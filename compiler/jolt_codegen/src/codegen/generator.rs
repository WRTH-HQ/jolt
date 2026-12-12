//! The LLVM module of one program: its functions, the runtime functions it
//! calls, and the object file.

use std::collections::HashMap;
use std::path::Path;

use inkwell::AddressSpace;
use inkwell::OptimizationLevel;
use inkwell::basic_block::BasicBlock;
use inkwell::builder::{Builder, BuilderError};
use inkwell::context::Context;
use inkwell::debug_info::DILocation;
use inkwell::module::{Linkage, Module};
use inkwell::passes::PassBuilderOptions;
use inkwell::targets::{
    CodeModel, FileType, InitializationConfig, RelocMode, Target, TargetData, TargetMachine,
};
use inkwell::types::{BasicMetadataTypeEnum, BasicType, BasicTypeEnum, IntType, StructType};
use inkwell::values::{
    BasicValueEnum, FunctionValue, InstructionValue, IntValue, MetadataValue, PointerValue,
};

use jolt_sema::evaluate::Constants;
use jolt_sema::names::{Names, Together, VariableId};
use jolt_sema::ownership::Ownership;
use jolt_sema::pipeline::Parts;
use jolt_sema::types::{Array, Callable, Channel, Type, Types};
use jolt_syntax::source::SourceFile;
use jolt_syntax::syntax::{
    ExprId, FunctionBody, FunctionId, FunctionKind, ItemKind, Pattern, Stmt, Tree,
};

use super::callback::Holds;
use super::channel::ChannelCode;
use super::debug::{ActiveScope, DebugInfo, FunctionInfo, LocalInfo};
use super::isolate::IsolatedTask;
use super::object::Lent;
use super::spawn::Spawned;
use super::task::{Held, Task};
use super::together::GroupCode;

/// A checked program and the function it starts in.
pub struct Program<'p> {
    pub source: &'p SourceFile,
    pub parts: &'p Parts,
    pub tree: &'p Tree,
    pub names: &'p Names,
    pub types: &'p Types,
    pub ownership: &'p Ownership,
    pub constants: &'p Constants,
    pub main: Option<FunctionId>,
    pub no_runtime: bool,
}

/// What building an instruction gives. An error is a mistake in the
/// generator, never in the program being compiled.
pub(super) type Built<T> = Result<T, BuilderError>;

/// Writes the object file of `program` to `object`.
pub fn write_object(program: &Program, object: &Path, optimize: bool) -> Result<(), String> {
    static NATIVE: std::sync::OnceLock<Result<(), String>> = std::sync::OnceLock::new();
    NATIVE
        .get_or_init(|| Target::initialize_native(&InitializationConfig::default()))
        .clone()?;
    let triple = TargetMachine::get_default_triple();
    let target = Target::from_triple(&triple).map_err(|error| error.to_string())?;
    let level = if optimize {
        OptimizationLevel::Aggressive
    } else {
        OptimizationLevel::None
    };
    let machine = target
        .create_target_machine(
            &triple,
            "generic",
            "",
            level,
            RelocMode::PIC,
            CodeModel::Default,
        )
        .ok_or("LLVM cannot make code for this computer")?;

    let context = Context::create();
    let module = context.create_module(program.source.path());
    module.set_triple(&triple);
    module.set_data_layout(&machine.get_target_data().get_data_layout());

    let target = machine.get_target_data();
    let mut generator = Generator::new(&context, module, target, program, optimize);
    generator
        .program()
        .map_err(|error| format!("the code generator made a wrong instruction: {error}"))?;
    generator.debug.finalize();
    let has_tasks = generator.has_tasks();
    let module = generator.module;
    let uwtable_kind = inkwell::attributes::Attribute::get_named_enum_kind_id("uwtable");
    let uwtable = context.create_enum_attribute(uwtable_kind, 2);
    let mut current = module.get_first_function();
    while let Some(function) = current {
        if function.get_first_basic_block().is_some() {
            function.add_attribute(inkwell::attributes::AttributeLoc::Function, uwtable);
        }
        current = function.get_next_function();
    }
    module
        .verify()
        .map_err(|error| format!("the code generator made wrong code:\n{error}"))?;
    // concurrency #starting-tasks
    // A coroutine is split into the code that starts it, goes on with it
    // and ends it early, which LLVM does in passes of its own. Those
    // pass over the functions that something calls, so one that nothing
    // calls is dropped first.
    let passes = match (optimize, has_tasks) {
        (true, _) => Some("default<O3>"),
        (false, true) => Some("coro-early,globaldce,cgscc(coro-split),coro-cleanup"),
        (false, false) => None,
    };
    if let Some(passes) = passes {
        module
            .run_passes(passes, &machine, PassBuilderOptions::create())
            .map_err(|error| error.to_string())?;
    }
    machine
        .write_to_file(&module, FileType::Object, object)
        .map_err(|error| error.to_string())
}

