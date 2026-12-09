//! One function's code as steps, and the order they can run in.

use crate::names::VariableId;
use crate::path::Path;
use crate::syntax::{ExprId, FunctionId};

/// The steps of one function. It starts at the first block.
#[derive(Debug, Default)]
pub(super) struct Flow {
    pub blocks: Vec<Block>,
}

/// Steps that run one after the other, and the blocks that can run next.
#[derive(Debug, Default)]
pub(super) struct Block {
    pub steps: Vec<Step>,
    pub next: Vec<usize>,
}

#[derive(Debug)]
pub(super) enum Step {
    /// A variable is given a value as a whole.
    Set(VariableId),
    /// What the path holds is read or changed by the expression `at`.
    Use { path: Path, at: ExprId },
    /// What the path holds moves away for good.
    Move { path: Path, at: ExprId, into: Taker },
    /// What the path holds is passed to a parameter of a function, which
    /// borrows it or keeps it.
    Pass {
        path: Path,
        at: ExprId,
        function: FunctionId,
        param: usize,
    },
}

/// What a moved object goes into.
#[derive(Debug, Clone)]
pub(super) enum Taker {
    /// A variable or a field.
    Place(Path),
    /// An object being made, or a place with no name.
    Object,
    /// The caller of the function.
    Return,
}
