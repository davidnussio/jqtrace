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


const sampled = trace('.[]', [1, 2], { samples: 1 });
assert.equal(sampled.stages[0].omitted, 1);
assert.deepEqual(sampled.output, [1, 2]);
assert.match(trace('.[]', [1, 2], { max_events: 1 }).error, /events limit/);
assert.deepEqual(trace('. | . + 1', 2147483647).output, [2147483648]);
assert.match(trace('now', null).error, /clock/);
assert.deepEqual(trace('1 / 0 | tostring', null).output, ['Infinity']);
console.log(cases.length, 'WASM fixtures passed, zero imports,', bytes.length, 'bytes');
