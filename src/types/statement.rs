//! The checks on statements.

use std::mem;

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::literal;
use crate::source::Span;
use crate::syntax::{
    Case, Declarator, Expr, ExprId, Item, ItemKind, Pattern, Place, Stmt, StmtId, UnaryOp,
    VariableKind,
};

use super::checker::{Body, Breakable, Checker};
use super::enums::EnumValue;
use super::expression::Asked;
use super::narrowing::{Fact, Known, Shown};
use super::object::Taker;
use super::string_set::quoted;
use super::ty::Type;
use crate::path::Path;

/// What a `case` written as a literal holds.
#[derive(PartialEq)]
enum CaseValue {
    Whole(i128),
    /// The bits of a number that is not whole.
    Fraction(u64),
    String(String),
    Boolean(bool),
    Null,
}

impl CaseValue {
    /// `1.0` and `1` are one value, and so are `0` and `-0`.
    fn of_number(value: f64) -> Self {
        let whole = value as i128;
        if whole as f64 == value {
            Self::Whole(whole)
        } else {
            Self::Fraction(value.to_bits())
        }
    }
}

impl Checker<'_> {
    /// Checks a statement. Returns whether the statement after it can run.
    pub(super) fn stmt(&mut self, body: &mut Body, id: StmtId) -> bool {
        let span = self.tree.stmt_span(id);
        match self.tree.stmt(id) {
            Stmt::Error | Stmt::Empty => true,
            Stmt::Expr(expr) => {
                self.unused(body, *expr);
                // errors #errors-and-bugs-are-different-things
                !self.names.stops_program(self.tree, *expr)
            }
            Stmt::Block(stmts) => {
                let mut reaches_end = true;
                for &stmt in stmts {
                    reaches_end &= self.stmt(body, stmt);
                }
                reaches_end
            }
            Stmt::Item(item) => {
                self.local_item(body, id, item);
                true
            }
            Stmt::If {
                condition,
                then,
                otherwise,
            } => {
                self.condition(body, *condition, Asked::Test);
                let shown = self.shown(*condition);
                let before = body.known.clone();
                body.known.extend(shown.when_true);
                let then_ends = self.stmt(body, *then);
                let after_then = mem::replace(&mut body.known, before);
                body.known.extend(shown.when_false);
                let otherwise_ends = otherwise.is_none_or(|otherwise| self.stmt(body, otherwise));
                // What follows runs after whichever branch reaches its end.
                match (then_ends, otherwise_ends) {
                    (true, true) => body.known.retain(|fact| after_then.contains(fact)),
                    (true, false) => body.known = after_then,
                    (false, _) => {}
                }
                then_ends || otherwise_ends
            }
            Stmt::While {
                condition,
                body: inner,
            } => {
                let known = self.before_loop(body, &[Some(*condition)], *inner);
                self.condition(body, *condition, Asked::Test);
                let shown = self.shown(*condition);
                let mut ways_out = Vec::new();
                if !self.is_true(*condition) {
                    ways_out.push(Self::with_facts(&body.known, shown.when_false));
                }
                body.known.extend(shown.when_true);
                let (_, around) = self.loop_body(body, *inner);
                let left = around.left;
                ways_out.extend(around.known_where_left);
                Self::after_loop(body, known, ways_out);
                left || !self.is_true(*condition)
            }
            Stmt::DoWhile {
                body: inner,
                condition,
            } => {
                let known = self.before_loop(body, &[Some(*condition)], *inner);
                let (ends, around) = self.loop_body(body, *inner);
                let left = around.left;
                // The condition comes after the end of the body and after
                // each `continue`.
                let mut ways_to_condition = around.known_where_continued;
                if ends {
                    ways_to_condition.push(body.known.clone());
                }
                let reached = !ways_to_condition.is_empty();
                body.known = Self::known_on_every_way(ways_to_condition).unwrap_or(known.clone());
                self.condition(body, *condition, Asked::Test);
                let mut ways_out = around.known_where_left;
                if reached && !self.is_true(*condition) {
                    let when_false = self.shown(*condition).when_false;
                    ways_out.push(Self::with_facts(&body.known, when_false));
                }
                Self::after_loop(body, known, ways_out);
                left || !self.is_true(*condition)
            }
            Stmt::For {
                init,
                condition,
                step,
                body: inner,
            } => {
                if let Some(init) = init {
                    self.stmt(body, *init);
                }
                let known = self.before_loop(body, &[*condition, *step], *inner);
                let mut shown = Shown::default();
                if let Some(condition) = condition {
                    self.condition(body, *condition, Asked::Test);
                    shown = self.shown(*condition);
                }
                let ends_by_condition = condition.is_some_and(|condition| !self.is_true(condition));
                let mut ways_out = Vec::new();
                if ends_by_condition {
                    ways_out.push(Self::with_facts(&body.known, shown.when_false));
                }
                body.known.extend(shown.when_true);
                let (_, around) = self.loop_body(body, *inner);
                let left = around.left;
                ways_out.extend(around.known_where_left);
                // A `continue` comes to the step from anywhere in the body.
                body.known.clone_from(&known);
                if let Some(step) = step {
                    self.unused(body, *step);
                }
                Self::after_loop(body, known, ways_out);
                left || ends_by_condition
            }
            Stmt::Return(value) => {
                self.returned(body, span, *value);
                false
            }
            Stmt::Break => {
                let known = body.known.clone();
                match body.breakables.last_mut() {
                    Some(innermost) => {
                        innermost.left = true;
                        innermost.known_where_left.push(known);
                    }
                    None => self.outside(
                        ErrorName::BreakOutsideLoop,
                        span,
                        "`break` is used outside a loop or a `switch`",
                        "there is no loop or `switch` around this",
                    ),
                }
                false
            }
            Stmt::Continue => {
                let known = body.known.clone();
                let mut around = body.breakables.iter_mut().rev();
                match around.find(|around| around.is_loop) {
                    Some(innermost) => innermost.known_where_continued.push(known),
                    None => self.outside(
                        ErrorName::ContinueOutsideLoop,
                        span,
                        "`continue` is used outside a loop",
                        "there is no loop around this",
                    ),
                }
                false
            }
            Stmt::Unsafe(_) => self.unbuilt_statement(span, "unsafe", "`unsafe` blocks"),
            // types #arrays-map-and-set
            Stmt::ForOf {
                is_await: false,
                pattern,
                iterable,
                body: inner,
                ..
            } => self.for_of(body, *pattern, *iterable, *inner),
            // concurrency #two-ways-for-tasks-to-exchange-data
            Stmt::ForOf {
                is_await: true,
                pattern,
                iterable,
                body: inner,
                ..
            } => self.for_await(body, id, (*pattern, *iterable), *inner),
            Stmt::Switch { subject, cases } => self.switch(body, *subject, cases),
            Stmt::Import(_) => self.unbuilt_statement(span, "import", "imports"),
            Stmt::ExportList { .. } => self.unbuilt_statement(span, "export", "export lists"),
        }
    }

    /// Reports a statement the checker does not handle, at its first word.
    fn unbuilt_statement(&mut self, span: Span, word: &str, what: &str) -> bool {
        let word_span = Span::new(span.start, span.start + word.len() as u32);
        self.unbuilt(word_span, what);
        true
    }

    /// Checks the body of a loop. Returns whether its end is reached, and
    /// what was noted of the ways that leave it and that start its next
    /// turn.
    pub(super) fn loop_body(&mut self, body: &mut Body, inner: StmtId) -> (bool, Breakable) {
        body.breakables.push(Breakable {
            is_loop: true,
            left: false,
            known_where_left: Vec::new(),
            known_where_continued: Vec::new(),
        });
        let ends = self.stmt(body, inner);
        (ends, body.breakables.pop().expect("pushed above"))
    }

    /// Sets what is known after a loop: `known`, which the loop cannot
    /// change, and what is known on every one of the `ways_out` of it,
    /// each a `break` or the condition being false.
    // types #optional
    pub(super) fn after_loop(body: &mut Body, known: Known, ways_out: Vec<Known>) {
        body.known = known;
        body.known
            .extend(Self::known_on_every_way(ways_out).unwrap_or_default());
    }

    /// What is known whichever of `ways` the code came by. `None` when
    /// there is no way.
    fn known_on_every_way(mut ways: Vec<Known>) -> Option<Known> {
        let mut known = ways.pop()?;
        for way in &ways {
            known.retain(|fact| way.contains(fact));
        }
        Some(known)
    }

    fn with_facts(known: &Known, facts: Vec<Fact>) -> Known {
        let mut known = known.clone();
        known.extend(facts);
        known
    }

    fn is_true(&self, condition: ExprId) -> bool {
        matches!(self.tree.expr(condition), Expr::Bool(true))
    }

    // basics #loops
    fn outside(&mut self, name: ErrorName, span: Span, message: &str, label: &str) {
        self.diagnostics.push(Diagnostic::new(
            name,
            message.to_owned(),
            span,
            label.to_owned(),
        ));
    }

    /// Checks a `switch`. Returns whether the statement after it can run.
    // basics #switch
    fn switch(&mut self, body: &mut Body, subject: ExprId, cases: &[Case]) -> bool {
        let tree = self.tree;
        let subject_span = tree.expr_span(subject);
        let subject_ty = self.value(body, subject);
        let tests: Vec<ExprId> = cases.iter().filter_map(|case| case.test).collect();
        self.compared_as_it_is(subject, &tests);
        // A case starts from the top, after any of the values, or after
        // the case in front of it.
        let from_top = self.before_cases(body, &tests);
        body.breakables.push(Breakable {
            is_loop: false,
            left: false,
            known_where_left: Vec::new(),
            known_where_continued: Vec::new(),
        });
        let mut values: Vec<(CaseValue, Span)> = Vec::new();
        let mut default = None;
        // What holds in a `default`: none of the cases matched.
        // types #optional, types #union-types
        let shown_by_cases = tests
            .iter()
            .map(|&test| self.shown_by_case(subject, test, &tests));
        let no_case: Vec<Fact> = shown_by_cases.flat_map(|shown| shown.when_false).collect();
        // Whether the case in front can run on into the one being checked.
        let mut runs_off_end = false;
        for case in cases {
            let mut shown = Vec::new();
            let after_case_in_front = mem::replace(&mut body.known, from_top.clone());
            match case.test {
                Some(test) => {
                    let fits = self.expect(body, test, subject_ty, |described| {
                        (subject_span, format!("the `switch` is on {described}"))
                    });
                    if fits {
                        self.check_case_is_new(test, &mut values);
                    }
                    // types #optional, types #union-types
                    if !runs_off_end {
                        shown = self.shown_by_case(subject, test, &tests).when_true;
                    }
                }
                None => {
                    let Place(span) = case.place;
                    if let Some(first) = default.replace(span) {
                        self.second_default(span, first);
                    }
                    if !runs_off_end {
                        shown.clone_from(&no_case);
                    }
                }
            }
            if runs_off_end {
                body.known.retain(|fact| after_case_in_front.contains(fact));
            }
            body.known.extend(shown);
            runs_off_end = true;
            for &stmt in &case.body {
                runs_off_end &= self.stmt(body, stmt);
            }
        }
        let at_end = mem::replace(&mut body.known, from_top);
        let switch = body.breakables.pop().expect("pushed above");
        let covered =
            default.is_some() || self.covers_every_value(body, subject, subject_ty, &values);
        if covered && default.is_none() {
            self.covered.insert(subject);
        }
        // What follows comes after a `break`, after the last case, or
        // after no case at all, and what all of those have shown still
        // holds.
        let mut ways_out = switch.known_where_left;
        if runs_off_end && !cases.is_empty() {
            ways_out.push(at_end);
        }
        if !covered {
            ways_out.push(Self::with_facts(&body.known, no_case));
        }
        if let Some(known) = Self::known_on_every_way(ways_out) {
            body.known = known;
        }
        switch.left || runs_off_end || cases.is_empty() || !covered
    }

    /// Whether the cases of a `switch` with no `default` hold every value
    /// of the type switched on. A set of strings must have them all, and
    /// so must the number that tells the objects of a union apart. The
    /// ones left out are reported.
    // types #union-types
    fn covers_every_value(
        &mut self,
        body: &Body,
        subject: ExprId,
        ty: Type,
        values: &[(CaseValue, Span)],
    ) -> bool {
        let has = |value: CaseValue| values.iter().any(|(held, _)| *held == value);
        let ty = self.resolve(ty);
        let inner = self.without_null(ty);
        let has_null = inner == ty || has(CaseValue::Null);
        let mut label = format!("this is {}", self.described(ty));
        let mut missing: Vec<String> = match (inner, self.numbers_told_by(body, subject)) {
            (Type::StringSet(set), _) => self
                .strings_of(set)
                .filter(|text| !has(CaseValue::String((*text).to_owned())))
                .map(|text| format!("`{}`", quoted(text)))
                .collect(),
            (Type::Boolean, _) => {
                return has_null && has(CaseValue::Boolean(true)) && has(CaseValue::Boolean(false));
            }
            // types #enums
            (Type::Enum(of), _) => {
                let members = self.enums.members(of).iter();
                let left = members.filter(|&&(_, value)| {
                    !has(match value {
                        EnumValue::Number(number) => CaseValue::of_number(number),
                        EnumValue::Whole(whole) => CaseValue::Whole(whole),
                        EnumValue::String(string) => {
                            CaseValue::String(self.string_sets.texts()[string as usize].clone())
                        }
                    })
                });
                let of_text = self.tree.text(self.enums.name(of));
                left.map(|&(member, _)| format!("`{of_text}.{}`", self.tree.text(member)))
                    .collect()
            }
            (_, Some((union, numbers))) => {
                label = format!("this tells the objects of {} apart", self.described(union));
                numbers
                    .into_iter()
                    .filter(|&number| !has(CaseValue::Whole(i128::from(number))))
                    .map(|number| format!("`{number}`"))
                    .collect()
            }
            _ => return false,
        };
        if !has_null {
            missing.push("`null`".to_owned());
        }
        let listed = match &missing[..] {
            [] => return true,
            [only] => only.clone(),
            [first @ .., last] => format!("{} and {last}", first.join(", ")),
        };
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::MissingCase,
                format!("this `switch` has no case for {listed}"),
                self.tree.expr_span(subject),
                label,
            )
            .with_help("add a `case` for each, or a `default` for the rest".to_owned()),
        );
        true
    }

    /// Reports a `case` whose literal an earlier case of the `switch`
    /// holds, and remembers the literal of any other.
    // basics #switch
    fn check_case_is_new(&mut self, test: ExprId, values: &mut Vec<(CaseValue, Span)>) {
        let Some(value) = self.case_value(test) else {
            return;
        };
        let span = self.tree.expr_span(test);
        let Some(&(_, first)) = values.iter().find(|(earlier, _)| *earlier == value) else {
            values.push((value, span));
            return;
        };
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::DuplicateCase,
                "this `case` holds the value of an earlier one".to_owned(),
                span,
                "this case can never run".to_owned(),
            )
            .with_secondary(first, "the first case with this value".to_owned()),
        );
    }

    /// The value of a `case` that is written as a literal.
    fn case_value(&self, test: ExprId) -> Option<CaseValue> {
        let tree = self.tree;
        if let Some(&whole) = self.literals.get(&test) {
            return Some(CaseValue::Whole(whole));
        }
        // types #enums
        match self.enum_members.get(&test) {
            Some(&EnumValue::Number(number)) => return Some(CaseValue::of_number(number)),
            Some(&EnumValue::Whole(whole)) => return Some(CaseValue::Whole(whole)),
            Some(&EnumValue::String(string)) => {
                let text = self.string_sets.texts()[string as usize].clone();
                return Some(CaseValue::String(text));
            }
            None => {}
        }
        let (negative, written) = match tree.expr(test) {
            Expr::Unary {
                op: UnaryOp::Negate,
                operand,
            } => (true, *operand),
            _ => (false, test),
        };
        match tree.expr(written) {
            Expr::Number(symbol) => {
                let value = literal::number(tree.text(*symbol));
                let value = if negative { -value } else { value };
                Some(CaseValue::of_number(value))
            }
            Expr::String(symbol) if !negative => {
                let text = literal::string(tree.text(*symbol)).ok()?;
                Some(CaseValue::String(text))
            }
            Expr::Bool(value) if !negative => Some(CaseValue::Boolean(*value)),
            Expr::Null if !negative => Some(CaseValue::Null),
            _ => None,
        }
    }

    // basics #switch
    fn second_default(&mut self, span: Span, first: Span) {
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::DuplicateCase,
                "this `switch` has a second `default`".to_owned(),
                span,
                "a `switch` has one `default`".to_owned(),
            )
            .with_secondary(first, "the first `default`".to_owned()),
        );
    }

    fn local_item(&mut self, body: &mut Body, stmt: StmtId, item: &Item) {
        if let Some(attribute) = item.attributes.first() {
            self.unbuilt(attribute.name.span, "attributes");
            return;
        }
        match &item.kind {
            ItemKind::Variable { kind, declarators } => {
                for declarator in declarators {
                    self.declarator(body, *kind, declarator);
                }
            }
            // ownership #6
            ItemKind::Function { function, .. } => self.closure_checked(body, *function),
            ItemKind::TypeAlias { name, .. } | ItemKind::Interface { name, .. } => {
                self.declared_type(stmt, name.span);
            }
            _ => self.unbuilt_item(item),
        }
    }

    // basics #variables
    pub(super) fn declarator(
        &mut self,
        body: &mut Body,
        kind: VariableKind,
        declarator: &Declarator,
    ) {
        if self.closure_declared(body, declarator) {
            return;
        }
        let tree = self.tree;
        let span = tree.pattern_span(declarator.pattern);
        let Pattern::Name(name) = tree.pattern(declarator.pattern) else {
            self.unbuilt(span, "declarations that take a value apart");
            return;
        };
        let name = tree.text(name.symbol);
        // ownership #1
        // A name for whichever object is picked has no one place to
        // borrow, so it owns the object.
        let picks = declarator
            .init
            .is_some_and(|init| self.picked(init).is_some());
        let taker = match self.names.binding(declarator.pattern) {
            Some(_) if picks && body.function.is_some() => Taker::Place,
            Some(variable) if kind == VariableKind::Const && body.function.is_some() => {
                Taker::Constant(variable)
            }
            // ownership #1
            // A name that can be given another object owns the one it
            // has, as a variable that is assigned does.
            _ if body.function.is_some() => Taker::Place,
            _ => Taker::Declaration,
        };
        let written = declarator.ty.map(|ty| {
            let type_span = tree.type_span(ty);
            // types #a-part-of-an-array-is-a-view
            let is_name = matches!(tree.ty(ty), crate::syntax::Type::Name { .. });
            self.view_allowed = kind == VariableKind::Const && is_name;
            let found = self.place_type(ty);
            self.view_allowed = false;
            match found {
                Type::Void => (self.no_value_type(type_span), type_span),
                written => (written, type_span),
            }
        });
        // types #numbers
        if let (Some(variable), Some(init)) =
            (self.names.binding(declarator.pattern), declarator.init)
            && self.is_search(init)
        {
            self.searched.insert(variable);
        }
        // concurrency #tasks-cannot-outlive-their-owner
        // An array of promises that is made here is the variable's.
        if let Some(init) = declarator.init
            && matches!(tree.expr(init), Expr::Array(_) | Expr::Call { .. })
        {
            self.promise_arrays_used.insert(init);
        }
        // concurrency #keeping-a-changing-set-of-tasks
        // A task group is owned by the `const` it is made for.
        if let (Some(init), VariableKind::Const) = (declarator.init, kind)
            && matches!(tree.expr(init), Expr::New { .. })
        {
            self.task_groups_used.insert(init);
        }
        let ty = match (written, declarator.init) {
            (Some((expected, type_span)), Some(init)) => {
                let fits = self.expect(body, init, expected, |described| {
                    (type_span, format!("`{name}` is declared as {described}"))
                });
                if fits {
                    self.takes(init, expected, taker);
                }
                expected
            }
            (None, Some(init)) => {
                let ty = self.value(body, init);
                self.takes(init, ty, taker);
                match self.resolve(ty) {
                    Type::Undecided(open) => {
                        self.decisions.mark_for_variable(open);
                        ty
                    }
                    Type::Null => self.null_needs_type(span, name),
                    _ => ty,
                }
            }
            (_, None) if kind == VariableKind::Const => {
                // projects #modules
                let help = if body.function.is_some() {
                    format!("write `const {name} = ...`, or declare it with `let`")
                } else {
                    format!("write `const {name} = ...`")
                };
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::ConstWithoutValue,
                        format!("the constant `{name}` has no value"),
                        span,
                        "a `const` is given its value where it is declared".to_owned(),
                    )
                    .with_help(help),
                );
                Type::Error
            }
            // basics #variables
            (Some((written, _)), None) => {
                // objects #classes
                let what = "a variable for an object with a cleanup that is declared with no value";
                self.cleanup_not_kept_in(span, written, what);
                self.unset.extend(self.names.binding(declarator.pattern));
                written
            }
            (None, None) => {
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::VariableNeedsType,
                        format!("`{name}` has no type and no value"),
                        span,
                        "nothing says what this variable holds".to_owned(),
                    )
                    .with_help(format!(
                        "write its type, as in `let {name}: number`, or give it a value"
                    )),
                );
                Type::Error
            }
        };
        if let Some(variable) = self.names.binding(declarator.pattern) {
            self.variables.insert(variable, ty);
            if let Some(init) = declarator.init {
                self.given(body, Some(Path::variable(variable)), ty, init);
            }
        }
    }

    /// Checks `value` as what a function written `=> value` returns.
    pub(super) fn returned_value(&mut self, body: &mut Body, value: ExprId) {
        self.returned(body, self.tree.expr_span(value), Some(value));
    }

    // basics #functions
    fn returned(&mut self, body: &mut Body, span: Span, value: Option<ExprId>) {
        // objects #classes
        self.constructor_ends(body, span);
        let tree = self.tree;
        let function = body.function.expect("a `return` stands in a function");
        let name = self.function_name(function).to_owned();
        let source = body
            .result_source
            .zip(body.result)
            .map(|(source, result)| (source, self.result_source_label(body, result)));
        match (body.result, value) {
            (None, Some(value)) => {
                // ownership #6
                let ty = match self.function_to_keep(body, value, None) {
                    Some(found) => found,
                    None => self.expr(body, value),
                };
                let ty = self.returned_by_task(function, value, ty);
                self.takes(value, ty, Taker::Return);
                self.note_returned(body, value, ty);
                body.result = Some(ty);
                body.result_source = Some(tree.expr_span(value));
            }
            (None, None) => {
                body.result = Some(Type::Void);
                body.result_source = Some(span);
            }
            (Some(Type::Void), Some(value)) => {
                let found = self.expr(body, value);
                if matches!(found, Type::Void | Type::Error) {
                    return;
                }
                let found = self.resolve(found);
                let mut diagnostic = Diagnostic::new(
                    ErrorName::TypeMismatch,
                    format!(
                        "{name} returns nothing, and this `return` gives {}",
                        self.described(found)
                    ),
                    tree.expr_span(value),
                    format!("this is {}", self.described(found)),
                );
                if let Some((source, label)) = source {
                    diagnostic = diagnostic.with_secondary(source, label);
                }
                self.diagnostics.push(diagnostic);
            }
            // projects #tests
            (Some(expected), Some(value)) if self.is_held_by(function, value, expected) => {
                let found = self.expr(body, value);
                self.conversions.insert(value, expected);
                self.takes(value, found, Taker::Return);
                self.note_returned(body, value, expected);
            }
            (Some(expected), Some(value)) => {
                let because = |described: &str| {
                    source.unwrap_or((span, format!("{name} returns {described}")))
                };
                // ownership #6
                let fits = match self.function_to_keep(body, value, Some(expected)) {
                    Some(found) => self.expect_found(value, found, expected, because),
                    None => self.expect(body, value, expected, because),
                };
                if fits {
                    self.takes(value, expected, Taker::Return);
                    self.note_returned(body, value, expected);
                }
            }
            (Some(Type::Void | Type::Error), None) => {}
            (Some(expected), None) => {
                let given = self.given_by_call(function, expected);
                let mut diagnostic = Diagnostic::new(
                    ErrorName::MissingReturn,
                    format!(
                        "{name} returns {}, and this `return` gives no value",
                        self.described(given)
                    ),
                    span,
                    "a value is needed here".to_owned(),
                );
                if let Some((source, label)) = source {
                    diagnostic = diagnostic.with_secondary(source, label);
                }
                self.diagnostics.push(diagnostic);
            }
        }
    }
}
