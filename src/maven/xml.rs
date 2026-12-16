use std::{ops::Range, path::Path};

use quick_xml::{
    Reader,
    errors::IllFormedError,
    events::{BytesStart, Event},
};

use crate::error::{Error, Result};

pub const MAX_DEPTH: usize = 256;

pub const XML_WHITESPACE: [char; 4] = [' ', '\t', '\n', '\r'];

pub fn is_xml_whitespace(text: &str) -> bool {
    text.trim_matches(XML_WHITESPACE).is_empty()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    pub children: Vec<Node>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    Declaration(String),
    Doctype(String),
    Instruction(String),
    Comment(String),
    CData(String),
    Text(String),
    Element(Element),
}

impl Node {
    pub fn as_element(&self) -> Option<&Element> {
        match self {
            Self::Element(element) => Some(element),
            _ => None,
        }
    }

    pub fn whitespace(&self) -> Option<&str> {
        match self {
            Self::Text(text) if is_xml_whitespace(text) => Some(text),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attribute {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Element {
    pub name: String,
    pub attributes: Vec<Attribute>,
    pub children: Vec<Node>,
    pub self_closing: bool,
    pub span: Range<usize>,
}

impl Element {
    pub fn child(&self, name: &str) -> Option<&Element> {
        self.children
            .iter()
            .filter_map(Node::as_element)
            .find(|element| element.name == name)
    }

    pub fn text(&self) -> String {
        let mut out = String::new();

        for child in &self.children {
            if let Node::Text(text) = child {
                out.push_str(text);
            }
        }
        out.trim().to_owned()
    }

    pub fn preserves_space(&self) -> bool {
        self.attributes
            .iter()
            .any(|attribute| attribute.name == "xml:space" && attribute.value == "preserve")
    }
}

struct Open {
    element: Element,
    start: usize,
}

pub fn parse(source: &str, path: &Path) -> Result<Document> {
    let mut reader = Reader::from_str(source);

    reader.config_mut().trim_text(false);
    reader.config_mut().check_end_names = true;

    let syntax = |position: usize, error: quick_xml::Error| Error::XmlSyntax {
        path: path.to_path_buf(),
        position: position as u64,
        source: error,
    };

    let mut document = Document {
        children: Vec::new(),
    };
    let mut stack: Vec<Open> = Vec::new();

    loop {
        let before = offset(reader.buffer_position());
        let event = reader
            .read_event()
            .map_err(|error| syntax(offset(reader.error_position()), error))?;
        let after = offset(reader.buffer_position());

        let raw = &source[before..after];

        let node = match event {
            Event::Eof => break,

            Event::Start(start) => {
                if stack.len() >= MAX_DEPTH {
                    return Err(Error::NestingTooDeep {
                        path: path.to_path_buf(),
                        line: line_of(source, before),
                        limit: MAX_DEPTH,
                    });
                }

                let element =
                    element(&start, false, before..after).map_err(|error| syntax(before, error))?;

                stack.push(Open {
                    element,
                    start: before,
                });
                continue;
            }

            Event::End(_) => {
                let Some(mut open) = stack.pop() else {
                    return Err(syntax(
                        before,
                        IllFormedError::UnmatchedEndTag(raw.to_owned()).into(),
                    ));
                };

                open.element.span = open.start..after;
                Node::Element(open.element)
            }

            Event::Empty(start) => Node::Element(
                element(&start, true, before..after).map_err(|error| syntax(before, error))?,
            ),
            Event::Text(_) | Event::GeneralRef(_) => Node::Text(raw.to_owned()),
            Event::CData(_) => Node::CData(raw.to_owned()),
            Event::Comment(_) => Node::Comment(raw.to_owned()),
            Event::Decl(_) => Node::Declaration(declaration(raw)),
            Event::PI(_) => Node::Instruction(raw.to_owned()),
            Event::DocType(_) => Node::Doctype(raw.to_owned()),
        };

        let children = match stack.last_mut() {
            Some(open) => &mut open.element.children,
            None => &mut document.children,
        };

        push(children, node);
    }

    if let Some(open) = stack.pop() {
        return Err(syntax(
            source.len(),
            IllFormedError::MissingEndTag(open.element.name).into(),
        ));
    }
    Ok(document)
}

fn offset(position: u64) -> usize {
    usize::try_from(position).unwrap_or(usize::MAX)
}

fn line_of(source: &str, offset: usize) -> usize {
    source[..offset.min(source.len())].matches('\n').count() + 1
}

fn push(children: &mut Vec<Node>, node: Node) {
    if let (Node::Text(addition), Some(Node::Text(existing))) = (&node, children.last_mut()) {
        existing.push_str(addition);
        return;
    }

    children.push(node);
}

fn element(
    start: &BytesStart<'_>,
    self_closing: bool,
    span: Range<usize>,
) -> std::result::Result<Element, quick_xml::Error> {
    let name = start.name().as_ref().to_owned();
    let mut attributes = Vec::new();

    for attribute in start.attributes() {
        let attribute = attribute?;

        attributes.push(Attribute {
            name: attribute.key.as_ref().to_owned(),
            value: attribute.value.into_owned(),
        });
    }

    Ok(Element {
        name,
        attributes,
        children: Vec::new(),
        self_closing,
        span,
    })
}

fn declaration(raw: &str) -> String {
    let Some(inner) = raw
        .strip_prefix("<?xml")
        .and_then(|rest| rest.strip_suffix("?>"))
    else {
        return raw.to_owned();
    };

    let mut pairs = Vec::new();
    let mut rest = inner.trim_start();

    while !rest.is_empty() {
        let Some((name, after_name)) = rest.split_once('=') else {
            return raw.to_owned();
        };
        let after_equals = after_name.trim_start();
        let Some(quote) = after_equals
            .chars()
            .next()
            .filter(|c| matches!(c, '"' | '\''))
        else {
            return raw.to_owned();
        };

        let Some((value, after_value)) = after_equals[1..].split_once(quote) else {
            return raw.to_owned();
        };

        if value.contains('"') {
            return raw.to_owned();
        }

        pairs.push(format!("{}=\"{value}\"", name.trim()));
        rest = after_value.trim_start();
    }

    format!("<?xml {}?>", pairs.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(source: &str) -> Document {
        parse(source, Path::new("pom.xml")).unwrap()
    }

    #[test]
    fn builds_an_owned_tree() {
        let source = "<?xml version='1.0' encoding=\"UTF-8\"?>\n<!-- c -->\n<a x='1' y=\"2\">t &amp; u<b/><![CDATA[z]]></a>\n";

        let document = parsed(source);

        assert_eq!(
            document.children[0],
            Node::Declaration("<?xml version=\"1.0\" encoding=\"UTF-8\"?>".to_owned())
        );
        assert_eq!(document.children[2], Node::Comment("<!-- c -->".to_owned()));

        let Node::Element(root) = &document.children[4] else {
            panic!("expected the root element");
        };

        assert_eq!(root.name, "a");
        assert_eq!(
            root.attributes,
            vec![
                Attribute {
                    name: "x".to_owned(),
                    value: "1".to_owned()
                },
                Attribute {
                    name: "y".to_owned(),
                    value: "2".to_owned()
                }
            ]
        );
        assert_eq!(root.children[0], Node::Text("t &amp; u".to_owned()));
        assert!(matches!(&root.children[1], Node::Element(b) if b.self_closing && b.name == "b"));
        assert_eq!(root.children[2], Node::CData("<![CDATA[z]]>".to_owned()));
        assert_eq!(
            &source[root.span.clone()],
            "<a x='1' y=\"2\">t &amp; u<b/><![CDATA[z]]></a>"
        );
    }

    #[test]
    fn malformed_documents_are_errors() {
        for source in [
            "<a><b></a>",
            "<a>",
            "<a x=1/>",
            "</a>",
            "<a x='1' x='2'/>",
            "<a>&</a>",
        ] {
            let error = parse(source, Path::new("pom.xml")).unwrap_err();

            assert!(
                matches!(error, Error::XmlSyntax { .. }),
                "{source:?} gave {error:?}"
            );
        }
    }

    #[test]
    fn deep_nesting_is_refused() {
        let source = "<a>".repeat(MAX_DEPTH + 1);

        let error = parse(&source, Path::new("pom.xml")).unwrap_err();

        assert!(matches!(error, Error::NestingTooDeep { .. }));
    }

    #[test]
    fn unusual_declarations_are_kept() {
        assert_eq!(
            declaration("<?xml version = '1.0'  standalone='yes' ?>"),
            "<?xml version=\"1.0\" standalone=\"yes\"?>"
        );
        assert_eq!(declaration("<?xml version?>"), "<?xml version?>");
    }
}
