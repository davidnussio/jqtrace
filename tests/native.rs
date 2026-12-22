#[test]
#[cfg(target_pointer_width = "64")]
fn integer_boundary_on_64_bit_hosts() {
    use serde_json::json;
    let result = jqtrace::trace(". | . + 1", json!(2147483647)).unwrap();
    assert_eq!(result["output"], json!([2147483648_i64]));
}
