use std::mem;

use unicode_width::UnicodeWidthStr;

use crate::doc::{Block, DocComment, Paragraph, Unit};

const CODE_TAGS: [&str; 3] = ["code", "literal", "snippet"];
const REGION_TAGS: [&str; 12] = [
    "pre",
    "table",
    "ul",
    "ol",
    "dl",
    "blockquote",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
];
const LINE_TAGS: [&str; 6] = ["li", "dt", "dd", "tr", "td", "th"];
const NAMED_TAGS: [&str; 6] = ["param", "throws", "exception", "see", "uses", "provides"];
const TAG_HANG: usize = 4;
const PARAGRAPH_TAG: &str = "<p>";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line<'a> {
    pub content: &'a str,
    pub verbatim: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Piece {
    Word(String),
    Line(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub align_tags: bool,
    pub split_inline_tags: bool,
}

pub fn is_doc_comment(text: &str) -> bool {
    text.len() >= 5
        && text.starts_with("/**")
        && !text.starts_with("/***")
        && text.ends_with("*/")
        && text
            .split('\n')
            .skip(1)
            .all(|line| line.trim_start().starts_with('*'))
}

pub fn lines(text: &str) -> Vec<Line<'_>> {
    let body = &text[3..text.len() - 2];
    let raw: Vec<&str> = body.split('\n').collect();
    let last = raw.len() - 1;
    let mut scanner = Scanner::default();
    let mut out = Vec::new();

    for (index, line) in raw.into_iter().enumerate() {
        let content = if index == 0 { line } else { strip_star(line) }.trim_ascii_end();

        if (index == 0 || index == last) && content.is_empty() {
            continue;
        }

        let verbatim = scanner.line(content);

        out.push(Line { content, verbatim });
    }
    out
}

pub fn canonical(text: &str) -> Option<Vec<Piece>> {
    if !is_doc_comment(text) {
        return None;
    }

    let mut pieces = Vec::new();

    for line in lines(text) {
        if line.verbatim {
            pieces.push(Piece::Line(line.content.to_owned()));
        } else {
            for word in line.content.split_ascii_whitespace() {
                match split_paragraph_tag(word) {
                    Some((tag, rest)) => {
                        pieces.push(Piece::Word(tag.to_owned()));
                        pieces.push(Piece::Word(rest.to_owned()));
                    }

                    None => pieces.push(Piece::Word(word.to_owned())),
                }
            }
        }
    }
    Some(pieces)
}

fn split_paragraph_tag(word: &str) -> Option<(&str, &str)> {
    let tag = word.get(..PARAGRAPH_TAG.len())?;

    (word.len() > tag.len() && tag.eq_ignore_ascii_case(PARAGRAPH_TAG))
        .then(|| word.split_at(tag.len()))
}

pub fn layout(text: &str, one_line: bool, options: Options) -> Option<DocComment> {
    if !is_doc_comment(text) {
        return None;
    }

    let lines = lines(text);

    if one_line && lines.iter().any(|line| line.verbatim) {
        return None;
    }

    let mut sections = sections(&lines).into_iter();
    let mut blocks = Vec::new();

    if let Some(description) = sections.next() {
        push_parts(&mut blocks, parts(&description.items, options), 0);
    }

    let mut tags: Vec<(Option<usize>, Vec<Part>)> = sections
        .map(|section| (alignment_group(section.tag), parts(&section.items, options)))
        .collect();

    align(&mut tags, options.align_tags);

    for (index, (_, tag_parts)) in tags.into_iter().enumerate() {
        if index == 0 && !blocks.is_empty() {
            blocks.push(Block::Blank);
        }

        push_parts(&mut blocks, tag_parts, TAG_HANG);
    }
    Some(DocComment { blocks, one_line })
}

fn strip_star(line: &str) -> &str {
    let trimmed = line.trim_start();

    trimmed.strip_prefix('*').unwrap_or(trimmed)
}

