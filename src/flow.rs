//! What the code of each function does with the places it names, in the
//! order it can run: which of its parameters a function changes, and
//! which of its constants are declared with a place that has a name.

mod graph;
mod lower;

use std::collections::{HashMap, HashSet};

use crate::names::{Names, VariableId};
use crate::path::Path;
use crate::source::Span;
use crate::syntax::{ExprId, FunctionId, ItemKind, Mode, Stmt, Tree};

pub(crate) use graph::{Call, Flow, Step, Taker, To};

/// Where a function does something to what it is passed for a parameter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Done {
    pub at: Span,
    pub by: By,
}

/// What shows that a function does something to a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum By {
    /// The function's own code does it, with this expression.
    Code(ExprId),
    /// A function the parameter is passed on to does it.
    PassingOn,
    /// The parameter is written with the mode that says so.
    // ownership #2
    Mode,
    /// It is passed to a function that is itself a parameter, and that
    /// can be a function that does it.
    // ownership #6
    Callback,
}

impl Done {
    /// What to write where it is done: `function` is the function, and
    /// `does` what it does to the parameter, as in "keeps".
    pub(crate) fn label(&self, function: &str, does: &str) -> String {
        match self.by {
            By::Code(_) => format!("{function} {does} it here"),
            By::PassingOn => {
                format!("{function} passes it on here, to a function that {does} it")
            }
            By::Mode => format!("{function} says here that it {does} it"),
            By::Callback => format!("{function} can be a function that {does} it"),
        }
    }
}

/// A function and the number of one of its parameters.
pub(crate) type Parameter = (FunctionId, usize);

/// A parameter that is passed on to another function.
#[derive(Debug)]
struct Passed {
    from: Parameter,
    /// What is passed, and the argument that passes it.
    path: Path,
    at: ExprId,
    span: Span,
}

/// What the functions that a function is passed do, as far as the
/// function can tell. It is passed them by its caller, so it is read
/// twice: once for callers whose functions only read what they are passed,
/// and once for the others.
// ownership #6
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Callbacks {
    Read = 0,
    Change = 1,
}

/// What a `const` is declared with, when that has a name.
#[derive(Debug)]
enum Origin {
    Path(Path),
    /// The result of a call of `function`. `args` are the arguments that
    /// name a place, each with the number of its parameter.
    Result {
        function: FunctionId,
        args: Vec<(usize, Path)>,
    },
}

/// A place that a path can name once its second names are followed back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Source {
    pub path: Path,
    /// Whether the path names this place itself. When not, it names a
    /// place somewhere inside this one: it came out of a function that
    /// was passed this place and returned a borrow.
    pub exact: bool,
}

/// The flow of every function of one file.
#[derive(Debug, Default)]
pub struct Flows {
    pub(crate) functions: Vec<(FunctionId, Flow)>,
    /// The calls of methods the flows were read with.
    // objects #classes
    methods: Methods,
    parameter_of: HashMap<VariableId, Parameter>,
    /// The mode each parameter is written with, when it is written with
    /// one, and where.
    modes: HashMap<Parameter, (Mode, Span)>,
    /// What each `const` declared with a path or with a call is declared
    /// with.
    origins: HashMap<VariableId, Origin>,
    /// For each function that returns a borrow, the parameters its result
    /// can be a part of.
    result_from: HashMap<FunctionId, Vec<usize>>,
    /// For each function, the variables it uses that are declared in a
    /// function around it, each with the number it has after the written
    /// parameters: a call of the function is passed them as well.
    // ownership #6
    captured: HashMap<(FunctionId, VariableId), usize>,
    /// Each closure where a call names it or is passed it or a `return`
    /// gives it, and which of those it is.
    closures_used: HashMap<ExprId, (FunctionId, ClosureUse)>,
    /// Each parameter that holds a function which its own function can
    /// call more than once, with a place where it can be a second call.
    // ownership #6
    run_again: HashMap<Parameter, ExprId>,
    /// For each parameter, the parameters passed on to it.
    passed_from: HashMap<Parameter, Vec<Passed>>,
    /// What each function changes of what it is passed, for each of the
    /// two things the functions it is passed can do.
    // ownership #6
    changed: [HashMap<Parameter, Done>; 2],
    /// For each argument that names a place, what its call names.
    callee_of: HashMap<ExprId, ExprId>,
    /// What every call names that is passed a function which changes what
    /// that one is passed.
    // ownership #6
    with_changing: HashSet<ExprId>,
    /// Each variable a closure uses from around it and gives a new value.
    // ownership #6
    given: HashMap<Parameter, Done>,
}

