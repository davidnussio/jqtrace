use jqtrace::{trace, Error, Options, Plan};
use serde_json::json;

#[test]
fn entries_include_drops_and_keep_parent_ordinals_across_calls() {
    let src = ".[] | map(select(.keep) | .v | (., .)) | length";
    let data = json!([[{"keep":false},{"keep":true,"v":7}],[],[{"keep":true,"v":7}]]);
    let plan = Plan::compile_nested(src).unwrap();
    let report = plan.run(data.clone(), Options::default()).unwrap();
    let flat = trace(src, data).unwrap();
    assert!(flat.nested.is_empty());
    assert_eq!(report.output, flat.output);
    assert_eq!(report.output, [json!(2), json!(0), json!(2)]);
    assert_eq!(report.stages[1].inputs, 3);
    let child = &report.nested[0];
    assert_eq!(child.stage, 1);
    assert_eq!(
        child.entries.iter().map(|e| e.input).collect::<Vec<_>>(),
        [0, 0, 2]
    );
    let inner = &child.trace;
    assert_eq!(inner.stages[0].inputs, 3);
    assert_eq!(inner.replay().unwrap().children(0), Some(0..0));
    assert_eq!(inner.replay().unwrap().children(1), Some(0..1));
    assert_eq!(inner.lineage(3).unwrap()[0].input, 2);
    assert_eq!(inner.lineage(3).unwrap()[2].value, Some(&json!(7)));
    assert!(plan.run(json!([]), Options::default()).unwrap().nested[0]
        .entries
        .is_empty());
}

#[test]
fn recursive_ranges_diagnostics_and_opaque_bindings() {
    let src = r#"."🍏" | map(map(select(.ok == "true") | .id)) | [.[] | length]"#;
    let data = json!({"🍏":[[{"ok":true,"id":1}],[{"ok":false,"id":2}]]});
    let t = Plan::compile_nested(src)
        .unwrap()
        .run(data.clone(), Options::default())
        .unwrap();
    assert_eq!(t.output, [json!([0, 0])]);
    assert_eq!(t.nested.len(), 2);
    assert_eq!(t.nested[1].kind, "array");
    let sub = &t.nested[0].trace.nested[0];
    assert_eq!(sub.entries[1].input, 1);
    let edit = sub.trace.diagnostics[0].suggestion.as_ref().unwrap();
    assert_eq!(&src[edit.start..edit.end], r#""true""#);
    let mut fixed = src.to_owned();
    fixed.replace_range(edit.start..edit.end, &edit.replacement);
    assert_eq!(trace(&fixed, data).unwrap().output, [json!([1, 0])]);
    let r = Plan::compile_nested("(. as $x | $x) | (.[] | tostring)")
        .unwrap()
        .run(json!([1, 2]), Options::default())
        .unwrap();
    assert_eq!(r.nested.len(), 1);
    assert_eq!(r.nested[0].kind, "group");
    assert_eq!(r.output, [json!("1"), json!("2")]);
}

#[test]
fn nested_budgets_cover_dropped_inputs_and_missing_samples() {
    let plan = Plan::compile_nested("map(empty)").unwrap();
    assert!(matches!(
        plan.run(
            json!([1, 2]),
            Options {
                max_events: 1,
                ..Default::default()
            }
        ),
        Err(Error::Limit {
            resource: "events",
            ..
        })
    ));
    let p = Plan::compile_nested("map(.)").unwrap();
    let r = p
        .run(
            json!([null, null]),
            Options {
                sample_bytes: 4,
                ..Default::default()
            },
        )
        .unwrap();
    let n = &r.nested[0];
    assert_eq!(n.entries[0].sample, Some(0));
    assert_eq!(n.samples, [json!(null)]);
    assert_eq!(n.entries[1].sample, None);
    assert!(n.trace.lineage(1).unwrap()[0].value.is_none());
    assert_eq!(r.output, [json!([null, null])]);
}
