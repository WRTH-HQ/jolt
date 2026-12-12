//! Cleanup: the method a class writes as `[Symbol.dispose]`, which types
//! hold an object that has one, and what such an object cannot do.
// objects #classes

use jolt_syntax::diagnostic::{Diagnostic, ErrorName};
use jolt_syntax::source::Span;
use std::collections::HashSet;

use jolt_syntax::syntax::{BinaryOp, Expr, ExprId, FunctionId, FunctionKind, Modifiers, PostfixOp};

use super::checker::Checker;
use super::class::Classes;
use super::object::Objects;
use super::optional::Optionals;
use super::ty::Type;
use super::union::Unions;

pub(super) fn has_cleanup(
    classes: &Classes,
    objects: &Objects,
    optionals: &Optionals,
    unions: &Unions,
    ty: Type,
) -> bool {
    let mut seen = HashSet::new();
    has_cleanup_seen(classes, objects, optionals, unions, ty, &mut seen)
}

fn has_cleanup_seen(
    classes: &Classes,
    objects: &Objects,
    optionals: &Optionals,
    unions: &Unions,
    ty: Type,
    seen: &mut HashSet<super::ty::Object>,
) -> bool {
    match ty {
        Type::Object(object) => {
            if !seen.insert(object) {
                return false;
            }
            classes.cleanup(object).is_some()
                || objects.fields(object).iter().any(|field| {
                    has_cleanup_seen(classes, objects, optionals, unions, field.ty, seen)
                })
        }
        Type::Optional(optional) => has_cleanup_seen(
            classes,
            objects,
            optionals,
            unions,
            optionals.inner(optional),
            seen,
        ),
        Type::Union(union) => unions
            .members(union)
            .iter()
            .any(|&member| has_cleanup_seen(classes, objects, optionals, unions, member, seen)),
        _ => false,
    }
}

impl Checker<'_> {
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

    pub(super) fn cleanup_not_kept_in(&mut self, span: Span, ty: Type, what: &str) -> bool {
        if !self.has_cleanup(ty) {
            return false;
        }
        self.unbuilt(span, what);
        true
    }

    pub(super) fn clone_with_cleanup(&mut self, name: Span, ty: Type) -> bool {
        let check_ty = match self.resolve(ty) {
            Type::Array(array) | Type::View(array, _) => self.arrays.element(array),
            Type::FixedArray(fixed) => self.fixed_arrays.element(fixed),
            other => other,
        };
        if !self.has_cleanup(check_ty) {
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