/// What is done with a closure where it is named or written.
// ownership #6
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClosureUse {
    /// A call names it.
    Called,
    /// A call is passed it, for this parameter.
    Passed(Parameter),
    /// A `return` gives it to the caller to keep, or a task that no
    /// `await` waits for is started with it and keeps it.
    Kept,
}

/// The method that each call of one runs, by what the call names: the
/// type of the object says which, so the type checker finds them.
// objects #classes
pub type Methods = HashMap<ExprId, FunctionId>;

/// What a method of the library does to the object it is called on and to
/// what it is passed.
// types #arrays-map-and-set
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Effect {
    /// It changes the object, as `push` changes its array.
    pub changes: bool,
    /// The object keeps what the method is passed.
    pub keeps: bool,
    /// The elements of the array it is made on, and of each array it is
    /// passed, move into the array it gives, as with `concat` on arrays
    /// of objects. For an array spread into a new one, the effect is
    /// kept under the array that is spread.
    // types #arrays-map-and-set
    pub takes: bool,
    /// It gives a view of the object, which borrows it, as `slice` does.
    // types #a-part-of-an-array-is-a-view
    pub views: bool,
    /// What goes through a lazy view goes through this view, the first
    /// of the two, and is passed this function, which picks from it,
    /// ahead of what is written between the brackets.
    // types #a-part-of-an-array-is-a-view
    pub picked: Option<(ExprId, ExprId)>,
}

/// The effect of each call of a method of the library, by what the call
/// names: the type of the object says which method it is, so the type
/// checker finds them.
pub type Effects = HashMap<ExprId, Effect>;

