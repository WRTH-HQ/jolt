//! The checker's tables, and the types of functions.

use std::collections::{HashMap, HashSet};
use std::mem;

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::flow::{Effects, Flows, Methods};
use crate::modules;
use crate::names::{Generic, Names, VariableId};
use crate::source::Span;
use crate::syntax::{
    self, Expr, ExprId, FunctionBody, FunctionId, FunctionKind, Import, ImportNames, Item,
    ItemKind, Mode, Pattern, Stmt, StmtId, Symbol, Tree, TypeId,
};

use super::array::Arrays;
use super::bits::BitOperand;
use super::callback::{Callables, FunctionType};
use super::channel::Channels;
use super::class::{Classes, Start};
use super::cleanup;
use super::enums::{EnumValue, Enums};
use super::failure::{Outcome, Outcomes};
use super::generic::BuiltIn;
use super::interface::{Implemented, Interfaces};
use super::narrowing::{Known, Shown};
use super::object::{Field, Objects, Taker};
use super::optional::{self, Optionals};
use super::promise::Promises;
use super::result::Returns;
use super::shared::{SharedCall, Shareds};
use super::string_set::StringSets;
use super::ty::{
    Array, Callable, Channel, Enum, Object, Optional, Promise, Shared, Type, Union, ViewKind,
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
        promise_arrays_used: HashSet::new(),
        task_groups_used: HashSet::new(),
        awaited_calls: HashSet::new(),
        contextual: HashMap::new(),
        wanted_by: HashMap::new(),
        arrays: Arrays::default(),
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
    /// The types that are a `Map` or a `Set` of the library, each with
    /// whether it is a `Map`.
    // types #arrays-map-and-set
    collections: HashMap<Object, bool>,
    borrowed_results: HashSet<FunctionId>,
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
    effects: Effects,
    /// The type each function that picks for a lazy view is called as.
    // types #a-part-of-an-array-is-a-view
    lazy_tests: HashMap<ExprId, Callable>,
    /// Each call that gives the hash of the value it is made on.
    // types #arrays-map-and-set
    hashes: HashSet<ExprId>,
    /// Each call that says whether two keys are the same key.
    // types #arrays-map-and-set
    same_keys: HashSet<ExprId>,
    /// The variables of loops that stand for a key of a `Map` or a value
    /// of a `Set` where the collection keeps it, and the calls that give
    /// a view of them.
    // types #arrays-map-and-set
    key_names: HashSet<VariableId>,
    key_views: HashSet<ExprId>,
    /// The variables of the loops that go through a `Map` or a `Set`.
    // ownership #6
    entry_names: HashSet<VariableId>,
    /// Each function passed to `forEach` of a `Map` or a `Set`, with the
    /// argument that passes it and the number of its parameter that is
    /// handed a key.
    // types #arrays-map-and-set
    key_takers: Vec<(ExprId, FunctionId, usize)>,
    interfaces: Interfaces,
    covered: HashSet<ExprId>,
    borrows_made: HashSet<ExprId>,
    main: Option<FunctionId>,
    pub diagnostics: Vec<Diagnostic>,
}

