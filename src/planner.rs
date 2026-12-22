use crate::{runtime, stages, Error, Options, Stage, Trace};
use serde_json::Value;
use std::fmt::Write;

/// A compiled pipeline. Each run creates a fresh collector and budgets.
pub struct Plan {
    stages: Vec<Stage>,
    checks: Vec<Option<crate::diagnostics::Check>>,
    filter: jaq_core::Filter<runtime::Engine>,
}
impl Plan {
    pub fn compile(source: &str) -> Result<Self, Error> {
        let spans = stages(source)?;
        let mut code = String::new();
        let mut stages = Vec::new();
        // Avoid intercepting a user-defined function or making an undefined call valid.
        let probe = "__jqtrace_emit";
        if source.contains(probe) {
            return Err(Error::Unsupported {
                message: format!("reserved name {probe}"),
            });
        }
        for (id, range) in spans.into_iter().enumerate() {
            let expression = source[range.clone()].to_owned();
            if id > 0 {
                code.push_str(" | ");
            }
            write!(code, "({expression}) | {probe}({id})").unwrap();
            stages.push(Stage {
                id,
                start: range.start,
                end: range.end,
                expression,
                inputs: 0,
                outputs: 0,
                omitted: 0,
                links: Vec::new(),
            });
        }
        let filter = runtime::compile(&code, Some(probe))?;
        let checks = stages
            .iter()
            .map(crate::diagnostics::Check::parse)
            .collect();
        Ok(Self {
            stages,
            filter,
            checks,
        })
    }
    pub fn run(&self, input: Value, options: Options) -> Result<Trace, Error> {
        runtime::execute(
            &self.filter,
            self.stages.clone(),
            self.checks.clone(),
            input,
            options,
        )
    }
}