/// Reads the flow of every function in `tree`. `methods` are the calls
/// of methods that are known so far; a call of a method that is not
/// among them counts as one that can change what it is passed.
pub fn read(tree: &Tree, names: &Names, methods: &Methods, effects: &Effects) -> Flows {
    let functions = tree.root().iter().filter_map(|&stmt| {
        let Stmt::Item(item) = tree.stmt(stmt) else {
            return None;
        };
        match item.kind {
            ItemKind::Function {
                declared: false,
                function,
            } => Some(function),
            _ => None,
        }
    });
    // objects #interfaces-with-methods
    let functions = functions.chain(tree.instances().iter().map(|copy| copy.function));
    // ownership #6
    let closures = names.local_functions();
    let mut flows = Flows {
        methods: methods.clone(),
        ..Flows::default()
    };
    for function in functions.chain(names.methods()).chain(closures) {
        let variables = lower::parameters(tree, names, function);
        for (index, variable) in variables.into_iter().enumerate() {
            if let Some(variable) = variable {
                flows.parameter_of.insert(variable, (function, index));
            }
            let written = tree.function(function).params.get(index);
            if let Some(mode) = written.and_then(|param| param.mode.as_ref()) {
                let written = (mode.node, mode.place.0);
                flows.modes.insert((function, index), written);
            }
            // objects #classes
            // A parameter that is written as a field is kept in the field.
            let field = written
                .filter(|param| param.modifiers.visibility.is_some() || param.modifiers.readonly);
            if let Some(param) = field {
                let kept = (Mode::Own, tree.pattern_span(param.pattern));
                flows.modes.insert((function, index), kept);
            }
            // objects #classes
            // The mode of a method is written on `this`.
            let receiver = tree.function(function).receiver.as_ref();
            let on_this = receiver.and_then(|receiver| receiver.mode.as_ref());
            if let (Some(mode), true) = (on_this, index == tree.function(function).params.len()) {
                flows
                    .modes
                    .insert((function, index), (mode.node, mode.place.0));
            }
            // errors #catch-deal-with-it-here
            // The error is the handler's own: nothing else holds it.
            if let (true, Some(param)) = (names.is_handler(function), written) {
                let own = (Mode::Own, tree.pattern_span(param.pattern));
                flows.modes.insert((function, index), own);
            }
        }
        for (param, variable) in names.captured_parameters(tree, function) {
            flows.captured.insert((function, variable), param);
        }
        let flow = lower::flow_of(tree, names, (methods, effects), function);
        for call in &flow.calls {
            for (_, at, _) in &call.passed {
                // errors #catch-deal-with-it-here
                // A `catch` calls the handler written after it.
                let handler = call.function.filter(|&called| names.is_handler(called));
                if let Some(closure) = names.function_passed(tree, *at).or(handler) {
                    let mut passed = call.functions.iter();
                    let taker = passed.find(|(argument, _, _)| argument == at);
                    let taker = taker.zip(call.function);
                    let taker = taker.map(|(&(_, _, param), function)| (function, param));
                    let used = taker.map_or(ClosureUse::Called, ClosureUse::Passed);
                    flows.closures_used.insert(*at, (closure, used));
                }
            }
        }
        for &(at, closure) in flow.kept.iter().chain(&flow.started) {
            flows.closures_used.insert(at, (closure, ClosureUse::Kept));
        }
        flows.functions.push((function, flow));
    }

    flows.origins = origins(&flows);
    flows.result_from = result_from(&flows);

    // ownership #2
    let mut changed = flows.marked(Mode::Mut);
    let mut given = HashMap::new();
    let mut lent = Vec::new();
    let mut passed_from: HashMap<Parameter, Vec<Passed>> = HashMap::new();
    for (inside, step) in flows.steps_by_function() {
        match step {
            Step::Change { path, at } => {
                for parameter in flows.parameters_named(inside, path) {
                    first_done(&mut changed, parameter, tree, *at);
                }
            }
            Step::Pass { path, at, to } => {
                for from in flows.parameters_named(inside, path) {
                    lent.push((from, *at, *to));
                    let To::Parameter(function, param) = *to else {
                        continue;
                    };
                    let passed = passed_from.entry((function, param)).or_default();
                    passed.push(Passed {
                        from,
                        path: path.clone(),
                        at: *at,
                        span: tree.expr_span(*at),
                    });
                }
            }
            Step::Set { variable, at } => {
                let captured = flows.captured.get(&(inside, *variable));
                if let (Some(&index), Some(at)) = (captured, at) {
                    first_done(&mut given, (inside, index), tree, *at);
                }
            }
            Step::Read { .. }
            | Step::Take { .. }
            | Step::Named { .. }
            | Step::NamedResult { .. }
            | Step::Called { .. }
            | Step::Runs { .. } => {}
        }
    }
    flows.run_again = run_again(&flows, tree);
    flows.passed_from = passed_from;
    flows.passed_on(&mut given, |_, _| true);
    flows.given = given;
    flows.changed = [changed.clone(), changed];
    flows.changed_through(tree, &lent);
    flows
}

fn origins(flows: &Flows) -> HashMap<VariableId, Origin> {
    let mut origins = HashMap::new();
    for (_, flow) in &flows.functions {
        for step in flow.blocks.iter().flat_map(|block| &block.steps) {
            match step {
                Step::Named { name, path, .. } => {
                    origins.insert(*name, Origin::Path(path.clone()));
                }
                Step::NamedResult { name, call, .. } => {
                    let call = &flow.calls[*call];
                    let args = call.passed.iter();
                    let function = call.function.expect("a result with a name is a function's");
                    let args = args.filter_map(|(path, _, to)| match *to {
                        To::Parameter(of, param) if of == function => Some((param, path.clone())),
                        To::Parameter(..) | To::Callback(..) => None,
                    });
                    let args = args.collect();
                    origins.insert(*name, Origin::Result { function, args });
                }
                _ => {}
            }
        }
    }
    origins
}

