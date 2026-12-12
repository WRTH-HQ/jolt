//! Reads a function's body into its flow.

use crate::names::{Definition, Names, Together, VariableId};
use crate::path::Path;
use jolt_syntax::syntax::{
    Argument, AssignOp, BinaryOp, CatchHandler, Expr, ExprId, FunctionBody, FunctionId, ItemKind,
    Pattern, PatternId, PostfixOp, Property, Stmt, StmtId, Tree, Type, UnaryOp, VariableKind,
};

use std::collections::HashSet;

use super::graph::{Block, Call, Flow, Step, Taker, To};
use super::{Effects, Methods};

struct Breakable {
    continues_at: Option<usize>,
    breaks_to: usize,
}

struct Lowering<'a> {
    tree: &'a Tree,
    names: &'a Names,
    methods: &'a Methods,
    effects: &'a Effects,
    flow: Flow,
    current: usize,
    breakables: Vec<Breakable>,
    // ownership #6
    callbacks: HashSet<VariableId>,
    round: Vec<VariableId>,
    /// The views with no name that the expression being read has made so
    /// far, each with the call that made it: the expression may use one
    /// until all of it is worked out.
    // types #a-part-of-an-array-is-a-view
    views: Vec<(VariableId, ExprId)>,
    depth: usize,
}

pub(super) fn flow_of(
    tree: &Tree,
    names: &Names,
    (methods, effects): (&Methods, &Effects),
    function: FunctionId,
) -> Flow {
    let params = tree.function(function).params.iter();
    let callbacks = params.filter(|param| {
        let ty = param.ty.map(|ty| tree.ty(ty));
        matches!(ty, Some(Type::Function { .. }))
    });
    let callbacks = callbacks.filter_map(|param| names.binding(param.pattern));
    let mut lowering = Lowering {
        tree,
        names,
        methods,
        effects,
        flow: Flow::default(),
        current: 0,
        breakables: Vec::new(),
        callbacks: callbacks.collect(),
        round: Vec::new(),
        views: Vec::new(),
        depth: 0,
    };
    lowering.block();
    let function = tree.function(function);
    for param in &function.params {
        if let Some(default) = param.default {
            lowering.value(default);
        }
        if !matches!(tree.pattern(param.pattern), Pattern::Name(_)) {
            let base = (!lowering.pattern_has_rest(param.pattern))
                .then(|| names.binding(param.pattern).map(Path::variable))
                .flatten();
            let mut bound = Vec::new();
            lowering.bind_pattern_flow(param.pattern, base, None, &mut bound);
        }
    }
    match function.body {
        FunctionBody::Block(body) => lowering.stmt(body),
        FunctionBody::Expr(body) => lowering.returned(body),
        FunctionBody::None => {}
    }
    let mut flow = lowering.flow;
    let mut unvisited = vec![0];
    flow.blocks[0].runs = true;
    while let Some(block) = unvisited.pop() {
        for next in flow.blocks[block].next.clone() {
            if !flow.blocks[next].runs {
                flow.blocks[next].runs = true;
                unvisited.push(next);
            }
        }
    }
    flow
}

