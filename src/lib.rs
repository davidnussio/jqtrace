//! Single-pass tracing of top-level jaq pipelines.
//!
//! ```
//! let plan = jqtrace::Plan::compile(".[] | select(.)").unwrap();
//! let trace = plan.run(serde_json::json!([false, true]), Default::default()).unwrap();
//! assert_eq!(trace.stages[1].outputs, 1);
//! ```
#![deny(unsafe_code)]
mod collector;
mod diagnostics;
mod replay;
pub use diagnostics::{Diagnostic, Edit};
pub use replay::{Hop, Link, Replay};
mod parser;
mod planner;
mod runtime;
#[cfg(target_arch = "wasm32")]
mod wasm;

pub use parser::stages;
pub use planner::Plan;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, thiserror::Error, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Error {
    #[error("parser at byte {offset}: {message}")]
    Syntax { offset: usize, message: String },
    #[error("unsupported filter: {message}")]
    Unsupported { message: String },
    #[error("compile: {message}")]
    Compile { message: String },
    #[error("execution: {message}")]
    Runtime { message: String },
    #[error("{resource} limit ({limit}) exceeded")]
    Limit {
        resource: &'static str,
        limit: usize,
    },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Options {
    /// Maximum number of sampled emissions per stage. Zero keeps counts only.
    pub samples: usize,
    /// Total compact JSON payload budget for samples, excluding metadata.
    pub sample_bytes: usize,
    /// Hard stop on total stage emissions, even when sampling is off.
    pub max_events: usize,
    /// Hard stop on compact JSON payload bytes of the final stream.
    pub output_bytes: usize,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            samples: 20,
            sample_bytes: 1024 * 1024,
            max_events: 100_000,
            output_bytes: 8 * 1024 * 1024,
        }
    }
}

/// A child pipeline aggregates calls in execution order. Each entry points
/// to the enclosing stage's input, including calls that emitted nothing.
#[derive(Debug, Serialize)]
pub struct Nested {
    pub stage: usize,
    pub kind: &'static str,
    pub entries: Vec<Link>,
    pub samples: Vec<Value>,
    pub trace: Trace,
}

#[derive(Debug, Default, Serialize)]
pub struct Trace {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub nested: Vec<Nested>,
    pub stages: Vec<Stage>,
    pub events: Vec<TraceEvent>,
    /// Only the root owns full output. Nested emissions use sampled events.
    pub output: Vec<Value>,
    pub diagnostics: Vec<Diagnostic>,
}

/// A source range is a half-open UTF-8 byte interval, relative to the original filter.
#[derive(Debug, Clone, Serialize)]
pub struct Stage {
    pub id: usize,
    pub start: usize,
    pub end: usize,
    pub expression: String,
    pub inputs: usize,
    pub outputs: usize,
    pub omitted: usize,
    pub links: Vec<Link>,
}

#[derive(Debug, Serialize)]
pub struct TraceEvent {
    pub stage: usize,
    pub value: Value,
}

/// Compile and trace one JSON input with default limits.
pub fn trace(source: &str, input: Value) -> Result<Trace, Error> {
    Plan::compile(source)?.run(input, Options::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parity_with_unmodified_jaq() {
        let cases: Vec<(String, Value, Vec<usize>, Vec<Value>)> =
            serde_json::from_str(include_str!("../tests/cases.json")).unwrap();
        for (source, input, counts, expected) in cases {
            let baseline = runtime::baseline(&source, input.clone()).unwrap();
            assert_eq!(baseline, expected, "{source}");
            let result = trace(&source, input).unwrap();
            assert_eq!(result.output, baseline, "{source}");
            assert_eq!(
                result.stages.iter().map(|s| s.outputs).collect::<Vec<_>>(),
                counts,
                "{source}"
            );
        }
    }
}
