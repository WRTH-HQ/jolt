//! The checker's tables, and the types of functions.

use std::collections::{HashMap, HashSet};
use std::mem;

use crate::flow::{Effects, Flows, Methods};
use crate::names::{Generic, Names, VariableId};
use jolt_syntax::diagnostic::{Diagnostic, ErrorName};
use jolt_syntax::modules;
use jolt_syntax::source::Span;
use jolt_syntax::syntax::{
    self, Expr, ExprId, FunctionBody, FunctionId, FunctionKind, Import, ImportNames, Item,
    ItemKind, Mode, Pattern, Stmt, StmtId, Symbol, Tree, TypeId,
};

use super::array::{ArrayMake, Arrays};
use super::bits::BitOperand;
use super::callback::{Callables, FunctionType};
use super::channel::Channels;
use super::class::{Classes, Start};
use super::cleanup;
use super::enums::{EnumValue, Enums};
use super::failure::{Outcome, Outcomes};
use super::fixed_array::FixedArrays;
use super::generic::BuiltIn;
use super::interface::{Implemented, Interfaces};
use super::json::JsonCall;
use super::mem::{AsmCall, MemCall};
use super::narrowing::{Known, Shown};
use super::object::{Field, Layout, Objects, Taker};
use super::optional::{self, Optionals};
use super::promise::Promises;
use super::result::Returns;
use super::shared::{SharedCall, Shareds};
use super::string_set::StringSets;
use super::ty::{
    Array, Atomic, Callable, Channel, Enum, FixedArray, Object, Optional, Pointer, Promise, Shared,
    StringSet, Type, Union, ViewKind,
};
use super::undecided::Decisions;
use super::union::Unions;

/// Checks every function in `tree`.
pub fn check(tree: &Tree, names: &Names, flows: &Flows) -> Types {
    let mut checker = Checker {
        tree,
        names,
        flows,
        signatures: HashMap::new(),
        checked: HashSet::new(),
        variables: HashMap::new(),
        exprs: HashMap::new(),
        decisions: Decisions::default(),
        literals: HashMap::new(),
        unchecked_literals: Vec::new(),
        unchecked_negations: Vec::new(),
        unchecked_bit_operands: Vec::new(),
        conversions: HashMap::new(),
        calls_before_result: Vec::new(),
        passed_for_result: Vec::new(),
        objects: Objects::default(),
        classes: Classes::default(),
        outcomes: Outcomes::default(),
        tried: HashMap::new(),
        methods_called: Methods::new(),
        set_through: None,
        property_parameters: HashSet::new(),
        searched: HashSet::new(),
        instance_checks: HashMap::new(),
        static_values: HashMap::new(),
        enums: Enums::default(),
        enum_members: HashMap::new(),
        optionals: Optionals::default(),
        string_sets: StringSets::default(),
        unions: Unions::default(),
        constants: HashMap::new(),
        first_given: HashSet::new(),
        works_out: false,
        worked_out: HashSet::new(),
        shown_by_sides: HashMap::new(),
        unset: HashSet::new(),
        chains: HashMap::new(),
        declared: HashMap::new(),
        parameters: HashSet::new(),
        moved_param_patterns: HashSet::new(),
        borrowed_results: HashMap::new(),
        borrowed_calls: HashSet::new(),
        taken_as_borrowed: HashMap::new(),
        borrows_made: HashSet::new(),
        covered: HashSet::new(),
        widened: HashSet::new(),
        callables: Callables::default(),
        promises: Promises::default(),
        channels: Channels::default(),
        shareds: Shareds::default(),
        shared_calls: Vec::new(),
        crash_error: None,
        promise_arrays_used: HashSet::new(),
        task_groups_used: HashSet::new(),
        awaited_calls: HashSet::new(),
        contextual: HashMap::new(),
        wanted_by: HashMap::new(),
        arrays: Arrays::default(),
        fixed_arrays: FixedArrays::default(),
        effects: Effects::new(),
        lazy_views: HashMap::new(),
        lazy_names: HashMap::new(),
        lazy_tests: HashMap::new(),
        hashes: HashSet::new(),
        same_keys: HashSet::new(),
        key_names: HashSet::new(),
        key_views: HashSet::new(),
        entry_names: HashSet::new(),
        key_takers: Vec::new(),
        interfaces: Interfaces::default(),
        to_implement: Vec::new(),
        implemented: Vec::new(),
        interface_allowed: false,
        view_allowed: false,
        instances_wanted: Vec::new(),
        type_parameters: HashMap::new(),
        parameter_types: HashSet::new(),
        extended: HashMap::new(),
        promised: HashMap::new(),
        types_read: Vec::new(),
        types_made: HashMap::new(),
        bound_classes: HashMap::new(),
        class_args: HashMap::new(),
        class_instances_wanted: Vec::new(),
        checked_classes: HashSet::new(),
        bound: HashMap::new(),
        pointers: Vec::new(),
        atomics: Vec::new(),
        copy_parameters: HashSet::new(),
        extern_functions: HashSet::new(),
        exported_extern_functions: HashSet::new(),
        layout_queries: HashMap::new(),
        json_calls: HashMap::new(),
        array_makes: HashMap::new(),
        array_from_calls: Vec::new(),
        mem_calls: HashMap::new(),
        asm_calls: HashMap::new(),
        indirection_depth: 0,
        in_progress_objects: HashMap::new(),
        boxed_interfaces: HashSet::new(),
        dynamic_interface_functions: HashSet::new(),
        main: None,
        diagnostics: Vec::new(),
    };
    checker.module();
    // objects #interfaces-with-methods
    // What is wrong in a function is wrong in each copy of it, and is
    // reported for the function as it is written.
    // A copy is checked once a call has said which types it is for,
    // and a copy can hold the call that says so for another.
    let written = checker.diagnostics.len();
    loop {
        let ready = tree.instances().iter().find(|copy| {
            checker.bound.contains_key(&copy.function) && !checker.checked.contains(&copy.function)
        });
        if let Some(copy) = ready {
            checker.function(copy.function);
            continue;
        }
        // objects #generics
        let ready = tree.class_instances().iter().find(|copy| {
            checker.bound_classes.contains_key(&copy.class)
                && !checker.checked_classes.contains(&copy.class)
        });
        let Some(copy) = ready else {
            break;
        };
        checker.checked_classes.insert(copy.class);
        if let Stmt::Item(item) = tree.stmt(copy.class)
            && let ItemKind::Class(class) = &item.kind
        {
            checker.class(copy.class, class);
        }
    }
    // A copy of a class for a type parameter of the code around it is
    // checked, and no code is made for it.
    let patterns = checker.bound_classes.iter().filter(|(_, types)| {
        let mut types = types.iter();
        types.any(|&ty| checker.mentions_type_parameter(ty))
    });
    let patterns: HashSet<StmtId> = patterns.map(|(&class, _)| class).collect();
    let in_copies = checker.diagnostics.split_off(written);
    for diagnostic in in_copies {
        let mut known = checker.diagnostics.iter();
        if !known.any(|known| known.is_at_place_of(&diagnostic)) {
            checker.diagnostics.push(diagnostic);
        }
    }
    checker.borrows_passed_for_result();
    checker.promise_arrays_kept_whole();
    checker.shared_results_owned();
    checker.array_from_results_owned();
    checker.task_groups_kept_by_owner();
    checker.implements_checked();
    checker.cleanup_limits();
    for (call, function) in mem::take(&mut checker.calls_before_result) {
        let Expr::Call { args, .. } = tree.expr(call) else {
            unreachable!("only a call waits for a result type");
        };
        if let ResultState::Known(result) = checker.signature(function).result {
            let result = checker.call_result(call, function, args, result);
            checker.exprs.insert(call, result);
            checker.unused_promise(None, call, result);
        }
    }
    let decisions = &checker.decisions;
    let results = checker.signatures.iter().filter_map(|(&id, signature)| {
        let ResultState::Known(result) = signature.result else {
            return None;
        };
        Some((id, decisions.resolve(result)))
    });
    let params = checker.signatures.iter().filter_map(|(&id, signature)| {
        let params = signature.params.as_ref()?.iter();
        Some((id, params.map(|&param| decisions.resolve(param)).collect()))
    });
    let params = params.collect();
    // types #arrays-map-and-set
    let made = checker.class_args.keys();
    let collections = made.filter_map(|&object| {
        let (name, _) = checker.collection_of(Type::Object(object))?;
        Some((object, name == "Map"))
    });
    let collections = collections.collect();
    let variables = checker.variables.into_iter();
    let exprs = checker.exprs.into_iter();
    let borrowed_results = checker.borrowed_results.into_iter();
    Types {
        collections,
        borrowed_results: borrowed_results
            .filter_map(|(id, borrowed)| borrowed.map(|_| id))
            .collect(),
        results: results.collect(),
        params,
        variables: variables
            .map(|(id, ty)| (id, decisions.resolve(ty)))
            .collect(),
        exprs: exprs.map(|(id, ty)| (id, decisions.resolve(ty))).collect(),
        literals: checker.literals,
        conversions: checker.conversions,
        objects: checker.objects,
        enums: checker.enums,
        enum_members: checker.enum_members,
        optionals: checker.optionals,
        promises: checker.promises,
        channels: checker.channels,
        shareds: checker.shareds,
        shared_calls: checker.shared_calls,
        string_sets: checker.string_sets,
        unions: checker.unions,
        callables: checker.callables,
        constants: checker.constants,
        worked_out: checker.worked_out,
        first_given: checker.first_given,
        widened: checker.widened,
        classes: checker.classes,
        outcomes: checker.outcomes,
        tried: checker.tried,
        methods_called: checker.methods_called,
        static_values: checker.static_values,
        instance_checks: checker.instance_checks,
        implemented: checker.implemented,
        instances_wanted: checker.instances_wanted,
        class_instances_wanted: checker.class_instances_wanted,
        class_patterns: patterns,
        arrays: checker.arrays,
        fixed_arrays: checker.fixed_arrays,
        effects: checker.effects,
        lazy_tests: checker.lazy_tests,
        hashes: checker.hashes,
        same_keys: checker.same_keys,
        key_names: checker.key_names,
        key_views: checker.key_views,
        entry_names: checker.entry_names,
        key_takers: checker.key_takers,
        interfaces: checker.interfaces,
        covered: checker.covered,
        borrows_made: checker.borrows_made,
        moved_param_patterns: checker.moved_param_patterns,
        pointers: checker.pointers,
        atomics: checker.atomics,
        copy_parameters: checker.copy_parameters,
        extern_functions: checker.extern_functions,
        exported_extern_functions: checker.exported_extern_functions,
        layout_queries: checker.layout_queries,
        array_makes: checker.array_makes,
        mem_calls: checker
            .mem_calls
            .into_iter()
            .map(|(id, call)| {
                let resolved = match call {
                    MemCall::Alloc { elem, count } => MemCall::Alloc {
                        elem: decisions.resolve(elem),
                        count,
                    },
                    MemCall::Realloc { elem, ptr, count } => MemCall::Realloc {
                        elem: decisions.resolve(elem),
                        ptr,
                        count,
                    },
                    MemCall::ArenaAlloc { arena, elem, count } => MemCall::ArenaAlloc {
                        arena,
                        elem: decisions.resolve(elem),
                        count,
                    },
                    other => other,
                };
                (id, resolved)
            })
            .collect(),
        asm_calls: checker
            .asm_calls
            .into_iter()
            .map(|(id, mut call)| {
                call.output = call.output.map(|ty| decisions.resolve(ty));
                (id, call)
            })
            .collect(),
        json_calls: checker
            .json_calls
            .into_iter()
            .map(|(id, call)| {
                let resolved = match call {
                    JsonCall::Parse { target, error } => JsonCall::Parse {
                        target: decisions.resolve(target),
                        error: decisions.resolve(error),
                    },
                    JsonCall::Stringify { value } => JsonCall::Stringify {
                        value: decisions.resolve(value),
                    },
                };
                (id, resolved)
            })
            .collect(),
        boxed_interfaces: checker.boxed_interfaces,
        dynamic_interface_functions: checker.dynamic_interface_functions,
        main: checker.main,
        diagnostics: checker.diagnostics,
    }
}

