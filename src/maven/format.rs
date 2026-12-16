use unicode_width::UnicodeWidthStr;

use crate::{
    config::Style,
    maven::xml::{Attribute, Document, Element, Node, XML_WHITESPACE, is_xml_whitespace},
};

const LEADING_NOISE: [char; 5] = [' ', '\t', '\n', '\r', '\u{feff}'];

enum Content {
    Empty,
    Inline(String),
    Lines(Vec<String>),
    Raw(String),
    Verbatim,
    Block,
}

pub fn print(document: &Document, source: &str, style: &Style) -> String {
    let printer = Printer { source, style };

    let mut out = String::new();

    printer.block(&document.children, 0, &mut out);

    let body = out.trim_start_matches(LEADING_NOISE);
    if body.is_empty() {
        String::new()
    } else {
        format!("{body}\n")
    }
}

fn after_last_newline(text: &str) -> &str {
    text.rsplit('\n').next().unwrap_or(text)
}

fn leading_whitespace_length(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t']).len()
}

fn render_attribute(attribute: &Attribute) -> String {
    let quote = if attribute.value.contains('"') {
        '\''
    } else {
        '"'
    };
    format!("{}={quote}{}{quote}", attribute.name, attribute.value)
}

fn classify(element: &Element) -> Content {
    let mut has_text = false;
    let mut has_markup = false;
    let mut has_cdata = false;
    let mut multi_line_padding = false;

    for child in &element.children {
        match child {
            Node::Text(text) if is_xml_whitespace(text) => {
                multi_line_padding |= text.contains('\n');
            }

            Node::Text(_) => has_text = true,
            Node::CData(_) => has_cdata = true,
            Node::Element(_)
            | Node::Comment(_)
            | Node::Instruction(_)
            | Node::Declaration(_)
            | Node::Doctype(_) => has_markup = true,
        }
    }

    if has_text && (has_markup || has_cdata) {
        Content::Verbatim
    } else if has_text {
        text_content(&element.children)
    } else if has_cdata && !has_markup && !multi_line_padding {
        Content::Inline(
            concatenate(&element.children)
                .trim_matches(XML_WHITESPACE)
                .to_owned(),
        )
    } else if has_cdata || has_markup {
        Content::Block
    } else {
        Content::Empty
    }
}

fn concatenate(children: &[Node]) -> String {
    let mut out = String::new();

    for child in children {
        match child {
            Node::Text(text) | Node::CData(text) => out.push_str(text),
            _ => {}
        }
    }
    out
}

fn text_content(children: &[Node]) -> Content {
    let raw = concatenate(children);
    let inner = raw.trim_matches(XML_WHITESPACE);

    if !inner.contains('\n') {
        return Content::Inline(inner.to_owned());
    }

    let leading = &raw[..raw.len() - raw.trim_start_matches(XML_WHITESPACE).len()];
    let trailing = &raw[raw.trim_end_matches(XML_WHITESPACE).len()..];

    if !leading.contains('\n') || !trailing.contains('\n') {
        return Content::Raw(raw);
    }

    let mut lines: Vec<String> = inner.split('\n').map(str::to_owned).collect();

    lines[0] = format!("{}{}", after_last_newline(leading), lines[0]);

    let common = lines
        .iter()
        .filter(|line| !is_xml_whitespace(line))
        .map(|line| leading_whitespace_length(line))
        .min()
        .unwrap_or(0);

    Content::Lines(
        lines
            .iter()
            .map(|line| {
                if is_xml_whitespace(line) {
                    String::new()
                } else {
                    line[common..].trim_end_matches(XML_WHITESPACE).to_owned()
                }
            })
            .collect(),
    )
}

struct Printer<'a> {
    source: &'a str,
    style: &'a Style,
}

