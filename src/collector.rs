use crate::{
    diagnostics::{diagnose, Check},
    planner::{Layout, Probe, Scope},
    Error, Link, Nested, Options, Trace, TraceEvent,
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

#[derive(Default)]
struct Frame {
    trace: Trace,
    entries: Vec<Link>,
    samples: Vec<Value>,
    checks: Vec<Option<Check>>,
}
impl Frame {
    fn observe(&mut self, id: usize, value: &Val) {
        if let Some(stage) = self.trace.stages.get_mut(id) {
            stage.inputs += 1;
            if let Some(check) = &mut self.checks[id] {
                check.observe(value);
            }
        }
    }
    fn finish(mut self) -> Trace {
        for stage in &self.trace.stages {
            if let Some(d) = diagnose(stage, self.checks[stage.id].as_ref()) {
                self.trace.diagnostics.push(d);
            }
        }
        self.trace.nested.reverse();
        self.trace
    }
}

pub(crate) struct Collector {
    frames: Vec<Frame>,
    options: Options,
    remaining_samples: usize,
    remaining_output: usize,
    emissions: usize,
}
impl Collector {
    pub fn new(layout: &Layout, options: Options) -> Self {
        let mut frames: Vec<_> = layout
            .scopes
            .iter()
            .map(|Scope { stages, checks, .. }| Frame {
                trace: Trace {
                    stages: stages.clone(),
                    ..Default::default()
                },
                checks: checks.clone(),
                ..Default::default()
            })
            .collect();
        if frames.is_empty() {
            frames.push(Frame::default());
        } // Uninstrumented baseline
        Self {
            frames,
            options,
            remaining_samples: options.sample_bytes,
            remaining_output: options.output_bytes,
            emissions: 0,
        }
    }
    pub fn start(&mut self, value: &Val) {
        self.frames[0].observe(0, value);
    }
    fn sample(&mut self, index: usize, value: &Val) -> Option<Value> {
        if index >= self.options.samples || self.remaining_samples == 0 {
            return None;
        }
        // Non-JSON intermediate values must not change filter success.
        encode(value, &mut self.remaining_samples).ok().flatten()
    }
    pub fn emit(&mut self, layout: &Layout, probe: usize, value: &Val) -> Result<(), Error> {
        if self.emissions >= self.options.max_events {
            return Err(Error::Limit {
                resource: "events",
                limit: self.options.max_events,
            });
        }
        self.emissions += 1;
        // jaq evaluates pipes depth first. The current input is the most
        // recently observed one in this scope, even when siblings drop it.
        match layout.probes[probe] {
            Probe::Enter(scope) => {
                let (parent, stage, _) = layout.scopes[scope].parent.unwrap();
                let input = self.frames[parent].trace.stages[stage].inputs - 1;
                let payload = self.sample(self.frames[scope].entries.len(), value);
                let frame = &mut self.frames[scope];
                let sample = payload.map(|v| {
                    frame.samples.push(v);
                    frame.samples.len() - 1
                });
                frame.entries.push(Link { input, sample });
                frame.observe(0, value);
            }
            Probe::Emit(scope, id) => {
                let payload = self.sample(self.frames[scope].trace.stages[id].outputs, value);
                let frame = &mut self.frames[scope];
                frame.observe(id + 1, value);
                let stage = &mut frame.trace.stages[id];
                let sample = payload.map(|value| {
                    frame.trace.events.push(TraceEvent { stage: id, value });
                    frame.trace.events.len() - 1
                });
                stage.outputs += 1;
                stage.omitted += usize::from(sample.is_none());
                stage.links.push(Link {
                    input: stage.inputs - 1,
                    sample,
                });
            }
        }
        Ok(())
    }
    pub fn output(&mut self, value: &Val) -> Result<(), Error> {
        let value = encode(value, &mut self.remaining_output)?.ok_or(Error::Limit {
            resource: "output bytes",
            limit: self.options.output_bytes,
        })?;
        self.frames[0].trace.output.push(value);
        Ok(())
    }
    pub fn finish(mut self, layout: &Layout) -> Trace {
        // Scopes are allocated parent first. Fold children back in reverse.
        for i in (1..self.frames.len()).rev() {
            let (parent, stage, kind) = layout.scopes[i].parent.unwrap();
            let mut frame = self.frames.pop().unwrap();
            self.frames[parent].trace.nested.push(Nested {
                stage,
                kind,
                entries: std::mem::take(&mut frame.entries),
                samples: std::mem::take(&mut frame.samples),
                trace: frame.finish(),
            });
        }
        self.frames.pop().unwrap().finish()
    }
}
