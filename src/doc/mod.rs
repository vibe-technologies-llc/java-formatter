mod comment;
mod printer;

pub use self::{
    comment::{Block, DocComment, Paragraph, Unit},
    printer::{PrintOptions, print},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Soft,
    Space,
    Hard,
    Fresh,
    AfterLineComment,
    Kept,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndentKind {
    Block,
    Continuation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Doc {
    Nil,
    Text(String),
    Verbatim(String),
    Concat(Vec<Doc>),
    Group {
        contents: Box<Doc>,
        broken: bool,
    },
    Indent(IndentKind, Box<Doc>),
    Align(Box<Doc>),
    Line(LineKind),
    IfBreak {
        broken: Box<Doc>,
        flat: Box<Doc>,
    },
    LineSuffix(Box<Doc>),
    FlushSuffixes,
    BreakParent,
    Isolate(Box<Doc>),
    Choice {
        preferred: Box<Doc>,
        fallback: Box<Doc>,
    },
    Fill(Vec<Doc>),
    Comment(Box<DocComment>),
}

impl Doc {
    pub fn text(text: impl Into<String>) -> Self {
        let text = text.into();
        if text.is_empty() {
            Self::Nil
        } else {
            Self::Text(text)
        }
    }

    pub fn fill(parts: Vec<Doc>) -> Self {
        Self::Fill(parts)
    }

    pub fn comment(comment: DocComment) -> Self {
        Self::Comment(Box::new(comment))
    }

    pub fn verbatim(text: impl Into<String>) -> Self {
        Self::Verbatim(text.into())
    }

    pub fn concat(parts: impl IntoIterator<Item = Doc>) -> Self {
        let mut flat = Vec::new();

        for part in parts {
            match part {
                Self::Nil => {}
                Self::Concat(inner) => flat.extend(inner),
                other => flat.push(other),
            }
        }
        match flat.len() {
            0 => Self::Nil,
            1 => flat.pop().unwrap_or(Self::Nil),
            _ => Self::Concat(flat),
        }
    }

    pub fn group(contents: Doc) -> Self {
        let broken = contents.forces_break();
        Self::Group {
            contents: Box::new(contents),
            broken,
        }
    }

    pub fn broken_group(contents: Doc) -> Self {
        Self::Group {
            contents: Box::new(contents),
            broken: true,
        }
    }

    pub fn indent(contents: Doc) -> Self {
        Self::Indent(IndentKind::Block, Box::new(contents))
    }

    pub fn continuation(contents: Doc) -> Self {
        Self::Indent(IndentKind::Continuation, Box::new(contents))
    }

    pub fn align(contents: Doc) -> Self {
        Self::Align(Box::new(contents))
    }

    pub fn isolate(contents: Doc) -> Self {
        Self::Isolate(Box::new(contents))
    }

    pub fn softline() -> Self {
        Self::Line(LineKind::Soft)
    }

    pub fn line() -> Self {
        Self::Line(LineKind::Space)
    }

    pub fn hardline() -> Self {
        Self::Line(LineKind::Hard)
    }

    pub fn fresh_line() -> Self {
        Self::Line(LineKind::Fresh)
    }

    pub fn kept_line() -> Self {
        Self::Line(LineKind::Kept)
    }

    pub fn after_line_comment() -> Self {
        Self::Line(LineKind::AfterLineComment)
    }

    pub fn space() -> Self {
        Self::Text(" ".to_owned())
    }

    pub fn if_break(broken: Doc, flat: Doc) -> Self {
        Self::IfBreak {
            broken: Box::new(broken),
            flat: Box::new(flat),
        }
    }

    pub fn choice(preferred: Doc, fallback: Doc) -> Self {
        Self::Choice {
            preferred: Box::new(preferred),
            fallback: Box::new(fallback),
        }
    }

    pub fn line_suffix(contents: Doc) -> Self {
        Self::LineSuffix(Box::new(contents))
    }

    pub fn join(separator: &Doc, items: impl IntoIterator<Item = Doc>) -> Self {
        let mut parts = Vec::new();

        for (index, item) in items.into_iter().enumerate() {
            if index > 0 {
                parts.push(separator.clone());
            }

            parts.push(item);
        }
        Self::concat(parts)
    }

    pub fn is_nil(&self) -> bool {
        matches!(self, Self::Nil)
    }

    pub fn forces_break(&self) -> bool {
        match self {
            Self::BreakParent => true,
            Self::Group { broken, .. } => *broken,
            Self::Concat(parts) | Self::Fill(parts) => parts.iter().any(Self::forces_break),
            Self::Indent(_, inner) | Self::Align(inner) => inner.forces_break(),
            Self::IfBreak { broken, flat } => broken.forces_break() || flat.forces_break(),
            Self::Choice { fallback, .. } => fallback.forces_break(),
            Self::Nil
            | Self::Text(_)
            | Self::Verbatim(_)
            | Self::Line(_)
            | Self::Isolate(_)
            | Self::LineSuffix(_)
            | Self::FlushSuffixes
            | Self::Comment(_) => false,
        }
    }

    pub fn contains_hardline_outside_suffixes(&self) -> bool {
        match self {
            Self::Line(LineKind::Hard | LineKind::Fresh) => true,
            Self::Verbatim(text) => text.contains('\n'),
            Self::Group { contents, .. } => contents.contains_hardline_outside_suffixes(),

            Self::Concat(parts) | Self::Fill(parts) => {
                parts.iter().any(Self::contains_hardline_outside_suffixes)
            }

            Self::Indent(_, inner) | Self::Align(inner) | Self::Isolate(inner) => {
                inner.contains_hardline_outside_suffixes()
            }

            Self::IfBreak { broken, flat } => {
                broken.contains_hardline_outside_suffixes()
                    || flat.contains_hardline_outside_suffixes()
            }

            Self::Choice {
                preferred,
                fallback,
            } => {
                preferred.contains_hardline_outside_suffixes()
                    || fallback.contains_hardline_outside_suffixes()
            }

            Self::Comment(comment) => comment.one_line_text().is_none(),
            Self::Nil
            | Self::Text(_)
            | Self::Line(_)
            | Self::LineSuffix(_)
            | Self::BreakParent
            | Self::FlushSuffixes => false,
        }
    }

    pub fn contains_line_suffix(&self) -> bool {
        match self {
            Self::LineSuffix(_) => true,
            Self::Group {
                contents: inner, ..
            }
            | Self::Indent(_, inner)
            | Self::Align(inner)
            | Self::Isolate(inner) => inner.contains_line_suffix(),
            Self::Concat(parts) | Self::Fill(parts) => parts.iter().any(Self::contains_line_suffix),

            Self::IfBreak { broken, flat } => {
                broken.contains_line_suffix() || flat.contains_line_suffix()
            }

            Self::Choice {
                preferred,
                fallback,
            } => preferred.contains_line_suffix() || fallback.contains_line_suffix(),
            Self::Nil
            | Self::Text(_)
            | Self::Verbatim(_)
            | Self::Line(_)
            | Self::BreakParent
            | Self::FlushSuffixes
            | Self::Comment(_) => false,
        }
    }

    pub fn contains_hardline(&self) -> bool {
        match self {
            Self::Line(LineKind::Hard | LineKind::Fresh) => true,
            Self::Verbatim(text) => text.contains('\n'),
            Self::Comment(comment) => comment.one_line_text().is_none(),
            Self::Group { contents, .. } => contents.contains_hardline(),
            Self::Concat(parts) | Self::Fill(parts) => parts.iter().any(Self::contains_hardline),
            Self::Indent(_, inner)
            | Self::Align(inner)
            | Self::LineSuffix(inner)
            | Self::Isolate(inner) => inner.contains_hardline(),

            Self::IfBreak { broken, flat } => {
                broken.contains_hardline() || flat.contains_hardline()
            }

            Self::Choice {
                preferred,
                fallback,
            } => preferred.contains_hardline() || fallback.contains_hardline(),

            Self::Nil | Self::Text(_) | Self::Line(_) | Self::BreakParent | Self::FlushSuffixes => {
                false
            }
        }
    }
}
