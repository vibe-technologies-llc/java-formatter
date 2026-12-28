use super::Formatter;
use crate::{
    config::EmptyBody,
    doc::Doc,
    java::{
        javadoc,
        lexer::{Trivia, TriviaKind},
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    TrailingPrevious,
    InlineBefore,
    OwnLine,
}

fn trailing_previous(trivia: Trivia) -> Classified {
    Classified {
        trivia,
        placement: Placement::TrailingPrevious,
        blank_lines_before: 0,
    }
}

pub struct Classified {
    pub trivia: Trivia,
    pub placement: Placement,
    pub blank_lines_before: usize,
}

impl Formatter<'_> {
    pub fn classify(&self, token: usize) -> Vec<Classified> {
        let mut out = Vec::new();
        let mut same_line = token > 0;
        let mut pending: Vec<Trivia> = Vec::new();
        let mut newlines = 0usize;
        let mut joined: Vec<bool> = Vec::new();

        for item in self.lexed.leading_trivia(token) {
            match item.kind {
                TriviaKind::Whitespace => {
                    let count = self.lexed.trivia_text(item).matches('\n').count();

                    if count == 0 {
                        continue;
                    }
                    if same_line {
                        out.extend(pending.drain(..).map(trailing_previous));
                        same_line = false;
                        newlines = count;
                    } else {
                        newlines += count;
                    }
                }

                TriviaKind::LineComment if same_line => {
                    pending.push(*item);
                    out.extend(pending.drain(..).map(trailing_previous));
                    same_line = false;
                    newlines = 0;
                }

                TriviaKind::BlockComment if same_line => pending.push(*item),

                TriviaKind::LineComment | TriviaKind::BlockComment => {
                    joined.push(newlines == 0 && !out.is_empty());
                    out.push(Classified {
                        trivia: *item,
                        placement: Placement::OwnLine,
                        blank_lines_before: newlines.saturating_sub(1),
                    });
                    newlines = 0;
                }
            }
        }

        let at_end = token == self.lexed.eof();

        out.extend(pending.drain(..).map(|trivia| {
            if at_end {
                trailing_previous(trivia)
            } else {
                Classified {
                    trivia,
                    placement: Placement::InlineBefore,
                    blank_lines_before: 0,
                }
            }
        }));

        if newlines == 0 {
            let own_line = joined.len();
            let start = out.len() - own_line;

            for index in (start..out.len()).rev() {
                let comment = &mut out[index];

                if comment.placement != Placement::OwnLine
                    || comment.trivia.kind != TriviaKind::BlockComment
                {
                    break;
                }

                comment.placement = Placement::InlineBefore;

                if !joined[index - start] {
                    break;
                }
            }
        }
        out
    }

    pub fn blank_lines_before_token(&self, token: usize) -> usize {
        let classified = self.classify(token);

        if let Some(first) = classified
            .iter()
            .find(|comment| comment.placement != Placement::TrailingPrevious)
        {
            return first.blank_lines_before;
        }
        self.blank_lines_after_comments(token)
    }

    pub fn blank_lines_after_comments(&self, token: usize) -> usize {
        let trivia = self.lexed.leading_trivia(token);
        let mut newlines = 0;

        for item in trivia.iter().rev() {
            if item.kind != TriviaKind::Whitespace {
                break;
            }

            newlines += self.lexed.trivia_text(item).matches('\n').count();
        }
        newlines.saturating_sub(1)
    }

    fn blank_lines_after_own_line(&self, token: usize, own: &[Classified]) -> usize {
        let Some(last) = own.last() else {
            return 0;
        };
        let newlines: usize = self
            .lexed
            .leading_trivia(token)
            .iter()
            .skip_while(|item| item.start <= last.trivia.start)
            .take_while(|item| item.kind == TriviaKind::Whitespace)
            .map(|item| self.lexed.trivia_text(item).matches('\n').count())
            .sum();

        newlines.saturating_sub(1)
    }

    pub fn has_own_line_comments(&self, token: usize) -> bool {
        self.classify(token)
            .iter()
            .any(|comment| comment.placement == Placement::OwnLine)
    }

    fn own_line(&self, token: usize) -> Vec<Classified> {
        self.classify(token)
            .into_iter()
            .filter(|comment| comment.placement == Placement::OwnLine)
            .collect()
    }

    fn own_line_docs(&self, comments: &[Classified]) -> Option<Doc> {
        if comments.is_empty() {
            return None;
        }

        let mut parts = vec![Doc::BreakParent];

        for (index, comment) in comments.iter().enumerate() {
            if index > 0 {
                parts.push(Doc::hardline());

                for _ in 0..comment.blank_lines_before.min(self.style.max_blank_lines) {
                    parts.push(Doc::hardline());
                }
            }

            parts.push(self.own_line_comment_doc(&comment.trivia));
        }
        Some(Doc::concat(parts))
    }

    pub fn final_comments(&self, eof: usize) -> Option<Doc> {
        let comments: Vec<Classified> = self
            .classify(eof)
            .into_iter()
            .filter(|comment| {
                matches!(
                    comment.placement,
                    Placement::OwnLine | Placement::InlineBefore
                )
            })
            .collect();

        self.own_line_docs(&comments)
    }

    pub fn own_line_comments(&self, token: usize) -> Option<Doc> {
        self.own_line_docs(&self.own_line(token))
    }

    pub fn header_comment_count(&self, token: usize) -> usize {
        let own = self.own_line(token);

        if self.blank_lines_after_own_line(token, &own) > 0 {
            return own.len();
        }
        (1..own.len())
            .rev()
            .find(|index| own[*index].blank_lines_before > 0)
            .unwrap_or(0)
    }

    pub fn header_comments(&self, token: usize) -> Option<Doc> {
        let own = self.own_line(token);
        let count = self.header_comment_count(token);
        self.own_line_docs(&own[..count])
    }

    fn follows_line_comment(&self, token: usize) -> bool {
        self.classify(token).iter().any(|comment| {
            comment.placement == Placement::TrailingPrevious
                && comment.trivia.kind == TriviaKind::LineComment
        })
    }

    fn after_line_comment(&self, token: usize) -> Doc {
        if self.follows_line_comment(token) {
            Doc::after_line_comment()
        } else {
            Doc::Nil
        }
    }

    pub fn leading(&self, token: usize) -> Doc {
        self.leading_after(token, 0)
    }

    pub fn leading_after(&self, token: usize, skipped: usize) -> Doc {
        let mut parts = vec![self.after_line_comment(token)];
        let own = self.own_line(token);

        if let Some(comments) = self.own_line_docs(&own[skipped.min(own.len())..]) {
            parts.push(Doc::BreakParent);
            parts.push(Doc::fresh_line());
            parts.push(comments);
            parts.push(Doc::hardline());

            let after = self.blank_lines_after_own_line(token, &own);

            for _ in 0..after.min(self.style.max_blank_lines) {
                parts.push(Doc::hardline());
            }
        }

        for comment in self
            .classify(token)
            .iter()
            .filter(|comment| comment.placement == Placement::InlineBefore)
        {
            parts.push(self.comment_doc(&comment.trivia));
            parts.push(Doc::space());
        }
        Doc::concat(parts)
    }

    pub fn inline_leading(&self, token: usize) -> Doc {
        let mut parts = Vec::new();

        for comment in self
            .classify(token)
            .iter()
            .filter(|comment| comment.placement == Placement::InlineBefore)
        {
            parts.push(self.comment_doc(&comment.trivia));
            parts.push(Doc::space());
        }
        Doc::concat(parts)
    }

    pub fn closing(&self, token: usize) -> Doc {
        Doc::concat([
            self.after_line_comment(token),
            self.inline_leading(token),
            self.bare(token),
        ])
    }

    pub fn empty_braces(&self, open: usize, close: usize) -> Doc {
        if !self.inline_leading(close).is_nil() {
            return Doc::concat([self.tok(open), Doc::space(), self.closing(close)]);
        }

        if self.style.java.empty_body == EmptyBody::Split {
            return Doc::isolate(Doc::concat([
                self.tok(open),
                Doc::hardline(),
                self.closing(close),
            ]));
        }
        Doc::concat([self.tok(open), self.closing(close)])
    }

    pub fn trailing(&self, token: usize) -> Doc {
        if let Some(withheld) = self.detached.borrow_mut().get_mut(&token) {
            *withheld = true;
            return Doc::Nil;
        }
        self.trailing_comments(token)
    }

    pub fn has_trailing_comments(&self, token: usize) -> bool {
        self.classify(token + 1)
            .iter()
            .any(|comment| comment.placement == Placement::TrailingPrevious)
    }

    pub fn trails_to_line_end(&self, token: usize) -> bool {
        let mut trailing = self
            .classify(token + 1)
            .into_iter()
            .filter(|comment| comment.placement == Placement::TrailingPrevious)
            .peekable();

        trailing.peek().is_some()
            && trailing.all(|comment| comment.trivia.kind == TriviaKind::BlockComment)
    }

    pub fn detach_trailing(&self, token: usize) {
        self.detached.borrow_mut().insert(token, false);
    }

    pub fn reattach_trailing(&self, token: usize) -> Doc {
        match self.detached.borrow_mut().remove(&token) {
            Some(true) => self.trailing_comments(token),
            Some(false) | None => Doc::Nil,
        }
    }

    fn trailing_comments(&self, token: usize) -> Doc {
        let next = token + 1;

        if next >= self.lexed.tokens.len() {
            return Doc::Nil;
        }

        let mut parts = Vec::new();

        for comment in self.classify(next) {
            if comment.placement != Placement::TrailingPrevious {
                continue;
            }

            let text = self.lexed.trivia_text(&comment.trivia);
            let doc = if comment.trivia.kind == TriviaKind::BlockComment && text.contains('\n') {
                Doc::verbatim(text)
            } else {
                self.comment_doc(&comment.trivia)
            };

            parts.push(Doc::line_suffix(Doc::concat([Doc::space(), doc])));

            if comment.trivia.kind == TriviaKind::LineComment {
                parts.push(Doc::BreakParent);
            }
        }
        Doc::concat(parts)
    }

    fn javadoc_options(&self) -> javadoc::Options {
        javadoc::Options {
            align_tags: self.style.java.javadoc_align_tags,
            split_inline_tags: self.style.java.javadoc_split_inline_tags,
        }
    }

    fn own_line_comment_doc(&self, trivia: &Trivia) -> Doc {
        let text = self.lexed.trivia_text(trivia);

        if self.style.java.javadoc_reflow
            && trivia.kind == TriviaKind::BlockComment
            && !text.contains('\n')
            && let Some(comment) = javadoc::layout(text, true, self.javadoc_options())
        {
            return Doc::concat([Doc::FlushSuffixes, Doc::comment(comment)]);
        }
        self.comment_doc(trivia)
    }

    pub fn comment_doc(&self, trivia: &Trivia) -> Doc {
        let text = self.lexed.trivia_text(trivia);

        if trivia.kind == TriviaKind::LineComment {
            return Doc::text(text.trim_end());
        }

        if !text.contains('\n') {
            return Doc::text(text);
        }

        if self.style.java.javadoc_reflow
            && let Some(comment) = javadoc::layout(text, false, self.javadoc_options())
        {
            return Doc::concat([Doc::FlushSuffixes, Doc::BreakParent, Doc::comment(comment)]);
        }

        let lines: Vec<&str> = text.split('\n').collect();
        let starred = lines
            .iter()
            .skip(1)
            .all(|line| line.trim_start().starts_with('*'));

        if !starred {
            return Doc::concat([Doc::FlushSuffixes, Doc::BreakParent, Doc::verbatim(text)]);
        }

        let mut parts = vec![
            Doc::FlushSuffixes,
            Doc::BreakParent,
            Doc::text(lines[0].trim_end()),
        ];

        for line in &lines[1..] {
            parts.push(Doc::hardline());
            parts.push(Doc::text(format!(" {}", line.trim())));
        }
        Doc::concat(parts)
    }
}
