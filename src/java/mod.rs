pub mod format;
pub mod index;
pub mod javadoc;
pub mod lexer;
pub mod packages;
pub mod parser;
pub mod rewrite;
#[cfg(feature = "cli")]
pub mod source_tree;
pub mod syntax;
pub mod verify;

use std::path::Path;

use self::{
    lexer::lex,
    parser::{Recovery, parse_with},
};
use crate::{
    Context,
    config::Style,
    error::{Error, Result},
};

pub fn format(source: &str, style: &Style, path: &Path) -> Result<String> {
    format_with(source, style, path, &Context::default())
}

pub fn format_with(
    source: &str,
    style: &Style,
    path: &Path,
    context: &Context<'_>,
) -> Result<String> {
    let (lexed, tree, output) = format_unverified(source, style, path, context)?;
    let recovery = recovery(context);

    verify::check_with(
        &lexed,
        &tree,
        &output,
        &style.java,
        recovery,
        context.packages,
    )
    .map_err(|reason| Error::UnsafeFormat {
        path: path.to_path_buf(),
        reason,
    })?;
    Ok(output)
}

pub fn format_unverified<'a>(
    source: &'a str,
    style: &Style,
    path: &Path,
    context: &Context<'_>,
) -> Result<(lexer::Lexed<'a>, syntax::Node, String)> {
    let lexed = lex(source);

    if let Some(offset) = lexed.unterminated {
        return Err(Error::UnterminatedLiteral {
            path: path.to_path_buf(),
            line: lexed.line_of(offset),
        });
    }

    let tree = parse_with(&lexed, recovery(context)).map_err(|error| {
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

    let output = format::format_tree(&lexed, &tree, style, context);
    Ok((lexed, tree, output))
}

fn recovery(context: &Context<'_>) -> Recovery {
    if context.allow_errors {
        Recovery::On
    } else {
        Recovery::Off
    }
}