impl Types {
    /// The type of an expression's own value.
    pub fn of(&self, expr: ExprId) -> Type {
        self.exprs.get(&expr).copied().unwrap_or(Type::Error)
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
    // concurrency #two-ways-for-tasks-to-exchange-data
    pub fn shared(&self, shared: Shared) -> Type {
        self.shareds.held(shared)
    }

    /// The functions that `read` and `update` of a shared object are
    /// passed, each with whether it may change the object.
    // concurrency #two-ways-for-tasks-to-exchange-data
    pub fn shared_calls(&self) -> &[SharedCall] {
        &self.shared_calls
    }

    /// What `receive` gives on a channel of the type `channel`: a value
    /// that goes through it, or `null`.
    // concurrency #two-ways-for-tasks-to-exchange-data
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
    // ownership #6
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
        optional::can_be_object(&self.optionals, &self.unions, ty)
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

    /// Whether `function` gives its caller the place its result is kept
    /// in: it returns a borrow of an object. A view it returns is a value
    /// of its own, which holds the borrow.
    // types #a-part-of-an-array-is-a-view
    pub fn returns_place(&self, function: FunctionId) -> bool {
        self.returns_borrow(function) && !matches!(self.result(function), Type::View(..))
    }

    /// The type that `test`, the function that picks for a lazy view,
    /// is called as: with an element and its number, for a `boolean`.
    // types #a-part-of-an-array-is-a-view
    pub fn picks_as(&self, test: ExprId) -> Option<Callable> {
        self.lazy_tests.get(&test).copied()
    }

    /// Whether `call` gives the hash of the value it is made on: the
    /// number a `Map` and a `Set` find a key by.
    // types #arrays-map-and-set
    pub fn is_hash(&self, call: ExprId) -> bool {
        self.hashes.contains(&call)
    }

    /// Whether `variable` is the variable of a loop that stands for a
    /// key of a `Map` or a value of a `Set`, where the collection keeps
    /// it: a collection finds a key by what it holds, so the key is not
    /// changed there.
    // types #arrays-map-and-set
    pub fn names_key(&self, variable: VariableId) -> bool {
        self.key_names.contains(&variable)
    }

    /// Whether `variable` is the variable of a loop that goes through a
    /// `Map` or a `Set`. It names what the collection keeps where it
    /// keeps it, a number or a string as well, so the loop borrows the
    /// collection whatever it holds.
    // ownership #6
    pub fn names_entry(&self, variable: VariableId) -> bool {
        self.entry_names.contains(&variable)
    }

    /// Whether `call` gives a view of the keys of a `Map` or of the
    /// values of a `Set`.
    // types #arrays-map-and-set
    pub fn gives_keys(&self, call: ExprId) -> bool {
        self.key_views.contains(&call)
    }

    /// Each function passed to `forEach` of a `Map` or a `Set`: the
    /// argument that passes it, the function, and the number of its
    /// parameter that is handed a key where the collection keeps it.
    // types #arrays-map-and-set
    pub fn key_takers(&self) -> &[(ExprId, FunctionId, usize)] {
        &self.key_takers
    }

    /// Whether `call` says whether the value it is made on and the one
    /// it is passed are the same key of a `Map` or a `Set`: equal as
    /// `===` says, or both `NaN`.
    // types #arrays-map-and-set
    pub fn is_same_key(&self, call: ExprId) -> bool {
        self.same_keys.contains(&call)
    }

    /// Whether a value of the type `ty` has an array in it, at any depth
    /// that is kept with the value.
    // types #a-part-of-an-array-is-a-view
    pub fn holds_array(&self, ty: Type) -> bool {
        match ty {
            Type::Array(_) => true,
            Type::Object(object) => {
                let mut fields = self.fields(object).iter();
                fields.any(|field| self.holds_array(field.ty))
            }
            Type::Optional(optional) => self.holds_array(self.inner(optional)),
            Type::Union(union) => {
                let mut members = self.members(union).iter();
                members.any(|&member| self.holds_array(member))
            }
            _ => false,
        }
    }

    /// Whether `function` gives its caller a borrow that may be `null`:
    /// the address of the object, or no address. Its result is a `T?`,
    /// and the object is kept as a `T` or as a `T?`.
    // ownership #3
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
    // objects #classes
    pub fn instance_check(&self, expr: ExprId) -> Option<Type> {
        self.instance_checks.get(&expr).copied()
    }

    /// The value that `expr` stands for, when it names a `static` field
    /// of a class. A constant has no place of its own.
    // objects #classes
    pub fn static_value(&self, expr: ExprId) -> Option<ExprId> {
        self.static_values.get(&expr).copied()
    }

    /// Whether `object` is the type of a `Map` of the library, where it is
    /// one of a `Map` or of a `Set`: `None` for any other type.
    // types #arrays-map-and-set
    pub fn is_map(&self, object: Object) -> Option<bool> {
        self.collections.get(&object).copied()
    }

    /// The name of the class whose type is `object`, when it is the type
    /// of a class.
    // objects #classes
    pub fn class_name(&self, object: Object) -> Option<Symbol> {
        self.classes.name(object)
    }

    /// Whether `function` is compiled as its copies and not as itself:
    /// one of its parameters takes an object of any class that an
    /// interface with methods fits.
    // objects #interfaces-with-methods
    pub fn is_copied(&self, function: FunctionId) -> bool {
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
    // objects #interfaces-with-methods
    pub fn instances_wanted(&self) -> &[(FunctionId, String)] {
        &self.instances_wanted
    }

    /// The type of the elements of an array type.
    // types #arrays-map-and-set
    pub fn element(&self, array: Array) -> Type {
        self.arrays.element(array)
    }

    /// What each call of a method of the library does to its object and
    /// to what it is passed, by what the call names.
    // types #arrays-map-and-set
    pub fn effects(&self) -> &Effects {
        &self.effects
    }

    /// The copies of classes that the code needs and the tree does not
    /// have yet: each class, with the types it is to be copied for as a
    /// message writes them.
    // objects #generics
    pub fn class_instances_wanted(&self) -> &[(StmtId, String)] {
        &self.class_instances_wanted
    }

    /// Whether the copy of a class that `class` declares is made for a
    /// type parameter of the code around it: it is checked, and no code
    /// is made for it.
    // objects #generics
    pub fn is_class_pattern(&self, class: StmtId) -> bool {
        self.class_patterns.contains(&class)
    }

    /// Each method of a class that stands in for a method of an
    /// interface the class is written to implement.
    // objects #interfaces-with-methods
    pub fn implemented(&self) -> &[Implemented] {
        &self.implemented
    }

    /// Whether `assignment`, in a constructor, gives a field that holds
    /// an object with a cleanup its first value: the field holds nothing
    /// to clean up before it.
    // objects #classes
    pub fn is_first_given(&self, assignment: ExprId) -> bool {
        self.first_given.contains(&assignment)
    }

    /// The cleanup of the class whose type is `object`, when it is a
    /// class and has one: the method written `[Symbol.dispose]`.
    // objects #classes
    pub fn cleanup(&self, object: Object) -> Option<FunctionId> {
        self.classes.cleanup(object)
    }

    /// Whether a value of the type is, or holds, an object of a class
    /// with a cleanup.
    // objects #classes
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
    // objects #classes
    pub fn constructor(&self, object: Object) -> Option<FunctionId> {
        self.classes.constructor(object)
    }

    /// The fields of the class whose type is `object` that have a value
    /// before its constructor runs, each with the value it is written
    /// with: `None` for a field that starts as `null`.
    // objects #classes
    pub fn fields_given(&self, object: Object) -> &[(Symbol, Start)] {
        self.classes.given(object)
    }

    /// Whether the result of `call` is a borrow that can be a part of an
    /// object made for the call, which lives until the block the call
    /// stands in ends.
    // ownership #3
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
    /// What each function does with its parameters.
    pub flows: &'t Flows,
    signatures: HashMap<FunctionId, Signature>,
    /// The functions whose bodies have been checked, or are being checked.
    checked: HashSet<FunctionId>,
    /// The type of each variable whose declaration has been checked.
    pub variables: HashMap<VariableId, Type>,
    pub exprs: HashMap<ExprId, Type>,
    pub decisions: Decisions,
    /// The value of each whole-number literal.
    pub literals: HashMap<ExprId, i128>,
    /// The literals not yet checked against the type they ended up with.
    pub unchecked_literals: Vec<ExprId>,
    /// The operands of `-` not yet checked against the type they ended up
    /// with.
    pub unchecked_negations: Vec<ExprId>,
    /// The sides of bit operators not yet checked against the type they
    /// ended up with.
    pub unchecked_bit_operands: Vec<BitOperand>,
    /// The type each expression is converted to where it is used.
    pub conversions: HashMap<ExprId, Type>,
    /// The calls whose value nothing uses, made while the result type of
    /// the function they call was being found. Their type is that result.
    pub calls_before_result: Vec<(ExprId, FunctionId)>,
    /// Each function passed where what it returns is used, with the
    /// argument that passes it.
    // ownership #6
    pub passed_for_result: Vec<(ExprId, FunctionId)>,
    pub objects: Objects,
    pub enums: Enums,
    /// The value of each expression that names a member of an enum.
    pub enum_members: HashMap<ExprId, EnumValue>,
    pub optionals: Optionals,
    pub string_sets: StringSets,
    pub unions: Unions,
    /// The value of each module-level constant, when it has one with no
    /// error.
    pub constants: HashMap<VariableId, Option<ExprId>>,
    /// The assignments in constructors that give a field which holds an
    /// object with a cleanup its first value.
    // objects #classes
    pub first_given: HashSet<ExprId>,
    /// Whether the constant being checked calls a function or joins
    /// strings, and the constants that do: each has to be worked out
    /// while compiling.
    pub works_out: bool,
    pub worked_out: HashSet<VariableId>,
    /// What each `&&` and `||` shows, from when it was checked until the
    /// code around it asks.
    pub shown_by_sides: HashMap<ExprId, Shown>,
    /// The variables declared without a value.
    pub unset: HashSet<VariableId>,
    /// For each expression after a `?.` in its chain, the type it has
    /// when the chain did not stop at a `null`.
    // types #optional
    pub chains: HashMap<ExprId, Type>,
    /// The type each `type`, `interface` and `enum` declaration stands for. `None`
    /// while the declaration is being read.
    pub declared: HashMap<StmtId, Option<Type>>,
    pub classes: Classes,
    pub outcomes: Outcomes,
    /// For each `try`, the type of the error it passes on and the type
    /// the function returns it as.
    // errors #try-pass-the-error-up
    pub tried: HashMap<ExprId, (Type, Type)>,
    /// The method that each call of one runs, by what the call names.
    // objects #classes
    pub methods_called: Methods,
    /// `this` where it is the object of the field that an assignment is
    /// about to set.
    // objects #classes
    pub set_through: Option<ExprId>,
    /// The value that each expression which names a `static` field
    /// stands for.
    // objects #classes
    pub static_values: HashMap<ExprId, ExprId>,
    /// The class type that each `instanceof` asks about.
    // objects #classes
    pub instance_checks: HashMap<ExprId, Type>,
    /// The parameters of constructors that are written as fields.
    // objects #classes
    pub property_parameters: HashSet<VariableId>,
    /// The variables declared with what a search gives, as in
    /// `const at = items.indexOf(x)`.
    // types #numbers
    pub searched: HashSet<VariableId>,
    /// The variables that are parameters.
    pub parameters: HashSet<VariableId>,
    /// For each function whose body has been checked, the first `return`
    /// that gives a borrow, when one does.
    pub borrowed_results: HashMap<FunctionId, Option<ExprId>>,
    /// The calls whose result is borrowed from their arguments.
    pub borrowed_calls: HashSet<ExprId>,
    /// The calls whose result is borrowed and can be a part of an object
    /// that was made for the call.
    // ownership #3
    pub borrows_made: HashSet<ExprId>,
    /// The subject of each `switch` with no `default` whose cases hold
    /// every value the subject can have.
    pub covered: HashSet<ExprId>,
    /// For each function that calls itself where its result can come
    /// from what it is passed, the first such call: the result is taken
    /// as a borrow there, before the body has shown that it is one.
    // ownership #3
    pub taken_as_borrowed: HashMap<FunctionId, ExprId>,
    /// The named objects that a `const` is declared with as a wider type
    /// than their own, which moves them there.
    // ownership #1
    pub widened: HashSet<ExprId>,
    pub callables: Callables,
    pub promises: Promises,
    pub channels: Channels,
    pub shareds: Shareds,
    /// The functions that `read` and `update` of a shared object are
    /// passed.
    pub shared_calls: Vec<SharedCall>,
    /// The expressions that give an array of promises where one may be
    /// used: where it is declared, grown or handed on to be waited for.
    // concurrency #tasks-cannot-outlive-their-owner
    pub promise_arrays_used: HashSet<ExprId>,
    /// The expressions that give a task group where one may be used:
    /// where its `const` is declared, and its owner's name in a call of
    /// `add` or `join`.
    // concurrency #keeping-a-changing-set-of-tasks
    pub task_groups_used: HashSet<ExprId>,
    /// The calls that an `await` stands before.
    // concurrency #A
    pub awaited_calls: HashSet<ExprId>,
    /// The types a call passes to a function that is written where the
    /// call takes one: its parameters may leave their types out.
    // ownership #6
    pub contextual: HashMap<FunctionId, Vec<Type>>,
    /// The code that wants the result of each function whose result type
    /// is not written and comes from there.
    pub wanted_by: HashMap<FunctionId, Span>,
    // types #arrays-map-and-set
    pub arrays: Arrays,
    /// What each call of a method of the library does, by what the call
    /// names.
    pub effects: Effects,
    /// Each call of `filter`, with the view it picks from and the
    /// function that picks.
    // types #a-part-of-an-array-is-a-view
    pub lazy_views: HashMap<ExprId, (ExprId, ExprId)>,
    /// Each `const` that holds a lazy view, with the function that
    /// picks for it.
    pub lazy_names: HashMap<VariableId, ExprId>,
    /// The type each function that picks for a lazy view is called as.
    pub lazy_tests: HashMap<ExprId, Callable>,
    /// Each call that gives the hash of the value it is made on.
    // types #arrays-map-and-set
    pub hashes: HashSet<ExprId>,
    /// Each call that says whether two keys are the same key.
    // types #arrays-map-and-set
    pub same_keys: HashSet<ExprId>,
    /// The variables of loops that stand for a key of a `Map` or a value
    /// of a `Set` where the collection keeps it, and the calls that give
    /// a view of them.
    // types #arrays-map-and-set
    pub key_names: HashSet<VariableId>,
    pub key_views: HashSet<ExprId>,
    /// The variables of the loops that go through a `Map` or a `Set`.
    // ownership #6
    pub entry_names: HashSet<VariableId>,
    /// Each function passed to `forEach` of a `Map` or a `Set`, with the
    /// argument that passes it and the number of its parameter that is
    /// handed a key.
    // types #arrays-map-and-set
    pub key_takers: Vec<(ExprId, FunctionId, usize)>,
    // objects #interfaces-with-methods
    pub interfaces: Interfaces,
    /// Each class written to implement an interface, with the type of
    /// the interface and where the class names it.
    pub to_implement: Vec<(StmtId, Object, Span)>,
    /// Each method of a class that stands in for one of an interface.
    pub implemented: Vec<Implemented>,
    /// Whether the type being read is that of a parameter that can take
    /// an object of any class an interface fits.
    pub interface_allowed: bool,
    /// Whether the type being read is that of a parameter or of a
    /// `const`, which can hold a view.
    // types #a-part-of-an-array-is-a-view
    pub view_allowed: bool,
    /// The copies of functions that calls need and the tree does not
    /// have: the function, and the types it is to be copied for, as a
    /// message writes them.
    pub instances_wanted: Vec<(FunctionId, String)>,
    /// What each type parameter of a function stands for in the function
    /// as it is written, and the object types that are such types.
    // objects #generics
    pub type_parameters: HashMap<(Generic, usize), Type>,
    pub parameter_types: HashSet<Object>,
    /// For each such type, the type its type parameter extends.
    pub extended: HashMap<Object, Object>,
    /// The interface of the language's own that each type parameter is
    /// written to extend, by the type that stands for the parameter.
    // objects #built-in-interfaces
    pub promised: HashMap<Object, BuiltIn>,
    /// The type aliases and interfaces with type parameters whose code
    /// is being read, each with what its type parameters stand for, and
    /// the types that reading them has given.
    pub types_read: Vec<(StmtId, Vec<Type>)>,
    pub types_made: HashMap<(StmtId, Vec<Type>), Type>,
    /// The types each copy of a class is made for, one for each of its
    /// type parameters, by the statement that declares the copy.
    pub bound_classes: HashMap<StmtId, Vec<Type>>,
    /// For the type of each copy of a class, the class as it is written
    /// and the types the copy is made for.
    pub class_args: HashMap<Object, (StmtId, Vec<Type>)>,
    /// The copies of classes that the code needs and the tree does not
    /// have: the class, and the types it is to be copied for.
    pub class_instances_wanted: Vec<(StmtId, String)>,
    /// The copies of classes whose members have been checked.
    pub checked_classes: HashSet<StmtId>,
    /// The types each copy of a function is made for, as the calls that
    /// run it have them: one for each type parameter, then one for each
    /// parameter whose type is an interface with methods.
    pub bound: HashMap<FunctionId, Vec<Type>>,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResultState {
    /// Not written, and the body has not been checked yet.
    Unknown,
    /// Not written, and the body is being checked to find it.
    Finding,
    Known(Type),
}

/// A loop or a `switch`: what a `break` leaves.
pub(super) struct Breakable {
    pub is_loop: bool,
    /// Whether a `break` leaves it.
    pub left: bool,
    /// What is known at each `break` that leaves it.
    pub known_where_left: Vec<Known>,
    /// What is known at each `continue` that starts a loop's next turn.
    pub known_where_continued: Vec<Known>,
}

/// What the checker knows about the function whose body it is in.
pub(super) struct Body {
    /// `None` for the value of a module-level constant.
    pub function: Option<FunctionId>,
    /// `None` until the first `return` of a function whose result type is
    /// not written.
    pub result: Option<Type>,
    /// Where `result` comes from: the written type, or the first `return`.
    pub result_source: Option<Span>,
    /// The loops and `switch` statements around the current statement,
    /// the innermost last.
    pub breakables: Vec<Breakable>,
    /// What the code has shown about its variables and fields at the
    /// statement being checked.
    pub known: Known,
    pub returns: Returns,
}

impl Body {
    /// What the checker knows where a module-level constant gets its
    /// value, outside every function.
    pub(super) fn of_module() -> Self {
        Self {
            function: None,
            result: None,
            result_source: None,
            breakables: Vec::new(),
            known: Known::new(),
            returns: Returns::default(),
        }
    }
}

impl Checker<'_> {
    fn module(&mut self) {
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
                Stmt::ExportList { .. } => {
                    self.unbuilt(self.tree.stmt_span(stmt), "export lists");
                }
                // A statement at the top of a module is reported with the
                // names.
                _ => {}
            }
        }
    }

