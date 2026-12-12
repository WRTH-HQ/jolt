//! Patterns: what stands on the left of `=` in a declaration, and in
//! parameters.

use super::core::Parser;
use crate::syntax::{ArrayPatternElement, Name, ObjectPatternField, Pattern, PatternId};
use crate::token::{Punct, TokenKind};

enum ObjectPart {
    Field(ObjectPatternField),
    Rest(Name),
}

enum ArrayPart {
    Element(Option<ArrayPatternElement>),
    Rest(PatternId),
}

impl Parser<'_> {
    pub(super) fn parse_pattern(&mut self) -> PatternId {
        self.nested(Self::parse_pattern_part)
    }

    fn parse_pattern_part(&mut self) -> PatternId {
        let start = self.start();
        let pattern = match self.peek().kind {
            TokenKind::Ident => {
                let token = self.bump();
                Pattern::Name(self.name_from(token))
            }
            TokenKind::Punct(Punct::LBrace) => self.parse_object_pattern(),
            TokenKind::Punct(Punct::LBracket) => self.parse_array_pattern(),
            _ => {
                self.unexpected("a name");
                Pattern::Error
            }
        };
        self.tree.add_pattern(pattern, self.span_from(start))
    }

    fn parse_object_pattern(&mut self) -> Pattern {
        let parts = self.delimited(Punct::LBrace, Punct::RBrace, |parser| {
            if parser.eat(Punct::DotDotDot) {
                return ObjectPart::Rest(parser.name("a name"));
            }
            let key = parser.name("a field name");
            let value = parser.eat(Punct::Colon).then(|| parser.parse_pattern());
            let default = parser.eat(Punct::Eq).then(|| parser.parse_assignment());
            ObjectPart::Field(ObjectPatternField {
                key,
                value,
                default,
            })
        });
        let mut fields = Vec::new();
        let mut rest = None;
        for part in parts {
            match part {
                ObjectPart::Field(field) => fields.push(field),
                ObjectPart::Rest(name) => rest = Some(name),
            }
        }
        Pattern::Object { fields, rest }
    }

    fn parse_array_pattern(&mut self) -> Pattern {
        let parts = self.delimited(Punct::LBracket, Punct::RBracket, |parser| {
            if parser.at(Punct::Comma) {
                return ArrayPart::Element(None);
            }
            if parser.eat(Punct::DotDotDot) {
                return ArrayPart::Rest(parser.parse_pattern());
            }
            let pattern = parser.parse_pattern();
            let default = parser.eat(Punct::Eq).then(|| parser.parse_assignment());
            ArrayPart::Element(Some(ArrayPatternElement { pattern, default }))
        });
        let mut elements = Vec::new();
        let mut rest = None;
        for part in parts {
            match part {
                ArrayPart::Element(element) => elements.push(element),
                ArrayPart::Rest(pattern) => rest = Some(pattern),
            }
        }
        Pattern::Array { elements, rest }
    }
}
