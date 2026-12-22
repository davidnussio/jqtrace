import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createTracer, createReplay } from "../examples/trace.mjs";
import { records, follow, sample, splitSpan } from "../web/model.mjs";

import { orders, paidItems, summary } from "../web/orders.mjs";

const trace = await createTracer(readFileSync("target/web/jqtrace.wasm"));
const filter = '."🍏"[] | select(.active == "true") | .name';
const input = {
  "🍏": [
    { name: "A", active: true },
    { name: "B", active: false },
    { name: "A", active: true },
  ],
};
const bad = trace(filter, input);
const edit = bad.diagnostics[0].suggestion;
const [before, literal, after] = splitSpan(filter, edit);
assert.equal(literal, '"true"');
assert.deepEqual(records(bad.stages[2]), []);
const fixed = trace(before + edit.replacement + after, input, { samples: 1 });
const rows = fixed.stages.map(records);
assert.deepEqual(fixed.output, ["A", "A"]);
assert.deepEqual(
  follow(rows, 1, rows[1][1]).map((r) => r.output),
  [1, null],
);
assert.deepEqual(
  follow(rows, 0, rows[0][2]).map((r) => r.output),
  [2, 1, 1],
);
assert.deepEqual(
  follow(rows, 2, rows[2][1]),
  createReplay(fixed)
    .lineage(1)
    .map(({ input, output }) => ({ input, output })),
);
assert.equal(sample(fixed, 0, 2), undefined);
assert.equal(sample(fixed, 2, 1), "A");
const multi = trace(".[] | ., . | .", [null, false]);
const groups = multi.stages.map(records);
assert.equal(sample(multi, 0, 0), null);
assert.deepEqual(
  follow(groups, 2, groups[2][3]).map((r) => r.output),
  [1, 3, 3],
);
assert.deepEqual(
  follow(groups, 0, groups[0][1]).map((r) => r.output),
  [1, 2, 2],
);

const paid = trace(paidItems, orders);
assert.deepEqual(paid.output, [48, 60, 48]);
assert.deepEqual(
  paid.stages.map((s) => s.outputs),
  [3, 2, 5, 4, 4, 3, 3],
);
const paidRows = paid.stages.map(records);
const sourceOrder = (i) => sample(paid, 0, follow(paidRows, 6, paidRows[6][i])[0].output).id;
assert.equal(sourceOrder(0), "A101");
assert.equal(sourceOrder(2), "C303");
assert.equal(follow(paidRows, 1, paidRows[1][1]).length, 2);
const grouped = trace(summary, orders);
assert.equal(grouped.stages.length, 6);
assert.deepEqual(grouped.output, [
  { id: "A101", total: 116 },
  { id: "C303", total: 48 },
]);
assert.equal(sample(grouped, 0, 0).length, 3);
assert.equal(sample(grouped, 1, 0).length, 2);
console.log(
  "Web replay, nested orders, duplicates, dropped inputs, fan-out and Unicode edits passed",
);

import { entryValue } from "../web/model.mjs";
const drill = trace(summary, orders, { nested: true });
assert.deepEqual(drill.output, grouped.output);
const paidFilter = drill.nested[0];
assert.equal(paidFilter.stage, 1);
assert.equal(entryValue(paidFilter, 1).id, "B202");
assert.equal(records(paidFilter.trace.stages[0])[1].output, null);
assert.equal(sample(paidFilter.trace, 0, 1).id, "C303");
const omitted = trace("map(.)", [null, 1], { nested: true, samples: 1 }).nested[0];
assert.equal(entryValue(omitted, 0), null);
assert.equal(entryValue(omitted, 1), undefined);
assert.equal(sample(omitted.trace, 0, 1), undefined);