impl Printer<'_> {
    fn indent(&self, depth: usize) -> String {
        self.style.indent_unit().repeat(depth)
    }

    fn columns(&self, depth: usize) -> usize {
        depth * self.style.indent_width
    }

    fn block(&self, nodes: &[Node], depth: usize, out: &mut String) {
        let indent = self.indent(depth);
        let mut newlines = 0_usize;
        let mut previous_indent = "";
        let mut first = true;

        for node in nodes {
            if let Some(whitespace) = node.whitespace() {
                newlines += whitespace.matches('\n').count();
                previous_indent = after_last_newline(whitespace);
                continue;
            }

            let follows_content = depth > 0 || !first;

            if matches!(node, Node::Comment(_)) && newlines == 0 && follows_content {
                out.push(' ');
                self.node(node, depth, None, out);
            } else {
                out.push('\n');

                if !first {
                    let blanks = newlines.saturating_sub(1).min(self.style.max_blank_lines);

                    out.push_str(&"\n".repeat(blanks));
                }

                out.push_str(&indent);

                let original_indent = (newlines > 0).then_some(previous_indent);

                self.node(node, depth, original_indent, out);
            }

            newlines = 0;
            previous_indent = "";
            first = false;
        }
    }

    fn node(&self, node: &Node, depth: usize, original_indent: Option<&str>, out: &mut String) {
        match node {
            Node::Element(element) => self.element(element, depth, out),

            Node::Comment(text) => {
                out.push_str(&shift(text, original_indent, &self.indent(depth)));
            }

            Node::Text(text) => out.push_str(text.trim_matches(XML_WHITESPACE)),
            Node::Declaration(text)
            | Node::Doctype(text)
            | Node::Instruction(text)
            | Node::CData(text) => out.push_str(text),
        }
    }

    fn element(&self, element: &Element, depth: usize, out: &mut String) {
        let content = classify(element);

        if element.name.is_empty()
            || element.preserves_space()
            || matches!(content, Content::Verbatim)
        {
            out.push_str(&self.source[element.span.clone()]);
            return;
        }

        let tail = if element.self_closing { "/>" } else { ">" };

        self.open_tag(element, depth, tail, out);

        if element.self_closing {
            return;
        }

        match content {
            Content::Empty | Content::Verbatim => {}
            Content::Inline(text) | Content::Raw(text) => out.push_str(&text),

            Content::Lines(lines) => {
                let inner = self.indent(depth + 1);

                for line in lines {
                    out.push('\n');

                    if !line.is_empty() {
                        out.push_str(&inner);
                        out.push_str(&line);
                    }
                }

                out.push('\n');
                out.push_str(&self.indent(depth));
            }

            Content::Block => {
                self.block(&element.children, depth + 1, out);
                out.push('\n');
                out.push_str(&self.indent(depth));
            }
        }

        out.push_str("</");
        out.push_str(&element.name);
        out.push('>');
    }

    fn open_tag(&self, element: &Element, depth: usize, tail: &str, out: &mut String) {
        let attributes: Vec<String> = element.attributes.iter().map(render_attribute).collect();

        let mut single = format!("<{}", element.name);

        for attribute in &attributes {
            single.push(' ');
            single.push_str(attribute);
        }

        single.push_str(tail);

        let width = self.columns(depth) + single.width();

        if attributes.len() < 2 || width <= self.style.max_width {
            out.push_str(&single);
            return;
        }

        let align = format!(
            "{}{}",
            self.indent(depth),
            " ".repeat(element.name.width() + 2)
        );

        out.push('<');
        out.push_str(&element.name);
        out.push(' ');
        out.push_str(&attributes[0]);

        for attribute in &attributes[1..] {
            out.push('\n');
            out.push_str(&align);
            out.push_str(attribute);
        }

        out.push_str(tail);
    }
}

