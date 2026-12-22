import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createTracer, createReplay } from '../examples/trace.mjs';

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

const replay = createReplay(trace('.[] | select(.) | (.,.)', [1, false, 1], { samples: 0 }));
assert.equal(replay.backward(), undefined);
assert.equal(replay.forward().id, 1);
assert.equal(replay.seek(2).id, 2);
assert.equal(replay.forward(), undefined);
assert.equal(replay.current().id, 2);
assert.deepEqual(replay.lineage(3).map(h => h.output), [2, 1, 3]);
assert.equal(replay.lineage(3)[0].value, undefined);
assert.equal(replay.lineage(3)[2].value, 1);
assert.equal(replay.lineage(4), undefined);
const mismatch = trace('.[] | select(.active == "true")', [{ active: true }], { samples: 0 });
assert.equal(mismatch.diagnostics[0].code, 'JQT001');
assert.equal(mismatch.diagnostics[0].suggestion.replacement, 'true');
assert.equal(trace('select(.missing)', {}).diagnostics[0].code, 'JQT002');
assert.equal(trace('empty', null).diagnostics[0].code, 'JQT003');
console.log(cases.length, 'WASM fixtures, replay, lineage and diagnostics passed,', bytes.length, 'bytes');

for (const [filter, input] of cases) {
  const nested = trace(filter, input, {nested: true});
  assert.deepEqual(nested.output, trace(filter, input, true).output, filter);
}
const inner = trace('map(select(.) | (.,.))', [0, false, 0], {nested:true}).nested[0];
assert.equal(inner.trace.stages[0].inputs,3);
assert.equal(createReplay(inner.trace).lineage(3)[0].input,2);
assert.equal(createReplay(inner.trace).lineage(3)[1].value,0);
assert.equal(trace('map(.)', [1]).nested, undefined);
