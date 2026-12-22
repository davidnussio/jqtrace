use crate::{
    diagnostics::{diagnose, Check},
    Error, Link, Options, Stage, Trace, TraceEvent,
};
use jaq_json::{write, Val};
use serde_json::Value;
use std::io::{self, Write};

struct Buffer {
    bytes: Vec<u8>,
    max: usize,
}
impl Write for Buffer {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if data.len() > self.max - self.bytes.len() {
            return Err(io::Error::other("payload budget exceeded"));
        }
        self.bytes.extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

// Stop encoding at the budget instead of allocating an unbounded JSON string first.
fn encode(value: &Val, remaining: &mut usize) -> Result<Option<Value>, Error> {
    let mut buf = Buffer {
        bytes: Vec::new(),
        max: *remaining,
    };
    if write::write(&mut buf, &Default::default(), 0, value).is_err() {
        return Ok(None);
    }
    *remaining -= buf.bytes.len();
    serde_json::from_slice(&buf.bytes)
        .map(Some)
        .map_err(|e| Error::Runtime {
            message: format!("cannot represent value as JSON: {e}"),
        })
}

pub(crate) struct Collector {
    trace: Trace,
    options: Options,
    remaining_samples: usize,
    remaining_output: usize,
    checks: Vec<Option<Check>>,
    emissions: usize,
}
impl Collector {
    pub fn new(stages: Vec<Stage>, checks: Vec<Option<Check>>, options: Options) -> Self {
        Self {
            trace: Trace {
                stages,
                diagnostics: vec![],
                events: vec![],
                output: vec![],
            },
            options,
            checks,
            remaining_samples: options.sample_bytes,
            remaining_output: options.output_bytes,
            emissions: 0,
        }
    }
    pub fn observe(&mut self, id: usize, value: &Val) {
        if let Some(Some(check)) = self.checks.get_mut(id) {
            check.observe(value);
        }
    }
    pub fn emit(&mut self, id: usize, value: &Val) -> Result<(), Error> {
        if self.emissions >= self.options.max_events {
            return Err(Error::Limit {
                resource: "events",
                limit: self.options.max_events,
            });
        }
        self.emissions += 1;
        // jaq evaluates linear pipes depth first. All emissions for one input
        // precede the next upstream emission, including fan-out and drops.
        self.observe(id + 1, value);
        let input = if id == 0 {
            0
        } else {
            self.trace.stages[id - 1].outputs - 1
        };
        let stage = &mut self.trace.stages[id];
        stage.outputs += 1;
        if stage.outputs <= self.options.samples && self.remaining_samples > 0 {
            // Intermediate values (e.g. infinity before tostring) may not be JSON.
            // Sampling must never change whether the actual filter succeeds.
            if let Ok(Some(value)) = encode(value, &mut self.remaining_samples) {
                stage.links.push(Link {
                    input,
                    sample: Some(self.trace.events.len()),
                });
                self.trace.events.push(TraceEvent { stage: id, value });
                return Ok(());
            }
        }
        stage.links.push(Link {
            input,
            sample: None,
        });
        stage.omitted += 1;
        Ok(())
    }
    pub fn output(&mut self, value: &Val) -> Result<(), Error> {
        let value = encode(value, &mut self.remaining_output)?.ok_or(Error::Limit {
            resource: "output bytes",
            limit: self.options.output_bytes,
        })?;
        self.trace.output.push(value);
        Ok(())
    }
    pub fn finish(mut self) -> Trace {
        let mut inputs = 1;
        for stage in &mut self.trace.stages {
            stage.inputs = inputs;
            if let Some(d) = diagnose(stage, self.checks[stage.id].as_ref()) {
                self.trace.diagnostics.push(d);
            }
            inputs = stage.outputs;
        }
        self.trace
    }
}