    fn module_item(&mut self, stmt: StmtId, item: &Item) {
        if let Some(attribute) = item.attributes.first() {
            self.unbuilt(attribute.name.span, "attributes");
            return;
        }
        match &item.kind {
            ItemKind::Function {
                declared: false,
                function,
            } => self.function(*function),
            // projects #the-standard-library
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
            // objects #classes
            ItemKind::Class(class) => self.class(stmt, class),
            // A `const` is checked with the constants, and a `let` is
            // reported with the names.
            ItemKind::Variable { .. } => {}
            _ => self.unbuilt_item(item),
        }
    }

    /// Whether `import`, the statement `stmt`, takes names from a module
    /// of the library or from another file of the program.
    // projects #the-standard-library, projects #modules
    fn is_from_module(&self, stmt: StmtId, import: &Import) -> bool {
        let source = self.tree.text(import.source);
        let source = source.trim_matches(|quote| quote == '"' || quote == '\'');
        let importer = self.tree.file_at(self.tree.stmt_span(stmt).start);
        let file = modules::named_by(importer.unwrap_or(modules::ENTRY), source);
        let is_file = file.is_some_and(|name| self.tree.files().any(|file| file == name));
        let is_named = matches!(import.names, ImportNames::Named(_));
        is_named && (is_file || self.tree.libraries().any(|library| library == source))
    }