/// The parameters each function's result can be a part of: those it
/// returns, whole or in part, under any name. A result named after the
/// result of another function depends on what that one returns, so this
/// goes round until nothing is added.
// ownership #3
fn result_from(flows: &Flows) -> HashMap<FunctionId, Vec<usize>> {
    let mut result_from: HashMap<FunctionId, Vec<usize>> = HashMap::new();
    loop {
        let mut added = false;
        for (function, flow) in &flows.functions {
            let blocks = flow.blocks.iter().filter(|block| block.runs);
            for step in blocks.flat_map(|block| &block.steps) {
                let Step::Take {
                    path,
                    into: Taker::Return,
                    ..
                } = step
                else {
                    continue;
                };
                let mut sources = Vec::new();
                let outside = |name| flows.captured.contains_key(&(*function, name));
                let follows = |name| !outside(name);
                flows.add_sources(&result_from, path.clone(), true, &follows, &mut sources);
                for source in sources {
                    let Some((_, param)) = flows.lent_parameter_in(*function, source.path.root)
                    else {
                        continue;
                    };
                    let params = result_from.entry(*function).or_default();
                    if !params.contains(&param) {
                        params.push(param);
                        added = true;
                    }
                }
            }
        }
        if !added {
            return result_from;
        }
    }
}

/// Each parameter that holds a function which its own function can call
/// more than once: twice on one way through its code, in a loop, or by
/// passing it on to a function that can. A function can pass its callback
/// on to itself, so this goes round until nothing is added.
// ownership #6
fn run_again(flows: &Flows, tree: &Tree) -> HashMap<Parameter, ExprId> {
    let mut run_again: HashMap<Parameter, ExprId> = HashMap::new();
    loop {
        let mut added = false;
        for (_, flow) in &flows.functions {
            // How many times each callback has run at the start of each
            // block, on the way there that runs it most. Two stands for
            // any number above one.
            let mut before: Vec<HashMap<VariableId, u8>> = vec![HashMap::new(); flow.blocks.len()];
            let mut reached = vec![false; flow.blocks.len()];
            let mut unfinished = vec![0];
            reached[0] = true;
            while let Some(block) = unfinished.pop() {
                let mut runs = before[block].clone();
                for step in &flow.blocks[block].steps {
                    let Step::Runs {
                        callback,
                        at,
                        through,
                    } = step
                    else {
                        continue;
                    };
                    let again = through.is_some_and(|through| run_again.contains_key(&through));
                    let count = runs.entry(*callback).or_default();
                    *count = (*count + if again { 2 } else { 1 }).min(2);
                    let parameter = flows.written_parameter(*callback);
                    if let (2, Some(parameter)) = (*count, parameter) {
                        let first = run_again.entry(parameter).or_insert_with(|| {
                            added = true;
                            *at
                        });
                        if tree.expr_span(*at).start < tree.expr_span(*first).start {
                            *first = *at;
                        }
                    }
                }
                for &next in &flow.blocks[block].next {
                    let mut grew = false;
                    for (&callback, &count) in &runs {
                        let known = before[next].entry(callback).or_default();
                        grew |= count > *known;
                        *known = (*known).max(count);
                    }
                    if grew || !reached[next] {
                        reached[next] = true;
                        unfinished.push(next);
                    }
                }
            }
        }
        if !added {
            return run_again;
        }
    }
}

/// Records that `parameter` has something done to it by the expression
/// `with`, unless an earlier place in the file is recorded already.
pub(crate) fn first_done(
    done: &mut HashMap<Parameter, Done>,
    parameter: Parameter,
    tree: &Tree,
    with: ExprId,
) {
    let (at, by) = (tree.expr_span(with), By::Code(with));
    let here = Done { at, by };
    let first = done.entry(parameter).or_insert(here);
    if at.start < first.at.start {
        *first = here;
    }
}