/// The type of everything in one file, with the errors found while
/// checking. The types can be relied on only when there are no errors.
#[derive(Debug)]
pub struct Types {
    results: HashMap<FunctionId, Type>,
    params: HashMap<FunctionId, Vec<Type>>,
    variables: HashMap<VariableId, Type>,
    exprs: HashMap<ExprId, Type>,
    literals: HashMap<ExprId, i128>,
    conversions: HashMap<ExprId, Type>,
    objects: Objects,
    enums: Enums,
    enum_members: HashMap<ExprId, EnumValue>,
    optionals: Optionals,
    promises: Promises,
    channels: Channels,
    shareds: Shareds,
    shared_calls: Vec<SharedCall>,
    string_sets: StringSets,
    unions: Unions,
    callables: Callables,
    constants: HashMap<VariableId, Option<ExprId>>,
    worked_out: HashSet<VariableId>,
    first_given: HashSet<ExprId>,
    collections: HashMap<Object, bool>,
    borrowed_results: HashSet<FunctionId>,
    moved_param_patterns: HashSet<(FunctionId, usize)>,
    widened: HashSet<ExprId>,
    classes: Classes,
    outcomes: Outcomes,
    tried: HashMap<ExprId, (Type, Type)>,
    methods_called: Methods,
    static_values: HashMap<ExprId, ExprId>,
    instance_checks: HashMap<ExprId, Type>,
    implemented: Vec<Implemented>,
    instances_wanted: Vec<(FunctionId, String)>,
    class_instances_wanted: Vec<(StmtId, String)>,
    class_patterns: HashSet<StmtId>,
    arrays: Arrays,
    fixed_arrays: FixedArrays,
    effects: Effects,
    // types #a-part-of-an-array-is-a-view
    lazy_tests: HashMap<ExprId, Callable>,
    hashes: HashSet<ExprId>,
    same_keys: HashSet<ExprId>,
    /// The variables of loops that stand for a key of a `Map` or a value
    /// of a `Set` where the collection keeps it, and the calls that give
    /// a view of them.
    key_names: HashSet<VariableId>,
    key_views: HashSet<ExprId>,
    // ownership #6
    entry_names: HashSet<VariableId>,
    /// Each function passed to `forEach` of a `Map` or a `Set`, with the
    /// argument that passes it and the number of its parameter that is
    /// handed a key.
    key_takers: Vec<(ExprId, FunctionId, usize)>,
    interfaces: Interfaces,
    covered: HashSet<ExprId>,
    borrows_made: HashSet<ExprId>,
    pointers: Vec<Type>,
    atomics: Vec<Type>,
    copy_parameters: HashSet<Object>,
    extern_functions: HashSet<FunctionId>,
    exported_extern_functions: HashSet<FunctionId>,
    layout_queries: HashMap<ExprId, (bool, Type)>,
    array_makes: HashMap<ExprId, ArrayMake>,
    mem_calls: HashMap<ExprId, MemCall>,
    asm_calls: HashMap<ExprId, AsmCall>,
    json_calls: HashMap<ExprId, JsonCall>,
    boxed_interfaces: HashSet<(Object, Object)>,
    dynamic_interface_functions: HashSet<FunctionId>,
    main: Option<FunctionId>,
    pub diagnostics: Vec<Diagnostic>,
}

impl Types {
    /// Whether `object` refers back to itself through an indirection.
    pub fn is_recursive(&self, object: Object) -> bool {
        self.objects.is_recursive(object)
    }

    /// All recursive object types in the program.
    pub fn recursive_objects(&self) -> Vec<Object> {
        self.objects.recursive_objects()
    }

    /// Whether `object` is an interface with methods (represented dynamically as `{ data, vtable }`).
    pub fn is_interface(&self, object: Object) -> bool {
        self.interfaces.methods(object).is_some()
    }

    /// The methods declared by an interface, in declaration order.
    pub fn interface_methods(&self, object: Object) -> &[(syntax::Name, FunctionId)] {
        self.interfaces.methods(object).unwrap_or(&[])
    }

    /// The method of concrete class `class` named `name`.
    pub fn class_method(&self, class: Object, name: Symbol) -> Option<FunctionId> {
        self.classes.method(class, name)
    }

    /// Every `(concrete_class, interface)` pair that needs a vtable for dynamic boxing.
    pub fn boxed_interfaces(&self) -> &HashSet<(Object, Object)> {
        &self.boxed_interfaces
    }

