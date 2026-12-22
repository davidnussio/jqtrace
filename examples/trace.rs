use serde_json::json;

fn main() -> Result<(), String> {
    let input = json!({"users":[
        {"name":"Ada","active":true},
        {"name":"Lin","active":false},
        {"name":"Max","active":true}
    ]});
    let filter = std::env::args()
        .nth(1)
        .unwrap_or_else(|| ".users[] | select(.active) | .name".into());
    let trace = jqtrace::trace(&filter, input)?;
    for stage in trace["stages"].as_array().ok_or("missing stages")? {
        println!(
            "{} → {}  {}",
            stage["inputs"],
            stage["outputs"],
            stage["expression"].as_str().unwrap_or_default()
        );
    }
    println!("{}", trace["output"]);
    Ok(())
}