    /// Reports a declaration the checker does not handle. Uses of its name
    /// are then left alone.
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

    /// Every function whose parameters have their types, with those
    /// types, in the order the functions are written.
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

    /// The type of a parameter of `function` that is written as `ty`. A
    /// function declared in the module can take an object of any class
    /// that an interface with methods fits, and a copy of one takes the
    /// class it is made for: `taken_for` counts those parameters.
    // objects #interfaces-with-methods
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
        // objects #generics
        if !self.type_parameters_built(id) {
            handled = false;
        }

        let mut params = Vec::new();
        // objects #interfaces-with-methods
        let mut taken_for = 0;
        for param in &function.params {
            let span = self.tree.pattern_span(param.pattern);
            let unbuilt = if param.rest {
                Some("rest parameters")
            } else if !matches!(self.tree.pattern(param.pattern), Pattern::Name(_)) {
                Some("parameters that take a value apart")
            } else {
                None
            };
            if let Some(what) = unbuilt {
                self.unbuilt(span, what);
                handled = false;
                continue;
            }
            let ty = match (param.ty, param.default) {
                (Some(ty), _) => self.parameter_type(id, ty, &mut taken_for),
                (None, Some(default)) => self.type_of_default(span, default),
                // ownership #6
                (None, None) => {
                    let contextual = self.contextual.get(&id);
                    let passed = contextual.and_then(|passed| passed.get(params.len()));
                    match passed.copied() {
                        Some(passed) => passed,
                        None => self.parameter_needs_type(span),
                    }
                }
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
            // types #a-part-of-an-array-is-a-view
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
            // types #optional
            let taken = match param.default {
                Some(_) => self.optional(ty),
                None => ty,
            };
            params.push(taken);
        }

        // types #arrays-map-and-set
        // In a function of the library, `this` is the array the function
        // is called on, of the type written for it.
        if let (true, Some(receiver), Some(this)) = (
            self.tree.is_library(id),
            &function.receiver,
            self.names.receiver(id),
        ) {
            // types #a-part-of-an-array-is-a-view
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
            // objects #classes
            None if function.kind == FunctionKind::Constructor => ResultState::Known(Type::Void),
            Some(result) if function.is_async => {
                ResultState::Known(self.async_result(id, result.ty))
            }
            Some(result) => {
                // types #a-part-of-an-array-is-a-view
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

    /// The type of a parameter that is written with a default and no
    /// type: the type of the default, when that is a literal.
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

    /// Checks the default of each parameter that has one, as the value a
    /// variable of the parameter's type is given.
    // basics #functions
    fn defaults(&mut self, body: &mut Body, id: FunctionId) {
        let tree = self.tree;
        for param in &tree.function(id).params {
            let Some(default) = param.default else {
                continue;
            };
            let (Some(variable), Pattern::Name(name)) = (
                self.names.binding(param.pattern),
                tree.pattern(param.pattern),
            ) else {
                continue;
            };
            let expected = self.variables.get(&variable).copied();
            let expected = expected.unwrap_or(Type::Error);
            let (span, name) = (name.span, tree.text(name.symbol));
            // The default runs for some calls only.
            let before = body.known.clone();
            let fits = self.expect(body, default, expected, |described| {
                (span, format!("`{name}` is declared as {described}"))
            });
            body.known.retain(|fact| before.contains(fact));
            if fits {
                self.takes(default, expected, Taker::Default);
            }
        }
    }

    // basics #functions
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

    /// Where a message about a whole function points: its name, or the
    /// start of its body when it has none.
    pub(super) fn function_span(&self, id: FunctionId) -> Span {
        let function = self.tree.function(id);
        if let Some(name) = function.name {
            return name.span;
        }
        // objects #classes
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

    /// Checks the body of a function, once.
    pub(super) fn function(&mut self, id: FunctionId) {
        self.function_knowing(id, Known::new());
    }

    /// Checks the body of a function, once. `known` is what is known
    /// where the body starts. The body of an `async` function returns
    /// what its task gives, and a call of it gives a promise of that.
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
                // ownership #6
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

    /// Runs `check`, then decides every number type it left open and
    /// checks the literals against the types they ended up with.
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

    /// Gives `id`, a function whose result type is not written and whose
    /// body is still to be checked, the type that the code at `by` wants
    /// of it: its body is checked as if that type were written.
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

    // basics #functions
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

    /// The label for the place a function's result type comes from.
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
        // projects #modules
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
