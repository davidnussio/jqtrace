use jqtrace::{trace, Options, Plan};
use serde_json::{json, Value};

#[test]
fn duplicate_outputs_drops_and_fanout() {
    let t = trace(
        ".[] | select(.keep) | .items[] | (.,.)",
        json!([
            {"keep":true,"items":[7,7]},{"keep":false},{"keep":true,"items":[7]}
        ]),
    )
    .unwrap();
    assert_eq!(t.output, vec![json!(7); 6]);
    let mut cursor = t.replay().unwrap();
    assert_eq!(cursor.current().id, 0);
    assert!(cursor.backward().is_none());
    assert_eq!(cursor.forward().unwrap().id, 1);
    assert_eq!(cursor.children(0), Some(0..1));
    assert_eq!(cursor.children(1), Some(1..1));
    assert_eq!(cursor.children(2), Some(1..2));
    assert_eq!(cursor.children(3), None);
    assert!(cursor.seek(99).is_none());
    assert_eq!(cursor.current().id, 1);
    assert_eq!(cursor.seek(3).unwrap().outputs, 6);
    assert!(cursor.forward().is_none());
    assert_eq!(cursor.backward().unwrap().id, 2);
    assert_eq!(cursor.children(0), Some(0..2));
    assert_eq!(t.replay().unwrap().current().id, 0);
    for (index, path) in [
        [0, 0, 0, 0],
        [0, 0, 0, 1],
        [0, 0, 1, 2],
        [0, 0, 1, 3],
        [2, 1, 2, 4],
        [2, 1, 2, 5],
    ]
    .iter()
    .enumerate()
    {
        let hops = t.lineage(index).unwrap();
        assert_eq!(hops.iter().map(|h| h.output).collect::<Vec<_>>(), *path);
        assert_eq!(hops[0].value.unwrap()["keep"], true);
    }
    assert!(t.lineage(6).is_none());
    assert!(t.ancestry(99, 0).is_none());
}

#[test]
fn no_payloads_and_null_are_distinct() {
    let plan = Plan::compile(".[] | .").unwrap();
    let t = plan
        .run(
            json!([null, null]),
            Options {
                samples: 0,
                ..Default::default()
            },
        )
        .unwrap();
    assert!(t.events.is_empty());
    let hops = t.lineage(1).unwrap();
    assert!(hops[0].value.is_none());
    assert_eq!(hops[1].value, Some(&Value::Null));
    assert_eq!(hops[1].input, 1);
    let t = plan
        .run(
            json!(["long", 1]),
            Options {
                sample_bytes: 1,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(t.ancestry(0, 1).unwrap()[0].value, Some(&json!(1)));
    assert!(t.ancestry(0, 0).unwrap()[0].value.is_none());
}

#[test]
fn diagnostics_use_all_inputs_and_edits_use_utf8_spans() {
    let source = ".[] # 🚀\n | select( .active == \"true\" ) | .name";
    let plan = Plan::compile(source).unwrap();
    let options = Options {
        samples: 0,
        ..Default::default()
    };
    let users = json!([{"active":true,"name":"Ada"},{"active":false}]);
    let t = plan.run(users.clone(), options).unwrap();
    assert_eq!(t.diagnostics.len(), 1);
    let d = &t.diagnostics[0];
    assert_eq!((d.code, d.stage), ("JQT001", 1));
    let edit = d.suggestion.as_ref().unwrap();
    let mut fixed = source.to_owned();
    fixed.replace_range(edit.start..edit.end, &edit.replacement);
    assert_eq!(trace(&fixed, users).unwrap().output, vec![json!("Ada")]);
    for (users, code) in [
        (json!([{}, {}]), "JQT002"),
        (json!([{"active":true},{"active":null}]), "JQT003"),
        (json!([{"active":true},{"active":"no"}]), "JQT003"),
        (json!([]), "JQT003"),
    ] {
        let t = plan.run(users, options).unwrap();
        assert_eq!(t.diagnostics.len(), 1);
        assert_eq!(t.diagnostics[0].code, code);
        assert!(t.diagnostics[0].suggestion.is_none());
    }
    assert!(plan
        .run(json!([{"active":"true"}]), options)
        .unwrap()
        .diagnostics
        .is_empty());
    assert_eq!(
        trace("select(.flag == \"false\")", json!({"flag":false}))
            .unwrap()
            .diagnostics[0]
            .code,
        "JQT001"
    );
}
