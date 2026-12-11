//! Channels: the type `Channel<T>`, making one with `new`, and what is
//! sent and received through one.
// concurrency #two-ways-for-tasks-to-exchange-data

use std::collections::HashMap;

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::flow::Effect;
use crate::syntax::{self, Argument, ExprId, Name, Pattern, PatternId, StmtId, TypeId};

use super::checker::{Body, Checker};
use super::ty::{Channel, Type};

/// Every channel type of a program, each by the type of what goes
/// through it.
#[derive(Debug, Default)]
pub struct Channels {
    /// What goes through each, and what `receive` gives of it: that
    /// type or `null`.
    sent: Vec<(Type, Type)>,
    by_sent: HashMap<Type, Channel>,
}

impl Channels {
    fn of(&mut self, sent: Type, received: Type) -> Channel {
        if let Some(&channel) = self.by_sent.get(&sent) {
            return channel;
        }
        let channel = Channel::new(self.sent.len());
        self.sent.push((sent, received));
        self.by_sent.insert(sent, channel);
        channel
    }

    pub(super) fn sent(&self, channel: Channel) -> Type {
        self.sent[channel.index()].0
    }

    pub(super) fn received(&self, channel: Channel) -> Type {
        self.sent[channel.index()].1
    }
}

impl Checker<'_> {
    /// Whether the expression `id`, which has been checked, is a channel.
    pub(super) fn is_channel(&self, id: ExprId) -> bool {
        let found = self.exprs.get(&id).map(|&found| self.resolve(found));
        matches!(found, Some(Type::Channel(_)))
    }

    /// The type written `Channel<T>`, where `id` is all of it.
    pub(super) fn channel_type(&mut self, id: TypeId) -> Type {
        let syntax::Type::Name { args, .. } = self.tree.ty(id) else {
            unreachable!("a channel type is written with its name");
        };
        let span = self.tree.type_span(id);
        let [sent] = args[..] else {
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::TypeArguments,
                    "`Channel` takes one type argument".to_owned(),
                    span,
                    "the type of what is sent through it".to_owned(),
                )
                .with_help("write it, as in `Channel<string>`".to_owned()),
            );
            return Type::Error;
        };
        let sent_span = self.tree.type_span(sent);
        let sent = self.written_type(sent);
        self.channel_of(sent, sent_span)
    }

    /// The type of a channel that values of the type `sent`, written at
    /// `at`, go through. `receive` gives `null` once the channel is
    /// closed and empty, so a value that may be `null` itself cannot be
    /// told from that, and a value that only borrows cannot be sent.
    fn channel_of(&mut self, sent: Type, at: crate::source::Span) -> Type {
        match self.resolve(sent) {
            Type::Error => Type::Error,
            Type::Optional(_) | Type::Null => {
                let found = self.described(sent);
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::TypeArguments,
                        format!(
                            "a channel cannot send a value that may be `null`, and this is {found}"
                        ),
                        at,
                        "`receive` gives `null` once the channel is closed and empty".to_owned(),
                    )
                    .with_help(
                        "send an object that holds the value, or a `Result`, which is never `null`"
                            .to_owned(),
                    ),
                );
                Type::Error
            }
            Type::Void | Type::View(..) | Type::Promise(_) | Type::Function(_) => {
                self.unbuilt(at, "a channel of this type")
            }
            sent if self.has_cleanup(sent) => {
                self.unbuilt(at, "a channel of objects with a cleanup")
            }
            sent => {
                let received = self.optional(sent);
                Type::Channel(self.channels.of(sent, received))
            }
        }
    }

    /// The type of `new Channel<T>(args)`, the expression `id`: a
    /// channel that holds as many values as it is passed, and one where
    /// it is passed nothing.
    pub(super) fn channel_made(
        &mut self,
        body: &mut Body,
        id: ExprId,
        type_args: &[TypeId],
        args: &[Argument],
    ) -> Type {
        let span = self.tree.expr_span(id);
        if args.len() > 1 {
            self.wrong_argument_count(span, ("Channel", None), args, 0..=1);
        }
        for argument in args {
            let at = self.tree.expr_span(argument.value);
            self.expect(body, argument.value, Type::Number, |_| {
                (at, "how many values the channel holds".to_owned())
            });
        }
        let [sent] = type_args else {
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::TypeArguments,
                    "a new channel says what is sent through it".to_owned(),
                    span,
                    "the type of its values is not written".to_owned(),
                )
                .with_help("write it after the name, as in `new Channel<string>(8)`".to_owned()),
            );
            return Type::Error;
        };
        let sent_span = self.tree.type_span(*sent);
        let sent = self.written_type(*sent);
        self.channel_of(sent, sent_span)
    }

    /// The type of the call `id` of `object.name(args)` where `object`
    /// is a channel. `None` when it is none, with nothing checked.
    pub(super) fn channel_method_call(
        &mut self,
        body: &mut Body,
        id: ExprId,
        (object, name): (ExprId, Name),
        callee: ExprId,
        args: &[Argument],
    ) -> Option<Type> {
        let found = self.exprs.get(&object).copied()?;
        let Type::Channel(channel) = self.resolve(found) else {
            return None;
        };
        let sent = self.channels.sent(channel);
        let span = self.tree.expr_span(id);
        let text = self.tree.text(name.symbol);
        let takes = |checker: &mut Self, count: usize| {
            if args.len() != count {
                checker.wrong_argument_count(span, (text, None), args, count..=count);
            }
        };
        let result = match text {
            // The value moves into the channel.
            "send" => {
                takes(self, 1);
                for argument in args.iter().take(1) {
                    let fits = self.expect(body, argument.value, sent, |described| {
                        (name.span, format!("the channel sends {described}"))
                    });
                    if fits {
                        self.takes(argument.value, sent, super::object::Taker::Place);
                    }
                }
                let effect = Effect {
                    keeps: true,
                    ..Effect::default()
                };
                self.effects.insert(callee, effect);
                self.promise_of(Type::Void)
            }
            "receive" => {
                takes(self, 0);
                self.effects.insert(callee, Effect::default());
                let given = self.channels.received(channel);
                self.promise_of(given)
            }
            "close" => {
                takes(self, 0);
                self.effects.insert(callee, Effect::default());
                Type::Void
            }
            _ => {
                let described = self.described(found);
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::UnknownMember,
                    format!("{described} has no method `{text}`"),
                    name.span,
                    "a channel has `send`, `receive` and `close`".to_owned(),
                ));
                Type::Error
            }
        };
        for argument in args.iter().skip(1) {
            self.value(body, argument.value);
        }
        Some(result)
    }

    /// Checks the head of `for await (pattern of iterable)`: it goes
    /// through the values a channel gives until the channel is closed
    /// and empty, and each value is the loop's own.
    pub(super) fn for_await_head(&mut self, body: &mut Body, pattern: PatternId, iterable: ExprId) {
        let found = self.expr(body, iterable);
        let sent = match self.resolve(found) {
            Type::Channel(channel) => self.channels.sent(channel),
            Type::Error => Type::Error,
            found => {
                let described = self.described(found);
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::InvalidOperand,
                    format!(
                        "`for await` goes through the values a channel gives, and this is {described}"
                    ),
                    self.tree.expr_span(iterable),
                    format!("{described} is no channel"),
                ));
                Type::Error
            }
        };
        match (self.tree.pattern(pattern), self.names.binding(pattern)) {
            (Pattern::Name(_), Some(variable)) => {
                self.variables.insert(variable, sent);
            }
            _ => {
                let span = self.tree.pattern_span(pattern);
                self.unbuilt(span, "a loop variable that takes a value apart");
            }
        }
    }

    /// Checks `for await (pattern of iterable) inner`, the statement
    /// `stmt`.
    pub(super) fn for_await(
        &mut self,
        body: &mut Body,
        stmt: StmtId,
        (pattern, iterable): (PatternId, ExprId),
        inner: StmtId,
    ) -> bool {
        let span = self.tree.stmt_span(stmt);
        self.await_in_async(body, crate::source::Span::new(span.start, span.start + 3));
        self.for_await_head(body, pattern, iterable);
        let known = self.before_loop(body, &[], inner);
        let mut ways_out = vec![body.known.clone()];
        let (_, around) = self.loop_body(body, inner);
        ways_out.extend(around.known_where_left);
        Self::after_loop(body, known, ways_out);
        true
    }
}