#[derive(Default)]
struct Scanner {
    code: usize,
    html: usize,
}

impl Scanner {
    fn line(&mut self, content: &str) -> bool {
        let inside = self.code > 0 || self.html > 0;
        let bytes = content.as_bytes();
        let mut marked = false;
        let mut index = 0;

        while index < bytes.len() {
            let byte = bytes[index];

            if self.code > 0 {
                match byte {
                    b'{' => self.code += 1,
                    b'}' => self.code -= 1,
                    _ => {}
                }
            } else if byte == b'{'
                && let Some(length) = code_opener(&content[index..])
            {
                self.code = 1;
                index += length;
                continue;
            } else if byte == b'<'
                && let Some((name, closing)) = html_tag(&content[index + 1..])
            {
                if is_one_of(name, &REGION_TAGS) {
                    marked = true;
                    self.html = if closing {
                        self.html.saturating_sub(1)
                    } else {
                        self.html + 1
                    };
                } else if is_one_of(name, &LINE_TAGS) {
                    marked = true;
                }
            }

            index += 1;
        }
        inside || marked || self.code > 0 || self.html > 0
    }
}

fn is_one_of(name: &str, names: &[&str]) -> bool {
    names
        .iter()
        .any(|candidate| candidate.eq_ignore_ascii_case(name))
}

fn code_opener(rest: &str) -> Option<usize> {
    let after = rest.strip_prefix("{@")?;
    let end = after
        .find(|ch: char| !ch.is_ascii_alphabetic())
        .unwrap_or(after.len());

    let next = after[end..].chars().next();

    (CODE_TAGS.contains(&&after[..end])
        && next.is_none_or(|ch| ch == '}' || ch.is_ascii_whitespace()))
    .then_some(2 + end)
}

fn html_tag(rest: &str) -> Option<(&str, bool)> {
    let (closing, rest) = match rest.strip_prefix('/') {
        Some(rest) => (true, rest),
        None => (false, rest),
    };
    let end = rest
        .find(|ch: char| !ch.is_ascii_alphanumeric())
        .unwrap_or(rest.len());

    let terminated = rest[end..]
        .chars()
        .next()
        .is_none_or(|ch| ch == '>' || ch == '/' || ch.is_ascii_whitespace());

    (end > 0 && terminated).then_some((&rest[..end], closing))
}

fn words(content: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    let mut rest = content;

    while let Some(ch) = rest.chars().next() {
        if depth == 0
            && ch == '{'
            && let Some(length) = code_opener(rest)
        {
            current.push_str(&rest[..length]);
            rest = &rest[length..];
            depth = 1;
            continue;
        }

        if depth > 0 {
            match ch {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }

            current.push(ch);
        } else if ch.is_ascii_whitespace() {
            if !current.is_empty() {
                words.push(mem::take(&mut current));
            }
        } else {
            current.push(ch);
        }

        rest = &rest[ch.len_utf8()..];
    }

    if !current.is_empty() {
        words.push(current);
    }
    words
}

fn tag_name(content: &str) -> Option<&str> {
    let rest = content.trim_ascii_start().strip_prefix('@')?;
    let end = rest
        .find(|ch: char| !ch.is_ascii_alphanumeric())
        .unwrap_or(rest.len());

    rest.starts_with(|ch: char| ch.is_ascii_alphabetic())
        .then(|| &rest[..end])
}

enum Item<'a> {
    Blank,
    Verbatim(&'a str),
    Prose(&'a str),
}

struct Section<'a> {
    tag: Option<&'a str>,
    items: Vec<Item<'a>>,
}