    /// The element type of a fixed-size array `Array<T, N>`.
    pub fn fixed_element(&self, fixed: FixedArray) -> Type {
        self.fixed_arrays.element(fixed)
    }

    /// The constant length of a fixed-size array `Array<T, N>`.
    pub fn fixed_length(&self, fixed: FixedArray) -> usize {
        self.fixed_arrays.length(fixed)
    }

    /// The target type of a `Pointer<T>`.
    pub fn pointee(&self, pointer: Pointer) -> Type {
        self.pointers[pointer.index()]
    }

    /// The inner element type of an `Atomic<T>`.
    pub fn atomic_inner(&self, atomic: Atomic) -> Type {
        self.atomics[atomic.index()]
    }

    /// Instantiated `(params, result)` signature of a generic interface's method, if any.
    pub fn interface_method_signature(
        &self,
        object: Object,
        name: Symbol,
    ) -> Option<&(Vec<Type>, Type)> {
        self.interfaces.method_signature(object, name)
    }

    /// Whether `function` is an `@extern("C") declare function`.
    pub fn is_extern(&self, function: FunctionId) -> bool {
        self.extern_functions.contains(&function)
    }

    /// Whether `function` is a defined `@extern("C")` function exported with C ABI.
    pub fn is_exported_extern(&self, function: FunctionId) -> bool {
        self.exported_extern_functions.contains(&function)
    }

    /// The layout attributes on `object`.
    pub fn layout(&self, object: Object) -> Layout {
        self.objects.layout(object)
    }

    /// For a `sizeOf<T>()` or `alignOf<T>()` call, `(is_align, target_type)`.
    pub fn layout_query(&self, expr: ExprId) -> Option<(bool, Type)> {
        self.layout_queries.get(&expr).copied()
    }

    pub fn json_call(&self, expr: ExprId) -> Option<JsonCall> {
        self.json_calls.get(&expr).copied()
    }

    pub fn array_make(&self, expr: ExprId) -> Option<ArrayMake> {
        self.array_makes.get(&expr).copied()
    }

    pub fn mem_call(&self, expr: ExprId) -> Option<MemCall> {
        self.mem_calls.get(&expr).copied()
    }

    pub fn asm_call(&self, expr: ExprId) -> Option<&AsmCall> {
        self.asm_calls.get(&expr)
    }
    /// The type of an expression's own value.
    pub fn of(&self, expr: ExprId) -> Type {
        self.exprs.get(&expr).copied().unwrap_or(Type::Error)
    }