impl Lowering<'_> {
    fn block(&mut self) -> usize {
        self.flow.blocks.push(Block::default());
        self.flow.blocks.len() - 1
    }

    fn step(&mut self, step: Step) {
        self.flow.blocks[self.current].steps.push(step);
    }

    fn declared(&mut self, variable: VariableId) {
        let at = None;
        self.step(Step::Set { variable, at });
    }

    fn goes_to(&mut self, next: usize) {
        self.flow.blocks[self.current].next.push(next);
    }

    fn jump(&mut self, target: usize) {
        self.goes_to(target);
        self.current = self.block();
    }

    fn next_block(&mut self) -> usize {
        let next = self.block();
        self.goes_to(next);
        self.current = next;
        next
    }

    fn path(&self, id: ExprId) -> Option<Path> {
        Path::read_by(self.tree, self.names, self.methods, id)
    }

    fn viewed(&self, callee: ExprId) -> Option<Path> {
        let effect = self.effects.get(&callee)?;
        let Expr::Member { object, .. } = self.tree.expr(callee) else {
            return None;
        };
        // A function of the file that gives a view gives a borrowed
        // result, which says what it borrows from itself.
        let made_here = effect.views && self.called(callee).is_none();
        made_here.then(|| self.path(*object))?
    }

    fn gives_view(&self, callee: ExprId) -> bool {
        self.effects.get(&callee).is_some_and(|effect| effect.views)
    }

    fn views_used(&mut self) {
        for (view, at) in std::mem::take(&mut self.views) {
            let path = Path::variable(view);
            self.step(Step::Read { path, at });
        }
    }

    fn stmt(&mut self, id: StmtId) {
        self.views_used();
        self.statement(id);
        self.views_used();
    }

    fn statement(&mut self, id: StmtId) {
        match self.tree.stmt(id) {
            // Nothing reads the value of an assignment that is a statement.
            Stmt::Expr(expr) if matches!(self.tree.expr(*expr), Expr::Assign { .. }) => {
                self.place(*expr);
            }
            Stmt::Expr(expr) => self.value(*expr),
            Stmt::Block(stmts) | Stmt::Unsafe(stmts) => {
                for &stmt in stmts {
                    self.stmt(stmt);
                }
            }
            Stmt::Item(item) => {
                let ItemKind::Variable { kind, declarators } = &item.kind else {
                    return;
                };
                for declarator in declarators {
                    let Some(init) = declarator.init else {
                        continue;
                    };
                    if !matches!(self.tree.pattern(declarator.pattern), Pattern::Name(_)) {
                        self.destructured(*kind, declarator.pattern, init);
                        continue;
                    }
                    let variable = self.names.binding(declarator.pattern);
                    // A closure is where it is declared, and its name
                    // holds nothing.
                    if variable.is_some_and(|variable| self.names.closure(variable).is_some()) {
                        continue;
                    }
                    let made = match self.tree.expr(init) {
                        Expr::Unary {
                            op: UnaryOp::Mut,
                            operand,
                        } => *operand,
                        _ => init,
                    };
                    if let (VariableKind::Const, Some(name), Expr::Call { callee, args, .. }) =
                        (kind, variable, self.tree.expr(made))
                    {
                        let call = self.call(*callee, args);
                        let at = init;
                        // A view with no name that the call was made on
                        // or passed is done with once the call is.
                        self.views_used();
                        if let Some(path) = self.viewed(*callee) {
                            self.step(Step::Named {
                                name,
                                path,
                                at: Some(at),
                            });
                        } else if let Some(call) = call {
                            self.step(Step::NamedResult { name, call, at });
                        }
                        self.declared(name);
                        continue;
                    }
                    // ownership #1
                    // A `const` declared from a whole variable moves its
                    // object, as a `let` does; only parts, borrowed call
                    // results and views borrow.
                    let is_view = matches!(
                        self.tree.expr(init),
                        Expr::Unary {
                            op: UnaryOp::Mut,
                            ..
                        }
                    ) || self.effects.get(&init).is_some_and(|effect| effect.views);
                    if let (VariableKind::Const, Some(name), Some(path)) =
                        (kind, variable, self.path(init))
                        && (!path.fields.is_empty()
                            || self.names.variable(path.root).is_result
                            || is_view)
                    {
                        self.place(init);
                        self.step(Step::Named {
                            name,
                            path,
                            at: Some(init),
                        });
                        self.declared(name);
                        continue;
                    }
                    let into = variable.map_or(Taker::Object, |variable| {
                        Taker::Place(Path::variable(variable))
                    });
                    self.taken(init, into);
                    if let Some(variable) = variable {
                        self.declared(variable);
                        self.given(init);
                    }
                }
            }
            Stmt::If {
                condition,
                then,
                otherwise,
            } => {
                self.value(*condition);
                let before = self.current;
                let then_start = self.next_block();
                self.stmt(*then);
                let after_then = self.current;
                self.current = before;
                let otherwise_start = self.next_block();
                // types #optional
                if let Some((variable, when_null)) = self.null_test(*condition) {
                    let start = if when_null {
                        then_start
                    } else {
                        otherwise_start
                    };
                    self.flow.null_in.push((start, variable));
                }
                if let Some(otherwise) = otherwise {
                    self.stmt(*otherwise);
                }
                let after = self.next_block();
                self.flow.blocks[after_then].next.push(after);
            }
            Stmt::While { condition, body } => {
                let head = self.next_block();
                self.value(*condition);
                let after = self.block();
                self.goes_to(after);
                self.next_block();
                self.breakable(Some(head), after, |lowering| lowering.stmt(*body));
                self.goes_to(head);
                self.current = after;
            }
            Stmt::DoWhile { body, condition } => {
                let start = self.next_block();
                let (check, after) = (self.block(), self.block());
                self.breakable(Some(check), after, |lowering| lowering.stmt(*body));
                self.goes_to(check);
                self.current = check;
                self.value(*condition);
                self.goes_to(start);
                self.goes_to(after);
                self.current = after;
            }
            Stmt::For {
                init,
                condition,
                step,
                body,
            } => {
                if let Some(init) = init {
                    self.stmt(*init);
                }
                let head = self.next_block();
                if let Some(condition) = condition {
                    self.value(*condition);
                }
                let (turn_end, after) = (self.block(), self.block());
                if condition.is_some() {
                    self.goes_to(after);
                }
                self.next_block();
                self.breakable(Some(turn_end), after, |lowering| lowering.stmt(*body));
                self.goes_to(turn_end);
                self.current = turn_end;
                if let Some(step) = step {
                    let declared = init.map_or(Vec::new(), |init| self.declared_by(init));
                    let around = std::mem::replace(&mut self.round, declared);
                    self.value(*step);
                    self.round = around;
                }
                self.goes_to(head);
                self.current = after;
            }
            Stmt::Switch { subject, cases } => {
                self.value(*subject);
                // The value of a case is worked out only when no case
                // above it matched.
                let mut matched_in = Vec::new();
                for case in cases {
                    matched_in.push(case.test.map(|test| {
                        self.value(test);
                        let matched = self.current;
                        self.next_block();
                        matched
                    }));
                }
                let unmatched = self.current;
                let after = self.block();
                if cases.iter().all(|case| case.test.is_some()) {
                    self.goes_to(after);
                    self.flow.unmatched.push((*subject, unmatched, after));
                }
                let mut above: Option<usize> = None;
                for (case, matched_in) in cases.iter().zip(matched_in) {
                    // A case runs from where it matched, or on from the
                    // case above.
                    let body = self.block();
                    let from = matched_in.unwrap_or(unmatched);
                    self.flow.blocks[from].next.push(body);
                    if let Some(above) = above {
                        self.flow.blocks[above].next.push(body);
                    }
                    self.current = body;
                    self.breakable(None, after, |lowering| {
                        for &stmt in &case.body {
                            lowering.stmt(stmt);
                        }
                    });
                    above = Some(self.current);
                }
                if let Some(above) = above {
                    self.flow.blocks[above].next.push(after);
                }
                self.current = after;
            }
            Stmt::Return(value) => {
                if let Some(value) = value {
                    match self.names.function_passed(self.tree, *value) {
                        Some(function) => self.kept(function, *value),
                        None => self.returned(*value),
                    }
                }
                self.current = self.block();
            }
            Stmt::Break => {
                if let Some(breakable) = self.breakables.last() {
                    self.jump(breakable.breaks_to);
                }
            }
            Stmt::Continue => {
                let loops = self.breakables.iter().rev();
                if let Some(target) = loops.filter_map(|around| around.continues_at).next() {
                    self.jump(target);
                }
            }
            // types #arrays-map-and-set, ownership #6
            Stmt::ForOf {
                kind,
                pattern,
                iterable,
                body,
                is_await,
            } => {
                // A `Map` is gone through with a name for the key and
                // one for the value.
                let is_simple_pair = matches!(
                    self.tree.pattern(*pattern),
                    Pattern::Array { elements, rest: None }
                    if elements.len() == 2 && elements.iter().all(|elem| {
                        matches!(elem, Some(e) if e.default.is_none() && matches!(self.tree.pattern(e.pattern), Pattern::Name(_)))
                    })
                );
                let is_plain_name = matches!(self.tree.pattern(*pattern), Pattern::Name(_));
                // concurrency #two-ways-for-tasks-to-exchange-data
                // What a channel gives each round is the round's own, and
                // no second name for anything.
                let borrowed = self.path(*iterable).filter(|_| !is_await);
                match borrowed {
                    Some(_) => self.place(*iterable),
                    None => self.value(*iterable),
                }
                // The loop variable keeps a view the loop goes through
                // in use.
                self.views_used();
                let head = self.next_block();
                let (turn_end, after) = (self.block(), self.block());
                self.goes_to(after);
                self.next_block();
                // The loop variable is a second name for the element of
                // the round.
                let element = borrowed.clone().map(|mut path| {
                    path.fields.push(self.tree.element());
                    path
                });
                // The function of a lazy view picks each time round.
                let picked = self.effects.get(iterable).and_then(|effect| effect.picked);
                if let Some((_, test)) = picked {
                    self.picks(test, *iterable, element.clone());
                }
                let mut variables: Vec<VariableId> = Vec::new();
                if is_plain_name || is_simple_pair {
                    match self.tree.pattern(*pattern) {
                        Pattern::Array { elements, .. } => {
                            for elem in elements.iter().flatten() {
                                variables.extend(self.names.binding(elem.pattern));
                            }
                        }
                        _ => variables.extend(self.names.binding(*pattern)),
                    }
                    let parts = self.tree.entry_parts();
                    for (number, &name) in variables.iter().enumerate() {
                        // The key and the value of an entry of a `Map` are
                        // kept apart.
                        let named = match (&borrowed, variables.len()) {
                            (Some(collection), 2) => {
                                let mut path = collection.clone();
                                path.fields.push(parts[number]);
                                Some(path)
                            }
                            _ => element.clone(),
                        };
                        if let (VariableKind::Const, Some(path)) = (kind, named) {
                            let at = *iterable;
                            self.step(Step::Named {
                                name,
                                path,
                                at: Some(at),
                            });
                        }
                        self.declared(name);
                    }
                } else {
                    let base = (*kind == VariableKind::Const && !self.pattern_has_rest(*pattern))
                        .then(|| element.clone())
                        .flatten();
                    self.bind_pattern_flow(*pattern, base, Some(*iterable), &mut variables);
                }
                self.breakable(Some(turn_end), after, |lowering| lowering.stmt(*body));
                self.goes_to(turn_end);
                self.current = turn_end;
                // The loop borrows the array for as long as it runs: it
                // reads the next element through the same borrow.
                if element.is_some() {
                    for &name in &variables {
                        let (path, at) = (Path::variable(name), *iterable);
                        self.step(Step::Read { path, at });
                    }
                }
                self.goes_to(head);
                self.current = after;
            }
            Stmt::Error | Stmt::Empty | Stmt::Import(_) | Stmt::ExportList { .. } => {}
        }
    }

    fn destructured(&mut self, kind: VariableKind, pattern: PatternId, init: ExprId) {
        let takes = self.effects.get(&init).is_some_and(|effect| effect.takes);
        let mut bound = Vec::new();
        if takes {
            self.taken(init, Taker::Object);
            self.bind_pattern_flow(pattern, None, Some(init), &mut bound);
            return;
        }
        if kind == VariableKind::Const
            && !self.pattern_has_rest(pattern)
            && let Some(base) = self.path(init)
        {
            self.place(init);
            self.bind_pattern_flow(pattern, Some(base), Some(init), &mut bound);
            return;
        }
        self.value(init);
        self.bind_pattern_flow(pattern, None, Some(init), &mut bound);
    }

    fn pattern_has_rest(&self, pattern: PatternId) -> bool {
        match self.tree.pattern(pattern) {
            Pattern::Error | Pattern::This | Pattern::Name(_) => false,
            Pattern::Object { fields, rest } => {
                rest.is_some()
                    || fields
                        .iter()
                        .any(|field| field.value.is_some_and(|sub| self.pattern_has_rest(sub)))
            }
            Pattern::Array { elements, rest } => {
                rest.is_some()
                    || elements
                        .iter()
                        .flatten()
                        .any(|elem| self.pattern_has_rest(elem.pattern))
            }
        }
    }

    fn bind_pattern_flow(
        &mut self,
        pattern: PatternId,
        base: Option<Path>,
        at: Option<ExprId>,
        bound: &mut Vec<VariableId>,
    ) {
        match self.tree.pattern(pattern) {
            Pattern::Error | Pattern::This => {}
            Pattern::Name(_) => {
                if let Some(name) = self.names.binding(pattern) {
                    if let Some(path) = base {
                        self.step(Step::Named { name, path, at });
                    }
                    self.declared(name);
                    bound.push(name);
                }
            }
            Pattern::Object { fields, rest } => {
                for field in fields {
                    let next_base = if let Some(default_expr) = field.default {
                        self.taken(default_expr, Taker::Object);
                        None
                    } else {
                        base.clone().map(|mut path| {
                            path.fields.push(field.key.symbol);
                            path
                        })
                    };
                    match field.value {
                        Some(sub) => self.bind_pattern_flow(sub, next_base, at, bound),
                        None => {
                            if let Some(name) = self.names.name_binding(pattern, field.key) {
                                if let Some(path) = next_base {
                                    self.step(Step::Named { name, path, at });
                                }
                                self.declared(name);
                                bound.push(name);
                            }
                        }
                    }
                }
                if let Some(rest_name) = rest
                    && let Some(name) = self.names.name_binding(pattern, *rest_name)
                {
                    self.declared(name);
                    bound.push(name);
                }
            }
            Pattern::Array { elements, rest } => {
                for elem in elements.iter().flatten() {
                    let next_base = if let Some(default_expr) = elem.default {
                        self.taken(default_expr, Taker::Object);
                        None
                    } else {
                        base.clone().map(|mut path| {
                            path.fields.push(self.tree.element());
                            path
                        })
                    };
                    self.bind_pattern_flow(elem.pattern, next_base, at, bound);
                }
                if let Some(rest_pattern) = rest {
                    self.bind_pattern_flow(*rest_pattern, None, at, bound);
                }
            }
        }
    }

    fn null_test(&self, condition: ExprId) -> Option<(VariableId, bool)> {
        let Expr::Binary { op, left, right } = self.tree.expr(condition) else {
            return None;
        };
        let when_null = match op {
            BinaryOp::Equal => true,
            BinaryOp::NotEqual => false,
            _ => return None,
        };
        let tested = match (self.tree.expr(*left), self.tree.expr(*right)) {
            (_, Expr::Null) => *left,
            (Expr::Null, _) => *right,
            _ => return None,
        };
        let path = self.path(tested)?;
        path.fields.is_empty().then_some((path.root, when_null))
    }

    fn given(&mut self, value: ExprId) {
        if let Expr::Null = self.tree.expr(value) {
            let block = self.current;
            let step = self.flow.blocks[block].steps.len() - 1;
            self.flow.given_null.push((block, step));
        }
    }

    fn declared_by(&self, stmt: StmtId) -> Vec<VariableId> {
        let Stmt::Item(item) = self.tree.stmt(stmt) else {
            return Vec::new();
        };
        let ItemKind::Variable { declarators, .. } = &item.kind else {
            return Vec::new();
        };
        let bindings = declarators.iter();
        bindings
            .filter_map(|declarator| self.names.binding(declarator.pattern))
            .collect()
    }

    fn breakable(
        &mut self,
        continues_at: Option<usize>,
        breaks_to: usize,
        body: impl FnOnce(&mut Self),
    ) {
        self.breakables.push(Breakable {
            continues_at,
            breaks_to,
        });
        body(self);
        self.breakables.pop();
    }

    fn maybe(&mut self, side: impl FnOnce(&mut Self)) {
        let before = self.current;
        self.next_block();
        side(self);
        let after = self.next_block();
        self.flow.blocks[before].next.push(after);
    }

    fn either(&mut self, first: impl FnOnce(&mut Self), second: impl FnOnce(&mut Self)) {
        let before = self.current;
        self.next_block();
        first(self);
        let after_first = self.current;
        self.current = before;
        self.next_block();
        second(self);
        let after = self.next_block();
        self.flow.blocks[after_first].next.push(after);
    }

    fn value(&mut self, id: ExprId) {
        self.depth += 1;
        self.part(id);
        self.depth -= 1;
        if self.depth == 0 {
            self.views_used();
        }
    }

    fn part(&mut self, id: ExprId) {
        // objects #classes
        // A read of a member with a getter is a call of the getter.
        if let (Expr::Member { .. }, Some(&getter)) = (self.tree.expr(id), self.methods.get(&id)) {
            self.call_of(id, Some(getter), &[]);
            return;
        }
        if let Some(path) = self.path(id) {
            self.place(id);
            self.step(Step::Read { path, at: id });
            return;
        }
        match self.tree.expr(id) {
            Expr::Template { values, .. } => {
                for &value in values {
                    self.value(value);
                }
            }
            Expr::Object(properties) => {
                for property in properties {
                    match &property.node {
                        Property::Field { value, .. } | Property::Shorthand { value, .. } => {
                            self.taken(*value, Taker::Object);
                        }
                        Property::Spread(value) => {
                            let effect = self.effects.get(value);
                            if effect.is_some_and(|effect| effect.takes) {
                                self.taken(*value, Taker::Object);
                            } else {
                                self.value(*value);
                            }
                        }
                        Property::Method { .. } => {}
                    }
                }
            }
            // types #arrays-map-and-set
            // An array owns its elements, as an object owns its fields.
            Expr::Array(elements) => {
                for element in elements {
                    let effect = self.effects.get(&element.value);
                    if effect.is_some_and(|effect| effect.takes) {
                        self.taken(element.value, Taker::Array);
                    } else if element.spread {
                        self.value(element.value);
                    } else {
                        self.taken(element.value, Taker::Array);
                    }
                }
            }
            Expr::Unary {
                op: UnaryOp::Increment | UnaryOp::Decrement,
                operand,
            }
            | Expr::Postfix {
                op: PostfixOp::Increment | PostfixOp::Decrement,
                operand,
            } => self.assigned(*operand, None, false),
            // concurrency #A
            // The code waits here until the task is done, so a task
            // started here is lent what it is passed, as by any call.
            Expr::Unary {
                op: UnaryOp::Await,
                operand,
            } => {
                let mut calls = Vec::new();
                self.awaited(*operand, &mut calls);
                // concurrency #B
                if calls.len() > 1 {
                    self.flow.together.push(calls);
                }
            }
            // errors #try-pass-the-error-up
            // Where the call failed, the function returns from here.
            Expr::Unary {
                op: UnaryOp::Try,
                operand,
            } => {
                self.taken(*operand, Taker::Object);
                let returns = self.block();
                self.goes_to(returns);
                self.next_block();
            }
            // errors #catch-deal-with-it-here
            Expr::Catch { call, handler } => {
                self.value(*call);
                self.handled(id, handler, None);
            }
            Expr::Unary { operand, .. } | Expr::Postfix { operand, .. } => self.value(*operand),
            Expr::Binary {
                op: BinaryOp::And | BinaryOp::Or | BinaryOp::NullishOr,
                left,
                right,
            } => {
                self.value(*left);
                self.maybe(|lowering| lowering.value(*right));
            }
            Expr::Binary { left, right, .. } => {
                self.value(*left);
                self.value(*right);
            }
            Expr::Assign { .. } => self.place(id),
            Expr::Conditional {
                condition,
                then,
                otherwise,
            } => {
                self.value(*condition);
                self.either(
                    |lowering| lowering.value(*then),
                    |lowering| lowering.value(*otherwise),
                );
            }
            Expr::As { value, .. } => self.value(*value),
            Expr::Member { object, .. } => self.value(*object),
            Expr::Index {
                object,
                index,
                optional,
            } => {
                self.value(*object);
                if *optional {
                    self.maybe(|lowering| lowering.value(*index));
                } else {
                    self.value(*index);
                }
            }
            Expr::Call {
                callee,
                args,
                optional,
                ..
            } => {
                if *optional {
                    self.value(*callee);
                    self.maybe(|lowering| {
                        lowering.call(*callee, args);
                    });
                } else if let Expr::Member {
                    object,
                    optional: true,
                    ..
                } = self.tree.expr(*callee)
                {
                    self.value(*object);
                    self.maybe(|lowering| {
                        lowering.call(*callee, args);
                    });
                } else {
                    self.call(*callee, args);
                }
            }
            Expr::New { callee, args, .. } => {
                let constructor = match self.names.definition(*callee) {
                    Some(Definition::Item(class)) => self.names.constructor(self.tree, class),
                    _ => None,
                };
                self.call_of(*callee, constructor, args);
            }
            Expr::Error
            | Expr::Name(_)
            | Expr::This
            | Expr::Null
            | Expr::Bool(_)
            | Expr::Number(_)
            | Expr::String(_)
            | Expr::Function(_) => {}
        }
    }

    fn handled(&mut self, catch: ExprId, handler: &CatchHandler, into: Option<Taker>) {
        match handler {
            CatchHandler::Fallback(value) => self.maybe(|lowering| match into {
                Some(into) => lowering.taken(*value, into),
                None => lowering.value(*value),
            }),
            CatchHandler::Block { body, .. } => self.maybe(|lowering| {
                if let Some(error) = lowering.names.caught(catch) {
                    lowering.declared(error);
                }
                lowering.stmt(*body);
            }),
            CatchHandler::Arrow(function) => self.maybe(|lowering| {
                // The handler is passed the variables it uses from
                // around it, as a closure that is called is.
                let mut call = Call {
                    callee: catch,
                    function: Some(*function),
                    passed: Vec::new(),
                    functions: Vec::new(),
                    passes_on: false,
                    passes_held: false,
                };
                lowering.uses(*function, catch, &mut call.passed);
                for (path, at, to) in call.passed.clone() {
                    lowering.step(Step::Called { path, at, to });
                }
                lowering.flow.calls.push(call);
            }),
        }
    }

    /// The steps of giving the value of `value` to the caller of the
    /// function.
    fn returned(&mut self, value: ExprId) {
        // errors #returning-a-result
        if let Expr::Call { callee, args, .. } = self.tree.expr(value)
            && let Some("Ok" | "Err") = self.names.library_called(self.tree, *callee)
        {
            for argument in args {
                self.taken(argument.value, Taker::Result);
            }
            return;
        }
        self.taken(value, Taker::Return);
    }

    fn taken(&mut self, id: ExprId, into: Taker) {
        if let Some(function) = self.names.function_passed(self.tree, id) {
            self.kept(function, id);
            return;
        }
        if let Some(path) = self.path(id) {
            self.place(id);
            self.step(Step::Take { path, at: id, into });
            return;
        }
        match self.tree.expr(id) {
            Expr::Conditional {
                condition,
                then,
                otherwise,
            } => {
                self.value(*condition);
                let other = into.clone();
                self.either(
                    |lowering| lowering.taken(*then, into),
                    |lowering| lowering.taken(*otherwise, other),
                );
            }
            Expr::Binary {
                op: BinaryOp::NullishOr,
                left,
                right,
            } => {
                // The left side is taken only where it is not `null`.
                let Some(path) = self.path(*left) else {
                    self.taken(*left, into.clone());
                    self.maybe(|lowering| lowering.taken(*right, into));
                    return;
                };
                self.value(*left);
                let (at, other) = (*left, into.clone());
                self.either(
                    |lowering| lowering.step(Step::Take { path, at, into }),
                    |lowering| lowering.taken(*right, other),
                );
            }
            Expr::Catch { call, handler } => {
                self.value(*call);
                self.handled(id, handler, Some(into));
            }
            _ => self.value(id),
        }
    }

    fn place(&mut self, id: ExprId) {
        match self.tree.expr(id) {
            Expr::Postfix { operand: inner, .. }
            | Expr::Member { object: inner, .. }
            | Expr::Unary {
                op: UnaryOp::Mut,
                operand: inner,
            } => {
                self.place(*inner);
            }
            Expr::Index { object, index, .. } => {
                self.place(*object);
                self.value(*index);
            }
            // ownership #3
            Expr::Call { callee, args, .. } => {
                let call = self.call(*callee, args);
                if let Some(name) = self.names.result(id) {
                    // The promise of a task that starts here is new each
                    // time, and borrows from nothing.
                    if let Some(path) = self.viewed(*callee) {
                        self.step(Step::Named {
                            name,
                            path,
                            at: Some(id),
                        });
                        self.views.push((name, id));
                    } else if let Some(call) = call {
                        self.step(Step::NamedResult { name, call, at: id });
                        if self.gives_view(*callee) {
                            self.views.push((name, id));
                        }
                    }
                    self.declared(name);
                }
            }
            Expr::Assign { op, target, value } => match op {
                AssignOp::Assign => self.assigned(*target, Some(*value), false),
                AssignOp::Binary(BinaryOp::NullishOr | BinaryOp::And | BinaryOp::Or) => {
                    self.value(*target);
                    self.maybe(|lowering| lowering.assigned(*target, Some(*value), true));
                }
                AssignOp::Binary(_) => {
                    self.value(*target);
                    self.value(*value);
                    self.assigned(*target, None, true);
                }
            },
            _ => {}
        }
    }

    fn assigned(&mut self, target: ExprId, value: Option<ExprId>, found: bool) {
        // Giving a member with a setter a value is a call of the setter.
        if let (Some(&setter), Some(value)) = (self.methods.get(&target), value) {
            let args = [Argument {
                spread: false,
                value,
            }];
            self.call_of(target, Some(setter), &args);
            return;
        }
        let path = self.path(target);
        if path.is_some() && !found {
            self.place(target);
        }
        if let Some(value) = value {
            self.taken(value, path.clone().map_or(Taker::Object, Taker::Place));
        }
        match path {
            Some(path) if path.fields.is_empty() => {
                if self.round.contains(&path.root) {
                    self.flow.next_round.push(target);
                }
                self.step(Step::Set {
                    variable: path.root,
                    at: Some(target),
                });
                if let Some(value) = value {
                    self.given(value);
                }
            }
            Some(path) => self.step(Step::Change { path, at: target }),
            None if found => {}
            None => {
                if let Expr::Member { object, .. } = self.tree.expr(target) {
                    self.value(*object);
                }
            }
        }
    }

    fn awaited(&mut self, operand: ExprId, calls: &mut Vec<usize>) {
        let Expr::Call { callee, args, .. } = self.tree.expr(operand) else {
            self.taken(operand, Taker::Await);
            return;
        };
        if let Some((together, tasks)) = self.names.waited_together(self.tree, *callee, args) {
            if together == Together::Timeout {
                self.value(args[0].value);
            }
            for task in tasks {
                self.awaited(task.value, calls);
            }
            return;
        }
        // The tasks of an array of promises are waited for, and used up.
        if self.names.waits_together(self.tree, *callee).is_some() {
            for argument in args {
                self.taken(argument.value, Taker::Await);
            }
            return;
        }
        // A method of the library keeps what the type checker has found
        // it to keep, as `send` keeps the value it is passed.
        if self.effects.contains_key(callee) {
            self.call(*callee, args);
            return;
        }
        let is_spawn = self.names.is_spawn(self.tree, *callee);
        let is_isolate = self.names.is_isolate(self.tree, *callee);
        let call = match (self.names.spawned(self.tree, *callee, args), &args[..]) {
            // The function runs once, as if it were called here.
            (Some(function), _) => self.call_of(args[0].value, Some(function), &[]),
            (None, [held]) if is_isolate => {
                if let Some(function) = self.names.function_passed(self.tree, held.value) {
                    self.flow.isolated.push((held.value, function));
                    self.call_of(held.value, Some(function), &[])
                } else {
                    self.lending_call(held.value, &[])
                }
            }
            (None, [held]) if is_spawn => self.lending_call(held.value, &[]),
            (None, _) => self.lending_call(*callee, args),
        };
        calls.extend(call);
    }

    fn call(&mut self, callee: ExprId, args: &[Argument]) -> Option<usize> {
        let started = callee;
        if let Some(function) = self.names.spawned(self.tree, callee, args) {
            let at = args[0].value;
            for &variable in self.names.captures(function) {
                let (path, into) = (Path::variable(variable), Taker::Task { started });
                self.step(Step::Take { path, at, into });
            }
            self.flow.started.push((at, function));
            return None;
        }
        if self.names.is_isolate(self.tree, callee)
            && let [argument] = args
        {
            let at = argument.value;
            if let Some(function) = self.names.function_passed(self.tree, at) {
                self.flow.isolated.push((at, function));
                if self.tree.function(function).is_async {
                    for &variable in self.names.captures(function) {
                        let (path, into) = (Path::variable(variable), Taker::Task { started });
                        self.step(Step::Take { path, at, into });
                    }
                    self.flow.started.push((at, function));
                    return None;
                }
                return self.call_of(at, Some(function), &[]);
            }
            return self.lending_call(at, &[]);
        }
        // An `await` waits for the tasks this call starts, one for each
        // element of an array, so it lends as an awaited call does.
        if self.names.lends_through_map(callee) {
            let call = self.lending_call(callee, args);
            self.flow.lent_by_map.extend(call);
            return call;
        }
        // concurrency #starting-tasks
        // The task that waits for several tasks owns them.
        if let Some((together, tasks)) = self.names.waited_together(self.tree, callee, args) {
            if together == Together::Timeout {
                self.value(args[0].value);
            }
            for task in tasks {
                self.taken(task.value, Taker::Task { started });
            }
            return None;
        }
        if self.names.waits_together(self.tree, callee).is_some() {
            for argument in args {
                self.taken(argument.value, Taker::Task { started });
            }
            return None;
        }
        // A result keeps what it is made with.
        let library = self.names.library_called(self.tree, callee);
        if let Some("Ok" | "Err") = library {
            for argument in args {
                self.taken(argument.value, Taker::Object);
            }
            return None;
        }
        // errors #errors-and-bugs-are-different-things
        // Nothing runs after the program has stopped.
        // projects #the-program-entry
        if library == Some("panic") || self.names.exits_program(callee) {
            for argument in args {
                self.value(argument.value);
            }
            self.current = self.block();
            return None;
        }
        // A method of the library changes its object or keeps what it
        // is passed, as the type checker has found.
        let effect = self.effects.get(&callee).copied();
        let effect = effect.filter(|_| self.called(callee).is_none());
        if let (Some(effect), Expr::Member { object, .. }) = (effect, self.tree.expr(callee)) {
            if effect.runs_many
                && let [source, passed] = args
                && let Some(function) = self.names.function_passed(self.tree, passed.value)
            {
                self.value(*object);
                self.value(source.value);
                let head = self.next_block();
                let after = self.block();
                self.goes_to(after);
                self.next_block();
                let call = self.call_of(passed.value, Some(function), &[]);
                self.goes_to(head);
                self.current = after;
                return call;
            }
            // The function is run once, while the call lasts, as if it
            // were called here.
            if let (true, [passed]) = (effect.runs, args)
                && let Some(function) = self.names.function_passed(self.tree, passed.value)
            {
                self.value(*object);
                return self.call_of(passed.value, Some(function), &[]);
            }
            if effect.takes {
                self.taken(*object, Taker::Array);
                for argument in args {
                    self.taken(argument.value, Taker::Array);
                }
                return None;
            }
            let elements = self.path(*object).map(|mut path| {
                if !effect.replaces {
                    path.fields.push(self.tree.element());
                }
                path
            });
            match elements {
                Some(_) => self.place(*object),
                None => self.value(*object),
            }
            for argument in args {
                if argument.spread {
                    if self
                        .effects
                        .get(&argument.value)
                        .is_some_and(|effect| effect.takes)
                    {
                        self.taken(argument.value, Taker::Array);
                    } else {
                        self.value(argument.value);
                    }
                    continue;
                }
                match (effect.keeps, &elements) {
                    (true, Some(path)) => self.taken(argument.value, Taker::Place(path.clone())),
                    (true, None) => self.taken(argument.value, Taker::Object),
                    (false, _) => self.value(argument.value),
                }
            }
            if let (true, Some(path)) = (effect.changes, elements) {
                self.step(Step::Change { path, at: callee });
            }
            return None;
        }
        // The task keeps a function that a variable holds.
        if let ([held], true) = (args, self.names.is_spawn(self.tree, callee)) {
            self.taken(held.value, Taker::Task { started });
            return None;
        }
        let called = self.called(callee);
        if called.is_none_or(|called| !self.tree.function(called).is_async) {
            return self.lending_call(callee, args);
        }
        for argument in args {
            self.taken(argument.value, Taker::Task { started });
        }
        // The task of a closure keeps the closure, as one that `spawn`
        // starts does.
        if let Some(closure) = called.filter(|&called| !self.names.captures(called).is_empty()) {
            for &variable in self.names.captures(closure) {
                let (path, into) = (Path::variable(variable), Taker::Task { started });
                self.step(Step::Take {
                    path,
                    at: callee,
                    into,
                });
            }
            self.flow.started.push((callee, closure));
        }
        None
    }

    fn lending_call(&mut self, callee: ExprId, args: &[Argument]) -> Option<usize> {
        self.call_of(callee, self.called(callee), args)
    }

    fn called(&self, callee: ExprId) -> Option<FunctionId> {
        // objects #interfaces-with-methods
        // A call of a function that is copied for each class runs the
        // copy, which the type checker found as well.
        let found = self.methods.get(&callee).copied();
        found.or_else(|| self.names.function_called(callee))
    }

    fn call_of(
        &mut self,
        callee: ExprId,
        function: Option<FunctionId>,
        args: &[Argument],
    ) -> Option<usize> {
        // A method is passed the object it is called on, after what is
        // written between the brackets.
        // What goes through a lazy view is called on the view it picks
        // from, and is passed the function that picks first.
        let picked = self.effects.get(&callee).and_then(|effect| effect.picked);
        let with_test: Vec<Argument>;
        let args = match picked {
            Some((_, test)) => {
                let test = Argument {
                    spread: false,
                    value: test,
                };
                with_test = std::iter::once(test).chain(args.iter().cloned()).collect();
                &with_test[..]
            }
            None => args,
        };
        let receiver = match (self.tree.expr(callee), function) {
            (Expr::Member { object, .. }, Some(method)) => {
                let object = picked.map_or(*object, |(from, _)| from);
                let this = self.names.receiver_parameter(self.tree, method);
                this.map(|(param, _)| (object, To::Parameter(method, param)))
            }
            _ => None,
        };
        match self.tree.expr(callee) {
            Expr::Member { object, .. } if receiver.is_none() => self.value(*object),
            // The call that gives the function runs first, and its result
            // holds the function.
            Expr::Call { .. } => self.place(callee),
            _ => {}
        }
        let held = self.held(callee);
        if function.is_none() && held.is_none() {
            for argument in args {
                self.value(argument.value);
            }
            return None;
        }
        let to = |param: usize| match (function, held) {
            (Some(function), _) => To::Parameter(function, param),
            (None, Some(held)) => To::Callback(held, param),
            (None, None) => unreachable!("a call of neither has returned"),
        };
        let mut call = Call {
            callee,
            function,
            passed: Vec::new(),
            functions: Vec::new(),
            passes_on: false,
            passes_held: false,
        };
        if let Some((object, to)) = receiver {
            self.pass(object, to, &mut call.passed);
        }
        let fixed_count = function.map_or(args.len(), |function| {
            let ps = &self.tree.function(function).params;
            if ps.last().is_some_and(|param| param.rest) {
                ps.len().saturating_sub(1)
            } else {
                ps.len()
            }
        });
        let mut saw_spread = false;
        for (param, argument) in args.iter().enumerate() {
            if argument.spread {
                saw_spread = true;
                if self
                    .effects
                    .get(&argument.value)
                    .is_some_and(|effect| effect.takes)
                {
                    self.taken(argument.value, Taker::Array);
                } else {
                    self.value(argument.value);
                }
                continue;
            }
            if saw_spread || param >= fixed_count {
                self.taken(argument.value, Taker::Array);
                continue;
            }
            // A function that is passed can be called, so the call is
            // passed the variables it uses as well.
            if let Some(passed) = self.names.function_passed(self.tree, argument.value) {
                call.functions.push((argument.value, passed, param));
                self.uses(passed, argument.value, &mut call.passed);
                continue;
            }
            if let Some(callback) = self.callback(argument.value) {
                call.passes_on = true;
                let (at, through) = (argument.value, function.map(|function| (function, param)));
                self.step(Step::Runs {
                    callback,
                    at,
                    through,
                });
            } else if function.is_some_and(|function| self.takes_function(function, param)) {
                call.passes_held = true;
            }
            self.pass(argument.value, to(param), &mut call.passed);
        }
        if let Some(function) = function {
            self.uses(function, callee, &mut call.passed);
        }
        if let (None, Some(held)) = (function, held) {
            if self.callbacks.contains(&held) {
                let (callback, at, through) = (held, callee, None);
                self.step(Step::Runs {
                    callback,
                    at,
                    through,
                });
            }
            // A call of a function can change what the function holds.
            let path = Path::variable(held);
            self.step(Step::Change { path, at: callee });
        }
        for (path, at, to) in call.passed.clone() {
            self.step(Step::Called { path, at, to });
        }
        self.flow.calls.push(call);
        function.map(|_| self.flow.calls.len() - 1)
    }

    fn picks(&mut self, test: ExprId, at: ExprId, element: Option<Path>) {
        let Some(function) = self.names.function_passed(self.tree, test) else {
            if let Some(callback) = self.callback(test) {
                let through = None;
                self.step(Step::Runs {
                    callback,
                    at,
                    through,
                });
            }
            return;
        };
        let mut call = Call {
            callee: at,
            function: Some(function),
            passed: Vec::new(),
            functions: Vec::new(),
            passes_on: false,
            passes_held: false,
        };
        let takes_element = !self.tree.function(function).params.is_empty();
        if let (Some(path), true) = (element, takes_element) {
            let to = To::Parameter(function, 0);
            call.passed.push((path.clone(), at, to));
            self.step(Step::Pass { path, at, to });
        }
        self.uses(function, at, &mut call.passed);
        for (path, at, to) in call.passed.clone() {
            self.step(Step::Called { path, at, to });
        }
        self.flow.calls.push(call);
    }

    fn callback(&self, id: ExprId) -> Option<VariableId> {
        self.held(id).filter(|held| self.callbacks.contains(held))
    }

    fn held(&self, id: ExprId) -> Option<VariableId> {
        if self.names.function_called(id).is_some() {
            return None;
        }
        let path = self.path(id)?;
        path.fields.is_empty().then_some(path.root)
    }

    fn takes_function(&self, function: FunctionId, param: usize) -> bool {
        let param = self.tree.function(function).params.get(param);
        let ty = param.and_then(|param| param.ty).map(|ty| self.tree.ty(ty));
        matches!(ty, Some(Type::Function { .. }))
    }

    /// The steps of giving `function`, a closure, to the caller to keep:
    /// each variable it uses from around it goes into the closure for
    /// good. `at` is the closure where it is given.
    fn kept(&mut self, function: FunctionId, at: ExprId) {
        for &variable in self.names.captures(function) {
            let (path, into) = (Path::variable(variable), Taker::Closure(function));
            self.step(Step::Take { path, at, into });
        }
        self.flow.kept.push((at, function));
    }

    fn uses(&mut self, function: FunctionId, at: ExprId, passed: &mut Vec<(Path, ExprId, To)>) {
        for (param, variable) in self.names.captured_parameters(self.tree, function) {
            let (path, to) = (Path::variable(variable), To::Parameter(function, param));
            passed.push((path.clone(), at, to));
            self.step(Step::Pass { path, at, to });
        }
    }

    // ownership #2
    fn pass(&mut self, id: ExprId, to: To, passed: &mut Vec<(Path, ExprId, To)>) {
        if let Some(path) = self.path(id) {
            self.place(id);
            passed.push((path.clone(), id, to));
            self.step(Step::Pass { path, at: id, to });
            return;
        }
        match self.tree.expr(id) {
            Expr::Conditional {
                condition,
                then,
                otherwise,
            } => {
                self.value(*condition);
                let (mut first, mut second) = (Vec::new(), Vec::new());
                self.either(
                    |lowering| lowering.pass(*then, to, &mut first),
                    |lowering| lowering.pass(*otherwise, to, &mut second),
                );
                passed.append(&mut first);
                passed.append(&mut second);
            }
            Expr::Binary {
                op: BinaryOp::NullishOr,
                left,
                right,
            } => {
                // The left side is passed only where it is not `null`.
                let Some(path) = self.path(*left) else {
                    self.pass(*left, to, passed);
                    self.maybe(|lowering| lowering.pass(*right, to, passed));
                    return;
                };
                self.value(*left);
                passed.push((path.clone(), *left, to));
                let at = *left;
                let mut second = Vec::new();
                self.either(
                    |lowering| lowering.step(Step::Pass { path, at, to }),
                    |lowering| lowering.pass(*right, to, &mut second),
                );
                passed.append(&mut second);
            }
            _ => self.value(id),
        }
    }
}

pub(super) fn parameters(
    tree: &Tree,
    names: &Names,
    function: FunctionId,
) -> Vec<Option<VariableId>> {
    let params = tree.function(function).params.iter();
    let written = params.map(|param| names.binding(param.pattern));
    let receiver = names.receiver_parameter(tree, function);
    written
        .chain(receiver.map(|(_, this)| Some(this)))
        .collect()
}