fn sections<'a>(lines: &[Line<'a>]) -> Vec<Section<'a>> {
    let mut sections = vec![Section {
        tag: None,
        items: Vec::new(),
    }];

    for line in lines {
        let item = if line.verbatim {
            Item::Verbatim(line.content)
        } else if line.content.trim_ascii().is_empty() {
            Item::Blank
        } else {
            if let Some(tag) = tag_name(line.content) {
                sections.push(Section {
                    tag: Some(tag),
                    items: Vec::new(),
                });
            }
            Item::Prose(line.content)
        };

        if let Some(section) = sections.last_mut() {
            section.items.push(item);
        }
    }
    sections
}

enum Part {
    Paragraph {
        lead: String,
        units: Vec<Unit>,
        blank_before: bool,
    },
    Verbatim {
        content: String,
        blank_before: bool,
    },
}

impl Part {
    fn blank_before(&self) -> bool {
        match self {
            Self::Paragraph { blank_before, .. } | Self::Verbatim { blank_before, .. } => {
                *blank_before
            }
        }
    }

    fn opens_paragraph(&self) -> bool {
        matches!(self, Self::Paragraph { units, .. }
            if units.first().is_some_and(|unit| starts_paragraph(&unit.text)))
    }
}

fn parts(items: &[Item<'_>], options: Options) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut run: Vec<String> = Vec::new();
    let mut blank = false;

    for item in items {
        match item {
            Item::Prose(content) => run.extend(words(content)),

            Item::Blank => {
                flush(&mut parts, &mut run, &mut blank, options);
                blank = true;
            }

            Item::Verbatim(content) => {
                flush(&mut parts, &mut run, &mut blank, options);
                parts.push(Part::Verbatim {
                    content: (*content).to_owned(),
                    blank_before: mem::take(&mut blank),
                });
            }
        }
    }

    flush(&mut parts, &mut run, &mut blank, options);
    parts
}

fn flush(parts: &mut Vec<Part>, run: &mut Vec<String>, blank: &mut bool, options: Options) {
    if run.is_empty() {
        return;
    }

    let mut paragraphs: Vec<Vec<Unit>> = Vec::new();

    for unit in glue(mem::take(run), options.split_inline_tags) {
        match paragraphs.last_mut() {
            Some(paragraph) if unit.glued || !starts_paragraph(&unit.text) => {
                paragraph.push(unit);
            }

            _ => paragraphs.push(vec![unit]),
        }
    }

    for mut units in paragraphs {
        attach_paragraph_tag(&mut units);
        parts.push(Part::Paragraph {
            lead: String::new(),
            units,
            blank_before: mem::take(blank),
        });
    }
}

fn attach_paragraph_tag(units: &mut Vec<Unit>) {
    if units.len() > 1 && units[0].text.eq_ignore_ascii_case(PARAGRAPH_TAG) {
        let next = units.remove(1);

        units[0].text.push_str(&next.text);
    }
}

fn starts_paragraph(word: &str) -> bool {
    let lower = word.to_ascii_lowercase();

    lower.starts_with(PARAGRAPH_TAG) || lower == "<p"
}

fn glue(words: Vec<String>, split_inline_tags: bool) -> Vec<Unit> {
    let mut units = Vec::with_capacity(words.len());
    let mut reference = false;
    let mut parens = 0usize;

    for (index, text) in words.into_iter().enumerate() {
        let continues = reference || parens > 0;
        let glued = index > 0 && (continues || text.starts_with('@'));

        if continues {
            parens = parens.saturating_add_signed(balance(&text));
        }

        reference = !split_inline_tags && opens_inline_tag(&text);
        units.push(Unit { text, glued });
    }
    units
}

fn balance(text: &str) -> isize {
    text.chars()
        .map(|ch| match ch {
            '(' => 1,
            ')' => -1,
            _ => 0,
        })
        .sum()
}

fn opens_inline_tag(word: &str) -> bool {
    word.rfind("{@").is_some_and(|start| {
        let name = &word[start + 2..];
        !name.is_empty() && name.chars().all(|ch| ch.is_ascii_alphabetic())
    })
}

fn alignment_group(tag: Option<&str>) -> Option<usize> {
    match tag? {
        "param" => Some(0),
        "throws" | "exception" => Some(1),
        _ => None,
    }
}

fn align(tags: &mut [(Option<usize>, Vec<Part>)], align_tags: bool) {
    for part in tags.iter_mut().filter_map(|(_, parts)| parts.first_mut()) {
        lead_from_units(part);
    }

    if !align_tags {
        return;
    }

    let mut start = 0;

    while start < tags.len() {
        let group = tags[start].0;
        let mut end = start + 1;

        if group.is_some() {
            while end < tags.len() && tags[end].0 == group {
                end += 1;
            }

            pad_leads(&mut tags[start..end]);
        }

        start = end;
    }
}

fn pad_leads(run: &mut [(Option<usize>, Vec<Part>)]) {
    let width = run
        .iter()
        .filter_map(|(_, parts)| lead_of(parts.first()))
        .map(UnicodeWidthStr::width)
        .max()
        .unwrap_or(0);

    for (_, parts) in run {
        if let Some(Part::Paragraph { lead, .. }) = parts.first_mut() {
            let padding = width.saturating_sub(lead.width());

            lead.push_str(&" ".repeat(padding));
        }
    }
}

fn lead_of(part: Option<&Part>) -> Option<&str> {
    match part? {
        Part::Paragraph { lead, .. } => Some(lead),
        Part::Verbatim { .. } => None,
    }
}

fn lead_from_units(part: &mut Part) {
    let Part::Paragraph { lead, units, .. } = part else {
        return;
    };
    let mut rest = mem::take(units).into_iter();

    let Some(tag) = rest.next() else {
        return;
    };
    let named = tag_name(&tag.text).is_some_and(|name| NAMED_TAGS.contains(&name));

    *lead = tag.text;

    if named && let Some(name) = rest.next() {
        let mut parens = balance(&name.text);

        lead.push(' ');
        lead.push_str(&name.text);

        while parens > 0
            && let Some(next) = rest.next()
        {
            parens += balance(&next.text);
            lead.push(' ');
            lead.push_str(&next.text);
        }
    }

    *units = rest.collect();
}

fn push_parts(blocks: &mut Vec<Block>, parts: Vec<Part>, hang: usize) {
    let mut previous_paragraph: Option<bool> = None;

    for (index, part) in parts.into_iter().enumerate() {
        let paragraph = matches!(part, Part::Paragraph { .. });

        if let Some(previous) = previous_paragraph
            && (part.blank_before() || (previous && paragraph) || part.opens_paragraph())
        {
            blocks.push(Block::Blank);
        }

        previous_paragraph = Some(paragraph);

        match part {
            Part::Paragraph { lead, units, .. } => blocks.push(Block::Paragraph(Paragraph {
                lead,
                indent: if index == 0 { 0 } else { hang },
                hang,
                units,
            })),
            Part::Verbatim { content, .. } => blocks.push(Block::Verbatim(content)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALIGNED: Options = Options {
        align_tags: true,
        split_inline_tags: false,
    };
    const GOOGLE: Options = Options {
        align_tags: false,
        split_inline_tags: true,
    };

    fn render_with(text: &str, max_width: usize, options: Options) -> String {
        let one_line = !text.contains('\n');
        let comment = layout(text, one_line, options).expect("a doc comment");

        comment.lines(0, 0, max_width).join("\n")
    }

    fn render(text: &str, max_width: usize) -> String {
        render_with(text, max_width, ALIGNED)
    }

    fn reflows_to_itself(text: &str, max_width: usize, options: Options) {
        let once = render_with(text, max_width, options);
        let twice = render_with(&once, max_width, options);

        assert_eq!(once, twice, "reflowing\n{text}");
        assert_eq!(canonical(text), canonical(&once), "words of\n{text}");
    }

    #[test]
    fn only_starred_doc_comments_qualify() {
        assert!(is_doc_comment("/** a */"));
        assert!(is_doc_comment("/**\n * a\n */"));
        assert!(is_doc_comment("/**\n\u{b}*/"));
        assert!(!is_doc_comment("/**/"));
        assert!(!is_doc_comment("/*** banner ***/"));
        assert!(!is_doc_comment("/* plain */"));
        assert!(!is_doc_comment("/**\n   unstarred\n */"));
    }

    #[test]
    fn regions_and_multi_line_code_are_verbatim() {
        let text = "/**\n * Text {@code a}.\n * <pre>{@code\n *   x();\n * }</pre>\n * More {@code b\n * c} end.\n * After.\n */";
        let verbatim: Vec<bool> = lines(text).iter().map(|line| line.verbatim).collect();

        assert_eq!(verbatim, [false, true, true, true, true, true, false]);
    }

    #[test]
    fn paragraphs_wrap_and_block_tags_get_a_blank_line() {
        let text = "/**\n * Returns the value of the thing that this method looks up in the table.\n * <p>Second paragraph.\n * @param key the key\n * @param defaultValue the value returned when the key is missing from the table\n * @return the value\n */";

        assert_eq!(
            render(text, 50),
            "/**\n * Returns the value of the thing that this method\n * looks up in the table.\n *\n * <p>Second paragraph.\n *\n * @param key          the key\n * @param defaultValue the value returned when the\n *     key is missing from the table\n * @return the value\n */"
        );
    }

    #[test]
    fn unaligned_tags_keep_one_space_after_the_reference() {
        let text = "/**\n * @param key          the key\n * @param defaultValue the default\n * @throws IllegalStateException when bad\n * @throws IOException when the disk fails\n */";

        assert_eq!(
            render_with(text, 80, GOOGLE),
            "/**\n * @param key the key\n * @param defaultValue the default\n * @throws IllegalStateException when bad\n * @throws IOException when the disk fails\n */"
        );
    }

    #[test]
    fn inline_references_and_code_spans_never_split() {
        let text = "/** See {@link java.util.Map#put(Object, Object) put} and {@code a  b} for details on how it works. */";

        assert_eq!(
            render(text, 40),
            "/**\n * See\n * {@link java.util.Map#put(Object, Object)\n * put} and {@code a  b} for details on\n * how it works.\n */"
        );
    }

    #[test]
    fn split_inline_tags_break_like_prose_and_code_spans_stay_whole() {
        let text = "/** See {@link java.util.Map#put(Object, Object) put} and {@code a  b} for details on how it works. */";

        assert_eq!(
            render_with(text, 40, GOOGLE),
            "/**\n * See {@link java.util.Map#put(Object,\n * Object) put} and {@code a  b} for\n * details on how it works.\n */"
        );
    }

    #[test]
    fn reflowed_comments_reflow_to_themselves() {
        let cases = [
            "/** Short. */",
            "/** No\u{a0}break space\u{a0} stays\u{a0}\u{a0} put. */",
            "/**   */",
            "/**\n */",
            "/** First line\n * continues @Override here and {@link Foo#bar(int,\n * int) label} too.\n *\n *\n * <ul>\n *   <li>one\n * </ul>\n * <p> after the list\n * @param a\n *   the a\n *\n * @throws IllegalStateException when the state is bad and the description is long\n * @see Foo#bar(int, int) the bar\n * @deprecated use something else entirely because this is old\n * @custom unknown tag */",
            "/**\n * <pre>\n * code {\n * }\n *\n * @param x inside pre\n * </pre>\n * @return {@code\n *     x\n * } the result <p> and more\n */",
            "/** @return the value */",
            "/**\n * Unclosed <ul> list\n * @param x the x\n */",
        ];

        for case in cases {
            for width in [20, 40, 80] {
                reflows_to_itself(case, width, ALIGNED);
                reflows_to_itself(case, width, GOOGLE);
            }
        }
    }
}
