pub mod elements;
pub mod finals;
pub mod imports;
pub mod modifiers;
pub mod paragraphs;
pub mod wildcards;

use super::lexer::{Lexed, TriviaKind};

const OFF_MARKERS: [&str; 2] = ["@formatter:off", "java-formatter:off"];
const ON_MARKERS: [&str; 2] = ["@formatter:on", "java-formatter:on"];

pub fn off_regions(lexed: &Lexed<'_>) -> Vec<(u32, u32)> {
    let mut regions = Vec::new();
    let mut open: Option<u32> = None;

    for trivia in &lexed.trivia {
        if trivia.kind == TriviaKind::Whitespace {
            continue;
        }

        let text = lexed.trivia_text(trivia);
        match open {
            None if OFF_MARKERS.iter().any(|marker| text.contains(marker)) => {
                open = Some(trivia.start);
            }

            Some(start) if ON_MARKERS.iter().any(|marker| text.contains(marker)) => {
                regions.push((start, trivia.end));
                open = None;
            }

            _ => {}
        }
    }

    if let Some(start) = open {
        regions.push((start, u32::MAX));
    }
    regions
}
