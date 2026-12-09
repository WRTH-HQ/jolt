//! One function's code as steps, and the order they can run in.

use crate::names::VariableId;
use crate::path::Path;
use crate::syntax::{ExprId, FunctionId};

/// The steps of one function. It starts at the first block.
#[derive(Debug, Default)]
pub(crate) struct Flow {
    pub blocks: Vec<Block>,
    pub calls: Vec<Call>,
}

/// A call of a function, with the arguments that name a place: the path
/// of each, the argument, and the number of its parameter.
#[derive(Debug)]
pub(crate) struct Call {
    pub function: FunctionId,
    pub passed: Vec<(Path, ExprId, usize)>,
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
    Pass {
        path: Path,
        at: ExprId,
        function: FunctionId,
        param: usize,
    },
    /// The call that the path was passed to starts, once every argument
    /// is worked out. A function that borrows the object uses it from
    /// here.
    Called {
        path: Path,
        at: ExprId,
        function: FunctionId,
        param: usize,
    },
}

/// What a value is taken into.
#[derive(Debug, Clone)]
pub(crate) enum Taker {
    /// A variable or a field.
    Place(Path),
    /// An object being made, or a place with no name.
    Object,
    /// The caller of the function.
    Return,
}
