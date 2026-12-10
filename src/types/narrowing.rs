//! What a function's code has shown about its values: which variables
//! and fields are not `null` at one point, which type of its union each
//! holds, what shows it, and what ends it.

use std::collections::{HashMap, HashSet};

use crate::names::{Definition, Global, VariableId};
use crate::syntax::{
    Argument, AssignOp, BinaryOp, CatchHandler, Expr, ExprId, FunctionBody, FunctionId, ItemKind,
    PostfixOp, Property, PropertyName, Stmt, StmtId, UnaryOp,
};

use super::checker::{Body, Checker};
use super::ty::{Type, Union};
use crate::diagnostic::{Diagnostic, ErrorName};
use crate::flow::Source;
use crate::path::Path;

/// One thing the code has shown about what a path holds.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct Fact {
    pub path: Path,
    pub shows: Shows,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Shows {
    /// A variable declared without a value has been given one. Nothing
    /// ends this.
    // basics #variables
    Given,
    NotNull,
    /// The value is `null`, which rules out everything else it can be.
    Null,
    /// The value in a union is of this type.
    Is(Type),
    /// The value in a union is of another type than this.
    IsNot(Type),
    /// The value in a set of strings is the string with this number.
    IsString(u32),
    /// The value in a set of strings is another string than the one with
    /// this number.
    IsNotString(u32),
}

impl Fact {
    fn not_null(path: Path) -> Self {
        let shows = Shows::NotNull;
        Self { path, shows }
    }
}

/// What is known at one point.
pub(super) type Known = HashSet<Fact>;

/// What a condition shows about the paths in it.
#[derive(Debug, Default)]
pub(super) struct Shown {
    pub when_true: Vec<Fact>,
    pub when_false: Vec<Fact>,
    /// Each path a check of the condition is about, with the type of the
    /// value checked.
    checked: Vec<(Path, Type)>,
}

impl Shown {
    /// What the condition shows with a `!` before it.
    fn reversed(self) -> Self {
        Self {
            when_true: self.when_false,
            when_false: self.when_true,
            checked: self.checked,
        }
    }
}

/// What a piece of code can change when it runs. Each path is written
/// from its first name.
#[derive(Debug, Default)]
struct Changes {
    /// Given a new value.
    assigned: Vec<Path>,
    /// Lent to a function, which can give its fields new values.
    lent: Vec<Path>,
    /// Changed somewhere inside, through a name for a borrowed result.
    through: Vec<Through>,
}

/// A change made through a name for a borrowed result.
// ownership #3
#[derive(Debug)]
struct Through {
    /// The place that is changed, as the code writes it.
    written: Path,
    /// What the name borrows from, written from its first name.
    source: Path,
    /// Whether the place is given a new value. When not, its fields can
    /// be.
    is_assigned: bool,
}

impl Changes {
    fn is_empty(&self) -> bool {
        self.assigned.is_empty() && self.lent.is_empty() && self.through.is_empty()
    }

    /// Whether what `path`, written from its first name, holds can differ
    /// after the changes.
    fn reach(&self, path: &Path) -> bool {
        let assigned = self.assigned.iter().any(|outer| path.is_within(outer));
        let lent = |outer: &Path| path.is_within(outer) && path.fields.len() > outer.fields.len();
        let mut through = self.through.iter().map(|through| &through.source);
        assigned || self.lent.iter().any(lent) || through.any(lent)
    }

    /// Whether the changes are to `path`, written from its first name, to
    /// what it is a part of or to a part of it.
    fn touch(&self, path: &Path) -> bool {
        let through = self.through.iter().map(|through| &through.source);
        let mut changed = self.assigned.iter().chain(&self.lent).chain(through);
        changed.any(|other| path.is_within(other) || other.is_within(path))
    }

    /// Whether what `written` holds can differ after the changes. It is
    /// written from a name for a borrowed result, which borrows from
    /// `source`. A change through that same name is to a place that is
    /// known, and any other is taken to be to the same object.
    // ownership #3
    fn reach_result(&self, written: &Path, source: &Path) -> bool {
        let touches = |other: &Path| source.is_within(other) || other.is_within(source);
        let mut changed = self.assigned.iter().chain(&self.lent);
        let mut through = self.through.iter();
        changed.any(touches)
            || through.any(|through| {
                let by = &through.written;
                if by.root != written.root {
                    touches(&through.source)
                } else if through.is_assigned {
                    written.is_within(by)
                } else {
                    written.is_within(by) && written.fields.len() > by.fields.len()
                }
            })
    }
}

