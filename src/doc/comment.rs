use unicode_width::UnicodeWidthStr;

const OPEN: &str = "/**";
const STAR: &str = " *";
const CLOSE: &str = " */";
const PREFIX_WIDTH: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocComment {
    pub blocks: Vec<Block>,
    pub one_line: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Blank,
    Verbatim(String),
    Paragraph(Paragraph),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paragraph {
    pub lead: String,
    pub indent: usize,
    pub hang: usize,
    pub units: Vec<Unit>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    pub text: String,
    pub glued: bool,
}

struct Chunk {
    text: String,
    forced: bool,
}

impl DocComment {
    pub fn one_line_text(&self) -> Option<String> {
        if !self.one_line {
            return None;
        }
        match self.blocks.as_slice() {
            [] => Some(format!("{OPEN}{CLOSE}")),
            [Block::Paragraph(paragraph)] => Some(format!("{OPEN} {}{CLOSE}", paragraph.flat())),
            _ => None,
        }
    }

    pub fn lines(&self, column: usize, indent: usize, max_width: usize) -> Vec<String> {
        if let Some(line) = self.one_line_text()
            && column + line.width() <= max_width
        {
            return vec![line];
        }

        let available = max_width.saturating_sub(indent + PREFIX_WIDTH);
        let mut lines = vec![OPEN.to_owned()];

        for block in &self.blocks {
            match block {
                Block::Blank => lines.push(STAR.to_owned()),
                Block::Verbatim(content) => lines.push(format!("{STAR}{content}")),
                Block::Paragraph(paragraph) => lines.extend(
                    paragraph
                        .fill(available)
                        .into_iter()
                        .map(|text| starred(&text)),
                ),
            }
        }

        lines.push(CLOSE.to_owned());
        lines
    }
}

fn starred(text: &str) -> String {
    if text.is_empty() {
        STAR.to_owned()
    } else {
        format!("{STAR} {text}")
    }
}

impl Paragraph {
    fn flat(&self) -> String {
        let lead = self.lead.trim_end_matches(' ');

        self.chunks()
            .into_iter()
            .map(|chunk| chunk.text)
            .fold(lead.to_owned(), |line, text| {
                if line.is_empty() {
                    text
                } else {
                    format!("{line} {text}")
                }
            })
    }

    fn chunks(&self) -> Vec<Chunk> {
        let mut chunks: Vec<Chunk> = Vec::new();

        for unit in &self.units {
            match chunks.last_mut() {
                Some(last) if unit.glued => {
                    last.text.push(' ');
                    last.text.push_str(&unit.text);
                }

                _ => chunks.push(Chunk {
                    text: unit.text.clone(),
                    forced: unit.glued,
                }),
            }
        }
        chunks
    }

    fn fill(&self, available: usize) -> Vec<String> {
        let mut lines = Vec::new();
        let mut line = format!("{}{}", " ".repeat(self.indent), self.lead);

        let mut width = line.width();
        let mut filled = !self.lead.is_empty();

        for chunk in self.chunks() {
            let chunk_width = chunk.text.width();

            if !filled || chunk.forced || width + 1 + chunk_width <= available {
                if filled {
                    line.push(' ');
                    width += 1;
                }

                line.push_str(&chunk.text);
                width += chunk_width;
                filled = true;
            } else {
                lines.push(line.trim_end_matches(' ').to_owned());
                line = format!("{}{}", " ".repeat(self.hang), chunk.text);
                width = self.hang + chunk_width;
            }
        }

        lines.push(line.trim_end_matches(' ').to_owned());
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(text: &str) -> Unit {
        Unit {
            text: text.to_owned(),
            glued: text.starts_with('@'),
        }
    }

    fn paragraph(lead: &str, hang: usize, words: &str) -> Block {
        Block::Paragraph(Paragraph {
            lead: lead.to_owned(),
            indent: 0,
            hang,
            units: words.split_whitespace().map(unit).collect(),
        })
    }

    #[test]
    fn a_paragraph_fills_each_line_greedily() {
        let comment = DocComment {
            blocks: vec![paragraph("", 0, "one two three four five six")],
            one_line: false,
        };

        assert_eq!(
            comment.lines(0, 0, 16),
            ["/**", " * one two three", " * four five six", " */"]
        );
    }

    #[test]
    fn a_word_wider_than_the_line_stands_alone() {
        let comment = DocComment {
            blocks: vec![paragraph("", 0, "a https://example.com/a/very/long/path b")],
            one_line: false,
        };

        assert_eq!(
            comment.lines(0, 0, 20),
            [
                "/**",
                " * a",
                " * https://example.com/a/very/long/path",
                " * b",
                " */"
            ]
        );
    }

    #[test]
    fn tag_continuations_hang_and_glued_words_stay_on_their_line() {
        let comment = DocComment {
            blocks: vec![paragraph("@param name", 4, "@Nullable the name of it")],
            one_line: false,
        };

        assert_eq!(
            comment.lines(0, 4, 30),
            [
                "/**",
                " * @param name @Nullable",
                " *     the name of it",
                " */"
            ]
        );
    }

    #[test]
    fn a_one_liner_stays_on_one_line_only_where_it_fits() {
        let comment = DocComment {
            blocks: vec![paragraph("", 0, "Short.")],
            one_line: true,
        };

        assert_eq!(comment.lines(4, 4, 20), ["/** Short. */"]);
        assert_eq!(comment.lines(10, 4, 20), ["/**", " * Short.", " */"]);
    }
}
