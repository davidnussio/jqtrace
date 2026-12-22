// Optional comparison with the official jq executable on PATH.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';

const cases = JSON.parse(readFileSync('tests/cases.json'));
for (const [filter, input, , expected] of cases) {
  const output = execFileSync('jq', ['-c', filter], {
    input: JSON.stringify(input), encoding: 'utf8'
  }).trim();
  assert.deepEqual(output ? output.split('\n').map(line => JSON.parse(line)) : [], expected, filter);
}
console.log(cases.length, 'output fixtures passed with', execFileSync('jq', ['--version'], {encoding:'utf8'}).trim());
