//! The operators that work on the bits of an integer.

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::syntax::{BinaryOp, ExprId};

use super::checker::Checker;
use super::ty::Type;

/// One side of an operator and its type.
type Side = (ExprId, Type);

/// A side of a bit operator, kept until every type in its function is
/// decided.
pub(super) struct BitOperand {
    /// The operator as the program has it: `|`, `<<=`.
    op: String,
    side: Side,
    /// Whether this is the second side of its operator, which is passed
    /// over when the first side already has an error.
    second: bool,
}

impl Checker<'_> {
    /// `&`, `|` and `^`, which take two integers of one type.
    // low-level #integer-arithmetic
    pub(super) fn bit_operator(&mut self, op: &str, left: Side, right: Side) -> Type {
        if !(self.sized(op, left, false) && self.sized(op, right, true)) {
            return Type::Error;
        }
        match self.common(left, right) {
            Some(ty) => ty,
            None => {
                self.two_number_types(op, left, right);
                Type::Error
            }
        }
    }

    /// `~`.
    pub(super) fn bit_not(&mut self, operand: Side) -> Type {
        if self.sized("~", operand, false) {
            operand.1
        } else {
            Type::Error
        }
    }

    /// `<<`, `>>` and `>>>`. The left side gives the type; the right side
    /// is any integer.
    // low-level #integer-arithmetic
    pub(super) fn shift(&mut self, op: &str, left: Side, right: Side) -> Type {
        let left_fits = self.sized(op, left, false);
        let amount = match self.resolve(right.1) {
            Type::Undecided(open) => {
                self.decisions.need_integer(open);
                true
            }
            Type::Integer(_) | Type::Error => true,
            ty => {
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::InvalidOperand,
                    format!(
                        "`{op}` shifts by a whole number, and this is {}",
                        self.described(ty)
                    ),
                    self.tree.expr_span(right.0),
                    format!("this is {}", self.described(ty)),
                ));
                false
            }
        };
        if left_fits && amount {
            left.1
        } else {
            Type::Error
        }
    }

    /// Whether a side can be an integer whose size the code names. What
    /// cannot be told yet is checked by [`Checker::check_bit_operands`].
    pub(super) fn sized(&mut self, op: &str, side: Side, second: bool) -> bool {
        match self.resolve(side.1) {
            Type::Error => false,
            Type::Integer(_) | Type::Undecided(_) => {
                self.unchecked_bit_operands.push(BitOperand {
                    op: op.to_owned(),
                    side,
                    second,
                });
                true
            }
            ty => {
                self.not_sized(op, side.0, ty);
                false
            }
        }
    }

    fn not_sized(&mut self, op: &str, id: ExprId, ty: Type) {
        let diagnostic = Diagnostic::new(
            ErrorName::InvalidOperand,
            format!(
                "`{op}` works on sized integers such as `u32`, and this is {}",
                self.described(ty)
            ),
            self.tree.expr_span(id),
            format!("this is {}", self.described(ty)),
        );
        let help = "name the size the bits are in, as in `flags as u32`";
        self.diagnostics.push(diagnostic.with_help(help.to_owned()));
    }

    /// Checks the sides of bit operators from `first` on against the types
    /// they ended up with.
    // low-level #integer-arithmetic
    pub(super) fn check_bit_operands(&mut self, first: usize) {
        let mut first_side_failed = false;
        for operand in self.unchecked_bit_operands.split_off(first) {
            let BitOperand { op, side, second } = operand;
            if second && first_side_failed {
                continue;
            }
            let (id, ty) = side;
            first_side_failed = true;
            let integer = match self.resolve(ty) {
                Type::Integer(integer) => integer,
                Type::Error => continue,
                resolved => {
                    self.not_sized(&op, id, resolved);
                    continue;
                }
            };
            let described = integer.described();
            if self.decisions.is_for_variable(ty) {
                let diagnostic = Diagnostic::new(
                    ErrorName::InvalidOperand,
                    format!(
                        "`{op}` needs an integer whose size is written, and the size of this one \
                         was worked out from how it is used"
                    ),
                    self.tree.expr_span(id),
                    format!("worked out to be {described}"),
                );
                let help = "write the type where it is declared, as in `let bits: u32 = 0`, or \
                            convert it with `as`";
                self.diagnostics.push(diagnostic.with_help(help.to_owned()));
            } else if op.starts_with(BinaryOp::ShiftRightUnsigned.text()) && integer.is_signed() {
                let diagnostic = Diagnostic::new(
                    ErrorName::InvalidOperand,
                    format!("`{op}` is for unsigned integers, and this is {described}"),
                    self.tree.expr_span(id),
                    format!("this is {described}"),
                );
                let help = "`>>` shifts a signed integer and keeps its sign";
                self.diagnostics.push(diagnostic.with_help(help.to_owned()));
            } else {
                first_side_failed = false;
            }
        }
    }
}