impl Flows {
    /// Every step of every function that the code can get to.
    /// The method that the call which names `callee` runs, as far as the
    /// flows were read with it.
    // objects #classes
    pub(crate) fn method(&self, callee: ExprId) -> Option<FunctionId> {
        self.methods.get(&callee).copied()
    }

    /// Takes out the way past every case of each `switch` with no
    /// `default` whose cases hold every value its subject can have, as
    /// `covers` says of the subject: the code cannot go that way.
    // basics #switch
    pub fn without_unmatched(&mut self, covers: impl Fn(ExprId) -> bool) {
        for (_, flow) in &mut self.functions {
            for &(subject, unmatched, after) in &flow.unmatched {
                if covers(subject) {
                    flow.blocks[unmatched].next.retain(|&next| next != after);
                }
            }
        }
    }

    /// Where a task is started that goes on without the code that
    /// starts it, by a call of a closure that uses variables of the code
    /// around it: the first such call.
    // concurrency #A
    pub(crate) fn first_task_of_closure(&self) -> Option<ExprId> {
        let mut started = self.functions.iter().flat_map(|(_, flow)| &flow.started);
        started.next().map(|&(at, _)| at)
    }

    pub(crate) fn steps(&self) -> impl Iterator<Item = &Step> + Clone {
        self.steps_by_function().map(|(_, step)| step)
    }

    /// Every step that the code can get to, with the function it is in.
    pub(crate) fn steps_by_function(&self) -> impl Iterator<Item = (FunctionId, &Step)> + Clone {
        self.functions.iter().flat_map(|(function, flow)| {
            let blocks = flow.blocks.iter().filter(|block| block.runs);
            let steps = blocks.flat_map(|block| &block.steps);
            steps.map(|step| (*function, step))
        })
    }

    /// The places `path` can name, each written from a variable that is
    /// not itself a second name: with `const home = user.home`,
    /// `home.city` is `user.home.city`. `is_second_name` says of a `const`
    /// declared with a place or a call whether it is another name for an
    /// object, and not a copy or an owner of its own.
    // ownership #1, ownership #3
    pub(crate) fn sources(
        &self,
        path: &Path,
        is_second_name: impl Fn(VariableId) -> bool,
    ) -> Vec<Source> {
        let mut sources = Vec::new();
        let path = path.clone();
        self.add_sources(&self.result_from, path, true, &is_second_name, &mut sources);
        sources
    }

    fn add_sources(
        &self,
        result_from: &HashMap<FunctionId, Vec<usize>>,
        mut path: Path,
        exact: bool,
        is_second_name: &dyn Fn(VariableId) -> bool,
        sources: &mut Vec<Source>,
    ) {
        let origin = self.origins.get(&path.root);
        // A declaration is written above its uses, so this ends.
        match origin.filter(|_| is_second_name(path.root)) {
            Some(Origin::Path(declared_with)) => {
                let mut fields = declared_with.fields.clone();
                if exact {
                    fields.append(&mut path.fields);
                }
                let root = declared_with.root;
                let path = Path { root, fields };
                self.add_sources(result_from, path, exact, is_second_name, sources);
            }
            Some(Origin::Result { function, args })
                if result_from
                    .get(function)
                    .is_some_and(|from| args.iter().any(|(param, _)| from.contains(param))) =>
            {
                let from = &result_from[function];
                for (_, arg) in args.iter().filter(|(param, _)| from.contains(param)) {
                    self.add_sources(result_from, arg.clone(), false, is_second_name, sources);
                }
            }
            _ => {
                let source = Source { path, exact };
                if !sources.contains(&source) {
                    sources.push(source);
                }
            }
        }
    }

