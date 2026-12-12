//! LLVM code for statements.

use inkwell::values::BasicValueEnum;

use jolt_sema::types::Type;
use jolt_syntax::syntax::{Case, Declarator, Expr, ExprId, ItemKind, Stmt, StmtId};

use super::generator::{Breakable, Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn stmt(&mut self, id: StmtId) -> Built<()> {
        if self.ended() {
            // What follows a `return` or a `break` can never run. It gets a
            // block of its own, which nothing jumps to.
            let unreachable = self
                .context
                .append_basic_block(self.function(), "unreachable");
            self.builder.position_at_end(unreachable);
        }
        self.set_debug_location(self.tree.stmt_span(id).start);
        match self.tree.stmt(id) {
            Stmt::Error | Stmt::Empty => {}
            Stmt::Expr(expr) => self.discard(*expr)?,
            Stmt::Block(stmts) | Stmt::Unsafe(stmts) => {
                self.enter();
                for &stmt in stmts {
                    self.stmt(stmt)?;
                }
                self.leave()?;
            }
            Stmt::Item(item) => match &item.kind {
                ItemKind::Variable { declarators, .. } => {
                    for declarator in declarators {
                        self.declarator(declarator)?;
                    }
                }
                // ownership #6
                // A function declared here is a closure, written with the
                // other functions.
                ItemKind::Interface { .. }
                | ItemKind::TypeAlias { .. }
                | ItemKind::Enum { .. }
                | ItemKind::Function { .. } => {}
                ItemKind::Class(_) => {
                    unreachable!("the checker accepts no class inside a function")
                }
            },
            Stmt::If {
                condition,
                then,
                otherwise,
            } => self.if_statement(*condition, *then, *otherwise)?,
            Stmt::While { condition, body } => {
                self.loop_statement(Some(*condition), None, *body, true)?;
            }
            Stmt::DoWhile { body, condition } => {
                self.loop_statement(Some(*condition), None, *body, false)?;
            }
            Stmt::For {
                init,
                condition,
                step,
                body,
            } => {
                self.enter();
                if let Some(init) = init {
                    self.stmt(*init)?;
                }
                self.loop_statement(*condition, *step, *body, true)?;
                self.leave()?;
            }
            Stmt::Return(value) => self.returned(*value)?,
            Stmt::Switch { subject, cases } => self.switch(*subject, cases)?,
            Stmt::Break => {
                let innermost = self.breakables.last();
                let innermost = innermost.expect("the checker accepts `break` only inside one");
                let (end, depth) = (innermost.end, innermost.depth);
                self.release_scopes_from(depth)?;
                self.builder.build_unconditional_branch(end)?;
            }
            Stmt::Continue => {
                let mut loops = self.breakables.iter().rev();
                let innermost = loops.find_map(|around| Some((around.next?, around.depth)));
                let (next, depth) =
                    innermost.expect("the checker accepts `continue` only in a loop");
                self.release_scopes_from(depth)?;
                self.builder.build_unconditional_branch(next)?;
            }
            // types #arrays-map-and-set
            // concurrency #two-ways-for-tasks-to-exchange-data
            Stmt::ForOf {
                is_await: true,
                pattern,
                iterable,
                body,
                ..
            } => self.for_await(*pattern, *iterable, *body)?,
            Stmt::ForOf {
                pattern,
                iterable,
                body,
                ..
            } => self.for_of(*pattern, *iterable, *body)?,
            Stmt::Import(_) | Stmt::ExportList { .. } => {
                unreachable!("the checker reports this statement as not built")
            }
        }
        Ok(())
    }

    pub(super) fn returned(&mut self, value: Option<ExprId>) -> Built<()> {
        let mut moved = None;
        let value = match (value, self.borrowed_result) {
            // ownership #3
            (Some(value), Some(result)) => Some(self.borrowed_place(value, result)?.into()),
            (Some(value), None) if self.names.function_passed(self.tree, value).is_some() => {
                let function = self.names.function_passed(self.tree, value);
                let function = function.expect("the arm is for a function");
                let Type::Function(callable) = self.types.of(value) else {
                    unreachable!("the checker gives a returned function its type");
                };
                let kept = self.kept_function(function, callable)?;
                Some(self.widen(kept, self.types.of(value), self.types.used_as(value))?)
            }
            (Some(value), None) if self.returns_a_variable(value) => {
                let (place, declared) = self.variable_place(value);
                moved = Some(place);
                let llvm = self.llvm_type(declared);
                let held = self.builder.build_load(llvm, place, "returned")?;
                let ty = self.types.of(value);
                let own = self.narrowed(held, declared, ty)?;
                if self.is_boxed_optional(declared) && declared != ty {
                    self.retain(own, ty)?;
                    self.release(held, declared)?;
                }
                Some(self.widen(own, ty, self.types.used_as(value))?)
            }
            // errors #returning-a-result
            // The variable moves into the result that goes to the caller.
            (Some(value), None) if self.returned_in_result(value).is_some() => {
                let (holds_value, held) =
                    self.returned_in_result(value).expect("the arm is for one");
                let (place, declared) = self.variable_place(held);
                moved = Some(place);
                let llvm = self.llvm_type(declared);
                let loaded = self.builder.build_load(llvm, place, "returned")?;
                let ty = self.types.of(held);
                let own = self.narrowed(loaded, declared, ty)?;
                if self.is_boxed_optional(declared) && declared != ty {
                    self.retain(own, ty)?;
                    self.release(loaded, declared)?;
                }
                let own = self.widen(own, ty, self.types.used_as(held))?;
                let made = self.outcome_object(self.types.of(value), holds_value, Some(own))?;
                Some(self.widen(made, self.types.of(value), self.types.used_as(value))?)
            }
            (Some(value), None) => self.expr(value)?,
            (None, _) => None,
        };
        self.release_scopes(0, moved)?;
        // objects #classes
        let value = match self.making {
            Some((place, object)) => Some(self.builder.build_load(
                self.llvm_type(object),
                place,
                "made",
            )?),
            None => value,
        };
        self.give_back(value)
    }

    /// Whether a `return` gives the object a variable of the function
    /// holds. The object then moves to the caller, and the variable does
    /// not let go of it. A parameter is kept by the caller, which lets go
    /// of it there, so the caller is given a copy of that.
    // ownership #2
    fn returns_a_variable(&self, value: ExprId) -> bool {
        if !self.is_lent(self.types.of(value)) || !matches!(self.tree.expr(value), Expr::Name(_)) {
            return false;
        }
        let (place, _) = self.variable_place(value);
        let mut held = self.scopes.iter().flatten();
        held.any(|&(kept, _)| kept == place)
    }

    /// The variable that `value` gives the caller inside a result, when
    /// it is `Ok(name)` or `Err(name)` with a variable the function
    /// holds, and whether it is `Ok`.
    fn returned_in_result(&self, value: ExprId) -> Option<(bool, ExprId)> {
        let Expr::Call { callee, args, .. } = self.tree.expr(value) else {
            return None;
        };
        let holds_value = match self.names.library_called(self.tree, *callee)? {
            "Ok" => true,
            "Err" => false,
            _ => return None,
        };
        let [held] = &args[..] else {
            return None;
        };
        self.returns_a_variable(held.value)
            .then_some((holds_value, held.value))
    }

    fn scoped(&mut self, stmt: StmtId) -> Built<()> {
        self.enter();
        self.stmt(stmt)?;
        self.leave()
    }

    fn declarator(&mut self, declarator: &Declarator) -> Built<()> {
        if !matches!(
            self.tree.pattern(declarator.pattern),
            jolt_syntax::syntax::Pattern::Name(_)
        ) {
            let init = declarator
                .init
                .expect("the checker requires an initializer for destructuring");
            return self.destructured_declarator(declarator.pattern, init);
        }
        let variable = self.names.binding(declarator.pattern);
        let variable = variable.expect("the checker accepts only named variables");
        // A closure is a function of its own, and its name holds nothing.
        if self.names.closure(variable).is_some() {
            return Ok(());
        }
        // ownership #1
        // types #a-part-of-an-array-is-a-view
        // A view borrows too, and is a value of its own to keep.
        let is_view = matches!(self.types.variable(variable), Type::View(..));
        // A second name for what a call lends, where that may be `null`,
        // holds the address it is given.
        if let Some(init) = declarator.init
            && self.ownership.borrows_or_null(variable)
        {
            let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
            let address = self.lent_address(init)?;
            let slot = self.room_of(pointer)?;
            self.builder.build_store(slot, address)?;
            self.variables.insert(variable, slot);
            return Ok(());
        }
        if let Some(init) = declarator.init
            && self.ownership.borrows(variable)
            && !is_view
        {
            let (place, temporary) = self.object_place(init)?;
            debug_assert!(
                temporary.is_none(),
                "a second name is declared with a place"
            );
            self.variables.insert(variable, place);
            return Ok(());
        }
        let ty = self.types.variable(variable);
        let value = match declarator.init {
            Some(init) => self.value(init)?,
            // basics #variables
            None => self.blank(ty)?,
        };
        let place = self.room(ty)?;
        self.builder.build_store(place, value)?;
        self.declare_local_debug(variable, place, ty, None);
        self.variables.insert(variable, place);
        self.own(place, ty);
        self.arm(place, ty)
    }

    pub(super) fn blank(&mut self, ty: Type) -> Built<BasicValueEnum<'ctx>> {
        match ty {
            Type::String => self.string_constant(""),
            Type::Object(object) => {
                let mut made = self.object_type(object).get_undef();
                for (index, field) in self.types.fields(object).to_vec().iter().enumerate() {
                    let blank = self.blank(field.ty)?;
                    let with_field =
                        self.builder
                            .build_insert_value(made, blank, index as u32, "blank")?;
                    made = with_field.into_struct_value();
                }
                Ok(made.into())
            }
            Type::Union(union) => {
                let first = self.types.members(union)[0];
                let blank = self.blank(first)?;
                self.widen(blank, first, ty)
            }
            _ => Ok(self.llvm_type(ty).const_zero()),
        }
    }

    fn if_statement(
        &mut self,
        condition: ExprId,
        then: StmtId,
        otherwise: Option<StmtId>,
    ) -> Built<()> {
        let function = self.function();
        let then_block = self.context.append_basic_block(function, "then");
        let else_block = otherwise.map(|_| self.context.append_basic_block(function, "else"));
        let after = self.context.append_basic_block(function, "after");

        let condition = self.boolean(condition)?;
        self.builder.build_conditional_branch(
            condition,
            then_block,
            else_block.unwrap_or(after),
        )?;
        for (block, stmt) in [(Some(then_block), Some(then)), (else_block, otherwise)] {
            let (Some(block), Some(stmt)) = (block, stmt) else {
                continue;
            };
            self.builder.position_at_end(block);
            self.scoped(stmt)?;
            if !self.ended() {
                self.builder.build_unconditional_branch(after)?;
            }
        }
        self.builder.position_at_end(after);
        Ok(())
    }

    fn loop_statement(
        &mut self,
        condition: Option<ExprId>,
        step: Option<ExprId>,
        body: StmtId,
        test_first: bool,
    ) -> Built<()> {
        let function = self.function();
        let test_block = self.context.append_basic_block(function, "test");
        let body_block = self.context.append_basic_block(function, "body");
        let step_block = self.context.append_basic_block(function, "step");
        let end = self.context.append_basic_block(function, "end");

        let first = if test_first { test_block } else { body_block };
        self.builder.build_unconditional_branch(first)?;

        self.builder.position_at_end(test_block);
        match condition {
            Some(condition) => {
                let condition = self.boolean(condition)?;
                self.builder
                    .build_conditional_branch(condition, body_block, end)?;
            }
            None => {
                self.builder.build_unconditional_branch(body_block)?;
            }
        }

        self.builder.position_at_end(body_block);
        self.breakables.push(Breakable {
            next: Some(step_block),
            end,
            depth: self.scopes.len(),
        });
        self.scoped(body)?;
        self.breakables.pop();
        if !self.ended() {
            self.builder.build_unconditional_branch(step_block)?;
        }

        self.builder.position_at_end(step_block);
        if let Some(step) = step {
            self.discard(step)?;
        }
        self.builder.build_unconditional_branch(test_block)?;

        self.builder.position_at_end(end);
        Ok(())
    }

    // basics #switch
    fn switch(&mut self, subject: ExprId, cases: &[Case]) -> Built<()> {
        let function = self.function();
        let ty = self.types.used_as(subject);
        let llvm = self.llvm_type(ty);
        let depth = self.scopes.len();
        // The value lives in a scope of its own, so that every way out of
        // the `switch` lets go of it.
        self.enter();
        let value = self.value(subject)?;
        let place = self.room(ty)?;
        self.builder.build_store(place, value)?;
        self.own(place, ty);

        let bodies: Vec<_> = cases
            .iter()
            .map(|_| self.context.append_basic_block(function, "case"))
            .collect();
        let after = self.context.append_basic_block(function, "after");
        let end = self.context.append_basic_block(function, "end");

        for (case, &body) in cases.iter().zip(&bodies) {
            let Some(test) = case.test else {
                continue;
            };
            let tested = self.value(test)?;
            let switched = self.builder.build_load(llvm, place, "switched")?;
            let equal = self.equal(ty, switched, tested, true)?;
            self.release(tested, ty)?;
            let next = self.context.append_basic_block(function, "next");
            self.builder.build_conditional_branch(equal, body, next)?;
            self.builder.position_at_end(next);
        }
        let default = cases.iter().position(|case| case.test.is_none());
        let unmatched = default.map_or(after, |index| bodies[index]);
        self.builder.build_unconditional_branch(unmatched)?;

        self.breakables.push(Breakable {
            next: None,
            end,
            depth,
        });
        for (index, case) in cases.iter().enumerate() {
            self.builder.position_at_end(bodies[index]);
            self.enter();
            for &stmt in &case.body {
                self.stmt(stmt)?;
            }
            self.leave()?;
            if !self.ended() {
                let following = bodies.get(index + 1).copied().unwrap_or(after);
                self.builder.build_unconditional_branch(following)?;
            }
        }
        self.breakables.pop();

        self.builder.position_at_end(after);
        self.leave()?;
        self.builder.build_unconditional_branch(end)?;
        self.builder.position_at_end(end);
        Ok(())
    }
}