fn shift(text: &str, original_indent: Option<&str>, indent: &str) -> String {
    let mut lines = text.split('\n');

    let mut out = lines.next().unwrap_or_default().to_owned();

    for line in lines {
        out.push('\n');
        match original_indent {
            Some(old) if !is_xml_whitespace(line) && line.starts_with(old) => {
                out.push_str(indent);
                out.push_str(line[old.len()..].trim_end_matches(XML_WHITESPACE));
            }

            _ => out.push_str(line.trim_end_matches(XML_WHITESPACE)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::maven::xml;

    fn printed(source: &str) -> String {
        printed_with(source, &Style::default())
    }

    fn printed_with(source: &str, style: &Style) -> String {
        let document = xml::parse(source, Path::new("pom.xml")).unwrap();
        print(&document, source, style)
    }

    #[test]
    fn indents_elements_and_keeps_text_inline() {
        let source = "<?xml version='1.0'?>\n<project>\n<a>  text  </a>\n      <b>\n<c>1</c>\n    </b>\n</project>";

        let formatted = printed(source);

        assert_eq!(
            formatted,
            "<?xml version=\"1.0\"?>\n<project>\n    <a>text</a>\n    <b>\n        <c>1</c>\n    </b>\n</project>\n"
        );
    }

    #[test]
    fn empty_elements_keep_their_form() {
        let formatted = printed("<a><b/><c></c><d>\n   </d><e /></a>");

        assert_eq!(
            formatted,
            "<a>\n    <b/>\n    <c></c>\n    <d></d>\n    <e/>\n</a>\n"
        );
    }

    #[test]
    fn blank_lines_are_capped_and_trimmed_at_edges() {
        let source = "<a>\n\n\n<b/>\n\n\n\n<c/>\n\n</a>\n";

        let formatted = printed(source);

        assert_eq!(formatted, "<a>\n    <b/>\n\n    <c/>\n</a>\n");
    }

    #[test]
    fn mixed_content_and_preserved_space_are_verbatim() {
        let source = "<a>\n<p>Some <b>bold</b>   text</p>\n<q xml:space=\"preserve\">\n  <r>  x </r>\n</q>\n</a>";

        let formatted = printed(source);

        assert_eq!(
            formatted,
            "<a>\n    <p>Some <b>bold</b>   text</p>\n    <q xml:space=\"preserve\">\n  <r>  x </r>\n</q>\n</a>\n"
        );
    }

    #[test]
    fn comments_and_cdata() {
        let source = "<a>\n<b>1</b>   <!-- trailing -->\n        <!--\n          note\n        -->\n<s><![CDATA[ if (a < b) {} ]]></s>\n<t>\n  <![CDATA[\n x\n]]>\n</t>\n</a>";

        let formatted = printed(source);

        assert_eq!(
            formatted,
            "<a>\n    <b>1</b> <!-- trailing -->\n    <!--\n      note\n    -->\n    <s><![CDATA[ if (a < b) {} ]]></s>\n    <t>\n        <![CDATA[\n x\n]]>\n    </t>\n</a>\n"
        );
    }

    #[test]
    fn multi_line_text_is_reindented() {
        let source = "<a>\n<description>\n      First line\n        indented\n      last\n</description>\n<odd>keep\n  this</odd>\n</a>";

        let formatted = printed(source);

        assert_eq!(
            formatted,
            "<a>\n    <description>\n        First line\n          indented\n        last\n    </description>\n    <odd>keep\n  this</odd>\n</a>\n"
        );
    }

    #[test]
    fn long_attribute_lists_wrap_aligned() {
        let source = "<project xmlns=\"http://maven.apache.org/POM/4.0.0\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:schemaLocation=\"http://maven.apache.org/POM/4.0.0 https://maven.apache.org/xsd/maven-4.0.0.xsd\"><a x='1' y=\"2\"/></project>";

        let formatted = printed(source);

        assert_eq!(
            formatted,
            "<project xmlns=\"http://maven.apache.org/POM/4.0.0\"\n         xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"\n         xsi:schemaLocation=\"http://maven.apache.org/POM/4.0.0 https://maven.apache.org/xsd/maven-4.0.0.xsd\">\n    <a x=\"1\" y=\"2\"/>\n</project>\n"
        );
    }

    #[test]
    fn attribute_quotes_survive() {
        let formatted = printed("<a x='say \"hi\"' y=\"it's\"/>");

        assert_eq!(formatted, "<a x='say \"hi\"' y=\"it's\"/>\n");
    }

    #[test]
    fn tabs_when_requested() {
        let style = Style {
            use_tabs: true,

            ..Style::default()
        };

        let formatted = printed_with("<a><b><c/></b></a>", &style);

        assert_eq!(formatted, "<a>\n\t<b>\n\t\t<c/>\n\t</b>\n</a>\n");
    }

    #[test]
    fn output_never_starts_with_a_byte_order_mark() {
        let formatted = printed("\n\u{feff}<a/>");
        let stray = printed(" \u{feff} \u{feff}");

        assert_eq!(formatted, "<a/>\n");
        assert_eq!(stray, "");
    }

    #[test]
    fn only_xml_whitespace_counts_as_whitespace() {
        let once = printed("\n\n\u{feff}\u{feff}\x0c\n<a/>");

        assert_eq!(once, "\x0c\n<a/>\n");
        assert_eq!(printed(&once), once);
    }

    #[test]
    fn nameless_elements_are_printed_as_written() {
        let formatted = printed("<\t/>");

        assert_eq!(formatted, "<\t/>\n");
    }

    #[test]
    fn idempotent() {
        let sources = [
            "<a>\n<description>\n  x\n    y\n</description><!-- c --><b> <!-- d -->\n<c/></b></a>",
            "<?xml version='1.0'?>\n\n\n<!-- top -->\n<a  b = 'c'>&amp;\n</a>\n",
        ];

        for source in sources {
            let once = printed(source);

            assert_eq!(printed(&once), once, "{source:?}");
        }
    }
}