    /// Whether `name` is a `const` declared with a place that has a name,
    /// or with a call that can return a borrow.
    pub(crate) fn has_origin(&self, name: VariableId) -> bool {
        self.origins.contains_key(&name)
    }

    /// The variables the places of `name`, a `const`, are written from
    /// where it is declared: one for a path, and one for each argument a
    /// borrowed result can be a part of.
    pub(crate) fn named_from(&self, name: VariableId) -> Vec<VariableId> {
        match self.origins.get(&name) {
            Some(Origin::Path(path)) => vec![path.root],
            Some(Origin::Result { function, args }) => {
                let from = self.result_from(*function);
                let args = args.iter().filter(|(param, _)| from.contains(param));
                args.map(|(_, path)| path.root).collect()
            }
            None => Vec::new(),
        }
    }

    /// The function whose result `name` is declared with, when it is a
    /// `const` declared with a call.
    pub(crate) fn named_result_of(&self, name: VariableId) -> Option<FunctionId> {
        match self.origins.get(&name) {
            Some(Origin::Result { function, .. }) => Some(*function),
            Some(Origin::Path(_)) | None => None,
        }
    }

    /// The parameters of `function` that its result can be a part of.
    /// Empty when no `return` gives a parameter or a part of one.
    // ownership #3
    pub(crate) fn result_from(&self, function: FunctionId) -> &[usize] {
        self.result_from.get(&function).map_or(&[], Vec::as_slice)
    }

    /// The parameters of `function` that `path`, written in its body,
    /// names or names a part of, under any name.
    fn parameters_named(&self, function: FunctionId, path: &Path) -> Vec<Parameter> {
        // A name declared outside the function is what the function is
        // passed.
        let inside = |name| !self.captured.contains_key(&(function, name));
        let sources = self.sources(path, inside);
        let parameters = sources
            .iter()
            .filter_map(|source| self.parameter_in(function, source.path.root));
        parameters.collect()
    }

    /// The parameter of `function` that `variable` is, when it is one: a
    /// parameter the function is written with, or a variable it uses that
    /// is declared in a function around it.
    // ownership #6
    pub(crate) fn parameter_in(
        &self,
        function: FunctionId,
        variable: VariableId,
    ) -> Option<Parameter> {
        let captured = self.captured.get(&(function, variable));
        let captured = captured.map(|&index| (function, index));
        let written = self.parameter_of.get(&variable).copied();
        captured.or(written.filter(|&(of, _)| of == function))
    }

    /// The parameter of `function` that `variable` is, when it is one
    /// whose object stays the caller's: one that is not written `own`.
    // ownership #2
    pub(crate) fn lent_parameter_in(
        &self,
        function: FunctionId,
        variable: VariableId,
    ) -> Option<Parameter> {
        let parameter = self.parameter_in(function, variable)?;
        (self.mode(parameter) != Some(Mode::Own)).then_some(parameter)
    }

    /// The closure that `at` is, where a call names it or is passed it.
    /// What the closure uses is passed to the call there.
    // ownership #6
    pub(crate) fn closure_used(&self, at: ExprId) -> Option<FunctionId> {
        self.closures_used.get(&at).map(|&(closure, _)| closure)
    }

    /// The closure that `at` is, and what is done with it there.
    // ownership #6
    pub(crate) fn closure_use(&self, at: ExprId) -> Option<(FunctionId, ClosureUse)> {
        self.closures_used.get(&at).copied()
    }

    /// The parameter that the closure `at` is passed for, where a call is
    /// passed it.
    // ownership #6
    pub(crate) fn passed_for(&self, at: ExprId) -> Option<Parameter> {
        match self.closures_used.get(&at) {
            Some(&(_, ClosureUse::Passed(taker))) => Some(taker),
            _ => None,
        }
    }

    /// A place where `parameter`, which holds a function, can be called
    /// for a second time by its own function. `None` when the function
    /// calls it once at most.
    // ownership #6
    pub(crate) fn run_again(&self, parameter: Parameter) -> Option<ExprId> {
        self.run_again.get(&parameter).copied()
    }

