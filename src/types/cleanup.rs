//! Cleanup: the method a class writes as `[Symbol.dispose]`, which types
//! hold an object that has one, and what such an object cannot do.
// objects #classes

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::source::Span;
use std::collections::HashSet;

use crate::syntax::{BinaryOp, Expr, ExprId, FunctionId, FunctionKind, Modifiers, PostfixOp};

use super::checker::Checker;
use super::class::Classes;
use super::object::Objects;
use super::optional::Optionals;
use super::ty::Type;
use super::union::Unions;

/// Whether a value of the type is, or holds, an object of a class with
/// a cleanup.
pub(super) fn has_cleanup(
    classes: &Classes,
    objects: &Objects,
    optionals: &Optionals,
    unions: &Unions,
    ty: Type,
) -> bool {
    let inside = |ty| has_cleanup(classes, objects, optionals, unions, ty);
    match ty {
        Type::Object(object) => {
            classes.cleanup(object).is_some()
                || objects.fields(object).iter().any(|field| inside(field.ty))
        }
        Type::Optional(optional) => inside(optionals.inner(optional)),
        Type::Union(union) => unions.members(union).iter().any(|&member| inside(member)),
        _ => false,
    }
}

impl Checker<'_> {
    /// Whether a value of the type is, or holds, an object of a class
    /// with a cleanup.
    pub(super) fn has_cleanup(&self, ty: Type) -> bool {
        let ty = self.resolve(ty);
        has_cleanup(
            &self.classes,
            &self.objects,
            &self.optionals,
            &self.unions,
            ty,
        )
    }

    /// Checks how `function`, the cleanup of a class, is written: it
    /// takes nothing, returns nothing, and belongs to one object.
    /// `place` is where its name is written.
    pub(super) fn cleanup_written(
        &mut self,
        function: FunctionId,
        modifiers: &Modifiers,
        place: Span,
    ) {
        let written = self.tree.function(function);
        let wrong = if modifiers.is_static {
            Some((place, "is written `static`"))
        } else if written.kind != FunctionKind::Method {
            Some((place, "is written as a getter or a setter"))
        } else if written.is_async {
            Some((place, "is written `async`"))
        } else if let Some(param) = written.params.first() {
            Some((self.tree.pattern_span(param.pattern), "takes a value"))
        } else {
            let result = written.result.as_ref();
            let result = result.map(|result| (result.ty, self.written_type(result.ty)));
            match result {
                Some((ty, found)) if !matches!(found, Type::Void | Type::Error) => {
                    Some((self.tree.type_span(ty), "returns a value"))
                }
                _ => None,
            }
        };
        if let Some((span, how)) = wrong {
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::InvalidCleanup,
                    format!(
                        "`[Symbol.dispose]` cleans up one object, takes nothing and returns \
                         nothing, and this one {how}"
                    ),
                    span,
                    "not what a cleanup has".to_owned(),
                )
                .with_help("write it as `[Symbol.dispose](): void { ... }`".to_owned()),
            );
        }
        self.result_wanted(function, Type::Void, place);
    }

    /// Reports a field, a parameter or a variable of the type `ty` that
    /// is written at `span` in a way that is not built for a type with a
    /// cleanup. Returns whether it reported one.
    pub(super) fn cleanup_not_kept_in(&mut self, span: Span, ty: Type, what: &str) -> bool {
        if !self.has_cleanup(ty) {
            return false;
        }
        self.unbuilt(span, what);
        true
    }

    /// Reports `object.clone()` where the object has a cleanup: it stands
    /// for one thing, and is not copied.
    pub(super) fn clone_with_cleanup(&mut self, name: Span, ty: Type) -> bool {
        if !self.has_cleanup(ty) {
            return false;
        }
        let described = self.described(ty);
        self.diagnostics.push(Diagnostic::new(
            ErrorName::UnknownMember,
            format!("{described} has a cleanup, so it has no `clone`"),
            name,
            "an object with a cleanup stands for one thing, and is not copied".to_owned(),
        ));
        true
    }

    /// Reports `object[Symbol.dispose]()`, a call that names `callee`:
    /// only the compiler calls a cleanup.
    pub(super) fn cleanup_called(&mut self, callee: ExprId) -> bool {
        let Expr::Index { index, .. } = self.tree.expr(callee) else {
            return false;
        };
        if !self.names.names_cleanup(self.tree, *index) {
            return false;
        }
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::CleanupCalled,
                "`[Symbol.dispose]` is called by the compiler, when the object is done with"
                    .to_owned(),
                self.tree.expr_span(callee),
                "called here".to_owned(),
            )
            .with_help(
                "remove the call; to clean up earlier, declare the object in a block that ends \
                 earlier"
                    .to_owned(),
            ),
        );
        true
    }

    /// Whether `id` is `a ? b : c` where each side names a place that
    /// holds a value of the type `id` gives: the object it picks is used
    /// where it is kept.
    fn picks_in_place(&self, id: ExprId) -> bool {
        let Expr::Conditional {
            then, otherwise, ..
        } = self.tree.expr(id)
        else {
            return false;
        };
        let picked = self.resolve(self.exprs[&id]);
        [*then, *otherwise].into_iter().all(|side| {
            let found = self.exprs.get(&side).map(|&found| self.resolve(found));
            found == Some(picked) && self.lent_path(side).is_some()
        })
    }

    /// The expression that `id` reads its object from, through each `.`
    /// and `!` it is written with.
    fn root_of(&self, id: ExprId) -> ExprId {
        match self.tree.expr(id) {
            Expr::Member { object, .. } => self.root_of(*object),
            Expr::Postfix {
                op: PostfixOp::NonNull,
                operand,
            } => self.root_of(*operand),
            _ => id,
        }
    }

    /// Reports each use of an object with a cleanup that the generated
    /// code cannot run its cleanup exactly once for. Runs once every
    /// expression has its type.
    pub(super) fn cleanup_limits(&mut self) {
        // An object with a cleanup that is a part of an object with no
        // name is read where it is, as the object of a `.`: taken out, it
        // would be cleaned up with the object it came from as well.
        let read_in_place: HashSet<ExprId> = self
            .exprs
            .keys()
            .filter_map(|&id| match self.tree.expr(id) {
                Expr::Member { object, .. } => Some(*object),
                _ => None,
            })
            .collect();
        let mut exprs: Vec<ExprId> = self.exprs.keys().copied().collect();
        exprs.sort_by_key(|&id| {
            let span = self.tree.expr_span(id);
            (span.start, span.end)
        });
        for id in exprs {
            let span = self.tree.expr_span(id);
            match self.tree.expr(id) {
                Expr::Conditional { .. }
                | Expr::Binary {
                    op: BinaryOp::NullishOr,
                    ..
                } if self.has_cleanup(self.exprs[&id])
                    && !self.is_new_object(id)
                    && !self.picks_in_place(id) =>
                {
                    let what = "a choice between an object with a cleanup that has a name and \
                                another value";
                    self.unbuilt(span, what);
                }
                Expr::Member { object, .. }
                    if self.has_cleanup(self.exprs[&id])
                        && !read_in_place.contains(&id)
                        && self.lent_path(id).is_none()
                        && self.is_new_object(self.root_of(*object)) =>
                {
                    let what = "taking an object with a cleanup out of an object that has no name";
                    self.unbuilt(span, what);
                }
                Expr::Binary {
                    op: BinaryOp::Equal | BinaryOp::NotEqual,
                    left,
                    right,
                } => {
                    for side in [*left, *right] {
                        let found = self.exprs.get(&side).copied();
                        let unnamed = found.is_some_and(|found| self.has_cleanup(found))
                            && self.is_new_object(side);
                        if unnamed {
                            let span = self.tree.expr_span(side);
                            self.unbuilt(
                                span,
                                "comparing an object with a cleanup that has no name",
                            );
                        }
                    }
                }
                _ => {}
            }
        }
        for (function, params) in self.parameter_types() {
            let written = &self.tree.function(function).params;
            for (param, &ty) in written.iter().zip(&params) {
                let span = self.tree.pattern_span(param.pattern);
                if param.default.is_some() {
                    self.cleanup_not_kept_in(span, ty, "a default for an object with a cleanup");
                }
            }
        }
    }
}