    pub fn expr_types(&self) -> impl Iterator<Item = (ExprId, Type)> + '_ {
        self.exprs.iter().map(|(&id, &ty)| (id, ty))
    }

    /// Formats `ty` in Jolt surface syntax for editor hover and completions.
    pub fn format_type(&self, tree: &Tree, ty: Type) -> String {
        self.format_type_depth(tree, ty, 0)
    }

    fn format_type_depth(&self, tree: &Tree, ty: Type, depth: usize) -> String {
        if depth > 6 {
            return "...".to_owned();
        }
        if let Some(outcome) = self.outcomes.of(ty) {
            return format!(
                "Result<{}, {}>",
                self.format_type_depth(tree, outcome.value, depth + 1),
                self.format_type_depth(tree, outcome.error, depth + 1),
            );
        }
        match ty {
            Type::Number | Type::Undecided(_) => "number".to_owned(),
            Type::F32 => "f32".to_owned(),
            Type::Integer(int) => int.name().to_owned(),
            Type::Boolean => "boolean".to_owned(),
            Type::String => "string".to_owned(),
            Type::StringPos => "StringPos".to_owned(),
            Type::Null => "null".to_owned(),
            Type::Void => "void".to_owned(),
            Type::Error => "unknown".to_owned(),
            Type::TaskGroup => "TaskGroup".to_owned(),
            Type::Optional(opt) => {
                format!(
                    "{}?",
                    self.format_type_depth(tree, self.inner(opt), depth + 1)
                )
            }
            Type::Array(arr) => {
                format!(
                    "{}[]",
                    self.format_type_depth(tree, self.element(arr), depth + 1)
                )
            }
            Type::FixedArray(fixed) => format!(
                "Array<{}, {}>",
                self.format_type_depth(tree, self.fixed_element(fixed), depth + 1),
                self.fixed_length(fixed),
            ),
            Type::View(arr, kind) => {
                let inner = self.format_type_depth(tree, self.element(arr), depth + 1);
                match kind {
                    ViewKind::Writes => format!("mut View<{inner}>"),
                    ViewKind::Reads | ViewKind::Picks => format!("View<{inner}>"),
                }
            }
            Type::Promise(promise) => format!(
                "Promise<{}>",
                self.format_type_depth(tree, self.awaited(promise), depth + 1)
            ),
            Type::Channel(ch) => format!(
                "Channel<{}>",
                self.format_type_depth(tree, self.sent(ch), depth + 1)
            ),
            Type::Shared(sh) => format!(
                "Shared<{}>",
                self.format_type_depth(tree, self.shared(sh), depth + 1)
            ),
            Type::Weak(sh) => format!(
                "Weak<{}>",
                self.format_type_depth(tree, self.shared(sh), depth + 1)
            ),
            Type::Pointer(ptr) => format!(
                "Pointer<{}>",
                self.format_type_depth(tree, self.pointee(ptr), depth + 1)
            ),
            Type::Atomic(atom) => format!(
                "Atomic<{}>",
                self.format_type_depth(tree, self.atomic_inner(atom), depth + 1)
            ),
            Type::Arena => "Arena".to_owned(),
            Type::StringSet(set) => {
                let strings = self.set_strings();
                self.string_set_members(set)
                    .iter()
                    .map(|&n| format!("\"{}\"", strings[n as usize]))
                    .collect::<Vec<_>>()
                    .join(" | ")
            }
            Type::Enum(kind) => tree.text(self.enums.name(kind)).to_owned(),
            Type::Union(union) => self
                .members(union)
                .iter()
                .map(|&m| self.format_type_depth(tree, m, depth + 1))
                .collect::<Vec<_>>()
                .join(" | "),
            Type::Function(callable) => {
                let sig = self.callable(callable);
                let params: Vec<String> = sig
                    .params
                    .iter()
                    .map(|&p| self.format_type_depth(tree, p, depth + 1))
                    .collect();
                let ret = self.format_type_depth(tree, sig.result, depth + 1);
                format!("({}) => {ret}", params.join(", "))
            }
            Type::Object(obj) => {
                if let Some(name) = self.class_name(obj) {
                    return tree.text(name).to_owned();
                }
                if let Some(name) = self.objects.name(obj) {
                    return tree.text(name).to_owned();
                }
                let fields = self.fields(obj);
                if self.is_tuple(obj) {
                    let parts: Vec<String> = fields
                        .iter()
                        .map(|f| self.format_type_depth(tree, f.ty, depth + 1))
                        .collect();
                    return format!("[{}]", parts.join(", "));
                }
                let parts: Vec<String> = fields
                    .iter()
                    .map(|f| {
                        format!(
                            "{}: {}",
                            tree.text(f.name),
                            self.format_type_depth(tree, f.ty, depth + 1)
                        )
                    })
                    .collect();
                format!("{{ {} }}", parts.join("; "))
            }
        }
    }

    /// The type the value of an expression has where it is used. It
    /// differs from [`Types::of`] where an integer is used as a `number` or
    /// as a larger integer.
    pub fn used_as(&self, expr: ExprId) -> Type {
        let converted = self.conversions.get(&expr).copied();
        converted.unwrap_or_else(|| self.of(expr))
    }

    /// The value of a whole-number literal, with its `-` when it has one.
    pub fn literal(&self, expr: ExprId) -> Option<i128> {
        self.literals.get(&expr).copied()
    }

    pub fn variable(&self, variable: VariableId) -> Type {
        self.variables
            .get(&variable)
            .copied()
            .unwrap_or(Type::Error)
    }

    /// The fields of an object type, in the order it was first written
    /// with.
    pub fn fields(&self, object: Object) -> &[Field] {
        self.objects.fields(object)
    }

    /// Whether `object` is a tuple type `[A, B]`.
    pub fn is_tuple(&self, object: Object) -> bool {
        self.objects.is_tuple(object)
    }

    /// The type a value of an enum is stored as: a `number`, the integer
    /// type written for it, or the set of the strings of its members.
    pub fn kept_as(&self, of: Enum) -> Type {
        self.enums.kept_as(of)
    }

    /// The value of an expression that names a member of an enum.
    pub fn enum_member(&self, expr: ExprId) -> Option<EnumValue> {
        self.enum_members.get(&expr).copied()
    }

    /// The type an optional type adds `null` to.
    pub fn inner(&self, optional: Optional) -> Type {
        self.optionals.inner(optional)
    }

    /// The type of the values that go through a channel of the type
    /// `channel`.
    // concurrency #two-ways-for-tasks-to-exchange-data
    pub fn sent(&self, channel: Channel) -> Type {
        self.channels.sent(channel)
    }

    /// The type of the object that a shared object of the type `shared`
    /// holds.
    pub fn shared(&self, shared: Shared) -> Type {
        self.shareds.held(shared)
    }

    /// The functions that `read` and `update` of a shared object are
    /// passed, each with whether it may change the object.
    pub fn shared_calls(&self) -> &[SharedCall] {
        &self.shared_calls
    }

    /// What `receive` gives on a channel of the type `channel`: a value
    /// that goes through it, or `null`.
    pub fn received(&self, channel: Channel) -> Type {
        self.channels.received(channel)
    }

    /// The type of the value a task gives, where `promise` is the type
    /// of its promise.
    // concurrency #starting-tasks
    pub fn awaited(&self, promise: Promise) -> Type {
        self.promises.awaited(promise)
    }

    /// What the functions of a function type take and return.
    pub fn callable(&self, callable: Callable) -> &FunctionType {
        self.callables.get(callable)
    }

    /// Every string that a type made of a fixed set of strings holds. A
    /// value of such a type is the place of its string in this list.
    pub fn set_strings(&self) -> &[String] {
        self.string_sets.texts()
    }

    /// The value that stands for `text` in a type made of a fixed set of
    /// strings.
    pub fn string_number(&self, text: &str) -> Option<u32> {
        self.string_sets.number(text)
    }

    /// The types a union holds, ordered by kind.
    pub fn members(&self, union: Union) -> &[Type] {
        self.unions.members(union)
    }

    pub fn string_set_members(&self, set: StringSet) -> &[u32] {
        self.string_sets.members(set)
    }

    pub fn class_of(&self, object: Object) -> Option<StmtId> {
        self.classes.of(object)
    }

    /// The number that says, in a running program, that a union holds
    /// its type `member`. One of the objects of a union has the same
    /// number in every union that holds it.
    pub fn tag(&self, union: Union, member: Type) -> Option<u32> {
        self.unions.tag(union, member)
    }

    /// Whether one of the types a union holds is an object.
    pub fn holds_object(&self, union: Union) -> bool {
        self.unions.holds_object(union)
    }

    /// Whether a value of the type can be an object.
    pub fn can_be_object(&self, ty: Type) -> bool {
        optional::can_be_object(&self.optionals, &self.unions, &self.copy_parameters, ty)
    }

    /// The type of a union that a value of type `found` is held as.
    pub fn member_for(&self, union: Union, found: Type) -> Option<Type> {
        self.unions.member_for(union, found)
    }

    /// Whether the module-level constant `variable` has to be worked out
    /// while compiling: it calls a function or joins strings.
    // projects #modules
    pub fn is_worked_out(&self, variable: VariableId) -> bool {
        self.worked_out.contains(&variable)
    }

    /// The value of a module-level constant. `None` for any other
    /// variable.
    pub fn constant(&self, variable: VariableId) -> Option<ExprId> {
        self.constants.get(&variable).copied().flatten()
    }

    /// The type a call gives each parameter of `function` as. For a
    /// parameter with a default it has `null`, which the variable of the
    /// parameter has not.
    pub fn params(&self, function: FunctionId) -> &[Type] {
        self.params.get(&function).map_or(&[], Vec::as_slice)
    }

    /// The type a call to `function` gives.
    pub fn result(&self, function: FunctionId) -> Type {
        self.results.get(&function).copied().unwrap_or(Type::Error)
    }

    /// The function a program starts in.
    /// Whether what `function` returns is borrowed from what it is passed:
    /// it returns a parameter or a part of one, which stays where it is.
    // ownership #3
    pub fn returns_borrow(&self, function: FunctionId) -> bool {
        self.borrowed_results.contains(&function)
    }

    pub fn pattern_moves_parameter(&self, function: FunctionId, index: usize) -> bool {
        self.moved_param_patterns.contains(&(function, index))
    }

    /// Whether `function` gives its caller the place its result is kept
    /// in: it returns a borrow of an object. A view it returns is a value
    /// of its own, which holds the borrow.
    pub fn returns_place(&self, function: FunctionId) -> bool {
        self.returns_borrow(function) && !matches!(self.result(function), Type::View(..))
    }

    /// The type that `test`, the function that picks for a lazy view,
    /// is called as: with an element and its number, for a `boolean`.
    pub fn picks_as(&self, test: ExprId) -> Option<Callable> {
        self.lazy_tests.get(&test).copied()
    }

    /// Whether `call` gives the hash of the value it is made on: the
    /// number a `Map` and a `Set` find a key by.
    pub fn is_hash(&self, call: ExprId) -> bool {
        self.hashes.contains(&call)
    }

    /// Whether `variable` is the variable of a loop that stands for a
    /// key of a `Map` or a value of a `Set`, where the collection keeps
    /// it: a collection finds a key by what it holds, so the key is not
    /// changed there.
    pub fn names_key(&self, variable: VariableId) -> bool {
        self.key_names.contains(&variable)
    }

    /// Whether `variable` is the variable of a loop that goes through a
    /// `Map` or a `Set`. It names what the collection keeps where it
    /// keeps it, a number or a string as well, so the loop borrows the
    /// collection whatever it holds.
    pub fn names_entry(&self, variable: VariableId) -> bool {
        self.entry_names.contains(&variable)
    }

    /// Whether `call` gives a view of the keys of a `Map` or of the
    /// values of a `Set`.
    pub fn gives_keys(&self, call: ExprId) -> bool {
        self.key_views.contains(&call)
    }

    /// Each function passed to `forEach` of a `Map` or a `Set`: the
    /// argument that passes it, the function, and the number of its
    /// parameter that is handed a key where the collection keeps it.
    pub fn key_takers(&self) -> &[(ExprId, FunctionId, usize)] {
        &self.key_takers
    }

    /// Whether `call` says whether the value it is made on and the one
    /// it is passed are the same key of a `Map` or a `Set`: equal as
    /// `===` says, or both `NaN`.
    pub fn is_same_key(&self, call: ExprId) -> bool {
        self.same_keys.contains(&call)
    }

    /// Whether a value of the type `ty` has an array in it, at any depth
    /// that is kept with the value.
    pub fn holds_array(&self, ty: Type) -> bool {
        let mut seen = HashSet::new();
        self.holds_array_seen(ty, &mut seen)
    }

    fn holds_array_seen(&self, ty: Type, seen: &mut HashSet<Object>) -> bool {
        match ty {
            Type::Array(_) => true,
            Type::FixedArray(fixed) => self.holds_array_seen(self.fixed_element(fixed), seen),
            Type::Object(object) => {
                if !seen.insert(object) {
                    return false;
                }
                let mut fields = self.fields(object).iter();
                fields.any(|field| self.holds_array_seen(field.ty, seen))
            }
            Type::Optional(optional) => self.holds_array_seen(self.inner(optional), seen),
            Type::Union(union) => {
                let mut members = self.members(union).iter();
                members.any(|&member| self.holds_array_seen(member, seen))
            }
            _ => false,
        }
    }

    /// Whether `function` gives its caller a borrow that may be `null`:
    /// the address of the object, or no address. Its result is a `T?`,
    /// and the object is kept as a `T` or as a `T?`.
    pub fn lends_or_null(&self, function: FunctionId) -> bool {
        self.returns_place(function) && matches!(self.result(function), Type::Optional(_))
    }

    /// Whether `value`, a named object that a `const` is declared with,
    /// is taken there as a wider type than its own. It moves: the place
    /// it would stay in has no room for the type.
    // ownership #1
    pub fn taken_as_wider(&self, value: ExprId) -> bool {
        self.widened.contains(&value)
    }

    /// The method that each call of one runs, by what the call names.
    // objects #classes
    pub fn methods_called(&self) -> &Methods {
        &self.methods_called
    }

    /// What the `Result` type `ty` is made of, when it is one.
    // errors #keeping-a-result-for-later
    pub fn outcome(&self, ty: Type) -> Option<Outcome> {
        self.outcomes.of(ty)
    }

    /// For the `try` that `expr` is, the type of the error it passes on
    /// and the type the function returns it as.
    // errors #try-pass-the-error-up
    pub fn tried(&self, expr: ExprId) -> Option<(Type, Type)> {
        self.tried.get(&expr).copied()
    }

    /// The class type that the `instanceof` which `expr` is asks about.
    pub fn instance_check(&self, expr: ExprId) -> Option<Type> {
        self.instance_checks.get(&expr).copied()
    }

    /// The value that `expr` stands for, when it names a `static` field
    /// of a class. A constant has no place of its own.
    pub fn static_value(&self, expr: ExprId) -> Option<ExprId> {
        self.static_values.get(&expr).copied()
    }

    /// Whether `object` is the type of a `Map` of the library, where it is
    /// one of a `Map` or of a `Set`: `None` for any other type.
    pub fn is_map(&self, object: Object) -> Option<bool> {
        self.collections.get(&object).copied()
    }

    /// The name of the class whose type is `object`, when it is the type
    /// of a class.
    pub fn class_name(&self, object: Object) -> Option<Symbol> {
        self.classes.name(object)
    }

    /// Whether `function` is compiled as its copies and not as itself:
    /// one of its parameters takes an object of any class that an
    /// interface with methods fits.
    pub fn is_copied(&self, function: FunctionId) -> bool {
        if self.dynamic_interface_functions.contains(&function) {
            return false;
        }
        let params = self.params.get(&function);
        params.is_some_and(|params| {
            let mut params = params.iter();
            params.any(
                |&param| matches!(param, Type::Object(of) if self.interfaces.methods(of).is_some()),
            )
        })
    }

    /// The copies of functions that calls need and the tree does not
    /// have yet: each function, with the types it is to be copied for as
    /// a message writes them.
    pub fn instances_wanted(&self) -> &[(FunctionId, String)] {
        &self.instances_wanted
    }

    /// The type of the elements of an array type.
    pub fn element(&self, array: Array) -> Type {
        self.arrays.element(array)
    }

    /// What each call of a method of the library does to its object and
    /// to what it is passed, by what the call names.
    pub fn effects(&self) -> &Effects {
        &self.effects
    }

    /// The copies of classes that the code needs and the tree does not
    /// have yet: each class, with the types it is to be copied for as a
    /// message writes them.
    pub fn class_instances_wanted(&self) -> &[(StmtId, String)] {
        &self.class_instances_wanted
    }

    /// Whether the copy of a class that `class` declares is made for a
    /// type parameter of the code around it: it is checked, and no code
    /// is made for it.
    pub fn is_class_pattern(&self, class: StmtId) -> bool {
        self.class_patterns.contains(&class)
    }

    /// Each method of a class that stands in for a method of an
    /// interface the class is written to implement.
    pub fn implemented(&self) -> &[Implemented] {
        &self.implemented
    }

    /// Whether `assignment`, in a constructor, gives a field that holds
    /// an object with a cleanup its first value: the field holds nothing
    /// to clean up before it.
    pub fn is_first_given(&self, assignment: ExprId) -> bool {
        self.first_given.contains(&assignment)
    }

    /// The cleanup of the class whose type is `object`, when it is a
    /// class and has one: the method written `[Symbol.dispose]`.
    pub fn cleanup(&self, object: Object) -> Option<FunctionId> {
        self.classes.cleanup(object)
    }

    /// Whether a value of the type is, or holds, an object of a class
    /// with a cleanup.
    pub fn has_cleanup(&self, ty: Type) -> bool {
        cleanup::has_cleanup(
            &self.classes,
            &self.objects,
            &self.optionals,
            &self.unions,
            ty,
        )
    }

    /// The constructor of the class whose type is `object`, when it is a
    /// class and has one.
    pub fn constructor(&self, object: Object) -> Option<FunctionId> {
        self.classes.constructor(object)
    }

    /// The fields of the class whose type is `object` that have a value
    /// before its constructor runs, each with the value it is written
    /// with: `None` for a field that starts as `null`.
    pub fn fields_given(&self, object: Object) -> &[(Symbol, Start)] {
        self.classes.given(object)
    }

    /// Whether the result of `call` is a borrow that can be a part of an
    /// object made for the call, which lives until the block the call
    /// stands in ends.
    pub fn borrows_made_object(&self, call: ExprId) -> bool {
        self.borrows_made.contains(&call)
    }

    /// Whether `subject` is the subject of a `switch` with no `default`
    /// whose cases hold every value it can have.
    pub fn covers_every_value(&self, subject: ExprId) -> bool {
        self.covered.contains(&subject)
    }

    pub fn main(&self) -> Option<FunctionId> {
        self.main
    }
}

