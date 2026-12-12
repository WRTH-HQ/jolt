//! One function's code as steps, and the order they can run in.

use crate::names::VariableId;
use crate::path::Path;
use jolt_syntax::syntax::{ExprId, FunctionId};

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
    // errors #containing-a-bug-to-one-task
    pub isolated: Vec<(ExprId, FunctionId)>,
    // concurrency #B
    pub together: Vec<Vec<usize>>,
    /// The calls, by their numbers in `calls`, that each start a task
    /// for an element of an array, where an `await` waits for all of
    /// those tasks: they run at the same time.
    pub lent_by_map: Vec<usize>,
    /// The targets of the assignments, in the last part of the head of a
    /// `for`, to a variable the loop declares: the variable is a new one
    /// each time round, and the assignment gives the next one its value.
    pub next_round: Vec<ExprId>,
    // types #optional
    pub null_in: Vec<(usize, VariableId)>,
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
    pub callee: ExprId,
    pub function: Option<FunctionId>,
    pub passed: Vec<(Path, ExprId, To)>,
    pub functions: Vec<(ExprId, FunctionId, usize)>,
    pub passes_on: bool,
    pub passes_held: bool,
}

/// What an argument is passed to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum To {
    Parameter(FunctionId, usize),
    Callback(VariableId, usize),
}

/// Steps that run one after the other, and the blocks that can run next.
#[derive(Debug, Default)]
pub(crate) struct Block {
    pub steps: Vec<Step>,
    pub next: Vec<usize>,
    pub runs: bool,
}

#[derive(Debug)]
pub(crate) enum Step {
    Set {
        variable: VariableId,
        at: Option<ExprId>,
    },
    /// A `const` declared with a borrowed part, view or call result: borrows
    /// the path unless kept, or holds a copy of a non-object value.
    Named {
        name: VariableId,
        path: Path,
        at: Option<ExprId>,
    },
    /// A `const` is declared with the result of the call with this number
    /// in the flow's calls. Where the function returns a borrow, it is a
    /// name for an object inside what the call was passed.
    NamedResult {
        name: VariableId,
        call: usize,
        at: ExprId,
    },
    Read {
        path: Path,
        at: ExprId,
    },
    Change {
        path: Path,
        at: ExprId,
    },
    Take {
        path: Path,
        at: ExprId,
        into: Taker,
    },
    Pass {
        path: Path,
        at: ExprId,
        to: To,
    },
    /// The call that the path was passed to starts, once every argument
    /// is worked out. A function that borrows the object uses it from
    /// here.
    Called {
        path: Path,
        at: ExprId,
        to: To,
    },
    /// The function that the parameter `callback` holds is called by the
    /// call `at` names, or is passed on by the argument `at` to the
    /// parameter `through`, whose function can call it.
    Runs {
        callback: VariableId,
        at: ExprId,
        through: Option<(FunctionId, usize)>,
    },
}

/// What a value is taken into.
#[derive(Debug, Clone)]
pub(crate) enum Taker {
    Place(Path),
    Object,
    // types #arrays-map-and-set
    Array,
    /// The caller of the function.
    Return,
    /// The `Result` that a `return` makes with `Ok` or `Err` and gives
    /// the caller.
    // errors #returning-a-result
    Result,
    /// A closure that the caller of the function is given to keep.
    Closure(FunctionId),
    /// The task that a call starts, where no `await` stands before the
    /// call: the task can outlast the code that starts it. `started` is
    /// what the call names, an `async` function or `spawn`.
    Task {
        started: ExprId,
    },
    // concurrency #tasks-cannot-outlive-their-owner
    Await,
}