impl Checker<'_> {
    /// The path an expression names, when it names one.
    pub(super) fn path(&self, id: ExprId) -> Option<Path> {
        Path::named_by(self.tree, self.names, &self.methods_called, id)
    }

    // ownership #2
    pub(super) fn lent_path(&self, id: ExprId) -> Option<Path> {
        Path::held_by(self.tree, self.names, &self.methods_called, id)
    }

    /// The path of the place `id` reads its value from, where a call's
    /// result stands for a place too.
    // ownership #3
    pub(super) fn read_path(&self, id: ExprId) -> Option<Path> {
        Path::read_by(self.tree, self.names, &self.methods_called, id)
    }

    /// The places `path` can name, each written from the variable its
    /// object was first named with: after `const home = user.home`,
    /// `home.city` is `user.home.city`. A change through one name is a
    /// change for every name of the same object.
    // ownership #1
    pub(super) fn first_names(&self, path: &Path) -> Vec<Source> {
        // A `const` further down, in a loop that is looked through before
        // it is checked, has no type yet and is taken for a second name.
        let is_second_name = |name: VariableId| {
            let declared = self.variables.get(&name);
            // ownership #3
            // A result its function owns is an object apart from what the
            // function was passed.
            let result_of = self.flows.named_result_of(name);
            let apart = result_of
                .is_some_and(|function| matches!(self.borrowed_results.get(&function), Some(None)));
            !apart && declared.is_none_or(|&ty| self.holds_object(ty))
        };
        self.flows.sources(path, is_second_name)
    }

    /// Records that `path` is given a new value.
    fn assigned(&self, changes: &mut Changes, path: &Path) {
        self.changed(changes, path, true);
    }

    /// Records that the fields of what `path` holds can be given new
    /// values.
    fn lent_out(&self, changes: &mut Changes, path: &Path) {
        self.changed(changes, path, false);
    }

    fn changed(&self, changes: &mut Changes, path: &Path, is_assigned: bool) {
        for place in self.first_names(path) {
            if !place.exact {
                changes.through.push(Through {
                    written: path.clone(),
                    source: place.path,
                    is_assigned,
                });
            } else if is_assigned {
                changes.assigned.push(place.path);
            } else {
                changes.lent.push(place.path);
            }
        }
    }

    /// Whether the changes can make what `path` holds differ.
    fn reached(&self, changes: &Changes, path: &Path) -> bool {
        let mut places = self.first_names(path).into_iter();
        places.any(|place| {
            if place.exact {
                changes.reach(&place.path)
            } else {
                changes.reach_result(path, &place.path)
            }
        })
    }

    /// Whether the changes can make `fact` untrue.
    fn ends(&self, changes: &Changes, fact: &Fact) -> bool {
        fact.shows != Shows::Given && self.reached(changes, &fact.path)
    }

    /// Forgets what a new value for `path` makes untrue.
    fn forget_within(&self, body: &mut Body, path: &Path) {
        let mut changes = Changes::default();
        self.assigned(&mut changes, path);
        body.known.retain(|fact| !self.ends(&changes, fact));
    }

    /// Whether working out any of `exprs` can change what `path` holds.
    // ownership #5
    pub(super) fn can_change(&self, exprs: impl IntoIterator<Item = ExprId>, path: &Path) -> bool {
        let mut changes = Changes::default();
        for expr in exprs {
            self.changes_in_expr(expr, &mut changes);
        }
        self.reached(&changes, path)
    }

    /// Whether working out any of `exprs` can change what `path` holds or
    /// any part of it.
    // ownership #5
    pub(super) fn can_change_within(
        &self,
        exprs: impl IntoIterator<Item = ExprId>,
        path: &Path,
    ) -> bool {
        let mut changes = Changes::default();
        for expr in exprs {
            self.changes_in_expr(expr, &mut changes);
        }
        let mut places = self.first_names(path).into_iter();
        places.any(|place| changes.touch(&place.path))
    }

    /// A path as the program writes it: `user.nickname`.
    pub(super) fn path_text(&self, id: ExprId) -> Option<String> {
        match self.tree.expr(id) {
            Expr::Name(symbol) => Some(self.tree.text(*symbol).to_owned()),
            Expr::Member {
                object,
                name,
                optional: false,
            } => {
                let object = self.path_text(*object)?;
                Some(format!("{object}.{}", self.tree.text(name.symbol)))
            }
            _ => None,
        }
    }

    /// The type that reading `id` gives where it stands. `declared` is the
    /// type of the variable or the field it names.
    // types #optional, types #union-types
    pub(super) fn narrowed(&mut self, body: &Body, id: ExprId, declared: Type) -> Type {
        let Some(path) = self.path(id) else {
            return declared;
        };
        let knows = |shows: Shows| {
            let path = path.clone();
            body.known.contains(&Fact { path, shows })
        };
        let Type::Optional(optional) = self.resolve(declared) else {
            return self.left_by_checks(declared, knows);
        };
        let inside = self.optionals.inner(optional);
        if knows(Shows::NotNull) {
            return self.left_by_checks(inside, knows);
        }
        // An object is read in the place that keeps it, and what is left
        // of a union has no place of its own inside a `T?`.
        if self.holds_object(inside) {
            return declared;
        }
        match self.left_by_checks(inside, knows) {
            left if left == inside => declared,
            left => self.optional(left),
        }
    }

    /// What the checks leave of the type `ty`, a union or a set of strings,
    /// where `knows` says what they have shown about the value.
    // types #union-types
    fn left_by_checks(&mut self, ty: Type, knows: impl Fn(Shows) -> bool + Copy) -> Type {
        let strings = self
            .set_in(ty)
            .map(|set| (Type::StringSet(set), self.strings_left(set, knows)));
        match (self.resolve(ty), strings) {
            (Type::StringSet(_), Some((_, strings))) => strings.left.unwrap_or(ty),
            (Type::Union(union), strings) => {
                let is_one = strings.map(|(set, strings)| (set, strings.is_one));
                let kept = self.members_kept(union, is_one, knows);
                self.union_narrowed(union, |member| match strings {
                    _ if !kept.contains(&member) => None,
                    Some((set, strings)) if set == member => strings.left,
                    _ => Some(member),
                })
            }
            _ => ty,
        }
    }

    /// The types of `union` that the checks leave. `strings` is its set of
    /// strings, with whether a check has shown the value to be one of
    /// them.
    fn members_kept(
        &self,
        union: Union,
        strings: Option<(Type, bool)>,
        knows: impl Fn(Shows) -> bool,
    ) -> Vec<Type> {
        let is = |member: Type| match strings {
            Some((set, true)) if set == member => true,
            _ => knows(Shows::Is(member)),
        };
        let members = self.unions.members(union);
        let is_one = members.iter().any(|&member| is(member));
        let left = |member: &Type| !knows(Shows::IsNot(*member)) && (!is_one || is(*member));
        members.iter().copied().filter(left).collect()
    }

    /// What the checks rule out of the type `ty`, a union or a set of
    /// strings: each type and each string the value can no longer be.
    fn ruled_out(&self, ty: Type, knows: impl Fn(Shows) -> bool + Copy) -> HashSet<Shows> {
        let mut ruled_out = HashSet::new();
        let ty = self.without_null(ty);
        let set = self.set_in(ty);
        let is_null = knows(Shows::Null);
        let mut is_one_string = false;
        if let Some(set) = set {
            let (gone, is_one) = self.strings_ruled_out(set, knows);
            is_one_string = is_one;
            ruled_out.extend(gone.into_iter().map(Shows::IsNotString));
        }
        if let Type::Union(union) = ty {
            let strings = set.map(|set| (Type::StringSet(set), is_one_string));
            let kept = match is_null {
                true => Vec::new(),
                false => self.members_kept(union, strings, knows),
            };
            let members = self.unions.members(union).iter();
            let gone = members.filter(|member| !kept.contains(member));
            ruled_out.extend(gone.map(|&member| Shows::IsNot(member)));
        }
        ruled_out
    }

    /// What holds where one of two conditions does: what both show, and
    /// what both rule out of a path, as `v === "a" || v === "b"` rules out
    /// every other string. `checked` has the type of each path a check is
    /// about.
    // types #union-types
    fn shown_by_either(
        &self,
        first: Vec<Fact>,
        second: &[Fact],
        checked: &[(Path, Type)],
    ) -> Vec<Fact> {
        let about_each_path = |facts: &[Fact]| {
            let mut shown: HashMap<Path, HashSet<Shows>> = HashMap::new();
            for fact in facts {
                let about_path = shown.entry(fact.path.clone()).or_default();
                about_path.insert(fact.shows);
            }
            shown
        };
        let (first_about, second_about) = (about_each_path(&first), about_each_path(second));
        let mut shown = first;
        shown.retain(|fact| {
            let about_path = second_about.get(&fact.path);
            about_path.is_some_and(|shown| shown.contains(&fact.shows))
        });
        for (path, ty) in checked {
            let (Some(of_first), Some(of_second)) = (first_about.get(path), second_about.get(path))
            else {
                continue;
            };
            let gone_by_first = self.ruled_out(*ty, |shows| of_first.contains(&shows));
            if gone_by_first.is_empty() {
                continue;
            }
            let gone_by_second = self.ruled_out(*ty, |shows| of_second.contains(&shows));
            for &shows in gone_by_first.intersection(&gone_by_second) {
                // Both sides showing it as it is put it there above.
                if !(of_first.contains(&shows) && of_second.contains(&shows)) {
                    let path = path.clone();
                    shown.push(Fact { path, shows });
                }
            }
        }
        shown
    }

    /// The type of a value that is asked whether it is `null`: its type
    /// with `null` where its variable or its field is declared with it,
    /// whatever has been shown, so that asking again is not an error.
    // types #optional
    pub(super) fn value_before_null_check(&mut self, body: &mut Body, id: ExprId) -> Type {
        let not_null = |shows| shows == Shows::NotNull;
        self.without(body, id, not_null, |checker, body| checker.value(body, id))
    }

    /// The type of a value that is asked which type of its union it
    /// holds: the union, whichever type it has been shown to hold, so
    /// that asking again is not an error.
    // types #union-types
    pub(super) fn value_before_check(&mut self, body: &mut Body, id: ExprId) -> Type {
        self.before_check(body, id, |checker, body| checker.value(body, id))
    }

    /// The type of the argument `id` as a function is lent it for a
    /// parameter of type `expected`, which holds an object, or `null`, or
    /// one of the objects of a union. Where the place the argument names
    /// is declared as the parameter is, the function is lent that place,
    /// whatever has been shown about what it holds.
    // ownership #2
    pub(super) fn lent_value(&mut self, body: &mut Body, id: ExprId, expected: Type) -> Type {
        let about_value = |shows| shows != Shows::Given;
        let declared = self.without(body, id, about_value, |checker, body| {
            checker.value_for(body, id, Some(expected))
        });
        let expected = self.resolve(expected);
        let not_null = self.before_check(body, id, |checker, body| {
            checker.narrowed(body, id, declared)
        });
        let narrowed = self.narrowed(body, id, declared);
        let fits = |ty: &Type| self.resolve(*ty) == expected;
        let lent = [declared, not_null].into_iter().find(fits);
        let lent = lent.unwrap_or(narrowed);
        self.exprs.insert(id, lent);
        lent
    }

    /// Runs `check` with nothing known about which type of its union the
    /// value of `id` holds.
    // types #union-types
    pub(super) fn before_check<R>(
        &mut self,
        body: &mut Body,
        id: ExprId,
        check: impl FnOnce(&mut Self, &mut Body) -> R,
    ) -> R {
        let which_type = |shows| {
            let which_string = matches!(shows, Shows::IsString(_) | Shows::IsNotString(_));
            which_string || matches!(shows, Shows::Is(_) | Shows::IsNot(_))
        };
        self.without(body, id, which_type, check)
    }

    /// Runs `check` without the facts about the path `id` names that
    /// `left_out` picks.
    fn without<R>(
        &mut self,
        body: &mut Body,
        id: ExprId,
        left_out: fn(Shows) -> bool,
        check: impl FnOnce(&mut Self, &mut Body) -> R,
    ) -> R {
        let Some(path) = self.path(id) else {
            return check(self, body);
        };
        let is_left_out = |fact: &Fact| fact.path == path && left_out(fact.shows);
        let shown: Vec<Fact> = body
            .known
            .iter()
            .filter(|fact| is_left_out(fact))
            .cloned()
            .collect();
        body.known.retain(|fact| !is_left_out(fact));
        let result = check(self, body);
        body.known.extend(shown);
        result
    }

    /// The part of `known` that nothing ends: that a variable has been
    /// given a value, and what was shown about the value of a `const`.
    pub(super) fn lasting(&self, known: &Known) -> Known {
        let lasts = |fact: &&Fact| {
            let is_const = self.names.variable(fact.path.root).is_const;
            fact.shows == Shows::Given || (is_const && fact.path.fields.is_empty())
        };
        known.iter().filter(lasts).cloned().collect()
    }

    /// Records that `path`, declared as `declared`, now holds the value of
    /// the expression `value`.
    // types #optional, types #union-types
    pub(super) fn given(&self, body: &mut Body, path: Option<Path>, declared: Type, value: ExprId) {
        let Some(path) = path else {
            return;
        };
        self.forget_within(body, &path);
        // basics #variables
        // objects #classes
        // A constructor gives the fields of `this` their values one by
        // one.
        if path.fields.len() <= 1 && self.unset.contains(&path.root) {
            let shows = Shows::Given;
            let path = path.clone();
            body.known.insert(Fact { path, shows });
        }
        let found = self.exprs.get(&value).map(|&ty| self.resolve(ty));
        let found = match found {
            None | Some(Type::Optional(_) | Type::Null | Type::Error) => return,
            Some(found) => found,
        };
        if let Type::Union(union) = self.without_null(declared)
            && let Some(member) = self.unions.member_for(union, found)
        {
            let shows = Shows::Is(member);
            let path = path.clone();
            body.known.insert(Fact { path, shows });
        }
        if matches!(self.resolve(declared), Type::Optional(_)) {
            body.known.insert(Fact::not_null(path));
        }
    }

    /// Records that `path` was given a value where it held `null`.
    /// `never_null` is whether that value is never `null` itself.
    // types #optional
    pub(super) fn given_if_null(&self, body: &mut Body, path: Option<Path>, never_null: bool) {
        let Some(path) = path else {
            return;
        };
        self.forget_within(body, &path);
        if never_null {
            body.known.insert(Fact::not_null(path));
        }
    }

    /// Records that a call was given `args`. The function can change the
    /// fields of each object it is lent.
    // ownership #5
    pub(super) fn lent(
        &self,
        body: &mut Body,
        callee: ExprId,
        function: FunctionId,
        args: &[Argument],
    ) {
        let mut changes = Changes::default();
        self.changes_in_call(callee, function, args, &mut changes);
        body.known.retain(|fact| !self.ends(&changes, fact));
    }

    /// The function of the file that a call of `callee` runs: one it
    /// names, the constructor of the class it names, or the method that
    /// an earlier reading of the file found for it.
    // objects #classes
    fn called(&self, callee: ExprId) -> Option<FunctionId> {
        let named = self.names.function_called(callee);
        let made = match self.names.definition(callee) {
            Some(Definition::Item(class)) => self.names.constructor(self.tree, class),
            _ => None,
        };
        // objects #interfaces-with-methods
        // What an earlier reading found comes first: it is the copy of a
        // function that the call runs.
        self.flows.method(callee).or(named).or(made)
    }

    /// Records that a function a parameter holds was called with `args`.
    /// It can change the fields of each object it is lent.
    // ownership #6
    pub(super) fn lent_to_callback(&self, body: &mut Body, args: &[Argument]) {
        let mut changes = Changes::default();
        for path in args.iter().filter_map(|arg| self.lent_path(arg.value)) {
            self.lent_out(&mut changes, &path);
        }
        body.known.retain(|fact| !self.ends(&changes, fact));
    }

    /// Records that a method of the library has changed the object that
    /// `object` names: what the checks showed of it and of what is in it
    /// may no longer hold.
    // types #arrays-map-and-set
    pub(super) fn changed_in_place(&self, body: &mut Body, object: ExprId) {
        let Some(path) = self.lent_path(object) else {
            return;
        };
        let mut changes = Changes::default();
        self.lent_out(&mut changes, &path);
        body.known.retain(|fact| !self.ends(&changes, fact));
    }

    /// Records that `function`, the closure written after the `catch`
    /// that ends `catch`, may have run: what it gives a new value or
    /// changes is no longer what the checks showed.
    // errors #catch-deal-with-it-here
    pub(super) fn handler_ran(&self, body: &mut Body, catch: ExprId, function: FunctionId) {
        let mut changes = Changes::default();
        let (given, changed) = self.changed_by_closure(catch, function);
        for path in given {
            self.assigned(&mut changes, &path);
        }
        for path in changed {
            self.lent_out(&mut changes, &path);
        }
        body.known.retain(|fact| !self.ends(&changes, fact));
    }

    /// Records what a call of `function` with `args` can change, where
    /// `callee` is what the call names.
    fn changes_in_call(
        &self,
        callee: ExprId,
        function: FunctionId,
        args: &[Argument],
        changes: &mut Changes,
    ) {
        for path in self.changed_by(callee, function, args) {
            self.lent_out(changes, &path);
        }
        // objects #classes
        // A method is passed the object it is called on.
        if let Expr::Member { object, .. } = self.tree.expr(callee)
            && let Some((this, _)) = self.names.receiver_parameter(self.tree, function)
            && self.flows.changes_in(callee, function, this)
            && let Some(path) = self.lent_path(*object)
        {
            self.lent_out(changes, &path);
        }
        // ownership #6
        // The call runs the closure itself, and each one it is passed.
        let passed = args
            .iter()
            .filter_map(|arg| self.names.function_passed(self.tree, arg.value));
        for closure in passed.chain([function]) {
            let (given, changed) = self.changed_by_closure(callee, closure);
            for path in given {
                self.assigned(changes, &path);
            }
            for path in changed {
                self.lent_out(changes, &path);
            }
        }
    }

    /// The paths of the arguments whose objects a call of `function` can
    /// change. A function that only reads a parameter leaves what the
    /// caller has checked as it is.
    // ownership #5
    fn changed_by<'a>(
        &'a self,
        callee: ExprId,
        function: FunctionId,
        args: &'a [Argument],
    ) -> impl Iterator<Item = Path> + 'a {
        let changed = args
            .iter()
            .enumerate()
            .filter(move |(param, _)| self.flows.changes_in(callee, function, *param));
        let sides = changed.flat_map(|(_, argument)| self.picked_from(argument.value));
        sides.filter_map(|side| self.read_path(side))
    }

    /// Reports a read of a variable that was declared without a value
    /// and may not have been given one where `id` reads it.
    // basics #variables
    pub(super) fn check_given(&mut self, body: &Body, id: ExprId) {
        let Some(Definition::Variable(variable)) = self.names.definition(id) else {
            return;
        };
        let shows = Shows::Given;
        let path = Path::variable(variable);
        if !self.unset.contains(&variable) || body.known.contains(&Fact { path, shows }) {
            return;
        }
        let declared = self.names.variable(variable).name;
        let name = self.tree.text(declared.symbol);
        let diagnostic = Diagnostic::new(
            ErrorName::UsedBeforeAssigned,
            format!("`{name}` may have no value here"),
            self.tree.expr_span(id),
            "read here".to_owned(),
        )
        .with_secondary(declared.span, "declared without a value".to_owned())
        .with_help(format!(
            "give `{name}` a value on every way to this line, or where it is declared"
        ));
        self.diagnostics.push(diagnostic);
    }

    /// Forgets, in front of a loop, what any part of the loop can change:
    /// each part can run after all the others have. Returns what is still
    /// known, which holds at every point of the loop and after it.
    // ownership #5
    pub(super) fn before_loop(
        &self,
        body: &mut Body,
        parts: &[Option<ExprId>],
        inner: StmtId,
    ) -> Known {
        let mut changes = Changes::default();
        for &part in parts.iter().flatten() {
            self.changes_in_expr(part, &mut changes);
        }
        self.changes_in_stmt(inner, &mut changes);
        body.known.retain(|fact| !self.ends(&changes, fact));
        body.known.clone()
    }

    /// Forgets, in front of the cases of a `switch`, what working out
    /// their values can change. Returns what is still known, which holds
    /// where a case starts from the top.
    // ownership #5
    pub(super) fn before_cases(&self, body: &mut Body, tests: &[ExprId]) -> Known {
        let mut changes = Changes::default();
        for &test in tests {
            self.changes_in_expr(test, &mut changes);
        }
        body.known.retain(|fact| !self.ends(&changes, fact));
        body.known.clone()
    }

    /// What `condition` shows once it has been worked out.
    // types #optional, types #union-types
    pub(super) fn shown(&mut self, condition: ExprId) -> Shown {
        let kept = self.shown_by_sides.remove(&condition);
        kept.unwrap_or_else(|| self.shown_by(condition))
    }

    /// Keeps what the `&&` or `||` at `id` shows, from what its `left`
    /// side shows, for the code around it to ask for. In a long chain each
    /// operator is then worked out once, from the one inside it.
    pub(super) fn keep_shown(&mut self, id: ExprId, op: BinaryOp, left: Shown, right: ExprId) {
        let right_shown = self.shown(right);
        let shown = self.shown_by_sides(op, left, right, right_shown);
        self.shown_by_sides.insert(id, shown);
    }

    /// The path a check on the value of `id` is about: the one the
    /// expression names, or the one it gives a new value, since
    /// `(line = next()) !== null` is a check on what `line` holds from
    /// then on.
    pub(super) fn checked_path(&self, id: ExprId) -> Option<Path> {
        match self.tree.expr(id) {
            Expr::Assign { target, .. } => self.path(*target),
            _ => self.path(id),
        }
    }

    /// The assignment whose value one side of a check asks about: the
    /// side itself, or what it reads a field of or takes the `typeof`, as
    /// in `(shape = next()).kind === "circle"`.
    fn assignment_checked(&self, id: ExprId) -> Option<ExprId> {
        match self.tree.expr(id) {
            Expr::Assign { .. } => Some(id),
            Expr::Member { object: value, .. }
            | Expr::Unary {
                op: UnaryOp::Typeof,
                operand: value,
            } => self.assignment_checked(*value),
            _ => None,
        }
    }

    /// Drops from what `left === right` shows the facts that working out
    /// the two sides ends. A fact about the path one side assigns holds
    /// for the value given there, so only the other side's changes after
    /// it count.
    fn still_shown(&self, left: ExprId, right: ExprId, facts: &mut Vec<Fact>) {
        let changes_in = |id: ExprId| {
            let mut changes = Changes::default();
            self.changes_in_expr(id, &mut changes);
            changes
        };
        let assigns = |id: ExprId, path: &Path| {
            let assignment = self.assignment_checked(id);
            assignment.and_then(|id| self.checked_path(id)).as_ref() == Some(path)
        };
        let (by_left, by_right) = (changes_in(left), changes_in(right));
        facts.retain(|fact| {
            if assigns(right, &fact.path) {
                return true;
            }
            let after_left = assigns(left, &fact.path) || !self.reached(&by_left, &fact.path);
            after_left && !self.reached(&by_right, &fact.path)
        });
    }

    /// What a `switch` on `subject` shows where the case for the value
    /// `test` starts, and where that case is passed over. `tests` are the
    /// values of all the cases, which are worked out on the way and can
    /// change what the paths hold.
    // basics #switch
    pub(super) fn shown_by_case(&self, subject: ExprId, test: ExprId, tests: &[ExprId]) -> Shown {
        let mut shown = self.shown_by_equal(subject, test);
        let mut changes = Changes::default();
        for &test in tests {
            self.changes_in_expr(test, &mut changes);
        }
        shown
            .when_true
            .retain(|fact| !self.reached(&changes, &fact.path));
        shown
            .when_false
            .retain(|fact| !self.reached(&changes, &fact.path));
        shown
    }

    fn shown_by(&self, id: ExprId) -> Shown {
        match self.tree.expr(id) {
            Expr::Binary {
                op: op @ (BinaryOp::Equal | BinaryOp::NotEqual),
                left,
                right,
            } => {
                let mut shown = self.shown_by_equal(*left, *right);
                self.still_shown(*left, *right, &mut shown.when_true);
                self.still_shown(*left, *right, &mut shown.when_false);
                if *op == BinaryOp::NotEqual {
                    shown.reversed()
                } else {
                    shown
                }
            }
            Expr::Binary {
                op: op @ (BinaryOp::And | BinaryOp::Or),
                left,
                right,
            } => {
                let (left, right_shown) = (self.shown_by(*left), self.shown_by(*right));
                self.shown_by_sides(*op, left, *right, right_shown)
            }
            // objects #classes
            Expr::Binary {
                op: BinaryOp::Instanceof,
                left,
                ..
            } => {
                let asked = self.instance_checks.get(&id).copied();
                match (self.checked_path(*left), asked) {
                    (Some(path), Some(asked)) => {
                        let is = Fact {
                            path: path.clone(),
                            shows: Shows::Is(asked),
                        };
                        let shows = Shows::IsNot(asked);
                        Shown {
                            when_true: vec![is],
                            when_false: vec![Fact { path, shows }],
                            checked: Vec::new(),
                        }
                    }
                    _ => Shown::default(),
                }
            }
            Expr::Unary {
                op: UnaryOp::Not,
                operand,
            } => self.shown_by(*operand).reversed(),
            // types #conditions
            Expr::Name(_) | Expr::Member { .. } => {
                if let Some(shown) = self.shown_by_boolean_field(id) {
                    return shown;
                }
                Shown {
                    when_true: self.path(id).map(Fact::not_null).into_iter().collect(),
                    ..Shown::default()
                }
            }
            _ => Shown::default(),
        }
    }

    /// What `left op right` shows, where `op` is `&&` or `||`, from what
    /// its two sides show.
    fn shown_by_sides(
        &self,
        op: BinaryOp,
        mut left: Shown,
        right: ExprId,
        right_shown: Shown,
    ) -> Shown {
        // The right side is worked out after the left, and what it
        // changes is no longer what the left side showed.
        let mut after_left = Changes::default();
        self.changes_in_expr(right, &mut after_left);
        if !after_left.is_empty() {
            left.when_true
                .retain(|fact| !self.reached(&after_left, &fact.path));
            left.when_false
                .retain(|fact| !self.reached(&after_left, &fact.path));
        }
        let right = right_shown;
        let both = |mut first: Vec<Fact>, second: Vec<Fact>| {
            for fact in second {
                if !first.contains(&fact) {
                    first.push(fact);
                }
            }
            first
        };
        let mut checked = left.checked;
        for (path, ty) in right.checked {
            if checked.iter().all(|(earlier, _)| *earlier != path) {
                checked.push((path, ty));
            }
        }
        let either = |first, second: Vec<Fact>| self.shown_by_either(first, &second, &checked);
        let (when_true, when_false) = if op == BinaryOp::And {
            (
                both(left.when_true, right.when_true),
                either(left.when_false, right.when_false),
            )
        } else {
            (
                either(left.when_true, right.when_true),
                both(left.when_false, right.when_false),
            )
        };
        Shown {
            when_true,
            when_false,
            checked,
        }
    }

    /// What `left === right` shows.
    // types #optional
    fn shown_by_equal(&self, left: ExprId, right: ExprId) -> Shown {
        if let Some(shown) = self.shown_by_typeof(left, right) {
            return shown;
        }
        let not_null = |id: ExprId| self.checked_path(id).map(Fact::not_null);
        let null = |id: ExprId| {
            let shows = Shows::Null;
            self.checked_path(id).map(|path| Fact { path, shows })
        };
        let never_null = |id: ExprId| {
            let ty = self.exprs.get(&id).map(|&ty| self.resolve(ty));
            ty.is_some_and(|ty| !matches!(ty, Type::Optional(_) | Type::Null | Type::Error))
        };
        let (mut when_true, mut when_false) = (Vec::new(), Vec::new());
        match (self.tree.expr(left), self.tree.expr(right)) {
            (_, Expr::Null) => {
                when_true.extend(null(left));
                when_false.extend(not_null(left));
            }
            (Expr::Null, _) => {
                when_true.extend(null(right));
                when_false.extend(not_null(right));
            }
            // What is equal to a value that is never `null` is not `null`.
            _ => {
                when_true.extend(not_null(left).filter(|_| never_null(right)));
                when_true.extend(not_null(right).filter(|_| never_null(left)));
                for (value, other) in [(left, right), (right, left)] {
                    if let Some((path, string)) = self.shown_by_equal_to_string(value, other) {
                        let fact = |shows| Fact {
                            path: path.clone(),
                            shows,
                        };
                        when_true.push(fact(Shows::IsString(string)));
                        when_false.push(fact(Shows::IsNotString(string)));
                        continue;
                    }
                    let Some((path, equal, differ)) = self.shown_by_equal_in_union(value, other)
                    else {
                        continue;
                    };
                    let fact = |shows| Fact {
                        path: path.clone(),
                        shows,
                    };
                    when_true.push(fact(equal));
                    when_false.extend(differ.map(fact));
                }
            }
        }
        let checked = [left, right].into_iter().filter_map(|value| {
            let ty = *self.exprs.get(&value)?;
            Some((self.checked_path(value)?, ty))
        });
        Shown {
            when_true,
            when_false,
            checked: checked.collect(),
        }
    }

    /// What `id` shows as a condition when it is the `true` or `false`
    /// that tells the two objects of a union apart.
    // types #union-types
    fn shown_by_boolean_field(&self, id: ExprId) -> Option<Shown> {
        let (value, when_true, when_false) = self.asked_by_boolean_field(id)?;
        let path = self.path(value)?;
        let facts = |shown: Vec<Shows>| {
            let facts = shown.into_iter().map(|shows| Fact {
                path: path.clone(),
                shows,
            });
            facts.collect()
        };
        Some(Shown {
            when_true: facts(when_true),
            when_false: facts(when_false),
            checked: vec![(path.clone(), *self.exprs.get(&value)?)],
        })
    }

    /// What `left === right` shows when one side asks which type of its
    /// union a path holds, and the other is the string for one.
    // types #union-types
    fn shown_by_typeof(&self, left: ExprId, right: ExprId) -> Option<Shown> {
        let asked = self.asked_which_type(left, right);
        let (value, equal, differ) = asked.or_else(|| self.asked_which_type(right, left))?;
        let path = self.checked_path(value)?;
        let facts = |shown: Vec<Shows>| {
            let facts = shown.into_iter().map(|shows| Fact {
                path: path.clone(),
                shows,
            });
            facts.collect()
        };
        Some(Shown {
            when_true: facts(equal),
            when_false: facts(differ),
            checked: vec![(path.clone(), *self.exprs.get(&value)?)],
        })
    }

    fn changes_in_stmt(&self, id: StmtId, changes: &mut Changes) {
        match self.tree.stmt(id) {
            Stmt::Error
            | Stmt::Empty
            | Stmt::Break
            | Stmt::Continue
            | Stmt::Import(_)
            | Stmt::ExportList { .. } => {}
            Stmt::Expr(expr) => self.changes_in_expr(*expr, changes),
            Stmt::Block(stmts) | Stmt::Unsafe(stmts) => {
                for &stmt in stmts {
                    self.changes_in_stmt(stmt, changes);
                }
            }
            Stmt::Item(item) => {
                if let ItemKind::Variable { declarators, .. } = &item.kind {
                    for init in declarators.iter().filter_map(|declarator| declarator.init) {
                        self.changes_in_expr(init, changes);
                    }
                }
            }
            Stmt::If {
                condition,
                then,
                otherwise,
            } => {
                self.changes_in_expr(*condition, changes);
                self.changes_in_stmt(*then, changes);
                if let Some(otherwise) = otherwise {
                    self.changes_in_stmt(*otherwise, changes);
                }
            }
            Stmt::For {
                init,
                condition,
                step,
                body,
            } => {
                if let Some(init) = init {
                    self.changes_in_stmt(*init, changes);
                }
                for &part in [condition, step].into_iter().flatten() {
                    self.changes_in_expr(part, changes);
                }
                self.changes_in_stmt(*body, changes);
            }
            Stmt::ForOf { iterable, body, .. } => {
                self.changes_in_expr(*iterable, changes);
                self.changes_in_stmt(*body, changes);
            }
            Stmt::While { condition, body } | Stmt::DoWhile { body, condition } => {
                self.changes_in_expr(*condition, changes);
                self.changes_in_stmt(*body, changes);
            }
            Stmt::Switch { subject, cases } => {
                self.changes_in_expr(*subject, changes);
                for case in cases {
                    if let Some(test) = case.test {
                        self.changes_in_expr(test, changes);
                    }
                    for &stmt in &case.body {
                        self.changes_in_stmt(stmt, changes);
                    }
                }
            }
            Stmt::Return(value) => {
                if let Some(value) = value {
                    self.changes_in_expr(*value, changes);
                }
            }
        }
    }

    fn changes_in_expr(&self, id: ExprId, changes: &mut Changes) {
        match self.tree.expr(id) {
            Expr::Error
            | Expr::Name(_)
            | Expr::This
            | Expr::Null
            | Expr::Bool(_)
            | Expr::Number(_)
            | Expr::String(_) => {}
            Expr::Template { values, .. } => {
                for &value in values {
                    self.changes_in_expr(value, changes);
                }
            }
            Expr::Array(elements) => {
                for element in elements {
                    self.changes_in_expr(element.value, changes);
                }
            }
            Expr::Object(properties) => {
                for property in properties {
                    match &property.node {
                        Property::Field { name, value } => {
                            if let PropertyName::Computed(name) = name {
                                self.changes_in_expr(*name, changes);
                            }
                            self.changes_in_expr(*value, changes);
                        }
                        Property::Spread(value) => self.changes_in_expr(*value, changes),
                        Property::Shorthand { .. } => {}
                        Property::Method { function, .. } => {
                            self.changes_in_function(*function, changes);
                        }
                    }
                }
            }
            Expr::Function(function) => self.changes_in_function(*function, changes),
            Expr::Unary {
                op: UnaryOp::Increment | UnaryOp::Decrement,
                operand,
            }
            | Expr::Postfix {
                op: PostfixOp::Increment | PostfixOp::Decrement,
                operand,
            } => self.changes_in_expr(*operand, changes),
            Expr::Unary { operand, .. } | Expr::Postfix { operand, .. } => {
                self.changes_in_expr(*operand, changes);
            }
            Expr::Binary { left, right, .. } => {
                self.changes_in_expr(*left, changes);
                self.changes_in_expr(*right, changes);
            }
            Expr::Assign { op, target, value } => {
                // An operator leaves the target with a value of the type
                // it was shown to hold, as `++` and `--` do.
                let keeps_type = matches!(op, AssignOp::Binary(op) if *op != BinaryOp::NullishOr);
                if keeps_type {
                    self.changes_in_expr(*target, changes);
                } else {
                    self.changes_in_target(*target, changes);
                }
                self.changes_in_expr(*value, changes);
            }
            Expr::Conditional {
                condition,
                then,
                otherwise,
            } => {
                self.changes_in_expr(*condition, changes);
                self.changes_in_expr(*then, changes);
                self.changes_in_expr(*otherwise, changes);
            }
            Expr::As { value, .. } => self.changes_in_expr(*value, changes),
            Expr::Catch { call, handler } => {
                self.changes_in_expr(*call, changes);
                match handler {
                    CatchHandler::Fallback(value) => self.changes_in_expr(*value, changes),
                    CatchHandler::Block { body, .. } => self.changes_in_stmt(*body, changes),
                    CatchHandler::Arrow(function) => self.changes_in_function(*function, changes),
                }
            }
            Expr::Member { object, .. } => self.changes_in_expr(*object, changes),
            Expr::Index { object, index, .. } => {
                self.changes_in_expr(*object, changes);
                self.changes_in_expr(*index, changes);
            }
            Expr::Call { callee, args, .. } | Expr::New { callee, args, .. } => {
                let only_reads = self.only_reads(*callee);
                let called = self.called(*callee);
                // A method that is not known yet can change the object
                // it is called on.
                if let Expr::Member { object, .. } = self.tree.expr(*callee)
                    && !only_reads
                    && called.is_none()
                    && let Some(path) = self.lent_path(*object)
                {
                    self.lent_out(changes, &path);
                }
                self.changes_in_expr(*callee, changes);
                match called {
                    Some(function) => self.changes_in_call(*callee, function, args, changes),
                    _ if only_reads => {}
                    _ => {
                        for path in args.iter().filter_map(|arg| self.lent_path(arg.value)) {
                            self.lent_out(changes, &path);
                        }
                    }
                }
                for argument in args {
                    self.changes_in_expr(argument.value, changes);
                }
            }
        }
    }

    /// Whether a call of `callee` is one of the language's own that
    /// changes neither the object it is called on nor its arguments:
    /// `console.log` and the like, `clone`, `div`, and a call that gives
    /// a view.
    fn only_reads(&self, callee: ExprId) -> bool {
        let Expr::Member { object, name, .. } = self.tree.expr(callee) else {
            return false;
        };
        // types #a-part-of-an-array-is-a-view
        let views = self.effects.get(&callee).is_some_and(|effect| effect.views);
        self.names.definition(*object) == Some(Definition::Global(Global::Console))
            || matches!(self.tree.text(name.symbol), "clone" | "div")
            || views
    }

    fn changes_in_target(&self, target: ExprId, changes: &mut Changes) {
        if let Some(path) = self.read_path(target) {
            self.assigned(changes, &path);
        }
        self.changes_in_expr(target, changes);
    }

    fn changes_in_function(&self, function: FunctionId, changes: &mut Changes) {
        match self.tree.function(function).body {
            FunctionBody::Block(body) => self.changes_in_stmt(body, changes),
            FunctionBody::Expr(body) => self.changes_in_expr(body, changes),
            FunctionBody::None => {}
        }
    }
}
