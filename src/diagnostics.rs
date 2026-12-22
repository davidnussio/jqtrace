use crate::Stage;
use jaq_core::load::{
    lex::{Lexer, Tok, Token},
    span,
};
use jaq_json::Val;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Diagnostic {
    pub code: &'static str,
    pub stage: usize,
    pub message: String,
    pub suggestion: Option<Edit>,
}

/// Suggested edit in original filter coordinates (half-open UTF-8 bytes).
#[derive(Debug, Clone, Serialize)]
pub struct Edit {
    pub start: usize,
    pub end: usize,
    pub replacement: String,
}

#[derive(Clone)]
pub(crate) struct Check {
    field: String,
    key: Val,
    edit: Option<Edit>,
    missing: usize,
    booleans: usize,
}

impl Check {
    // Deliberately narrow. Unsupported expressions still get stream diagnostics.
    pub fn parse(stage: &Stage) -> Option<Self> {
        let tokens = Lexer::new(&stage.expression).lex().ok()?;
        let [Token("select", _), Token(group, Tok::Block(inner))] = tokens.as_slice() else {
            return None;
        };
        if !group.starts_with('(') {
            return None;
        }
        let (path, literal) = match inner.as_slice() {
            [Token(path, _), Token(")", _)] => (*path, None),
            [Token(path, _), Token("==", _), Token(literal, _), Token(")", _)] => {
                (*path, Some(*literal))
            }
            _ => return None,
        };
        let field = path.strip_prefix('.')?;
        if field.is_empty() || field == "." {
            return None;
        }
        let edit = literal.and_then(|s| {
            let replacement = match s {
                r#""true""# => "true",
                r#""false""# => "false",
                _ => return None,
            };
            let range = span(&stage.expression, s);
            Some(Edit {
                start: stage.start + range.start,
                end: stage.start + range.end,
                replacement: replacement.into(),
            })
        });
        Some(Self {
            key: Val::from(field.to_owned()),
            field: field.into(),
            edit,
            missing: 0,
            booleans: 0,
        })
    }
    pub fn observe(&mut self, value: &Val) {
        if let Val::Obj(obj) = value {
            match obj.get(&self.key) {
                None => self.missing += 1,
                Some(Val::Bool(_)) => self.booleans += 1,
                _ => {}
            }
        }
    }
}

pub(crate) fn diagnose(stage: &Stage, check: Option<&Check>) -> Option<Diagnostic> {
    if stage.inputs == 0 || stage.outputs != 0 {
        return None;
    }
    let mut report = Diagnostic {
        code: "JQT003",
        stage: stage.id,
        message: "Stream became empty here. Inspect the input to this stage.".into(),
        suggestion: None,
    };
    if let Some(check) = check {
        if check.missing == stage.inputs {
            report.code = "JQT002";
            report.message = format!(
                "Field .{} was missing from every input object ({} checked).",
                check.field, stage.inputs
            );
        } else if check.booleans == stage.inputs && check.edit.is_some() {
            report.code = "JQT001";
            report.message = format!(
                ".{} was boolean in every input ({} checked), but the comparison uses a string.",
                check.field, stage.inputs
            );
            report.suggestion = check.edit.clone();
        }
    }
    Some(report)
}
