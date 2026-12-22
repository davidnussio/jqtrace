use crate::{Stage, Trace};
use serde::Serialize;
use serde_json::Value;

/// One entry per stage output, even when its JSON payload was omitted.
#[derive(Debug, Clone, Serialize)]
pub struct Link {
    /// Zero-based input ordinal within the enclosing stream.
    pub input: usize,
    /// Index into Trace.events for stage outputs or Nested.samples for entries.
    pub sample: Option<usize>,
}

/// A stage cursor that borrows a completed trace. Each cursor moves independently.
#[derive(Clone)]
pub struct Replay<'a> {
    trace: &'a Trace,
    position: usize,
}

impl<'a> Replay<'a> {
    pub fn current(&self) -> &'a Stage {
        &self.trace.stages[self.position]
    }
    /// Move to a zero-based stage. Invalid positions leave the cursor unchanged.
    pub fn seek(&mut self, position: usize) -> Option<&'a Stage> {
        let stage = self.trace.stages.get(position)?;
        self.position = position;
        Some(stage)
    }
    pub fn forward(&mut self) -> Option<&'a Stage> {
        self.seek(self.position + 1)
    }
    pub fn backward(&mut self) -> Option<&'a Stage> {
        self.seek(self.position.checked_sub(1)?)
    }
    /// All outputs of this stage produced by one upstream value.
    /// A valid but dropped input has an empty range.
    pub fn children(&self, input: usize) -> Option<std::ops::Range<usize>> {
        let stage = self.current();
        if input >= stage.inputs {
            return None;
        }
        let links = &stage.links;
        Some(
            links.partition_point(|l| l.input < input)..links.partition_point(|l| l.input <= input),
        )
    }
}

/// A hop in the ancestry of a particular emission.
#[derive(Debug)]
pub struct Hop<'a> {
    pub stage: usize,
    pub input: usize,
    pub output: usize,
    /// None means the intermediate payload is unavailable. JSON null is Some(Null).
    pub value: Option<&'a Value>,
}

impl Trace {
    pub fn replay(&self) -> Option<Replay<'_>> {
        self.stages.first().map(|_| Replay {
            trace: self,
            position: 0,
        })
    }
    /// Follow a final result back to its input and return the path in source order.
    pub fn lineage(&self, output: usize) -> Option<Vec<Hop<'_>>> {
        self.ancestry(self.stages.len().checked_sub(1)?, output)
    }
    /// Follow an intermediate emission by ordinal, including duplicates.
    pub fn ancestry(&self, stage: usize, mut output: usize) -> Option<Vec<Hop<'_>>> {
        let mut path = Vec::new();
        for stage in self.stages.get(..=stage)?.iter().rev() {
            let link = stage.links.get(output)?;
            let value = if stage.id + 1 == self.stages.len() && !self.output.is_empty() {
                self.output.get(output)
            } else {
                link.sample
                    .and_then(|i| self.events.get(i))
                    .map(|event| &event.value)
            };
            path.push(Hop {
                stage: stage.id,
                input: link.input,
                output,
                value,
            });
            output = link.input;
        }
        path.reverse();
        Some(path)
    }
}
