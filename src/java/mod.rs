pub mod format;
pub mod index;
pub mod lexer;
pub mod parser;
pub mod rewrite;
pub mod syntax;
pub mod verify;

use std::path::Path;

use self::{index::AnnotationIndex, lexer::lex, parser::parse};
use crate::{
    config::Style,
    error::{Error, Result},
};

pub fn format(source: &str, style: &Style, path: &Path) -> Result<String> {
    format_with(source, style, path, &AnnotationIndex::default())
}

pub fn format_with(
    source: &str,
    style: &Style,
    path: &Path,
    index: &AnnotationIndex,
) -> Result<String> {
    let (lexed, tree, output) = format_unverified(source, style, path, index)?;

    verify::check(&lexed, &tree, &output, &style.java).map_err(|reason| Error::UnsafeFormat {
        path: path.to_path_buf(),
        reason,
    })?;
    Ok(output)
}

pub fn format_unverified<'a>(
    source: &'a str,
    style: &Style,
    path: &Path,
    index: &AnnotationIndex,
) -> Result<(lexer::Lexed<'a>, syntax::Node, String)> {
    let lexed = lex(source);

    if let Some(offset) = lexed.unterminated {
        return Err(Error::UnterminatedLiteral {
            path: path.to_path_buf(),
            line: lexed.line_of(offset),
        });
    }

    let tree = parse(&lexed).map_err(|error| {
        let token = lexed.tokens[error.token];
        Error::JavaSyntax {
            path: path.to_path_buf(),
            line: lexed.line_of(token.start),
            column: lexed.column_of(token.start),
            expected: error.expected,
            found: if token.kind == lexer::TokenKind::Eof {
                "end of file".to_owned()
            } else {
                format!("`{}`", lexed.text(error.token))
            },
        }
    })?;

    let output = format::format_tree(&lexed, &tree, style, index);
    Ok((lexed, tree, output))
}