/// The runtime's functions, by the names `runtime/src` gives them.
pub(super) struct Runtime<'ctx> {
    pub console_log: Writers<'ctx>,
    pub console_log_shown: FunctionValue<'ctx>,
    pub console_log_space: FunctionValue<'ctx>,
    pub console_log_end: FunctionValue<'ctx>,
    pub shown_new: FunctionValue<'ctx>,
    pub shown_open: FunctionValue<'ctx>,
    pub shown_field: FunctionValue<'ctx>,
    pub shown_class: FunctionValue<'ctx>,
    pub shown_open_collection: FunctionValue<'ctx>,
    pub shown_open_call: FunctionValue<'ctx>,
    pub shown_arrow: FunctionValue<'ctx>,
    pub console_begin: FunctionValue<'ctx>,
    pub shown_close: FunctionValue<'ctx>,
    pub shown_add: Writers<'ctx>,
    pub shown_add_null: FunctionValue<'ctx>,
    pub number_power: FunctionValue<'ctx>,
    pub number_parse: FunctionValue<'ctx>,
    pub f32_parse: FunctionValue<'ctx>,
    pub integer_parse: FunctionValue<'ctx>,
    pub number_fixed: FunctionValue<'ctx>,
    pub number_is_integer: FunctionValue<'ctx>,
    pub math: MathFunctions<'ctx>,
    pub integer_power: FunctionValue<'ctx>,
    pub string_equal: FunctionValue<'ctx>,
    pub text_drop: FunctionValue<'ctx>,
    pub task_room: FunctionValue<'ctx>,
    pub task_free: FunctionValue<'ctx>,
    pub task_begin: FunctionValue<'ctx>,
    pub task_done: FunctionValue<'ctx>,
    pub task_await: FunctionValue<'ctx>,
    pub task_finished: FunctionValue<'ctx>,
    pub task_later: FunctionValue<'ctx>,
    pub task_take: FunctionValue<'ctx>,
    pub task_holds_value: FunctionValue<'ctx>,
    pub task_release: FunctionValue<'ctx>,
    pub tasks_code: FunctionValue<'ctx>,
    pub tasks_group: FunctionValue<'ctx>,
    pub channel_new: FunctionValue<'ctx>,
    pub channel_retain: FunctionValue<'ctx>,
    pub channel_release: FunctionValue<'ctx>,
    pub channel_closed: FunctionValue<'ctx>,
    pub channel_send: FunctionValue<'ctx>,
    pub channel_receive: FunctionValue<'ctx>,
    pub channel_close: FunctionValue<'ctx>,
    pub shared_new: FunctionValue<'ctx>,
    pub shared_inside: FunctionValue<'ctx>,
    pub shared_retain: FunctionValue<'ctx>,
    pub shared_release: FunctionValue<'ctx>,
    pub shared_weak: FunctionValue<'ctx>,
    pub shared_lock: FunctionValue<'ctx>,
    pub shared_unlock: FunctionValue<'ctx>,
    pub weak_retain: FunctionValue<'ctx>,
    pub weak_release: FunctionValue<'ctx>,
    pub weak_deref: FunctionValue<'ctx>,
    pub taskset_new: FunctionValue<'ctx>,
    pub taskset_add: FunctionValue<'ctx>,
    pub taskset_join: FunctionValue<'ctx>,
    pub taskset_release: FunctionValue<'ctx>,
    pub tasks_run: FunctionValue<'ctx>,
    pub hash_integer: FunctionValue<'ctx>,
    pub hash_number: FunctionValue<'ctx>,
    pub hash_string: FunctionValue<'ctx>,
    pub hash_both: FunctionValue<'ctx>,
    pub string_compare: FunctionValue<'ctx>,
    pub string_retain: FunctionValue<'ctx>,
    pub string_release: FunctionValue<'ctx>,
    pub string_methods: StringMethods<'ctx>,
    // ownership #6
    pub array_with_capacity: FunctionValue<'ctx>,
    pub array_length: FunctionValue<'ctx>,
    pub array_elements: FunctionValue<'ctx>,
    pub array_emptied: FunctionValue<'ctx>,
    pub array_grow: FunctionValue<'ctx>,
    pub array_shrink: FunctionValue<'ctx>,
    pub array_range: FunctionValue<'ctx>,
    pub array_reverse: FunctionValue<'ctx>,
    pub array_shift: FunctionValue<'ctx>,
    pub array_grow_front: FunctionValue<'ctx>,
    pub array_sort_strings: FunctionValue<'ctx>,
    pub array_reorder: FunctionValue<'ctx>,
    pub array_retain: FunctionValue<'ctx>,
    pub array_release: FunctionValue<'ctx>,
    pub shown_open_array: FunctionValue<'ctx>,
    pub closure_new: FunctionValue<'ctx>,
    pub closure_retain: FunctionValue<'ctx>,
    pub closure_release: FunctionValue<'ctx>,
    pub box_new: FunctionValue<'ctx>,
    pub box_retain: FunctionValue<'ctx>,
    pub box_release: FunctionValue<'ctx>,
    pub mem_alloc: FunctionValue<'ctx>,
    pub mem_realloc: FunctionValue<'ctx>,
    pub mem_free: FunctionValue<'ctx>,
    pub text_new: FunctionValue<'ctx>,
    pub text_add: Writers<'ctx>,
    pub text_finish: FunctionValue<'ctx>,
    pub bug: FunctionValue<'ctx>,
    pub panic: FunctionValue<'ctx>,
    pub isolate_run: FunctionValue<'ctx>,
    pub task_isolate: FunctionValue<'ctx>,
    pub failed: FunctionValue<'ctx>,
    pub end: FunctionValue<'ctx>,
}

/// The runtime's functions behind `Math`.
// types #numbers
#[derive(Clone, Copy)]
pub(super) struct MathFunctions<'ctx> {
    pub round: FunctionValue<'ctx>,
    pub sign: FunctionValue<'ctx>,
    pub cbrt: FunctionValue<'ctx>,
    pub tan: FunctionValue<'ctx>,
    pub asin: FunctionValue<'ctx>,
    pub acos: FunctionValue<'ctx>,
    pub atan: FunctionValue<'ctx>,
    pub atan2: FunctionValue<'ctx>,
    pub hypot: FunctionValue<'ctx>,
}

/// The runtime's functions behind the methods of strings.
// types #strings
pub(super) struct StringMethods<'ctx> {
    pub includes: FunctionValue<'ctx>,
    pub starts_with: FunctionValue<'ctx>,
    pub ends_with: FunctionValue<'ctx>,
    pub trim: FunctionValue<'ctx>,
    pub cased: FunctionValue<'ctx>,
    pub repeat: FunctionValue<'ctx>,
    pub first: FunctionValue<'ctx>,
    pub own: FunctionValue<'ctx>,
    pub pad: FunctionValue<'ctx>,
    pub replace: FunctionValue<'ctx>,
    pub split_next: FunctionValue<'ctx>,
    pub is_position: FunctionValue<'ctx>,
    pub index_of: FunctionValue<'ctx>,
    pub last_index_of: FunctionValue<'ctx>,
    pub slice: FunctionValue<'ctx>,
    pub char_at: FunctionValue<'ctx>,
    pub step: FunctionValue<'ctx>,
}

/// A group of the runtime's functions that do one thing with the text of a
/// value, one function for each kind of value.
#[derive(Clone, Copy)]
pub(super) struct Writers<'ctx> {
    pub number: FunctionValue<'ctx>,
    pub f32: FunctionValue<'ctx>,
    pub integer: FunctionValue<'ctx>,
    pub unsigned: FunctionValue<'ctx>,
    pub boolean: FunctionValue<'ctx>,
    pub string: FunctionValue<'ctx>,
}

/// A loop or a `switch` around the statement being written.
pub(super) struct Breakable<'ctx> {
    /// Where a `continue` jumps to. `None` for a `switch`.
    pub next: Option<inkwell::basic_block::BasicBlock<'ctx>>,
    pub end: inkwell::basic_block::BasicBlock<'ctx>,
    pub depth: usize,
}

/// Builder insertion point and debug scope saved while writing an internal helper function.
pub(super) struct SavedBuilder<'ctx> {
    block: Option<BasicBlock<'ctx>>,
    location: Option<DILocation<'ctx>>,
    scope: Option<ActiveScope<'ctx>>,
}

