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

pub(crate) use graph::{Call, Flow, Step, Taker};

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
}

impl Done {
    /// What to write where it is done: `function` is the function, and
    /// `does` what it does to the parameter, as in "keeps".
    pub(crate) fn label(&self, function: &str, does: &str) -> String {
        match self.by {
            By::Code(_) => format!("`{function}` {does} it here"),
            By::PassingOn => {
                format!("`{function}` passes it on here, to a function that {does} it")
            }
            By::Mode => format!("`{function}` says here that it {does} it"),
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
    /// Each closure where a call names it.
    closures_called: HashSet<ExprId>,
    /// For each parameter, the parameters passed on to it.
    passed_from: HashMap<Parameter, Vec<Passed>>,
    changed: HashMap<Parameter, Done>,
    /// Each variable a closure uses from around it and gives a new value.
    // ownership #6
    given: HashMap<Parameter, Done>,
}

/// Reads the flow of every function in `tree`.
pub fn read(tree: &Tree, names: &Names) -> Flows {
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
    // ownership #6
    let mut closures: Vec<(VariableId, FunctionId)> = names.closures().collect();
    closures.sort_by_key(|&(variable, _)| variable);
    let closures = closures.into_iter().map(|(_, function)| function);
    let mut flows = Flows::default();
    for function in functions.chain(closures) {
        let variables = lower::parameters(tree, names, function);
        for (index, variable) in variables.into_iter().enumerate() {
            if let Some(variable) = variable {
                flows.parameter_of.insert(variable, (function, index));
            }
            if let Some(mode) = &tree.function(function).params[index].mode {
                let written = (mode.node, mode.place.0);
                flows.modes.insert((function, index), written);
            }
        }
        for (param, variable) in names.captured_parameters(tree, function) {
            flows.captured.insert((function, variable), param);
        }
        let flow = lower::flow_of(tree, names, function);
        let passed = flow.calls.iter().flat_map(|call| &call.passed);
        let callees = passed.filter(|(_, at, _)| names.closure_called(*at).is_some());
        flows.closures_called.extend(callees.map(|(_, at, _)| *at));
        flows.functions.push((function, flow));
    }

    flows.origins = origins(&flows);
    flows.result_from = result_from(&flows);

    // ownership #2
    let mut changed = flows.marked(Mode::Mut);
    let mut given = HashMap::new();
    let mut passed_from: HashMap<Parameter, Vec<Passed>> = HashMap::new();
    for (inside, step) in flows.steps_by_function() {
        match step {
            Step::Change { path, at } => {
                for parameter in flows.parameters_named(inside, path) {
                    first_done(&mut changed, parameter, tree, *at);
                }
            }
            Step::Pass {
                path,
                at,
                function,
                param,
            } => {
                for from in flows.parameters_named(inside, path) {
                    let passed = passed_from.entry((*function, *param)).or_default();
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
            | Step::Called { .. } => {}
        }
    }
    flows.passed_from = passed_from;
    flows.passed_on(&mut changed, |_, _| true);
    flows.changed = changed;
    flows.passed_on(&mut given, |_, _| true);
    flows.given = given;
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
                    let origin = Origin::Result {
                        function: call.function,
                        args: args
                            .map(|(path, _, param)| (*param, path.clone()))
                            .collect(),
                    };
                    origins.insert(*name, origin);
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

    /// Whether `at` is a closure where a call names it. What the closure
    /// uses is passed to the call there.
    // ownership #6
    pub(crate) fn is_closure_called(&self, at: ExprId) -> bool {
        self.closures_called.contains(&at)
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

    /// Where `function` changes the object it is passed for its parameter
    /// number `param`: where it gives a field of it a new value, or passes
    /// it on to a function that does. `None` when it does neither.
    // ownership #2
    pub(crate) fn changed(&self, function: FunctionId, param: usize) -> Option<Done> {
        self.changed.get(&(function, param)).copied()
    }

    /// Whether `function`, a closure, gives the variable it uses as its
    /// parameter number `param` a new value, or calls a closure that does.
    // ownership #6
    pub(crate) fn given_new(&self, function: FunctionId, param: usize) -> bool {
        self.given.contains_key(&(function, param))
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
