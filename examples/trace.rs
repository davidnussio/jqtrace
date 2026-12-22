use serde_json::json;

fn main() -> Result<(), jqtrace::Error> {
    let input = json!({"users":[
        {"name":"Ada","active":true},
        {"name":"Lin","active":false},
        {"name":"Max","active":true}
    ]});
    let filter = std::env::args()
        .nth(1)
        .unwrap_or_else(|| ".users[] | select(.active) | .name".into());
    let trace = jqtrace::trace(&filter, input)?;
    for stage in trace.stages {
        println!("{} → {}  {}", stage.inputs, stage.outputs, stage.expression);
    }
    println!("{}", json!(trace.output));
    Ok(())
}
