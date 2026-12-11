//! One function's code as steps, and the order they can run in.

use crate::names::VariableId;
use crate::path::Path;
use crate::syntax::{ExprId, FunctionId};

/// The steps of one function. It starts at the first block.
#[derive(Debug, Default)]
pub(crate) struct Flow {
    pub blocks: Vec<Block>,
    pub calls: Vec<Call>,
    /// The functions of the file that the function gives its caller to
    /// keep, each with the expression that gives it.
    // ownership #6
    pub kept: Vec<(ExprId, FunctionId)>,
    /// The functions of the file that the function starts a task with
    /// that no `await` waits for there, each with the expression that
    /// passes it to `spawn`: the task keeps the function.
    // concurrency #A
    pub started: Vec<(ExprId, FunctionId)>,
    /// The calls, by their numbers in `calls`, whose tasks one `await`
    /// waits for together: they run at the same time.
    // concurrency #B
    pub together: Vec<Vec<usize>>,
    /// The calls, by their numbers in `calls`, that each start a task
    /// for an element of an array, where an `await` waits for all of
    /// those tasks: they run at the same time.
    // concurrency #B
    pub lent_by_map: Vec<usize>,
    /// The targets of the assignments, in the last part of the head of a
    /// `for`, to a variable the loop declares: the variable is a new one
    /// each time round, and the assignment gives the next one its value.
    // ownership #6
    pub next_round: Vec<ExprId>,
    /// The blocks that start where an `if` has shown a variable to hold
    /// `null`, each with the variable.
    // types #optional
    pub null_in: Vec<(usize, VariableId)>,
    /// The steps that give a variable the value written `null`: the
    /// number of the block of each, and of the step in it.
    // types #optional
    pub given_null: Vec<(usize, usize)>,
    /// For each `switch` with no `default`: its subject, the block the
    /// code is in when no case matched, and the block after the `switch`
    /// that it goes on to from there.
    pub unmatched: Vec<(ExprId, usize, usize)>,
}

/// A call, with the arguments that name a place: the path of each, the
/// argument, and what it is passed to.
#[derive(Debug)]
pub(crate) struct Call {
    /// What the call names.
    pub callee: ExprId,
    /// The function called, when it is one of the file.
    pub function: Option<FunctionId>,
    pub passed: Vec<(Path, ExprId, To)>,
    /// The functions of the file that the call is passed, each with the
    /// argument that passes it and the number of its parameter.
    // ownership #6
    pub functions: Vec<(ExprId, FunctionId, usize)>,
    /// Whether the call is passed a function that the function around it
    /// was passed itself.
    pub passes_on: bool,
    /// Whether the call is passed a function that a variable holds, which
    /// can be any function.
    pub passes_held: bool,
}

/// What an argument is passed to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum To {
    /// A parameter of a function of the file, by its number.
    Parameter(FunctionId, usize),
    /// A parameter, by its number, of a function that a variable holds:
    /// which function it is depends on what the variable was given.
    // ownership #6
    Callback(VariableId, usize),
}

/// Steps that run one after the other, and the blocks that can run next.
#[derive(Debug, Default)]
pub(crate) struct Block {
    pub steps: Vec<Step>,
    pub next: Vec<usize>,
    /// Whether the code can get here. Code after a `return` cannot.
    pub runs: bool,
}

#[derive(Debug)]
pub(crate) enum Step {
    /// A variable is given a value as a whole: where it is declared, or
    /// by the assignment to `at`.
    Set {
        variable: VariableId,
        at: Option<ExprId>,
    },
    /// A `const` is declared with what the path holds: it is a second name
    /// for an object, or the new owner of one, or holds a copy of any
    /// other value.
    Named {
        name: VariableId,
        path: Path,
        at: ExprId,
    },
    /// A `const` is declared with the result of the call with this number
    /// in the flow's calls. Where the function returns a borrow, it is a
    /// name for an object inside what the call was passed.
    NamedResult {
        name: VariableId,
        call: usize,
        at: ExprId,
    },
    /// What the path holds is read by the expression `at`.
    Read { path: Path, at: ExprId },
    /// A field, which is what the path names, is given a new value.
    Change { path: Path, at: ExprId },
    /// What the path holds is taken for good: an object moves away, and
    /// any other value is copied.
    Take { path: Path, at: ExprId, into: Taker },
    /// What the path holds is passed to a parameter of a function, which
    /// borrows it or keeps it.
    Pass { path: Path, at: ExprId, to: To },
    /// The call that the path was passed to starts, once every argument
    /// is worked out. A function that borrows the object uses it from
    /// here.
    Called { path: Path, at: ExprId, to: To },
    /// The function that the parameter `callback` holds is called by the
    /// call `at` names, or is passed on by the argument `at` to the
    /// parameter `through`, whose function can call it.
    // ownership #6
    Runs {
        callback: VariableId,
        at: ExprId,
        through: Option<(FunctionId, usize)>,
    },
}

/// What a value is taken into.
#[derive(Debug, Clone)]
pub(crate) enum Taker {
    /// A variable or a field.
    Place(Path),
    /// An object being made, or a place with no name.
    Object,
    /// An array being made with the value as an element.
    // types #arrays-map-and-set
    Array,
    /// The caller of the function.
    Return,
    /// The `Result` that a `return` makes with `Ok` or `Err` and gives
    /// the caller.
    // errors #returning-a-result
    Result,
    /// A closure that the caller of the function is given to keep.
    // ownership #6
    Closure(FunctionId),
    /// The task that a call starts, where no `await` stands before the
    /// call: the task can outlast the code that starts it. `started` is
    /// what the call names, an `async` function or `spawn`.
    // concurrency #A
    Task { started: ExprId },
    /// An `await`, which uses up the promise it waits for.
    // concurrency #tasks-cannot-outlive-their-owner
    Await,
}
