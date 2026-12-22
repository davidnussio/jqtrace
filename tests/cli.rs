use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

fn cli(args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_jqtrace"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn text_is_pipe_friendly() {
    let out = cli(&[".[] | . + 1", "-"], "[0,1]");
    assert!(out.status.success());
    assert_eq!(out.stdout, b"1\n2\n");
    assert!(String::from_utf8(out.stderr).unwrap().contains("1 → 2"));
    let out = cli(&["--explain", ".[] | select(false) | ."], "[null]");
    assert!(out.status.success() && out.stdout.is_empty());
    assert_eq!(
        String::from_utf8(out.stderr)
            .unwrap()
            .matches("Stream became empty")
            .count(),
        1
    );
}

#[test]
fn file_and_json_report() {
    let out = cli(
        &[
            "--format",
            "json",
            "--samples",
            "1",
            ".[0][3][]",
            "tests/cases.json",
        ],
        "",
    );
    assert!(out.status.success() && out.stderr.is_empty());
    let trace: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(trace["output"], json!(["Ada", "Max"]));
    assert_eq!(trace["stages"][0]["omitted"], 1);
    assert_eq!(trace["events"].as_array().unwrap().len(), 1);
}

#[test]
fn failures_have_no_partial_output() {
    for (args, input, reason) in [
        (vec!["."], "{", "stdin"),
        (
            vec![".", "missing-jqtrace-file"],
            "",
            "missing-jqtrace-file",
        ),
        (vec![". |"], "null", "parser"),
        (vec!["--max-events", "1", ".[]"], "[1,2]", "events limit"),
        (vec![".[] | error"], "[1]", "execution"),
        (vec!["--output-bytes", "1", ".[]"], "[1,2]", "output bytes"),
    ] {
        let out = cli(&args, input);
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8(out.stderr).unwrap().contains(reason));
    }
}

#[test]
fn inspect_without_changing_stdout() {
    let out = cli(&["--lineage", "2", ".[] | select(.) | ."], "[1,false,1]");
    assert_eq!(out.stdout, b"1\n1\n");
    assert!(String::from_utf8(out.stderr)
        .unwrap()
        .contains("input #3 → output #2"));
    let out = cli(
        &["--step", "2", "--explain", r#".[] | select(.ok == "true")"#],
        r#"[{"ok":true}]"#,
    );
    let log = String::from_utf8(out.stderr).unwrap();
    assert!(log.contains("JQT001") && log.contains("Try: .[] | select(.ok == true)"));
    assert!(!log.lines().any(|line| line.starts_with("01  ")));
    for flag in ["--lineage", "--step"] {
        let out = cli(&[flag, "2", "."], "null");
        assert!(!out.status.success() && out.stdout.is_empty());
    }
}

#[test]
fn nested_counts_do_not_pollute_stdout() {
    let out = cli(&["--nested", "map(select(.) | tostring)"], "[false,true]");
    assert!(out.status.success());
    assert_eq!(out.stdout, b"[\"true\"]\n");
    assert!(String::from_utf8(out.stderr)
        .unwrap()
        .contains("1.1  2 → 1  select(.)"));
}
