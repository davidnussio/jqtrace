use jqtrace::{stages, trace, Error, Options, Plan};
use serde_json::{json, Value};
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
        assert!(Plan::compile(code).is_err(), "{code}");
    }
}
#[test]
fn events_preserve_order_and_runs_are_isolated() {
    let plan = Plan::compile(".[] | select(.)").unwrap();
    let r = plan.run(json!([false, true]), Options::default()).unwrap();
    assert_eq!(
        json!(r.events),
        json!([{"stage":0,"value":false},{"stage":0,"value":true},{"stage":1,"value":true}])
    );
    assert!(matches!(
        plan.run(Value::Null, Options::default()),
        Err(Error::Runtime { .. })
    ));
    assert!(plan
        .run(json!([]), Options::default())
        .unwrap()
        .events
        .is_empty());
}
#[test]
fn limits() {
    let p = Plan::compile(".[] | . + 1").unwrap();
    let input = json!([1, 2, 3]);
    let r = p
        .run(
            input.clone(),
            Options {
                samples: 1,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(r.events.len(), 2);
    assert_eq!(r.stages[0].omitted, 2);
    assert_eq!(r.stages[1].inputs, 3);
    assert_eq!(r.output, vec![json!(2), json!(3), json!(4)]);
    let r = p
        .run(
            input.clone(),
            Options {
                sample_bytes: 1,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(r.events.len(), 1);
    for options in [
        Options {
            max_events: 4,
            ..Default::default()
        },
        Options {
            output_bytes: 2,
            ..Default::default()
        },
    ] {
        assert!(matches!(
            p.run(input.clone(), options),
            Err(Error::Limit { .. })
        ));
    }
    assert_eq!(p.run(input, Options::default()).unwrap().events.len(), 6);
}
#[test]
fn errors_are_classified() {
    assert!(matches!(
        trace(". |", Value::Null),
        Err(Error::Syntax { offset: 3, .. })
    ));
    assert!(matches!(
        trace("bad_fn", Value::Null),
        Err(Error::Compile { .. })
    ));
    assert!(matches!(
        trace("error", json!("failed")),
        Err(Error::Runtime { .. })
    ));
}

#[test]
fn samples_cannot_break_a_valid_final_result() {
    let t = trace("1 / 0 | tostring", Value::Null).unwrap();
    assert_eq!(t.stages[0].omitted, 1);
    assert_eq!(t.output, vec![json!("Infinity")]);
}
