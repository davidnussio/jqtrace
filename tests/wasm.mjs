import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createTracer } from '../examples/trace.mjs';

const bytes = readFileSync('target/wasm32-unknown-unknown/release/jqtrace.wasm');
assert.deepEqual(WebAssembly.Module.imports(new WebAssembly.Module(bytes)), []);
const trace = await createTracer(bytes);
const cases = JSON.parse(readFileSync('tests/cases.json'));
for (const [filter, input, counts, output] of cases) {
  const result = trace(filter, input);
  assert.deepEqual(result.output, trace(filter, input, true).output, filter);
  assert.deepEqual(result.output, output, filter);
  assert.deepEqual(result.stages.map(s => s.outputs), counts, filter);
  assert.deepEqual(result.events.filter(e => e.stage === counts.length - 1).map(e => e.value), output);
}
assert.match(trace('. |', null).error, /parser/);
assert.match(trace('error', 'failed').error, /failed/);
assert.deepEqual(trace('.', '🚀'.repeat(40000)).output, ['🚀'.repeat(40000)]);
assert.deepEqual(trace('empty', null).events, []);
console.log(cases.length, 'WASM fixtures passed, zero imports,', bytes.length, 'bytes');

// Characterize a runtime difference without making overflow a requirement.
const input = 2147483647;
const filter = '. | . + 1';
const observed = trace(filter, input).output;
assert.deepEqual(observed, trace(filter, input, true).output);
if (observed[0] !== input + 1) {
  console.warn('Known jaq wasm32 arithmetic divergence:', input, '+ 1 =', observed[0]);
}