    /// The parameter that `variable` is written as, when it is one.
    pub(crate) fn written_parameter(&self, variable: VariableId) -> Option<Parameter> {
        self.parameter_of.get(&variable).copied()
    }

    /// Whether `variable` is a parameter whose object stays the caller's.
    // ownership #2
    pub(crate) fn is_lent_parameter(&self, variable: VariableId) -> bool {
        let parameter = self.written_parameter(variable);
        parameter.is_some_and(|parameter| self.mode(parameter) != Some(Mode::Own))
    }

    /// The mode `parameter` is written with, when it is written with one.
    pub(crate) fn mode(&self, parameter: Parameter) -> Option<Mode> {
        self.modes.get(&parameter).map(|&(mode, _)| mode)
    }

    /// Every parameter written with `mode`, as done where the mode is
    /// written.
    pub(crate) fn marked(&self, mode: Mode) -> HashMap<Parameter, Done> {
        let marked = self.modes.iter().filter(|(_, written)| written.0 == mode);
        let by = By::Mode;
        marked
            .map(|(&parameter, &(_, at))| (parameter, Done { at, by }))
            .collect()
    }

    /// Where what the argument `at` passes to `to` is changed by the
    /// call: where the function gives a field of it a new value, or passes
    /// it on to a function that does. `None` when it does neither.
    // ownership #2
    pub(crate) fn changed_by(&self, tree: &Tree, at: ExprId, to: To) -> Option<Done> {
        match to {
            To::Parameter(function, param) => {
                let callee = self.callee_of.get(&at);
                let changing = callee.is_some_and(|callee| self.with_changing.contains(callee));
                self.changed[usize::from(changing)]
                    .get(&(function, param))
                    .copied()
            }
            // ownership #6
            To::Callback(..) => {
                let (at, by) = (tree.expr_span(at), By::Callback);
                Some(Done { at, by })
            }
        }
    }

    /// Whether what the argument `at` passes to `to` is changed only by a
    /// function that the call is passed with it.
    // ownership #6
    pub(crate) fn changed_by_passed(&self, at: ExprId, to: To) -> bool {
        let To::Parameter(function, param) = to else {
            return false;
        };
        let callee = self.callee_of.get(&at);
        let changing = callee.is_some_and(|callee| self.with_changing.contains(callee));
        changing && !self.changed[Callbacks::Read as usize].contains_key(&(function, param))
    }

    /// Where a function changes what it takes for `parameter`, whatever
    /// the functions it is passed do: where it gives a field of it a new
    /// value, or passes it on to a function that does.
    // objects #interfaces-with-methods
    pub(crate) fn changes(&self, parameter: Parameter) -> Option<Done> {
        self.changed[Callbacks::Read as usize]
            .get(&parameter)
            .copied()
    }

    /// Whether the call that names `callee` changes what `function`,
    /// which it names or is passed, takes for its parameter number
    /// `param`.
    pub(crate) fn changes_in(&self, callee: ExprId, function: FunctionId, param: usize) -> bool {
        let changing = self.with_changing.contains(&callee);
        self.changed[usize::from(changing)].contains_key(&(function, param))
    }

