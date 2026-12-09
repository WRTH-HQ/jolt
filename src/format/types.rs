//! Types.

use super::doc::{self, Doc};
use super::formatter::Formatter;
use crate::source::Span;
use crate::syntax::{
    ArrayLength, Mode, Placed, PropertyName, ResultType, Type, TypeId, TypeMember, TypeParam,
};

const UNION: u8 = 0;
const FUNCTION: u8 = 1;
const POSTFIX: u8 = 2;
const PRIMARY: u8 = 3;

impl<'s> Formatter<'s> {
    pub(super) fn ty(&mut self, id: TypeId) -> Doc {
        self.type_at(id, UNION, false)
    }

    /// The type after `as`, where a `?` is not read as part of the type
    /// unless a bracket encloses it.
    pub(super) fn type_after_as(&mut self, id: TypeId) -> Doc {
        self.type_at(id, UNION, true)
    }

    pub(super) fn result_type(&mut self, result: &ResultType) -> Doc {
        self.result(result, false)
    }

    fn result(&mut self, result: &ResultType, after_as: bool) -> Doc {
        let ty = self.type_at(result.ty, UNION, after_as);
        if result.is_ref {
            doc::concat(vec![doc::text("ref "), ty])
        } else {
            ty
        }
    }

    /// Lays out a type that stands where only types of `level` and above
    /// are read without brackets.
    fn type_at(&mut self, id: TypeId, level: u8, after_as: bool) -> Doc {
        let tree = self.tree;
        let ty = tree.ty(id);
        let own_level = match ty {
            Type::Union(_) => UNION,
            Type::Function { .. } => FUNCTION,
            Type::Optional(_) | Type::Array(_) | Type::FixedArray { .. } => POSTFIX,
            _ => PRIMARY,
        };
        if own_level < level || (after_as && matches!(ty, Type::Optional(_))) {
            let inner = self.type_at(id, UNION, false);
            return doc::concat(vec![doc::text("("), inner, doc::text(")")]);
        }
        match ty {
            Type::Error => doc::text(""),
            Type::Name { path, args } => {
                let path: Vec<&str> = path.iter().map(|name| tree.text(name.symbol)).collect();
                let name = doc::text(&path.join("."));
                if args.is_empty() {
                    name
                } else {
                    doc::concat(vec![name, self.type_args(args)])
                }
            }
            Type::Null => doc::text("null"),
            Type::Bool(value) => doc::text(if *value { "true" } else { "false" }),
            Type::Number(symbol) | Type::String(symbol) => self.symbol(*symbol),
            Type::Object(members) => {
                let span = tree.type_span(id);
                let inside = Span::new(span.start + 1, span.end - 1);
                let expanded = members.first().is_some_and(|first| {
                    self.line_of(span.start) != self.line_of(first.place.0.start)
                });
                let mut parts = self.list(
                    members,
                    inside,
                    ";",
                    true,
                    |_, member| member.place.0,
                    |formatter, member| formatter.type_member(member),
                );
                if expanded {
                    parts.push(Doc::BreakParent);
                }
                doc::bracketed("{", parts, "}", true)
            }
            Type::Tuple(members) => {
                let members = members.iter().map(|&member| self.ty(member)).collect();
                doc::bracketed("[", doc::separated(members, ",", true), "]", false)
            }
            Type::Array(element) => {
                let element = self.type_at(*element, POSTFIX, after_as);
                doc::concat(vec![element, doc::text("[]")])
            }
            Type::FixedArray { element, length } => {
                let element = self.type_at(*element, POSTFIX, after_as);
                let length = match length {
                    ArrayLength::Number(symbol) => self.symbol(*symbol),
                    ArrayLength::Name(name) => self.name(*name),
                };
                doc::concat(vec![element, doc::text("["), length, doc::text("]")])
            }
            Type::Optional(inner) => {
                let inner = self.type_at(*inner, POSTFIX, false);
                doc::concat(vec![inner, doc::text("?")])
            }
            Type::Union(members) => {
                let mut members = self.union_members(members, after_as).into_iter();
                let mut rest = Vec::new();
                let first = members.next();
                for member in members {
                    rest.extend([Doc::Line, doc::text("| "), member]);
                }
                let mut parts: Vec<Doc> = first.into_iter().collect();
                parts.push(doc::indent(doc::concat(rest)));
                doc::group(doc::concat(parts))
            }
            Type::Function {
                mode,
                params,
                result,
            } => {
                let mode = match mode {
                    Some(Mode::Mut) => "mut ",
                    Some(Mode::Own) => "own ",
                    None => "",
                };
                let params = self.params(params, tree.type_span(id).start);
                let result = self.result(result, after_as);
                doc::concat(vec![doc::text(mode), params, doc::text(" => "), result])
            }
        }
    }