pub(super) struct Checker<'t> {
    pub tree: &'t Tree,
    pub names: &'t Names,
    pub flows: &'t Flows,
    signatures: HashMap<FunctionId, Signature>,
    checked: HashSet<FunctionId>,
    pub variables: HashMap<VariableId, Type>,
    pub exprs: HashMap<ExprId, Type>,
    pub decisions: Decisions,
    pub literals: HashMap<ExprId, i128>,
    pub unchecked_literals: Vec<ExprId>,
    pub unchecked_negations: Vec<ExprId>,
    pub unchecked_bit_operands: Vec<BitOperand>,
    pub conversions: HashMap<ExprId, Type>,
    pub calls_before_result: Vec<(ExprId, FunctionId)>,
    pub passed_for_result: Vec<(ExprId, FunctionId)>,
    pub objects: Objects,
    pub enums: Enums,
    pub enum_members: HashMap<ExprId, EnumValue>,
    pub optionals: Optionals,
    pub string_sets: StringSets,
    pub unions: Unions,
    pub constants: HashMap<VariableId, Option<ExprId>>,
    pub first_given: HashSet<ExprId>,
    /// Whether the constant being checked calls a function or joins
    /// strings, and the constants that do: each has to be worked out
    /// while compiling.
    pub works_out: bool,
    pub worked_out: HashSet<VariableId>,
    pub shown_by_sides: HashMap<ExprId, Shown>,
    pub unset: HashSet<VariableId>,
    // types #optional
    pub chains: HashMap<ExprId, Type>,
    pub declared: HashMap<StmtId, Option<Type>>,
    pub classes: Classes,
    pub outcomes: Outcomes,
    pub tried: HashMap<ExprId, (Type, Type)>,
    pub methods_called: Methods,
    pub set_through: Option<ExprId>,
    pub static_values: HashMap<ExprId, ExprId>,
    pub instance_checks: HashMap<ExprId, Type>,
    pub property_parameters: HashSet<VariableId>,
    // types #numbers
    pub searched: HashSet<VariableId>,
    pub parameters: HashSet<VariableId>,
    pub moved_param_patterns: HashSet<(FunctionId, usize)>,
    pub borrowed_results: HashMap<FunctionId, Option<ExprId>>,
    pub borrowed_calls: HashSet<ExprId>,
    pub borrows_made: HashSet<ExprId>,
    pub covered: HashSet<ExprId>,
    /// For each function that calls itself where its result can come
    /// from what it is passed, the first such call: the result is taken
    /// as a borrow there, before the body has shown that it is one.
    pub taken_as_borrowed: HashMap<FunctionId, ExprId>,
    pub widened: HashSet<ExprId>,
    pub callables: Callables,
    pub promises: Promises,
    pub channels: Channels,
    pub shareds: Shareds,
    pub shared_calls: Vec<SharedCall>,
    pub crash_error: Option<Object>,
    // concurrency #tasks-cannot-outlive-their-owner
    pub promise_arrays_used: HashSet<ExprId>,
    /// The expressions that give a task group where one may be used:
    /// where its `const` is declared, and its owner's name in a call of
    /// `add` or `join`.
    // concurrency #keeping-a-changing-set-of-tasks
    pub task_groups_used: HashSet<ExprId>,
    // concurrency #A
    pub awaited_calls: HashSet<ExprId>,
    pub contextual: HashMap<FunctionId, Vec<Type>>,
    pub wanted_by: HashMap<FunctionId, Span>,
    pub arrays: Arrays,
    pub fixed_arrays: FixedArrays,
    pub effects: Effects,
    pub lazy_views: HashMap<ExprId, (ExprId, ExprId)>,
    pub lazy_names: HashMap<VariableId, ExprId>,
    pub lazy_tests: HashMap<ExprId, Callable>,
    pub hashes: HashSet<ExprId>,
    pub same_keys: HashSet<ExprId>,
    /// The variables of loops that stand for a key of a `Map` or a value
    /// of a `Set` where the collection keeps it, and the calls that give
    /// a view of them.
    pub key_names: HashSet<VariableId>,
    pub key_views: HashSet<ExprId>,
    pub entry_names: HashSet<VariableId>,
    /// Each function passed to `forEach` of a `Map` or a `Set`, with the
    /// argument that passes it and the number of its parameter that is
    /// handed a key.
    pub key_takers: Vec<(ExprId, FunctionId, usize)>,
    pub interfaces: Interfaces,
    pub to_implement: Vec<(StmtId, Object, Span)>,
    pub implemented: Vec<Implemented>,
    pub interface_allowed: bool,
    pub view_allowed: bool,
    /// The copies of functions that calls need and the tree does not
    /// have: the function, and the types it is to be copied for, as a
    /// message writes them.
    pub instances_wanted: Vec<(FunctionId, String)>,
    pub type_parameters: HashMap<(Generic, usize), Type>,
    pub parameter_types: HashSet<Object>,
    pub extended: HashMap<Object, Object>,
    // objects #built-in-interfaces
    pub promised: HashMap<Object, BuiltIn>,
    /// The type aliases and interfaces with type parameters whose code
    /// is being read, each with what its type parameters stand for, and
    /// the types that reading them has given.
    pub types_read: Vec<(StmtId, Vec<Type>)>,
    pub types_made: HashMap<(StmtId, Vec<Type>), Type>,
    pub bound_classes: HashMap<StmtId, Vec<Type>>,
    pub class_args: HashMap<Object, (StmtId, Vec<Type>)>,
    pub class_instances_wanted: Vec<(StmtId, String)>,
    pub checked_classes: HashSet<StmtId>,
    /// The types each copy of a function is made for, as the calls that
    /// run it have them: one for each type parameter, then one for each
    /// parameter whose type is an interface with methods.
    pub bound: HashMap<FunctionId, Vec<Type>>,
    pub pointers: Vec<Type>,
    pub atomics: Vec<Type>,
    pub copy_parameters: HashSet<Object>,
    pub extern_functions: HashSet<FunctionId>,
    pub exported_extern_functions: HashSet<FunctionId>,
    pub layout_queries: HashMap<ExprId, (bool, Type)>,
    pub array_makes: HashMap<ExprId, ArrayMake>,
    pub array_from_calls: Vec<FunctionId>,
    pub mem_calls: HashMap<ExprId, MemCall>,
    pub asm_calls: HashMap<ExprId, AsmCall>,
    pub json_calls: HashMap<ExprId, JsonCall>,
    pub indirection_depth: usize,
    pub in_progress_objects: HashMap<StmtId, (Object, usize)>,
    pub boxed_interfaces: HashSet<(Object, Object)>,
    pub dynamic_interface_functions: HashSet<FunctionId>,
    main: Option<FunctionId>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone)]
