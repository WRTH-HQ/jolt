//! A layout that has not yet been fitted to the page: text, and the places
//! where a line may break.

/// The widest a line may be when it can be broken.
const WIDTH: usize = 80;
const INDENT: usize = 2;

#[derive(Debug, Clone)]
pub(super) enum Doc {
    Text(String),
    /// A space, or a line break when the group around it is broken.
    Line,
    /// Nothing, or a line break when the group around it is broken.
    SoftLine,
    /// Always a line break. It breaks every group around it.
    HardLine,
    /// Text that appears only when the group around it is broken.
    IfBroken(&'static str),
    /// A comment that goes at the end of the line it is on. It breaks every
    /// group around it.
    TrailingComment(String),
    /// Nothing, but it breaks every group around it.
    BreakParent,
    Concat(Vec<Doc>),
    Indent(Box<Doc>),
    /// Kept on one line when it fits; otherwise every `Line` and `SoftLine`
    /// directly inside it breaks.
    Group(Box<Doc>),
}

pub(super) fn text(text: &str) -> Doc {
    Doc::Text(text.to_owned())
}

pub(super) fn concat(parts: Vec<Doc>) -> Doc {
    Doc::Concat(parts)
}

pub(super) fn indent(inner: Doc) -> Doc {
    Doc::Indent(Box::new(inner))
}

pub(super) fn group(inner: Doc) -> Doc {
    Doc::Group(Box::new(inner))
}

/// `open`, then `inside` on one line or indented on lines of its own, then
/// `close`. `spaced` puts a space inside the brackets when all is on one
/// line: `{ a, b }`.
pub(super) fn bracketed(open: &str, inside: Vec<Doc>, close: &str, spaced: bool) -> Doc {
    if inside.is_empty() {
        return text(&format!("{open}{close}"));
    }
    let edge = if spaced { Doc::Line } else { Doc::SoftLine };
    let mut indented = vec![edge.clone()];
    indented.extend(inside);
    group(concat(vec![
        text(open),
        indent(concat(indented)),
        edge,
        text(close),
    ]))
}

/// The items with `separator` and a possible line break between them, and
/// `separator` after the last one when `last_separator` is set and the
/// items are on lines of their own.
pub(super) fn separated(
    items: Vec<Doc>,
    separator: &'static str,
    last_separator: bool,
) -> Vec<Doc> {
    let mut parts = Vec::new();
    let count = items.len();
    for (index, item) in items.into_iter().enumerate() {
        parts.push(item);
        if index + 1 < count {
            parts.push(text(separator));
            parts.push(Doc::Line);
        } else if last_separator {
            parts.push(Doc::IfBroken(separator));
        }
    }
    parts
}

pub(super) fn render(doc: &Doc) -> String {
    let mut printer = Printer {
        out: String::new(),
        column: 0,
        line_suffix: Vec::new(),
    };
    let mut stack: Vec<(usize, bool, &Doc)> = vec![(0, true, doc)];
    while let Some((indentation, broken, doc)) = stack.pop() {
        match doc {
            Doc::Text(text) => printer.write(text),
            Doc::Line if broken => printer.new_line(indentation),
            Doc::Line => printer.write(" "),
            Doc::SoftLine if broken => printer.new_line(indentation),
            Doc::SoftLine => {}
            Doc::HardLine => printer.new_line(indentation),
            Doc::IfBroken(text) if broken => printer.write(text),
            Doc::IfBroken(_) => {}
            Doc::TrailingComment(comment) => printer.line_suffix.push(comment),
            Doc::BreakParent => {}
            Doc::Concat(parts) => {
                for part in parts.iter().rev() {
                    stack.push((indentation, broken, part));
                }
            }
            Doc::Indent(inner) => stack.push((indentation + INDENT, broken, inner)),
            Doc::Group(inner) => {
                let fits = !forces_break(inner) && fits(inner, printer.column, &stack);
                stack.push((indentation, !fits, inner));
            }
        }
    }
    printer.new_line(0);
    printer.out
}

struct Printer<'d> {
    out: String,
    column: usize,
    /// Trailing comments waiting for the end of the line.
    line_suffix: Vec<&'d String>,
}

impl Printer<'_> {
    fn write(&mut self, text: &str) {
        self.out.push_str(text);
        match text.rsplit_once('\n') {
            Some((_, last_line)) => self.column = last_line.chars().count(),
            None => self.column += text.chars().count(),
        }
    }

    fn new_line(&mut self, indentation: usize) {
        for comment in self.line_suffix.drain(..) {
            self.out.push(' ');
            self.out.push_str(comment);
        }
        let kept = self.out.trim_end_matches(' ').len();
        self.out.truncate(kept);
        self.out.push('\n');
        self.out.push_str(&" ".repeat(indentation));
        self.column = indentation;
    }
}

fn forces_break(doc: &Doc) -> bool {
    match doc {
        Doc::HardLine | Doc::TrailingComment(_) | Doc::BreakParent => true,
        Doc::Concat(parts) => parts.iter().any(forces_break),
        Doc::Indent(inner) | Doc::Group(inner) => forces_break(inner),
        Doc::Text(_) | Doc::Line | Doc::SoftLine | Doc::IfBroken(_) => false,
    }
}

/// Whether `doc`, laid out on one line starting at `column`, fits together
/// with whatever follows it up to the next line break.
fn fits(doc: &Doc, column: usize, rest: &[(usize, bool, &Doc)]) -> bool {
    let mut width = column;
    let mut rest = rest.iter().rev();
    let mut stack: Vec<(bool, &Doc)> = vec![(false, doc)];
    loop {
        let (broken, doc) = match stack.pop() {
            Some(entry) => entry,
            None => match rest.next() {
                Some(&(_, broken, doc)) => (broken, doc),
                None => return true,
            },
        };
        match doc {
            Doc::Text(text) => match text.split_once('\n') {
                Some((first_line, _)) => return width + first_line.chars().count() <= WIDTH,
                None => width += text.chars().count(),
            },
            Doc::Line if !broken => width += 1,
            Doc::IfBroken(text) if broken => width += text.len(),
            Doc::Line | Doc::HardLine | Doc::TrailingComment(_) => return true,
            Doc::SoftLine if broken => return true,
            Doc::SoftLine | Doc::IfBroken(_) | Doc::BreakParent => {}
            Doc::Concat(parts) => {
                for part in parts.iter().rev() {
                    stack.push((broken, part));
                }
            }
            Doc::Indent(inner) | Doc::Group(inner) => stack.push((broken, inner)),
        }
        if width > WIDTH {
            return false;
        }
    }
}