pub(super) struct Generator<'ctx, 'p> {
    pub context: &'ctx Context,
    pub module: Module<'ctx>,
    pub builder: Builder<'ctx>,
    pub debug: DebugInfo<'ctx>,
    pub source: &'p SourceFile,
    pub tree: &'p Tree,
    pub names: &'p Names,
    pub types: &'p Types,
    pub ownership: &'p Ownership,
    pub(super) constants: &'p Constants,
    main: Option<FunctionId>,
    pub no_runtime: bool,
    pub optimize: bool,
    pub memcmp: FunctionValue<'ctx>,
    tbaa_kind: u32,
    tbaa_array_header: MetadataValue<'ctx>,
    tbaa_data: MetadataValue<'ctx>,
    pub runtime: Runtime<'ctx>,
    pub target: TargetData,
    pub size_type: IntType<'ctx>,
    pub string_type: StructType<'ctx>,
    // types #a-part-of-an-array-is-a-view
    pub view_type: StructType<'ctx>,
    pub functions: HashMap<FunctionId, FunctionValue<'ctx>>,
    pub string_of_set: Option<FunctionValue<'ctx>>,
    /// The code that calls a function the way a function of a type is
    /// called, for each function that is used as a value of that type
    /// and each kind of block it then has.
    pub passed: HashMap<(FunctionId, Callable, Holds), FunctionValue<'ctx>>,
    /// The code that lets go of what the variables of a kept closure
    /// hold, for each closure that is kept. `None` for one whose
    /// variables hold nothing counted.
    pub dropped: HashMap<FunctionId, Option<FunctionValue<'ctx>>>,
    pub variables: HashMap<VariableId, PointerValue<'ctx>>,
    pub borrowed_result: Option<Type>,
    pub breakables: Vec<Breakable<'ctx>>,
    pub scopes: Vec<Vec<(PointerValue<'ctx>, Type)>>,
    // ownership #3
    pub made: HashMap<PointerValue<'ctx>, PointerValue<'ctx>>,
    // objects #classes
    pub armed: HashMap<PointerValue<'ctx>, PointerValue<'ctx>>,
    // types #arrays-map-and-set
    pub element_code: HashMap<(Array, bool), FunctionValue<'ctx>>,
    pub held_arrays: HashMap<ExprId, PointerValue<'ctx>>,
    /// What the expression being written has worked out and not yet
    /// used, the first one first. No variable holds these, so code that
    /// leaves the function from the middle of the expression lets go
    /// of each: a task that is let go of while it waits there, and a
    /// `try` that returns its error.
    // concurrency #tasks-cannot-outlive-their-owner
    pub held: Vec<Held<'ctx>>,
    pub task: Option<Task<'ctx>>,
    // concurrency #A
    pub awaited_call: Option<ExprId>,
    pub lends_to_task: bool,
    pub spawned: HashMap<Spawned, FunctionValue<'ctx>>,
    pub spawned_unwritten: Vec<Spawned>,
    pub groups: HashMap<(Together, Type), GroupCode<'ctx>>,
    // concurrency #two-ways-for-tasks-to-exchange-data
    pub channels: HashMap<Channel, ChannelCode<'ctx>>,
    pub shared_dropped: HashMap<Type, FunctionValue<'ctx>>,
    pub lent_to_task: Vec<Lent<'ctx>>,
    /// Whether the call being written starts a task for an element of an
    /// array whose `map` an `await` waits through: it borrows what it is
    /// passed, and nothing in the function it is in ends the loan.
    pub lends_through_map: bool,
    // objects #equality
    pub equal_code: HashMap<Array, FunctionValue<'ctx>>,
    pub hash_code: HashMap<Array, FunctionValue<'ctx>>,
    pub box_drops: HashMap<jolt_sema::types::Object, FunctionValue<'ctx>>,
    pub box_clones: HashMap<jolt_sema::types::Object, FunctionValue<'ctx>>,
    pub recursive_clones: HashMap<jolt_sema::types::Object, FunctionValue<'ctx>>,
    pub recursive_eqs: HashMap<jolt_sema::types::Object, FunctionValue<'ctx>>,
    pub recursive_shows: HashMap<jolt_sema::types::Object, FunctionValue<'ctx>>,
    pub vtables: HashMap<(jolt_sema::types::Object, jolt_sema::types::Object), PointerValue<'ctx>>,
    pub constant_globals: HashMap<VariableId, PointerValue<'ctx>>,
    pub isolated_tasks: HashMap<IsolatedTask, FunctionValue<'ctx>>,
    pub isolated_unwritten: Vec<IsolatedTask>,
    pub isolated_crash_handlers: HashMap<Type, FunctionValue<'ctx>>,
    pub json_writers: HashMap<Type, FunctionValue<'ctx>>,
    pub json_readers: HashMap<Type, FunctionValue<'ctx>>,
    pub returning: Type,
    pub making: Option<(PointerValue<'ctx>, Type)>,
}

impl<'ctx, 'p> Generator<'ctx, 'p> {
    fn new(
        context: &'ctx Context,
        module: Module<'ctx>,
        target: TargetData,
        program: &Program<'p>,
        optimize: bool,
    ) -> Self {
        let size_type = context.ptr_sized_int_type(&target, None);
        let debug = DebugInfo::new(
            context,
            &module,
            program.source,
            program.parts,
            u64::from(size_type.get_bit_width()),
            optimize,
        );
        let pointer = context.ptr_type(AddressSpace::default());
        let number = context.f64_type();
        let byte = context.i8_type();
        let widest = context.i64_type();
        let nothing = context.void_type();
        let power_params = [
            widest.into(),
            widest.into(),
            context.i32_type().into(),
            byte.into(),
            pointer.into(),
        ];
        let declare = |name: &str, ty| module.add_function(name, ty, None);
        let string_params = [pointer.into(), size_type.into()];
        let two_strings = [
            pointer.into(),
            size_type.into(),
            pointer.into(),
            size_type.into(),
        ];
        let writers = |prefix: &str, before: &[BasicMetadataTypeEnum<'ctx>]| {
            let taking = |kind: &str, value: &[BasicMetadataTypeEnum<'ctx>]| {
                let params = [before, value].concat();
                declare(&format!("{prefix}_{kind}"), nothing.fn_type(&params, false))
            };
            Writers {
                number: taking("number", &[number.into()]),
                f32: taking("f32", &[context.f32_type().into()]),
                integer: taking("integer", &[widest.into()]),
                unsigned: taking("unsigned", &[widest.into()]),
                boolean: taking("boolean", &[byte.into()]),
                string: taking("string", &string_params),
            }
        };
        let one_pointer = nothing.fn_type(&[pointer.into()], false);
        let string_methods = {
            let string: [BasicMetadataTypeEnum<'ctx>; 2] = [pointer.into(), size_type.into()];
            let giving = |name: &str, between: &[BasicMetadataTypeEnum<'ctx>]| {
                let params = [&string, between, &[pointer.into()]].concat();
                declare(name, nothing.fn_type(&params, false))
            };
            // A method that cuts a part out of the string takes the
            // buffer of the string as well, which the part shares.
            let cutting = |name: &str, between: &[BasicMetadataTypeEnum<'ctx>]| {
                let params = [&string[..], &[pointer.into()], between, &[pointer.into()]].concat();
                declare(name, nothing.fn_type(&params, false))
            };
            let asking = |name: &str| declare(name, byte.fn_type(&two_strings, false));
            let at = BasicMetadataTypeEnum::from(size_type);
            let searching = |name: &str, after: &[BasicMetadataTypeEnum<'ctx>]| {
                let params = [&two_strings[..], after].concat();
                declare(name, size_type.fn_type(&params, false))
            };
            StringMethods {
                includes: asking("jolt_string_includes"),
                starts_with: asking("jolt_string_starts_with"),
                ends_with: asking("jolt_string_ends_with"),
                trim: cutting("jolt_string_trim", &[byte.into()]),
                cased: giving("jolt_string_cased", &[byte.into()]),
                repeat: cutting("jolt_string_repeat", &[number.into()]),
                first: cutting("jolt_string_first", &[number.into(), byte.into()]),
                own: cutting("jolt_string_own", &[]),
                pad: cutting(
                    "jolt_string_pad",
                    &[number.into(), pointer.into(), size_type.into(), byte.into()],
                ),
                replace: giving(
                    "jolt_string_replace",
                    &[
                        pointer.into(),
                        size_type.into(),
                        pointer.into(),
                        size_type.into(),
                        byte.into(),
                    ],
                ),
                is_position: declare(
                    "jolt_string_is_position",
                    byte.fn_type(&[pointer.into(), size_type.into(), at], false),
                ),
                index_of: searching("jolt_string_index_of", &[at]),
                last_index_of: searching("jolt_string_last_index_of", &[]),
                slice: cutting("jolt_string_slice", &[at, at]),
                char_at: cutting("jolt_string_char_at", &[at]),
                step: declare(
                    "jolt_string_step",
                    size_type.fn_type(&[pointer.into(), size_type.into(), at, byte.into()], false),
                ),
                split_next: declare(
                    "jolt_string_split_next",
                    byte.fn_type(
                        &[
                            pointer.into(),
                            size_type.into(),
                            pointer.into(),
                            pointer.into(),
                            size_type.into(),
                            pointer.into(),
                            pointer.into(),
                        ],
                        false,
                    ),
                ),
            }
        };
        let math = {
            let of_one = |name: &str| declare(name, number.fn_type(&[number.into()], false));
            let of_two =
                |name: &str| declare(name, number.fn_type(&[number.into(), number.into()], false));
            MathFunctions {
                round: of_one("jolt_math_round"),
                sign: of_one("jolt_math_sign"),
                cbrt: of_one("jolt_math_cbrt"),
                tan: of_one("jolt_math_tan"),
                asin: of_one("jolt_math_asin"),
                acos: of_one("jolt_math_acos"),
                atan: of_one("jolt_math_atan"),
                atan2: of_two("jolt_math_atan2"),
                hypot: of_two("jolt_math_hypot"),
            }
        };
        let stream = context.i32_type();
        let to_stream = nothing.fn_type(&[stream.into()], false);
        let runtime = Runtime {
            console_log: writers("jolt_console_log", &[stream.into()]),
            console_log_shown: declare(
                "jolt_console_log_shown",
                nothing.fn_type(&[stream.into(), pointer.into()], false),
            ),
            shown_new: declare("jolt_shown_new", pointer.fn_type(&[], false)),
            shown_open: declare("jolt_shown_open", one_pointer),
            shown_field: declare(
                "jolt_shown_field",
                nothing.fn_type(&[pointer.into(), pointer.into(), size_type.into()], false),
            ),
            shown_class: declare(
                "jolt_shown_class",
                nothing.fn_type(&[pointer.into(), pointer.into(), size_type.into()], false),
            ),
            shown_open_collection: declare(
                "jolt_shown_open_collection",
                nothing.fn_type(&[pointer.into(), pointer.into(), size_type.into()], false),
            ),
            shown_open_call: declare(
                "jolt_shown_open_call",
                nothing.fn_type(&[pointer.into(), pointer.into(), size_type.into()], false),
            ),
            shown_close: declare("jolt_shown_close", one_pointer),
            shown_add: writers("jolt_shown_add", &[pointer.into()]),
            shown_add_null: declare("jolt_shown_add_null", one_pointer),
            shown_arrow: declare("jolt_shown_arrow", one_pointer),
            console_begin: declare("jolt_console_begin", to_stream),
            console_log_space: declare("jolt_console_log_space", to_stream),
            console_log_end: declare("jolt_console_log_end", to_stream),
            number_power: declare(
                "jolt_number_power",
                number.fn_type(&[number.into(), number.into()], false),
            ),
            number_parse: declare(
                "jolt_number_parse",
                byte.fn_type(&[pointer.into(), size_type.into(), pointer.into()], false),
            ),
            f32_parse: declare(
                "jolt_f32_parse",
                byte.fn_type(&[pointer.into(), size_type.into(), pointer.into()], false),
            ),
            integer_parse: declare(
                "jolt_integer_parse",
                byte.fn_type(
                    &[
                        pointer.into(),
                        size_type.into(),
                        number.into(),
                        context.i32_type().into(),
                        byte.into(),
                        pointer.into(),
                    ],
                    false,
                ),
            ),
            number_fixed: declare(
                "jolt_number_fixed",
                nothing.fn_type(&[number.into(), number.into(), pointer.into()], false),
            ),
            number_is_integer: declare(
                "jolt_number_is_integer",
                byte.fn_type(&[number.into()], false),
            ),
            math,
            integer_power: declare("jolt_integer_power", byte.fn_type(&power_params, false)),
            string_equal: declare("jolt_string_equal", byte.fn_type(&two_strings, false)),
            text_drop: declare("jolt_text_drop", nothing.fn_type(&[pointer.into()], false)),
            task_room: declare(
                "jolt_task_room",
                pointer.fn_type(&[size_type.into()], false),
            ),
            task_free: declare("jolt_task_free", nothing.fn_type(&[pointer.into()], false)),
            task_begin: declare("jolt_task_begin", nothing.fn_type(&[pointer.into()], false)),
            task_done: declare("jolt_task_done", byte.fn_type(&[pointer.into()], false)),
            task_await: declare(
                "jolt_task_await",
                nothing.fn_type(&[pointer.into(), pointer.into()], false),
            ),
            task_finished: declare(
                "jolt_task_finished",
                nothing.fn_type(&[pointer.into()], false),
            ),
            task_later: declare("jolt_task_later", nothing.fn_type(&[pointer.into()], false)),
            task_take: declare("jolt_task_take", nothing.fn_type(&[pointer.into()], false)),
            task_holds_value: declare(
                "jolt_task_holds_value",
                byte.fn_type(&[pointer.into()], false),
            ),
            task_release: declare(
                "jolt_task_release",
                nothing.fn_type(&[pointer.into()], false),
            ),
            tasks_code: declare(
                "jolt_tasks_code",
                nothing.fn_type(&[pointer.into(), pointer.into()], false),
            ),
            channel_new: declare(
                "jolt_channel_new",
                pointer.fn_type(
                    &[
                        size_type.into(),
                        size_type.into(),
                        pointer.into(),
                        pointer.into(),
                        pointer.into(),
                        pointer.into(),
                    ],
                    false,
                ),
            ),
            channel_retain: declare(
                "jolt_channel_retain",
                nothing.fn_type(&[pointer.into()], false),
            ),
            channel_release: declare(
                "jolt_channel_release",
                nothing.fn_type(&[pointer.into()], false),
            ),
            channel_closed: declare(
                "jolt_channel_closed",
                byte.fn_type(&[pointer.into()], false),
            ),
            channel_send: declare(
                "jolt_channel_send",
                pointer.fn_type(&[pointer.into(), pointer.into()], false),
            ),
            channel_receive: declare(
                "jolt_channel_receive",
                pointer.fn_type(&[pointer.into(), size_type.into()], false),
            ),
            channel_close: declare(
                "jolt_channel_close",
                nothing.fn_type(&[pointer.into()], false),
            ),
            shared_new: declare(
                "jolt_shared_new",
                pointer.fn_type(&[size_type.into(), pointer.into()], false),
            ),
            shared_inside: declare(
                "jolt_shared_inside",
                pointer.fn_type(&[pointer.into()], false),
            ),
            shared_retain: declare(
                "jolt_shared_retain",
                nothing.fn_type(&[pointer.into()], false),
            ),
            shared_release: declare(
                "jolt_shared_release",
                nothing.fn_type(&[pointer.into()], false),
            ),
            shared_weak: declare(
                "jolt_shared_weak",
                pointer.fn_type(&[pointer.into()], false),
            ),
            shared_lock: declare(
                "jolt_shared_lock",
                byte.fn_type(&[pointer.into(), byte.into()], false),
            ),
            shared_unlock: declare(
                "jolt_shared_unlock",
                nothing.fn_type(&[pointer.into(), byte.into()], false),
            ),
            weak_retain: declare(
                "jolt_weak_retain",
                nothing.fn_type(&[pointer.into()], false),
            ),
            weak_release: declare(
                "jolt_weak_release",
                nothing.fn_type(&[pointer.into()], false),
            ),
            weak_deref: declare("jolt_weak_deref", pointer.fn_type(&[pointer.into()], false)),
            taskset_new: declare("jolt_taskset_new", pointer.fn_type(&[], false)),
            taskset_add: declare(
                "jolt_taskset_add",
                nothing.fn_type(&[pointer.into(), pointer.into()], false),
            ),
            taskset_join: declare(
                "jolt_taskset_join",
                pointer.fn_type(&[pointer.into()], false),
            ),
            taskset_release: declare(
                "jolt_taskset_release",
                nothing.fn_type(&[pointer.into()], false),
            ),
            tasks_group: declare(
                "jolt_tasks_group",
                pointer.fn_type(
                    &[
                        size_type.into(),
                        pointer.into(),
                        size_type.into(),
                        size_type.into(),
                        pointer.into(),
                        pointer.into(),
                        pointer.into(),
                    ],
                    false,
                ),
            ),
            tasks_run: declare("jolt_tasks_run", nothing.fn_type(&[pointer.into()], false)),
            hash_integer: declare("jolt_hash_integer", widest.fn_type(&[widest.into()], false)),
            hash_number: declare("jolt_hash_number", widest.fn_type(&[number.into()], false)),
            hash_string: declare("jolt_hash_string", widest.fn_type(&string_params, false)),
            hash_both: declare(
                "jolt_hash_both",
                widest.fn_type(&[widest.into(), widest.into()], false),
            ),
            string_compare: declare(
                "jolt_string_compare",
                context.i32_type().fn_type(&two_strings, false),
            ),
            string_retain: declare("jolt_string_retain", one_pointer),
            string_release: declare("jolt_string_release", one_pointer),
            string_methods,
            array_with_capacity: declare(
                "jolt_array_with_capacity",
                pointer.fn_type(&[size_type.into(), size_type.into(), pointer.into()], false),
            ),
            array_length: declare(
                "jolt_array_length",
                size_type.fn_type(&[pointer.into()], false),
            ),
            array_elements: declare(
                "jolt_array_elements",
                pointer.fn_type(&[pointer.into()], false),
            ),
            array_emptied: declare(
                "jolt_array_emptied",
                nothing.fn_type(&[pointer.into()], false),
            ),
            array_grow: declare(
                "jolt_array_grow",
                pointer.fn_type(
                    &[
                        pointer.into(),
                        size_type.into(),
                        pointer.into(),
                        pointer.into(),
                    ],
                    false,
                ),
            ),
            array_shrink: declare(
                "jolt_array_shrink",
                pointer.fn_type(&[pointer.into()], false),
            ),
            array_range: declare(
                "jolt_array_range",
                size_type.fn_type(
                    &[
                        size_type.into(),
                        number.into(),
                        number.into(),
                        byte.into(),
                        pointer.into(),
                    ],
                    false,
                ),
            ),
            array_reverse: declare(
                "jolt_array_reverse",
                nothing.fn_type(&[pointer.into(), size_type.into(), size_type.into()], false),
            ),
            array_shift: declare(
                "jolt_array_shift",
                byte.fn_type(&[pointer.into(), pointer.into()], false),
            ),
            array_grow_front: declare(
                "jolt_array_grow_front",
                pointer.fn_type(
                    &[
                        pointer.into(),
                        size_type.into(),
                        pointer.into(),
                        pointer.into(),
                    ],
                    false,
                ),
            ),
            array_sort_strings: declare(
                "jolt_array_sort_strings",
                nothing.fn_type(&[pointer.into(), size_type.into()], false),
            ),
            array_reorder: declare(
                "jolt_array_reorder",
                nothing.fn_type(
                    &[
                        pointer.into(),
                        size_type.into(),
                        size_type.into(),
                        pointer.into(),
                    ],
                    false,
                ),
            ),
            array_retain: declare("jolt_array_retain", one_pointer),
            array_release: declare("jolt_array_release", one_pointer),
            shown_open_array: declare("jolt_shown_open_array", one_pointer),
            closure_new: declare(
                "jolt_closure_new",
                pointer.fn_type(&[size_type.into(), pointer.into()], false),
            ),
            closure_retain: declare("jolt_closure_retain", one_pointer),
            closure_release: declare("jolt_closure_release", one_pointer),
            box_new: declare(
                "jolt_box_new",
                pointer.fn_type(&[size_type.into(), pointer.into()], false),
            ),
            box_retain: declare("jolt_box_retain", one_pointer),
            box_release: declare("jolt_box_release", one_pointer),
            mem_alloc: declare(
                "jolt_mem_alloc",
                pointer.fn_type(&[size_type.into(), size_type.into()], false),
            ),
            mem_realloc: declare(
                "jolt_mem_realloc",
                pointer.fn_type(&[pointer.into(), size_type.into(), size_type.into()], false),
            ),
            mem_free: declare("jolt_mem_free", one_pointer),
            text_new: declare("jolt_text_new", pointer.fn_type(&[], false)),
            text_add: writers("jolt_text_add", &[pointer.into()]),
            text_finish: declare(
                "jolt_text_finish",
                nothing.fn_type(&[pointer.into(), pointer.into()], false),
            ),
            bug: declare("jolt_bug", nothing.fn_type(&string_params, false)),
            panic: declare(
                "jolt_panic",
                nothing.fn_type(
                    &[
                        pointer.into(),
                        size_type.into(),
                        pointer.into(),
                        size_type.into(),
                    ],
                    false,
                ),
            ),
            isolate_run: declare(
                "jolt_isolate_run",
                byte.fn_type(
                    &[
                        pointer.into(),
                        pointer.into(),
                        pointer.into(),
                        pointer.into(),
                    ],
                    false,
                ),
            ),
            task_isolate: declare(
                "jolt_task_isolate",
                nothing.fn_type(&[pointer.into(), pointer.into()], false),
            ),
            failed: declare("jolt_failed", nothing.fn_type(&[], false)),
            end: declare("jolt_end", nothing.fn_type(&[], false)),
        };
        let cold_id = inkwell::attributes::Attribute::get_named_enum_kind_id("cold");
        let noreturn_id = inkwell::attributes::Attribute::get_named_enum_kind_id("noreturn");
        let nocapture_id = inkwell::attributes::Attribute::get_named_enum_kind_id("nocapture");
        let cold = context.create_enum_attribute(cold_id, 0);
        let noreturn = context.create_enum_attribute(noreturn_id, 0);
        let nocapture = context.create_enum_attribute(nocapture_id, 0);
        for func in [runtime.bug, runtime.panic] {
            func.add_attribute(inkwell::attributes::AttributeLoc::Function, cold);
            func.add_attribute(inkwell::attributes::AttributeLoc::Function, noreturn);
        }
        for func in [runtime.array_grow, runtime.array_grow_front] {
            func.add_attribute(inkwell::attributes::AttributeLoc::Function, cold);
            func.add_attribute(inkwell::attributes::AttributeLoc::Param(0), nocapture);
        }
        for func in [
            runtime.array_length,
            runtime.array_elements,
            runtime.array_emptied,
            runtime.array_shrink,
            runtime.array_reverse,
            runtime.array_shift,
            runtime.array_sort_strings,
            runtime.array_reorder,
            runtime.array_retain,
            runtime.array_release,
            runtime.string_retain,
            runtime.string_release,
            runtime.string_equal,
            runtime.string_compare,
            runtime.string_methods.includes,
            runtime.string_methods.starts_with,
            runtime.string_methods.ends_with,
        ] {
            func.add_attribute(inkwell::attributes::AttributeLoc::Param(0), nocapture);
        }
        for func in [
            runtime.string_equal,
            runtime.string_compare,
            runtime.string_methods.includes,
            runtime.string_methods.starts_with,
            runtime.string_methods.ends_with,
        ] {
            func.add_attribute(inkwell::attributes::AttributeLoc::Param(2), nocapture);
        }
        runtime
            .text_finish
            .add_attribute(inkwell::attributes::AttributeLoc::Param(1), nocapture);
        let readonly_id = inkwell::attributes::Attribute::get_named_enum_kind_id("readonly");
        let nounwind_id = inkwell::attributes::Attribute::get_named_enum_kind_id("nounwind");
        let readonly = context.create_enum_attribute(readonly_id, 0);
        let nounwind = context.create_enum_attribute(nounwind_id, 0);
        let memcmp = module.add_function(
            "memcmp",
            context
                .i32_type()
                .fn_type(&[pointer.into(), pointer.into(), size_type.into()], false),
            None,
        );
        memcmp.add_attribute(inkwell::attributes::AttributeLoc::Function, nounwind);
        memcmp.add_attribute(inkwell::attributes::AttributeLoc::Param(0), nocapture);
        memcmp.add_attribute(inkwell::attributes::AttributeLoc::Param(0), readonly);
        memcmp.add_attribute(inkwell::attributes::AttributeLoc::Param(1), nocapture);
        memcmp.add_attribute(inkwell::attributes::AttributeLoc::Param(1), readonly);

        let zero_i64 = context.i64_type().const_zero();
        let tbaa_root = context.metadata_node(&[context.metadata_string("Jolt TBAA").into()]);
        let tbaa_header_ty = context.metadata_node(&[
            context.metadata_string("array_header").into(),
            tbaa_root.into(),
            zero_i64.into(),
        ]);
        let tbaa_array_header = context.metadata_node(&[
            tbaa_header_ty.into(),
            tbaa_header_ty.into(),
            zero_i64.into(),
        ]);
        let tbaa_data_ty = context.metadata_node(&[
            context.metadata_string("jolt_data").into(),
            tbaa_root.into(),
            zero_i64.into(),
        ]);
        let tbaa_data =
            context.metadata_node(&[tbaa_data_ty.into(), tbaa_data_ty.into(), zero_i64.into()]);
        let tbaa_kind = context.get_kind_id("tbaa");

        Self {
            context,
            builder: context.create_builder(),
            debug,
            source: program.source,
            tree: program.tree,
            names: program.names,
            types: program.types,
            ownership: program.ownership,
            constants: program.constants,
            main: program.main,
            no_runtime: program.no_runtime,
            optimize,
            memcmp,
            tbaa_kind,
            tbaa_array_header,
            tbaa_data,
            runtime,
            target,
            size_type,
            string_type: context
                .struct_type(&[pointer.into(), size_type.into(), pointer.into()], false),
            view_type: context.struct_type(&[pointer.into(), size_type.into()], false),
            functions: HashMap::new(),
            string_of_set: None,
            passed: HashMap::new(),
            dropped: HashMap::new(),
            variables: HashMap::new(),
            borrowed_result: None,
            breakables: Vec::new(),
            scopes: Vec::new(),
            made: HashMap::new(),
            armed: HashMap::new(),
            element_code: HashMap::new(),
            held: Vec::new(),
            task: None,
            awaited_call: None,
            lends_to_task: false,
            lent_to_task: Vec::new(),
            lends_through_map: false,
            spawned: HashMap::new(),
            spawned_unwritten: Vec::new(),
            groups: HashMap::new(),
            channels: HashMap::new(),
            shared_dropped: HashMap::new(),
            held_arrays: HashMap::new(),
            equal_code: HashMap::new(),
            hash_code: HashMap::new(),
            box_drops: HashMap::new(),
            box_clones: HashMap::new(),
            recursive_clones: HashMap::new(),
            recursive_eqs: HashMap::new(),
            recursive_shows: HashMap::new(),
            vtables: HashMap::new(),
            constant_globals: HashMap::new(),
            isolated_tasks: HashMap::new(),
            isolated_unwritten: Vec::new(),
            isolated_crash_handlers: HashMap::new(),
            json_writers: HashMap::new(),
            json_readers: HashMap::new(),
            returning: Type::Void,
            making: None,
            module,
        }
    }

    fn program(&mut self) -> Built<()> {
        let functions: Vec<FunctionId> = self
            .tree
            .root()
            .iter()
            .filter_map(|&stmt| match self.tree.stmt(stmt) {
                Stmt::Item(item) => match item.kind {
                    ItemKind::Function { function, .. } => Some(function),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        // objects #interfaces-with-methods
        // A function that takes an object of any class an interface fits
        // is compiled as its copies, one for each class it is used with.
        let copies = self.tree.instances().iter().map(|copy| copy.function);
        let functions = functions.into_iter().chain(copies);
        let closures = self.names.local_functions();
        let methods = self.names.methods();
        let functions = functions.chain(methods).chain(closures);
        // objects #generics
        let tree = self.tree;
        let is_written_to_copy = |function: FunctionId| {
            // A method of a class with type parameters is compiled in
            // the copies of the class.
            let of_generic_class = self.names.class_of(function).is_some_and(|class| {
                let generic = match tree.stmt(class) {
                    Stmt::Item(item) => matches!(&item.kind,
                        ItemKind::Class(class) if !class.type_params.is_empty()),
                    _ => false,
                };
                (generic && tree.class_copied(class).is_none())
                    || self.types.is_class_pattern(class)
            });
            let generic = !tree.function(function).type_params.is_empty();
            of_generic_class
                || (!tree.is_copy(function) && (generic || self.types.is_copied(function)))
        };
        let functions: Vec<FunctionId> = functions.collect();
        let copied: Vec<FunctionId> = functions
            .iter()
            .copied()
            .filter(|&function| is_written_to_copy(function))
            .collect();
        let functions = functions.into_iter().filter(|&function| {
            !copied
                .iter()
                .any(|&outer| function == outer || tree.is_inside(function, outer))
        });
        // projects #the-standard-library
        // A function of the runtime has no body to compile, and a module
        // of the library that the file does not import is left out.
        let no_runtime = self.no_runtime;
        let functions = functions.filter(|&function| {
            let body_at = match tree.function(function).body {
                FunctionBody::None => return false,
                FunctionBody::Block(body) => tree.stmt_span(body).start,
                FunctionBody::Expr(body) => tree.expr_span(body).start,
            };
            match tree.library_at(body_at) {
                Some(library) => (!no_runtime && library.is_empty()) || self.names.imports(library),
                None => true,
            }
        });
        let mut seen = std::collections::HashSet::new();
        let functions: Vec<FunctionId> = functions.filter(|f| seen.insert(*f)).collect();
        // Every function is declared before any body is written, so a call
        // can name a function that comes later in the file.
        for &function in &functions {
            self.declare(function);
        }
        for &function in &functions {
            if self.types.is_exported_extern(function) {
                self.declare_exported_extern(function);
            }
        }
        self.define_string_of_set()?;
        if !self.no_runtime {
            self.define_boxed_helpers()?;
        }
        for &function in &functions {
            self.define(function)?;
        }
        for &function in &functions {
            if self.types.is_exported_extern(function) {
                self.define_exported_extern(function)?;
            }
        }
        self.write_spawned()?;
        self.write_isolated()?;
        if let Some(main) = self.main {
            self.entry(main)?;
        }
        Ok(())
    }

    pub(super) fn llvm_type(&self, ty: Type) -> BasicTypeEnum<'ctx> {
        match ty {
            Type::Number => self.context.f64_type().into(),
            Type::F32 => self.context.f32_type().into(),
            Type::Integer(integer) => self.integer_type(integer).into(),
            Type::Boolean => self.context.bool_type().into(),
            Type::String => self.string_type.into(),
            Type::StringPos => self.size_type.into(),
            Type::Object(object) => self.object_type(object).into(),
            Type::Array(_) => self.context.ptr_type(AddressSpace::default()).into(),
            Type::FixedArray(fixed) => self.fixed_array_type(fixed).into(),
            Type::View(..) => self.view_type.into(),
            Type::Optional(optional) => self.optional_type(optional),
            // types #union-types
            Type::StringSet(_) => self.context.i32_type().into(),
            Type::Enum(of) => self.llvm_type(self.types.kept_as(of)),
            // A function is called through its address, with the places
            // of the variables it uses.
            Type::Function(_) => {
                let pointer = self.context.ptr_type(AddressSpace::default());
                self.context
                    .struct_type(&[pointer.into(), pointer.into()], false)
                    .into()
            }
            Type::Union(union) => self.union_type(union).into(),
            // A `null` that no optional type takes in is a bit nothing reads.
            Type::Null => self.context.bool_type().into(),
            // A promise is the address of the block of its task.
            Type::Promise(_)
            | Type::Channel(_)
            | Type::Shared(_)
            | Type::Weak(_)
            | Type::TaskGroup
            | Type::Pointer(_) => self.context.ptr_type(AddressSpace::default()).into(),
            Type::Atomic(atomic) => self.atomic_storage_type(atomic).into(),
            Type::Arena => self.arena_type().into(),
            Type::Void | Type::Error | Type::Undecided(_) => {
                unreachable!("the checker gives every value a type")
            }
        }
    }

    pub(super) fn param_types(&self, function: FunctionId) -> Vec<(VariableId, Type)> {
        let params = &self.tree.function(function).params;
        let variables = params.iter().map(|param| {
            let variable = self.names.binding(param.pattern);
            variable.expect("the checker accepts only named parameters")
        });
        let taken = self.types.params(function).iter().copied();
        variables.zip(taken).collect()
    }

    /// The type a function takes a parameter of type `ty` as. An object is
    /// lent: the function gets a pointer to where the caller keeps it.
    // ownership #2
    pub(super) fn param_type(&self, ty: Type) -> BasicMetadataTypeEnum<'ctx> {
        if self.is_lent(ty) {
            self.context.ptr_type(AddressSpace::default()).into()
        } else {
            self.llvm_type(ty).into()
        }
    }

    pub(super) fn is_lent(&self, ty: Type) -> bool {
        match ty {
            Type::Object(_)
            | Type::Function(_)
            | Type::Array(_)
            | Type::FixedArray(_)
            | Type::Atomic(_)
            | Type::Arena => true,
            Type::Union(union) => self.types.holds_object(union),
            Type::Optional(optional) => self.is_lent(self.types.inner(optional)),
            _ => false,
        }
    }

    fn declare(&mut self, id: FunctionId) {
        let written = self.param_types(id);
        let written = written.iter().map(|&(_, ty)| self.param_type(ty));
        // A closure is passed the place of each variable it uses from
        // around it.
        let pointer = self.context.ptr_type(AddressSpace::default());
        let used = self.names.captures(id).iter().map(|_| pointer.into());
        // A method is passed the place of the object it is called on.
        let receiver = self.names.receiver_parameter(self.tree, id);
        let receiver = receiver.map(|_| pointer.into());
        // An `async` function is passed last how its task starts:
        // whether it goes on without its caller, and so holds what it is
        // passed itself, and whether it is a task of its own from its
        // first line, as `spawn` starts one.
        let is_async = self.tree.function(id).is_async;
        let how = self.context.bool_type().into();
        let how = is_async.then_some([how, how]).into_iter().flatten();
        let params: Vec<BasicMetadataTypeEnum> =
            written.chain(receiver).chain(used).chain(how).collect();
        let made = self.made_by(id);
        let ty = match self.types.result(id) {
            // A constructor returns the object it makes.
            _ if made.is_some() => {
                let (_, object) = made.expect("checked by the guard");
                self.llvm_type(object).fn_type(&params, false)
            }
            Type::Void => self.context.void_type().fn_type(&params, false),
            // A borrowed result is where the object is kept.
            _ if self.types.returns_place(id) => {
                let pointer = self.context.ptr_type(AddressSpace::default());
                pointer.fn_type(&params, false)
            }
            result => self.llvm_type(result).fn_type(&params, false),
        };
        // The prefix keeps a Jolt function apart from the C functions the
        // program is linked with, `main` above all, and a closure apart
        // from a function of the same name.
        let name = match self.tree.function(id).name {
            Some(name) => format!("jolt.{}", self.tree.text(name.symbol)),
            None => "jolt.closure".to_owned(),
        };
        let value = self.module.add_function(&name, ty, Some(Linkage::Internal));
        self.functions.insert(id, value);
    }

    fn made_by(&self, function: FunctionId) -> Option<(VariableId, Type)> {
        if self.tree.function(function).kind != FunctionKind::Constructor {
            return None;
        }
        let this = self.names.receiver(function)?;
        Some((this, self.types.variable(this)))
    }

    fn define(&mut self, id: FunctionId) -> Built<()> {
        let result = self.define_body(id);
        self.debug.leave_function(&self.builder);
        result
    }

    fn define_body(&mut self, id: FunctionId) -> Built<()> {
        let tree = self.tree;
        let body = &tree.function(id).body;
        let function = self.functions[&id];
        let entry = self.context.append_basic_block(function, "entry");
        self.builder.position_at_end(entry);
        self.enter_function_debug(id, function);
        self.variables.clear();
        self.scopes.clear();
        self.made.clear();
        self.armed.clear();
        self.returning = self.returned_by(id);
        let returns_place = self.types.returns_place(id);
        self.borrowed_result = returns_place.then(|| self.types.result(id));
        self.task = None;
        self.held.clear();
        let is_async = self.tree.function(id).is_async;
        if is_async {
            self.task_begin(self.returned_by(id))?;
        }
        self.enter();
        for (index, (variable, ty)) in self.param_types(id).into_iter().enumerate() {
            let value = function.get_nth_param(index as u32);
            let value = value.expect("declared with this parameter");
            let param = &self.tree.function(id).params[index];
            if let Some(default) = param.default {
                let owns = is_async.then(|| self.task_owns(id, index));
                self.parameter_or_default(variable, value, ty, default, owns)?;
            } else if self.is_lent(ty) {
                let caller = value.into_pointer_value();
                let place = match is_async {
                    true => self.task_parameter(caller, ty, self.task_owns(id, index))?,
                    false => caller,
                };
                self.variables.insert(variable, place);
            } else {
                let place = self.room(ty)?;
                self.builder.build_store(place, value)?;
                self.declare_local_debug(variable, place, ty, Some(index as u32 + 1));
                self.variables.insert(variable, place);
                self.own(place, ty);
            }
            if !matches!(self.tree.pattern(param.pattern), Pattern::Name(_)) {
                let place = self.variables[&variable];
                let param_ty = self.types.variable(variable);
                self.bind_pattern_from_place(param.pattern, place, param_ty)?;
            }
        }
        if let Some((param, this)) = self.names.receiver_parameter(self.tree, id) {
            let place = function.get_nth_param(param as u32);
            let place = place.expect("declared with this parameter");
            let caller = place.into_pointer_value();
            let place = match is_async {
                true => {
                    let object = self.types.variable(this);
                    self.task_parameter(caller, object, self.task_owns(id, param))?
                }
                false => caller,
            };
            self.variables.insert(this, place);
        }
        self.making = None;
        if let Some((this, object)) = self.made_by(id) {
            let place = self.made(object)?;
            self.variables.insert(this, place);
            self.making = Some((place, object));
        }
        for (param, variable) in self.names.captured_parameters(self.tree, id) {
            let place = function.get_nth_param(param as u32);
            let place = place.expect("declared with this parameter");
            let place = place.into_pointer_value();
            // A task that goes on without its caller takes the variables
            // its closure uses with it.
            let place = match is_async {
                true => {
                    let ty = self.types.variable(variable);
                    self.task_parameter(place, ty, self.task_goes_on())?
                }
                false => place,
            };
            self.variables.insert(variable, place);
        }
        if is_async {
            let later = function.get_last_param();
            let later = later.expect("an `async` function is passed how its task starts");
            self.task_waits_to_start(Some(later.into_int_value()))?;
        }
        match body {
            FunctionBody::Block(body) => self.stmt(*body)?,
            // errors #errors-and-bugs-are-different-things
            FunctionBody::Expr(value) if self.names.is_panic(self.tree, *value) => {
                self.expr(*value)?;
            }
            FunctionBody::Expr(value) => self.returned(Some(*value))?,
            FunctionBody::None => unreachable!("the checker accepts only functions with a body"),
        }
        self.leave()?;
        if is_async {
            if !self.ended() {
                self.give_back(None)?;
            }
            return self.task_end();
        }
        if !self.ended() {
            // The checker has shown that a function with a result never
            // gets here.
            match (self.types.result(id), self.making) {
                (_, Some((place, object))) => {
                    let made = self
                        .builder
                        .build_load(self.llvm_type(object), place, "made")?;
                    self.builder.build_return(Some(&made))?
                }
                (Type::Void, None) => self.builder.build_return(None)?,
                _ => self.builder.build_unreachable()?,
            };
        }
        Ok(())
    }

    fn enter_function_debug(&mut self, id: FunctionId, function: FunctionValue<'ctx>) {
        let decl = self.tree.function(id);
        let (name, offset) = match decl.name {
            Some(name) => (self.tree.text(name.symbol), name.span.start),
            None => {
                let offset = match decl.body {
                    FunctionBody::Block(body) => self.tree.stmt_span(body).start,
                    FunctionBody::Expr(body) => self.tree.expr_span(body).start,
                    FunctionBody::None => 0,
                };
                ("<closure>", offset)
            }
        };
        let return_ty = self.types.result(id);
        let param_tys = self.types.params(id);
        self.debug.enter_function(
            &self.builder,
            self.source,
            function,
            FunctionInfo {
                name,
                offset,
                return_ty,
                param_tys,
            },
        );
    }

    pub(super) fn set_debug_location(&self, offset: u32) {
        self.debug.set_location(&self.builder, self.source, offset);
    }

    pub(super) fn declare_local_debug(
        &self,
        variable: VariableId,
        place: PointerValue<'ctx>,
        ty: Type,
        arg_no: Option<u32>,
    ) {
        let info = self.names.variable(variable);
        let name = self.tree.text(info.name.symbol);
        self.debug.declare_local(
            &self.builder,
            self.source,
            LocalInfo {
                name,
                offset: info.name.span.start,
                place,
                ty,
                arg_no,
            },
        );
    }

    pub(super) fn tag_array_header(&self, instr: InstructionValue<'ctx>) {
        let _ = instr.set_metadata(self.tbaa_array_header, self.tbaa_kind);
    }

    pub(super) fn tag_data(&self, instr: InstructionValue<'ctx>) {
        let _ = instr.set_metadata(self.tbaa_data, self.tbaa_kind);
    }

    pub(super) fn enter_internal_function(&mut self) -> SavedBuilder<'ctx> {
        let saved = SavedBuilder {
            block: self.builder.get_insert_block(),
            location: self.builder.get_current_debug_location(),
            scope: self.debug.take_scope(),
        };
        self.builder.unset_current_debug_location();
        saved
    }

    pub(super) fn leave_internal_function(&mut self, saved: SavedBuilder<'ctx>) {
        self.debug.restore_scope(saved.scope);
        if let Some(block) = saved.block {
            self.builder.position_at_end(block);
        }
        match saved.location {
            Some(location) => self.builder.set_current_debug_location(location),
            None => self.builder.unset_current_debug_location(),
        }
    }

    // types #optional
    fn parameter_or_default(
        &mut self,
        variable: VariableId,
        argument: BasicValueEnum<'ctx>,
        taken: Type,
        default: ExprId,
        owns: Option<IntValue<'ctx>>,
    ) -> Built<()> {
        let kept = self.types.variable(variable);
        let function = self.function();
        let absent = self.context.append_basic_block(function, "absent");
        let after = self.context.append_basic_block(function, "after");
        // An object stays where the caller keeps it. The one a default
        // makes is kept by the function, which lets go of it at its end.
        let lent = self.is_lent(taken);
        let (given, place) = if lent {
            let own = self.room(taken)?;
            self.builder.build_store(own, self.null(taken))?;
            self.own(own, taken);
            let caller = argument.into_pointer_value();
            let given = self
                .builder
                .build_load(self.llvm_type(taken), caller, "given")?;
            (given, own)
        } else {
            let place = self.room(kept)?;
            let inside = self.narrowed(argument, taken, kept)?;
            self.builder.build_store(place, inside)?;
            self.own(place, kept);
            (argument, place)
        };
        let present = self.is_present(given, taken)?;
        let start = self.builder.get_insert_block().expect("inside a function");
        self.builder
            .build_conditional_branch(present, after, absent)?;

        self.builder.position_at_end(absent);
        let value = self.value(default)?;
        let value = match (lent, kept == taken) {
            (true, false) => self.some(value, taken)?,
            _ => value,
        };
        self.builder.build_store(place, value)?;
        let absent_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        if !lent {
            self.variables.insert(variable, place);
            return Ok(());
        }
        let pointer = self.context.ptr_type(AddressSpace::default());
        let chosen = self.builder.build_phi(pointer, "kept")?;
        chosen.add_incoming(&[(&argument, start), (&place, absent_end)]);
        let chosen = chosen.as_basic_value().into_pointer_value();
        let kept_as = kept;
        let kept = self.narrowed_place(chosen, taken, kept)?;
        let kept = match owns {
            Some(owns) => self.task_parameter(kept, kept_as, owns)?,
            None => kept,
        };
        self.variables.insert(variable, kept);
        Ok(())
    }

    pub(super) fn main_function(&self) -> FunctionId {
        self.main.expect("entry requires a main function")
    }

    fn has_tasks(&self) -> bool {
        let mut functions = self.functions.keys();
        !self.spawned.is_empty()
            || !self.isolated_tasks.is_empty()
            || functions.any(|&function| self.tree.function(function).is_async)
    }

    fn entry(&mut self, main: FunctionId) -> Built<()> {
        let int = self.context.i32_type();
        let function = self
            .module
            .add_function("main", int.fn_type(&[], false), None);
        let entry = self.context.append_basic_block(function, "entry");
        self.builder.position_at_end(entry);
        if self.has_tasks() {
            self.tasks_code()?;
        }
        let result = if self.tree.function(main).is_async {
            self.main_task()?
        } else {
            let returned = self.builder.build_call(self.functions[&main], &[], "")?;
            returned.try_as_basic_value().basic()
        };
        // errors #main
        if let Some(result) = result {
            self.main_returned(result, self.returned_by(main))?;
        }
        if !self.no_runtime {
            self.builder.build_call(self.runtime.end, &[], "")?;
        }
        self.builder.build_return(Some(&int.const_zero()))?;
        Ok(())
    }

    pub(super) fn function(&self) -> FunctionValue<'ctx> {
        let block = self.builder.get_insert_block();
        let function = block.and_then(|block| block.get_parent());
        function.expect("the builder is inside a function")
    }

    pub(super) fn ended(&self) -> bool {
        let block = self.builder.get_insert_block();
        block.is_some_and(|block| block.get_terminator().is_some())
    }

    pub(super) fn room(&self, ty: Type) -> Built<PointerValue<'ctx>> {
        let place = self.room_of(self.llvm_type(ty))?;
        let align = self.types.align_of(ty);
        if align > 8
            && let Some(instruction) = place.as_instruction()
        {
            let _ = instruction.set_alignment(align as u32);
        }
        Ok(place)
    }

    pub(super) fn room_of(&self, ty: impl BasicType<'ctx>) -> Built<PointerValue<'ctx>> {
        let entry = self.function().get_first_basic_block();
        let entry = entry.expect("the function has its first block");
        let builder = self.context.create_builder();
        match entry.get_first_instruction() {
            Some(first) => builder.position_before(&first),
            None => builder.position_at_end(entry),
        }
        builder.build_alloca(ty, "variable")
    }
}