pub(super) struct Signature {
    /// `None` when the function is written with something the checker does
    /// not handle. Its body and the calls to it are then left unchecked.
    pub params: Option<Vec<Type>>,
    result: ResultState,
}

impl Signature {
    pub(super) fn known_result(&self) -> Option<Type> {
        match self.result {
            ResultState::Known(ty) => Some(ty),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResultState {
    Unknown,
    Finding,
    Known(Type),
}

/// A loop or a `switch`: what a `break` leaves.
pub(super) struct Breakable {
    pub is_loop: bool,
    pub left: bool,
    pub known_where_left: Vec<Known>,
    pub known_where_continued: Vec<Known>,
}

/// What the checker knows about the function whose body it is in.
pub(super) struct Body {
    /// `None` for the value of a module-level constant.
    pub function: Option<FunctionId>,
    pub result: Option<Type>,
    pub result_source: Option<Span>,
    pub breakables: Vec<Breakable>,
    pub known: Known,
    pub returns: Returns,
    pub in_unsafe: bool,
}

impl Body {
    pub(super) fn of_module() -> Self {
        Self {
            function: None,
            result: None,
            result_source: None,
            breakables: Vec::new(),
            known: Known::new(),
            returns: Returns::default(),
            in_unsafe: false,
        }
    }
}

impl Checker<'_> {
    fn module(&mut self) {
        // Register `@extern("C") declare function` items before checking bodies
        // so forward calls require `unsafe` regardless of declaration order.
        for &stmt in self.tree.root() {
            if let Stmt::Item(item) = self.tree.stmt(stmt)
                && let ItemKind::Function { declared, function } = &item.kind
                && !self.tree.is_library(*function)
            {
                if *declared {
                    self.extern_function(stmt, item, *function);
                } else if !item.attributes.is_empty() {
                    self.exported_extern_function(stmt, item, *function);
                }
            }
        }
        self.module_constants();
        for &stmt in self.tree.root() {
            match self.tree.stmt(stmt) {
                Stmt::Item(item) => self.module_item(stmt, item),
                // projects #the-standard-library
                // The names an import takes from a module of the library
                // are the names of what that module declares.
                Stmt::Import(import) if self.is_from_module(stmt, import) => {}
                Stmt::Import(_) => {
                    self.unbuilt(self.tree.stmt_span(stmt), "imports");
                }
                Stmt::ExportList {
                    source: Some(source),
                    ..
                } if !self.is_module_source(stmt, *source) => {
                    self.unbuilt(self.tree.stmt_span(stmt), "imports");
                }
                Stmt::ExportList { .. } => {}
                // A statement at the top of a module is reported with the
                // names.
                _ => {}
            }
        }
    }

    fn module_item(&mut self, stmt: StmtId, item: &Item) {
        if let ItemKind::Function {
            declared: true,
            function,
        } = &item.kind
            && !self.tree.is_library(*function)
        {
            return;
        }
        let allows_attr = matches!(
            item.kind,
            ItemKind::TypeAlias { .. }
                | ItemKind::Class(_)
                | ItemKind::Function {
                    declared: false,
                    ..
                }
        );
        if !allows_attr && let Some(attribute) = item.attributes.first() {
            self.unbuilt(attribute.name.span, "attributes");
            return;
        }
        match &item.kind {
            ItemKind::Function {
                declared: false,
                function,
            } => self.function(*function),
            // The library declares the functions of the runtime it
            // calls, which have no body to check.
            ItemKind::Function {
                declared: true,
                function,
            } if self.tree.is_library(*function) => {
                self.signature(*function);
            }
            ItemKind::TypeAlias { name, .. }
            | ItemKind::Interface { name, .. }
            | ItemKind::Enum { name, .. } => {
                self.declared_type(stmt, name.span);
            }
            ItemKind::Class(class) => self.class(stmt, class),
            // A `const` is checked with the constants, and a `let` is
            // reported with the names.
            ItemKind::Variable { .. } => {}
            _ => self.unbuilt_item(item),
        }
    }

    // projects #the-standard-library, projects #modules
    fn is_module_source(&self, stmt: StmtId, source: Symbol) -> bool {
        let source = self.tree.text(source);
        let source = source.trim_matches(|quote| quote == '"' || quote == '\'');
        let importer = self.tree.file_at(self.tree.stmt_span(stmt).start);
        let file = modules::resolve_module_name(importer.unwrap_or(modules::ENTRY), source);
        let is_file = file.is_some_and(|name| self.tree.files().any(|file| file == name));
        is_file || self.tree.libraries().any(|library| library == source)
    }

    fn is_from_module(&self, stmt: StmtId, import: &Import) -> bool {
        let supported = matches!(
            import.names,
            ImportNames::Named(_) | ImportNames::Namespace(_)
        );
        supported && self.is_module_source(stmt, import.source)
    }

    pub(super) fn unbuilt_item(&mut self, item: &Item) {
        let (span, what) = match &item.kind {
            // A variable is checked where it is declared.
            ItemKind::Variable { .. } => return,
            ItemKind::Function { function, .. } => {
                let name = self.tree.function(*function).name;
                let Some(name) = name else {
                    return;
                };
                (name.span, "functions declared outside Jolt")
            }
            ItemKind::Class(_)
            | ItemKind::Interface { .. }
            | ItemKind::TypeAlias { .. }
            | ItemKind::Enum { .. } => {
                return;
            }
        };
        self.unbuilt(span, what);
    }

    pub(super) fn unbuilt(&mut self, span: Span, what: &str) -> Type {
        self.diagnostics.push(Diagnostic::not_built(span, what));
        Type::Error
    }

    pub(super) fn parameter_types(&self) -> Vec<(FunctionId, Vec<Type>)> {
        let typed = self.signatures.iter().filter_map(|(&id, signature)| {
            let params = signature.params.clone()?;
            Some((id, params))
        });
        let mut typed: Vec<(FunctionId, Vec<Type>)> = typed.collect();
        typed.sort_by_key(|&(id, _)| id);
        typed
    }

    pub(super) fn signature(&mut self, id: FunctionId) -> &Signature {
        if !self.signatures.contains_key(&id) {
            let signature = self.read_signature(id);
            self.signatures.insert(id, signature);
        }
        &self.signatures[&id]
    }

    fn parameter_type(&mut self, function: FunctionId, ty: TypeId, taken_for: &mut usize) -> Type {
        let written = self.tree.function(function);
        let is_declared = written.kind == FunctionKind::Declaration && !written.is_async;
        let is_name = matches!(self.tree.ty(ty), syntax::Type::Name { .. });
        self.interface_allowed = is_declared && is_name && !self.names.is_local(function);
        self.view_allowed = is_name;
        let found = self.place_type(ty);
        self.interface_allowed = false;
        self.view_allowed = false;
        if !self.is_interface(found) {
            return found;
        }
        let after = written.type_params.len() + *taken_for;
        *taken_for += 1;
        if !self.tree.is_copy(function) {
            return found;
        }
        let bound = self.bound.get(&function);
        bound
            .and_then(|bound| bound.get(after))
            .copied()
            .unwrap_or(Type::Error)
    }

    fn read_signature(&mut self, id: FunctionId) -> Signature {
        let function = self.tree.function(id);
        let mut handled = true;
        if !self.type_parameters_built(id) {
            handled = false;
        }

        let mut params = Vec::new();
        let mut taken_for = 0;
        let param_count = function.params.len();
        for (index, param) in function.params.iter().enumerate() {
            let span = self.tree.pattern_span(param.pattern);
            let is_destructured = !matches!(self.tree.pattern(param.pattern), Pattern::Name(_));
            if is_destructured && (param.modifiers.visibility.is_some() || param.modifiers.readonly)
            {
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::InvalidOperand,
                    "a parameter that takes a value apart cannot be a field of the class"
                        .to_owned(),
                    span,
                    "write a plain parameter name to declare a field".to_owned(),
                ));
                handled = false;
                continue;
            }
            if param.rest {
                if index + 1 < param_count {
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::InvalidOperand,
                        "a rest parameter must be the last parameter".to_owned(),
                        span,
                        "written before another parameter".to_owned(),
                    ));
                }
                if let Some(default) = param.default {
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::InvalidOperand,
                        "a rest parameter cannot have a default value".to_owned(),
                        self.tree.expr_span(default),
                        "a rest parameter is already empty when no arguments are given".to_owned(),
                    ));
                }
            }
            let ty = match (param.ty, param.default) {
                (Some(ty), _) => self.parameter_type(id, ty, &mut taken_for),
                (None, Some(default)) if !param.rest => self.type_of_default(span, default),
                (None, _) => {
                    let contextual = self.contextual.get(&id);
                    let passed = contextual.and_then(|passed| passed.get(params.len()));
                    match passed.copied() {
                        Some(passed) => passed,
                        None => self.parameter_needs_type(span),
                    }
                }
            };
            let ty = if param.rest && !matches!(self.resolve(ty), Type::Array(_) | Type::Error) {
                let described = self.described(ty);
                let ty_span = param.ty.map_or(span, |ty| self.tree.type_span(ty));
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::TypeMismatch,
                        format!("a rest parameter must be an array, and this is {described}"),
                        ty_span,
                        format!("this is {described}"),
                    )
                    .with_help("write an array type, as in `...args: number[]`".to_owned()),
                );
                Type::Error
            } else {
                ty
            };
            let ty = match (ty, param.default) {
                (Type::Function(_), Some(_)) => self.unbuilt(span, "a default for a function"),
                _ => ty,
            };
            let ty = if ty == Type::Void {
                self.no_value_type(param.ty.map_or(span, |ty| self.tree.type_span(ty)))
            } else {
                ty
            };
            let is_mut = matches!(&param.mode, Some(mode) if mode.node == Mode::Mut);
            let ty = match self.resolve(ty) {
                Type::View(array, _) if is_mut => Type::View(array, ViewKind::Writes),
                _ => ty,
            };
            if let Some(variable) = self.names.binding(param.pattern) {
                self.variables.insert(variable, ty);
                self.parameters.insert(variable);
            }
            // A call may leave the argument out or give `null`, and the
            // default takes its place.
            let taken = match param.default {
                Some(_) if !param.rest => self.optional(ty),
                _ => ty,
            };
            params.push(taken);
        }

        // In a function of the library, `this` is the array the function
        // is called on, of the type written for it.
        if let (true, Some(receiver), Some(this)) = (
            self.tree.is_library(id),
            &function.receiver,
            self.names.receiver(id),
        ) {
            self.view_allowed = true;
            let ty = receiver.ty.map_or(Type::Error, |ty| self.place_type(ty));
            self.view_allowed = false;
            let is_mut = matches!(&receiver.mode, Some(mode) if mode.node == Mode::Mut);
            let ty = match self.resolve(ty) {
                Type::View(array, _) if is_mut => Type::View(array, ViewKind::Writes),
                _ => ty,
            };
            self.variables.insert(this, ty);
        }

        let result = match &function.result {
            None if function.kind == FunctionKind::Constructor => ResultState::Known(Type::Void),
            Some(result) if function.is_async => {
                ResultState::Known(self.async_result(id, result.ty))
            }
            Some(result) => {
                let is_name = matches!(self.tree.ty(result.ty), syntax::Type::Name { .. });
                self.view_allowed = is_name;
                let found = self.place_type(result.ty);
                self.view_allowed = false;
                ResultState::Known(found)
            }
            None => ResultState::Unknown,
        };
        Signature {
            params: handled.then_some(params),
            result,
        }
    }

    // basics #functions
    fn type_of_default(&mut self, span: Span, default: ExprId) -> Type {
        match self.tree.expr(default) {
            Expr::String(_) => return Type::String,
            Expr::Bool(_) => return Type::Boolean,
            _ if self.is_number_literal(default) => return Type::Number,
            _ => {}
        }
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::ParameterNeedsType,
                "a parameter needs a type".to_owned(),
                span,
                "no type is written for this parameter".to_owned(),
            )
            .with_secondary(
                self.tree.expr_span(default),
                "only a number, a string, `true` or `false` gives its type".to_owned(),
            )
            .with_help("write the type after the name, as in `count: number = 3`".to_owned()),
        );
        Type::Error
    }

    fn defaults(&mut self, body: &mut Body, id: FunctionId) {
        let tree = self.tree;
        for (index, param) in tree.function(id).params.iter().enumerate() {
            let Some(variable) = self.names.binding(param.pattern) else {
                continue;
            };
            let expected = self.variables.get(&variable).copied();
            let expected = expected.unwrap_or(Type::Error);
            if let Some(default) = param.default {
                let (span, label) = match tree.pattern(param.pattern) {
                    Pattern::Name(name) => (
                        name.span,
                        format!("`{}` is declared as", tree.text(name.symbol)),
                    ),
                    _ => (tree.pattern_span(param.pattern), "declared as".to_owned()),
                };
                // The default runs for some calls only.
                let before = body.known.clone();
                let fits = self.expect(body, default, expected, |described| {
                    (span, format!("{label} {described}"))
                });
                body.known.retain(|fact| before.contains(fact));
                if fits {
                    self.takes(default, expected, Taker::Default);
                }
            }
            if !matches!(tree.pattern(param.pattern), Pattern::Name(_)) {
                self.check_pattern(body, param.pattern, expected, true);
                if self.pattern_needs_owned(param.pattern)
                    && self.pattern_takes_object(param.pattern, expected)
                {
                    self.moved_param_patterns.insert((id, index));
                }
            }
        }
    }

    pub(super) fn parameter_needs_type(&mut self, span: Span) -> Type {
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::ParameterNeedsType,
                "a parameter needs a type".to_owned(),
                span,
                "no type is written for this parameter".to_owned(),
            )
            .with_help("write the type after the name, as in `count: number`".to_owned()),
        );
        Type::Error
    }

    pub(super) fn no_value_type(&mut self, span: Span) -> Type {
        self.diagnostics.push(Diagnostic::new(
            ErrorName::NoValue,
            "`void` is not the type of a value".to_owned(),
            span,
            "only the result of a function can be `void`".to_owned(),
        ));
        Type::Error
    }

    pub(super) fn function_span(&self, id: FunctionId) -> Span {
        let function = self.tree.function(id);
        if let Some(name) = function.name {
            return name.span;
        }
        if let Some(named) = self.names.method_span(self.tree, id) {
            return named;
        }
        match function.body {
            FunctionBody::Block(body) => self.tree.stmt_span(body),
            FunctionBody::Expr(body) => self.tree.expr_span(body),
            FunctionBody::None => Span::new(0, 0),
        }
    }

    pub(super) fn function_name(&self, id: FunctionId) -> String {
        self.names.function_name(self.tree, id)
    }

    /// The type a call to `id` gives. `None` when the result type is not
    /// written and the body that would give it is the one being checked.
    pub(super) fn result(&mut self, id: FunctionId) -> Option<Type> {
        if self.signature(id).result == ResultState::Unknown {
            self.function(id);
        }
        match self.signature(id).result {
            ResultState::Known(ty) => Some(ty),
            ResultState::Unknown | ResultState::Finding => None,
        }
    }

    pub(super) fn function(&mut self, id: FunctionId) {
        self.function_knowing(id, Known::new());
    }

    pub(super) fn function_knowing(&mut self, id: FunctionId, known: Known) {
        if !self.checked.insert(id) {
            return;
        }
        let signature = self.signature(id).clone();
        let function = self.tree.function(id);
        if matches!(function.body, FunctionBody::None) {
            return;
        }
        let written = match signature.result {
            ResultState::Known(ty) => Some(ty),
            ResultState::Unknown | ResultState::Finding => None,
        };
        if signature.params.is_none() {
            self.set_result(id, ResultState::Known(written.unwrap_or(Type::Error)));
            return;
        }
        if written.is_none() {
            self.set_result(id, ResultState::Finding);
        }

        let result_type = function.result.as_ref().map(|result| result.ty);
        let mut body = Body {
            function: Some(id),
            result: written.map(|written| self.returned_in(id, written)),
            result_source: result_type
                .map(|ty| self.tree.type_span(ty))
                .or_else(|| self.wanted_by.get(&id).copied()),
            breakables: Vec::new(),
            known,
            returns: Returns::default(),
            in_unsafe: false,
        };
        let reaches_end = self.settled(|checker| {
            checker.defaults(&mut body, id);
            checker.constructor_starts(&mut body, id);
            match &function.body {
                FunctionBody::Block(block) => {
                    let reaches_end = checker.stmt(&mut body, *block);
                    if reaches_end {
                        let end = checker.tree.stmt_span(*block).end;
                        let end = Span::new(end.saturating_sub(1), end);
                        checker.constructor_ends(&body, end);
                    }
                    reaches_end
                }
                // errors #errors-and-bugs-are-different-things
                // A function that only stops the program returns nothing,
                // whatever its result type is.
                FunctionBody::Expr(value) if checker.is_panic(*value) => {
                    checker.expr(&mut body, *value);
                    false
                }
                FunctionBody::Expr(value) => {
                    checker.returned_value(&mut body, *value);
                    false
                }
                FunctionBody::None => false,
            }
        });
        let result = self.decisions.resolve(body.result.unwrap_or(Type::Void));
        if let (true, FunctionBody::Block(block)) = (reaches_end, &function.body)
            && !matches!(result, Type::Void | Type::Error)
        {
            self.missing_return(&body, *block, result);
        }
        let given = self.given_by_call(id, result);
        self.set_result(id, ResultState::Known(given));
        self.result_kind(id, &body.returns, result);
        self.check_main(id, result);
    }

    pub(super) fn settled<R>(&mut self, check: impl FnOnce(&mut Self) -> R) -> R {
        let first_undecided = self.decisions.count();
        let first_literal = self.unchecked_literals.len();
        let first_negation = self.unchecked_negations.len();
        let first_bit_operand = self.unchecked_bit_operands.len();
        let checked = check(self);
        self.decisions.settle(first_undecided);
        self.check_literals(first_literal);
        self.check_negations(first_negation);
        self.check_bit_operands(first_bit_operand);
        checked
    }

    pub(super) fn result_wanted(&mut self, id: FunctionId, wanted: Type, by: Span) {
        self.signature(id);
        if self.tree.function(id).result.is_none() {
            self.set_result(id, ResultState::Known(wanted));
            self.wanted_by.insert(id, by);
        }
    }

    fn set_result(&mut self, id: FunctionId, result: ResultState) {
        let signature = self.signatures.get_mut(&id);
        signature
            .expect("the signature is read before the body")
            .result = result;
    }

    fn missing_return(&mut self, body: &Body, block: StmtId, result: Type) {
        let function = body.function.expect("a function's own body");
        let name = self.function_name(function);
        let end = self.tree.stmt_span(block).end;
        let given = self.given_by_call(function, result);
        let mut diagnostic = Diagnostic::new(
            ErrorName::MissingReturn,
            format!(
                "{name} returns {}, and its end can be reached without a `return`",
                self.described(given)
            ),
            Span::new(end.saturating_sub(1), end),
            "the function can end here with no value to return".to_owned(),
        );
        if let Some(source) = body.result_source {
            diagnostic = diagnostic.with_secondary(source, self.result_source_label(body, result));
        }
        self.diagnostics.push(diagnostic);
    }

    pub(super) fn result_source_label(&mut self, body: &Body, result: Type) -> String {
        let function = body.function.expect("a `return` stands in a function");
        let name = self.function_name(function);
        let given = self.given_by_call(function, result);
        let result = self.described(given);
        if self.tree.function(function).result.is_some() {
            format!("{name} is declared to return {result}")
        // errors #catch-deal-with-it-here
        } else if self.names.is_handler(function) {
            format!("this call gives {result} when it works")
        } else {
            format!("this `return` makes the result of {name} {result}")
        }
    }

    // projects #the-program-entry
    fn check_main(&mut self, id: FunctionId, result: Type) {
        let function = self.tree.function(id);
        if function.name.map(|name| self.tree.text(name.symbol)) != Some("main") {
            return;
        }
        // The program starts in the `main` of the file it is built from.
        let at = function.name.map(|name| name.span.start);
        if at.is_some_and(|at| self.tree.file_at(at).is_some()) {
            return;
        }
        self.main = Some(id);
        if let Some(param) = function.params.first() {
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::InvalidMain,
                    "`main` takes no parameters".to_owned(),
                    self.tree.pattern_span(param.pattern),
                    "nothing calls `main` with a value".to_owned(),
                )
                .with_help("the words of the command line are in `process.argv`".to_owned()),
            );
        }
        // errors #main
        let fails = self
            .outcome(result)
            .is_some_and(|outcome| outcome.value == Type::Void);
        if !matches!(result, Type::Void | Type::Error) && !fails {
            let span = match &function.result {
                Some(written) => self.tree.type_span(written.ty),
                None => self.function_span(id),
            };
            let given = self.given_by_call(id, result);
            self.diagnostics.push(Diagnostic::new(
                ErrorName::InvalidMain,
                format!(
                    "`main` returns nothing or a `Result<void, E>`, and this one returns {}",
                    self.described(given)
                ),
                span,
                "nothing uses a value returned by `main`".to_owned(),
            ));
        }
    }
}