    /// Adds to what each function changes what it passes on to a function
    /// that changes it. `lent` is every parameter that is passed on, with
    /// the argument that passes it and what it is passed to.
    // ownership #6
    fn changed_through(&mut self, tree: &Tree, lent: &[(Parameter, ExprId, To)]) {
        let mut call_of = HashMap::new();
        for (_, flow) in &self.functions {
            for call in &flow.calls {
                call_of.extend(call.passed.iter().map(|(_, at, _)| (*at, call)));
            }
        }
        let written = |function: FunctionId| 0..tree.function(function).params.len();
        let parameter_of = &self.parameter_of;
        // Whether the function a call names can count on the functions it
        // is passed to only read, where the function around the call can
        // count on `around`.
        let callbacks = |changed: &[HashMap<Parameter, Done>; 2], at, around| {
            let call: &Call = call_of[&at];
            let mut passed = call.functions.iter();
            let changing = passed.any(|&(_, function, _)| {
                let of = &changed[Callbacks::Change as usize];
                written(function).any(|param| of.contains_key(&(function, param)))
            });
            if changing || call.passes_held || (call.passes_on && around == Callbacks::Change) {
                Callbacks::Change
            } else {
                Callbacks::Read
            }
        };
        let changes = |changed: &[HashMap<Parameter, Done>; 2], at, to, around| match to {
            // A function the function around was passed does what its
            // caller says, and one a variable holds can be any function.
            To::Callback(held, _) => {
                around == Callbacks::Change || !parameter_of.contains_key(&held)
            }
            To::Parameter(function, param) => {
                let callbacks = callbacks(changed, at, around);
                changed[callbacks as usize].contains_key(&(function, param))
            }
        };
        let mut changed = std::mem::take(&mut self.changed);
        // A function can pass a parameter on to itself, so this goes
        // round until nothing is added.
        loop {
            let mut added = false;
            for around in [Callbacks::Read, Callbacks::Change] {
                for &(from, at, to) in lent {
                    let known = changed[around as usize].contains_key(&from);
                    if !known && changes(&changed, at, to, around) {
                        let (at, by) = (tree.expr_span(at), By::PassingOn);
                        changed[around as usize].insert(from, Done { at, by });
                        added = true;
                    }
                }
            }
            if !added {
                break;
            }
        }
        // The place recorded for a parameter is the first in the file.
        for around in [Callbacks::Read, Callbacks::Change] {
            for &(from, at, to) in lent {
                if !changes(&changed, at, to, around) {
                    continue;
                }
                let at = tree.expr_span(at);
                let done = changed[around as usize].get_mut(&from);
                let done = done.expect("the parameter is changed through this");
                if done.by == By::PassingOn && at.start < done.at.start {
                    done.at = at;
                }
            }
        }
        let changing = Callbacks::Change;
        let passed = call_of.iter();
        let with_changing =
            passed.filter(|&(&at, _)| callbacks(&changed, at, changing) == changing);
        let with_changing = with_changing.map(|(_, call)| call.callee).collect();
        let callee_of = call_of
            .iter()
            .map(|(&at, call)| (at, call.callee))
            .collect();
        self.with_changing = with_changing;
        self.callee_of = callee_of;
        self.changed = changed;
    }

    /// Whether `function`, a closure, gives the variable it uses as its
    /// parameter number `param` a new value, or calls a closure that does.
    // ownership #6
    pub(crate) fn given_new(&self, function: FunctionId, param: usize) -> bool {
        self.given.contains_key(&(function, param))
    }

    /// Where `function`, a closure, gives the variable it uses as its
    /// parameter number `param` a new value, when it does.
    // ownership #6
    pub(crate) fn given_new_at(&self, function: FunctionId, param: usize) -> Option<Done> {
        self.given.get(&(function, param)).copied()
    }

    /// Adds to `done` each parameter that is passed on to a parameter in
    /// it: a function does to a parameter what the function it passes it
    /// on to does.
    // ownership #2
    pub(crate) fn passed_on(
        &self,
        done: &mut HashMap<Parameter, Done>,
        counts: impl Fn(&Path, ExprId) -> bool,
    ) {
        let mut unfollowed: Vec<Parameter> = done.keys().copied().collect();
        unfollowed.sort_by_key(|parameter| done[parameter].at.start);
        while let Some(parameter) = unfollowed.pop() {
            let passed = self.passed_from.get(&parameter).into_iter().flatten();
            for passed in passed.filter(|passed| counts(&passed.path, passed.at)) {
                let (from, at) = (passed.from, passed.span);
                done.entry(from).or_insert_with(|| {
                    unfollowed.push(from);
                    let by = By::PassingOn;
                    Done { at, by }
                });
            }
        }
    }
}
