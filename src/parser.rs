use crate::Error;
use jaq_core::load::{
    lex::{Lexer, Token},
    parse::Parser,
    span,
};
use std::ops::Range;

fn validate(source: &str, tokens: &[Token<&str>]) -> Result<(), Error> {
    Parser::new(tokens)
        .parse(Parser::term)
        .map(|_| ())
        .map_err(|errors| {
            let (expected, found) = &errors[0];
            let offset = found.map_or(source.len(), |t| span(source, t.0).start);
            Error::Syntax {
                offset,
                message: format!("expected {}", expected.as_str()),
            }
        })
}

/// Locate top-level stages, retaining nested blocks and quoted pipes.
pub fn stages(source: &str) -> Result<Vec<Range<usize>>, Error> {
    let tokens = Lexer::new(source).lex().map_err(|errors| {
        let (expected, found) = &errors[0];
        Error::Syntax {
            offset: span(source, found).start,
            message: format!("expected {}", expected.as_str()),
        }
    })?;
    validate(source, &tokens)?;
    if let Some(t) = tokens.iter().find(|t| {
        matches!(
            t.0,
            "as" | "def" | "if" | "try" | "reduce" | "foreach" | "label"
        )
    }) {
        return Err(Error::Unsupported {
            message: format!("group the expression containing '{}' in parentheses", t.0),
        });
    }
    tokens
        .split(|t| t.0 == "|")
        .map(|part| {
            validate(source, part)?;
            let first = part.first().ok_or_else(|| Error::Syntax {
                offset: source.len(),
                message: "empty stage".into(),
            })?;
            Ok(span(source, first.0).start..span(source, part[part.len() - 1].0).end)
        })
        .collect()
}
