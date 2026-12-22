//! Experimental tracing of linear jaq pipelines on trusted JSON fixtures.
#![deny(unsafe_code)]
use jaq_core::{
    load::{lex::Lexer, parse::Parser, span, Arena, File, Loader},
    Bind, Compiler, Ctx, Native, RcIter,
};
use jaq_json::Val;
use serde_json::{json, Value};
use std::{cell::RefCell, ops::Range};

#[cfg(target_arch = "wasm32")]
mod wasm;

const PROBE: &str = "__jqtrace_emit";

// jaq 2.x native callbacks are function pointers. One synchronous run per thread.
thread_local! {
    static EVENTS: RefCell<Vec<(usize, Val)>> = const { RefCell::new(Vec::new()) };
}

pub fn stages(source: &str) -> Result<Vec<Range<usize>>, String> {
    if source.contains(PROBE) {
        return Err(format!("reserved probe name: {PROBE}"));
    }
    let tokens = Lexer::new(source)
        .lex()
        .map_err(|e| format!("lexer: {e:?}"))?;
    Parser::new(&tokens)
        .parse(Parser::term)
        .map_err(|e| format!("parser: {e:?}"))?;
    // Nested blocks and strings are single tokens. Reject ungrouped control flow
    // whose pipes can bind inside the expression instead of between stages.
    if tokens.iter().any(|t| {
        matches!(
            t.0,
            "as" | "def" | "if" | "try" | "reduce" | "foreach" | "label"
        )
    }) {
        return Err("unsupported top-level scope or control flow; group it in parentheses".into());
    }
    tokens
        .split(|t| t.0 == "|")
        .map(|part| {
            Parser::new(part)
                .parse(Parser::term)
                .map_err(|e| format!("stage: {e:?}"))?;
            let first = part.first().ok_or("empty stage")?;
            let last = part.last().ok_or("empty stage")?;
            Ok(span(source, first.0).start..span(source, last.0).end)
        })
        .collect()
}

fn run(code: &str, input: Value, instrument: bool) -> Result<Vec<Value>, String> {
    let loader = Loader::new(jaq_std::defs().chain(jaq_json::defs()));
    let arena = Arena::default();
    let modules = loader
        .load(&arena, File { code, path: () })
        .map_err(|e| format!("load: {e:?}"))?;
    let probe = (
        PROBE,
        Box::<[Bind]>::from([Bind::Var(())]),
        Native::<Val>::new(|_, (mut ctx, value)| {
            if let Val::Int(stage) = ctx.pop_var() {
                EVENTS.with_borrow_mut(|events| events.push((stage as usize, value.clone())));
            }
            Box::new(std::iter::once(Ok(value)))
        }),
    );
    let funs = jaq_std::funs()
        .chain(jaq_json::funs())
        .chain(instrument.then_some(probe));
    let filter = Compiler::default()
        .with_funs(funs)
        .compile(modules)
        .map_err(|e| format!("compile: {e:?}"))?;
    let inputs = RcIter::new(std::iter::empty());
    let stream = filter.run((Ctx::new([], &inputs), Val::from(input)));
    stream
        .map(|v| v.map(Value::from).map_err(|e| e.to_string()))
        .collect()
}

pub fn trace(source: &str, input: Value) -> Result<Value, String> {
    let spans = stages(source)?;
    let code = spans
        .iter()
        .enumerate()
        .map(|(i, r)| format!("({}) | {PROBE}({i})", &source[r.clone()]))
        .collect::<Vec<_>>()
        .join(" | ");
    EVENTS.with_borrow_mut(Vec::clear);
    let output = run(&code, input, true);
    let events = EVENTS.take();
    let output = output?;
    let mut counts = vec![0usize; spans.len()];
    let events = events
        .into_iter()
        .map(|(id, v)| {
            counts[id] += 1;
            json!({"stage":id,"value":Value::from(v)})
        })
        .collect::<Vec<_>>();
    let stages = spans
        .into_iter()
        .enumerate()
        .map(|(id, r)| {
            json!({
                "id":id,"start":r.start,"end":r.end,"expression":&source[r],
                "inputs":if id==0 {1} else {counts[id-1]}, "outputs":counts[id]
            })
        })
        .collect::<Vec<_>>();
    Ok(json!({"stages":stages,"events":events,"output":output}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parity_with_unmodified_jaq() {
        let cases: Vec<(String, Value, Vec<usize>, Vec<Value>)> =
            serde_json::from_str(include_str!("../tests/cases.json")).unwrap();
        for (source, input, counts, expected) in cases {
            let baseline = run(&source, input.clone(), false).unwrap();
            assert_eq!(baseline, expected, "{source}");
            let result = trace(&source, input).unwrap();
            assert_eq!(result["output"], json!(baseline), "{source}");
            let actual: Vec<_> = result["stages"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s["outputs"].clone())
                .collect();
            assert_eq!(json!(actual), json!(counts), "{source}");
        }
    }
    #[test]
    fn byte_spans_exclude_comments() {
        let code = "  \"🚀|\" # | comment
           |  .   | . ";
        let spans = stages(code).unwrap();
        assert_eq!(spans[0], 2..9);
        assert_eq!(
            spans.iter().map(|r| &code[r.clone()]).collect::<Vec<_>>(),
            ["\"🚀|\"", ".", "."]
        );
        assert!(spans[1].start < spans[2].start);
    }
    #[test]
    fn reject_ambiguous_or_invalid_filters() {
        for code in [
            ". |",
            "map(",
            ". as $x | $x",
            "if . then . | . else . end",
            "__jqtrace_emit(0)",
            "",
        ] {
            assert!(stages(code).is_err(), "{code}");
        }
    }
    #[test]
    fn events_preserve_order_and_runs_are_isolated() {
        let r = trace(".[] | select(.)", json!([false, true])).unwrap();
        assert_eq!(
            r["events"],
            json!([{"stage":0,"value":false},{"stage":0,"value":true},{"stage":1,"value":true}])
        );
        let code = ".[] | error";
        assert_eq!(
            trace(code, json!([1])).unwrap_err(),
            run(code, json!([1]), false).unwrap_err()
        );
        assert_eq!(trace("empty", Value::Null).unwrap()["events"], json!([]));
    }
}
