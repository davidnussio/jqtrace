use crate::{diagnostics::Check, runtime, stages, Error, Options, Stage, Trace};
use jaq_core::load::lex::{Lexer, Tok, Token};
use serde_json::Value;
use std::{fmt::Write, ops::Range};

const PROBE: &str = "__jqtrace_emit";

/// A compiled pipeline. Each run creates a fresh collector and budgets.
pub struct Plan {
    layout: Layout,
    filter: jaq_core::Filter<runtime::Engine>,
}

#[derive(Default)]
pub(crate) struct Layout {
    pub scopes: Vec<Scope>,
    pub probes: Vec<Probe>,
}

#[derive(Default)]
pub(crate) struct Scope {
    pub parent: Option<(usize, usize, &'static str)>,
    pub stages: Vec<Stage>,
    pub checks: Vec<Option<Check>>,
}

#[derive(Clone, Copy)]
pub(crate) enum Probe {
    Enter(usize),
    Emit(usize, usize),
}

// Only rewrite complete wrappers. Pipes in strings, predicates, bindings,
// update paths and arbitrary function arguments must retain their semantics.
fn body(expression: &str) -> Option<(&'static str, Range<usize>)> {
    let tokens = Lexer::new(expression).lex().ok()?;
    let (kind, block) = match tokens.as_slice() {
        [Token("map", _), Token(s, Tok::Block(_))] if s.starts_with('(') => ("map", *s),
        [Token(s, Tok::Block(_))] if s.starts_with('[') => ("array", *s),
        [Token(s, Tok::Block(_))] if s.starts_with('(') => ("group", *s),
        _ => return None,
    };
    let offset = jaq_core::load::span(expression, block).start;
    Some((kind, offset + 1..expression.len() - 1))
}

impl Layout {
    fn probe(&mut self, code: &mut String, target: Probe) {
        write!(code, "{PROBE}({})", self.probes.len()).unwrap();
        self.probes.push(target);
    }

    fn pipeline(
        &mut self,
        source: &str,
        offset: usize,
        spans: Vec<Range<usize>>,
        depth: usize,
        code: &mut String,
    ) {
        let scope = self.scopes.len() - 1;
        if scope != 0 {
            self.probe(code, Probe::Enter(scope));
            code.push_str(" | ");
        }
        for (id, range) in spans.into_iter().enumerate() {
            let start = offset + range.start;
            let end = offset + range.end;
            let expression = &source[start..end];
            if id > 0 {
                code.push_str(" | ");
            }
            code.push('(');
            let child =
                (depth > 0)
                    .then(|| body(expression))
                    .flatten()
                    .and_then(|(kind, inner)| {
                        let spans = stages(&expression[inner.clone()]).ok()?;
                        if kind == "group" && spans.len() < 2 {
                            return None;
                        }
                        Some((kind, inner, spans))
                    });
            if let Some((kind, inner, spans)) = child {
                self.scopes.push(Scope {
                    parent: Some((scope, id, kind)),
                    ..Default::default()
                });
                code.push_str(&expression[..inner.start]);
                self.pipeline(source, start + inner.start, spans, depth - 1, code);
                code.push_str(&expression[inner.end..]);
            } else {
                code.push_str(expression);
            }
            code.push_str(") | ");
            self.probe(code, Probe::Emit(scope, id));
            let stage = Stage {
                id,
                start,
                end,
                expression: expression.to_owned(),
                inputs: 0,
                outputs: 0,
                omitted: 0,
                links: vec![],
            };
            self.scopes[scope].checks.push(Check::parse(&stage));
            self.scopes[scope].stages.push(stage);
        }
    }
}

impl Plan {
    pub fn compile(source: &str) -> Result<Self, Error> {
        Self::build(source, 0)
    }

    /// Observe nested map, array and parenthesized pipelines in the same run.
    pub fn compile_nested(source: &str) -> Result<Self, Error> {
        Self::build(source, 8)
    }

    fn build(source: &str, depth: usize) -> Result<Self, Error> {
        let spans = stages(source)?;
        if source.contains(PROBE) {
            return Err(Error::Unsupported {
                message: format!("reserved name {PROBE}"),
            });
        }
        let mut code = String::new();
        let mut layout = Layout::default();
        layout.scopes.push(Scope::default());
        layout.pipeline(source, 0, spans, depth, &mut code);
        let filter = runtime::compile(&code, Some(PROBE))?;
        Ok(Self { layout, filter })
    }
    pub fn run(&self, input: Value, options: Options) -> Result<Trace, Error> {
        runtime::execute(&self.filter, &self.layout, input, options)
    }
}