    fn union_members(&mut self, members: &[TypeId], after_as: bool) -> Vec<Doc> {
        members
            .iter()
            .map(|&member| self.type_at(member, POSTFIX, after_as))
            .collect()
    }

    /// The type that a `type` declaration names, from the `=` on. A union
    /// that does not fit on the line gets one member per line.
    pub(super) fn aliased_type(&mut self, id: TypeId) -> Doc {
        let Type::Union(members) = self.tree.ty(id) else {
            let ty = self.ty(id);
            return doc::concat(vec![doc::text(" = "), ty]);
        };
        let mut parts = vec![Doc::Line, Doc::IfBroken("| ")];
        for (index, member) in self.union_members(members, false).into_iter().enumerate() {
            if index > 0 {
                parts.extend([Doc::Line, doc::text("| ")]);
            }
            parts.push(member);
        }
        doc::concat(vec![
            doc::text(" ="),
            doc::group(doc::indent(doc::concat(parts))),
        ])
    }

    /// `<A, B>` after the name of a generic type or function.
    pub(super) fn type_args(&mut self, args: &[TypeId]) -> Doc {
        let args = args.iter().map(|&arg| self.ty(arg)).collect();
        doc::bracketed("<", doc::separated(args, ",", true), ">", false)
    }

    /// `<T, U extends Shape = Circle>`, or nothing when there are none.
    pub(super) fn type_params(&mut self, params: &[TypeParam]) -> Doc {
        if params.is_empty() {
            return doc::text("");
        }
        let mut items = Vec::new();
        for param in params {
            let mut parts = vec![self.name(param.name)];
            if let Some(constraint) = param.constraint {
                parts.extend([doc::text(" extends "), self.ty(constraint)]);
            }
            if let Some(default) = param.default {
                parts.extend([doc::text(" = "), self.ty(default)]);
            }
            items.push(doc::concat(parts));
        }
        doc::bracketed("<", doc::separated(items, ",", true), ">", false)
    }

    /// Where the last of `params` ends.
    pub(super) fn type_params_end(&self, params: &[TypeParam]) -> Option<u32> {
        let last = params.last()?;
        let end = [last.constraint, last.default]
            .into_iter()
            .flatten()
            .map(|ty| self.tree.type_span(ty).end)
            .fold(last.name.span.end, u32::max);
        Some(end)
    }

    /// A field or method of an object type or an interface.
    pub(super) fn type_member(&mut self, member: &'s Placed<TypeMember>) -> Doc {
        match &member.node {
            TypeMember::Field { readonly, name, ty } => {
                let readonly = if *readonly { "readonly " } else { "" };
                let name = self.property_name(name);
                let ty = self.ty(*ty);
                doc::concat(vec![doc::text(readonly), name, doc::text(": "), ty])
            }
            TypeMember::Method { name, function } => {
                let lower = self.property_name_end(name).unwrap_or(member.place.0.start);
                let name = self.property_name(name);
                let rest = self.function_rest(self.tree.function(*function), lower);
                doc::concat(vec![name, rest])
            }
        }
    }

    pub(super) fn property_name(&mut self, name: &PropertyName) -> Doc {
        match name {
            PropertyName::Name(name) => self.name(*name),
            PropertyName::String(symbol) | PropertyName::Number(symbol) => self.symbol(*symbol),
            PropertyName::Computed(expr) => {
                let expr = self.expr(*expr);
                doc::concat(vec![doc::text("["), expr, doc::text("]")])
            }
        }
    }

    /// Where a property name ends, when the tree records it.
    pub(super) fn property_name_end(&self, name: &PropertyName) -> Option<u32> {
        match name {
            PropertyName::Name(name) => Some(name.span.end),
            PropertyName::Computed(expr) => Some(self.tree.expr_span(*expr).end),
            PropertyName::String(_) | PropertyName::Number(_) => None,
        }
    }
}
