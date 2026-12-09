'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const measured = require('./measured.js');
const { Fake } = require('./testing.js');

const rule = { filename: 'src/rules/budget.rs', status: 'modified' };
const findings = async (body, changed = [rule], settings = 'measured-paths = ["src/rules/*.rs"]') =>
  measured.findings(await Fake.pr({ body }, { changed }), Fake.settings(settings));
const table = (...rows) =>
  ['## Measured', '', '| Repository | Hit (file:line) | Verdict |', '| --- | --- | --- |', ...rows].join('\n');

test('a pull request changing no measured file, or in a repository measuring none, passes', async () => {
  assert.deepEqual(await findings('', [{ filename: 'src/rules/tests/budget.rs', status: 'modified' }]), []);
  assert.deepEqual(await findings('', [rule], ''), []);
  assert.deepEqual(await findings('', [{ ...rule, status: 'removed' }]), []);
});

test('judged hits, or a No hits line, pass', async () => {
  const body = table(
    '| piqueld | `crates/daemon/src/main.rs:12` | true positive |',
    '| origin | src/a.rs:3:7 | False positive: this spares a test module |',
    '| origin | [src/b.rs:4](https://github.com/o/r/blob/main/src/b.rs#L4) | **true positive** |',
  );
  assert.deepEqual(await findings(body), []);
  for (const line of ['No hits on piqueld or origin.', '- **No hits**', '_No hits_ on piqueld']) {
    assert.deepEqual(await findings(`## Measured\n<!-- the table -->\n${line}`), [], line);
  }
});

test('fenced output under the section is neither a row nor hides a No hits line', async () => {
  const output = ['```', 'warning: a lint', '  --> src/a.rs:1:1', '   |', ' 1 | fn a() {}', '   | ^^^^', '```'];
  assert.deepEqual(await findings(['## Measured', 'No hits', ...output].join('\n')), []);
  assert.equal((await findings(['## Measured', ...output].join('\n'))).length, 1);
});

test('a missing section, or one with an empty table, says what to write', async () => {
  for (const body of ['## What and why\nA rule.', table(), '## Measured\n<!-- | a | b:1 | true positive | -->']) {
    const [finding, ...rest] = await findings(body);
    assert.equal(rest.length, 0);
    assert.match(finding.message, /`src\/rules\/budget\.rs`, under `src\/rules\/\*\.rs`/);
    assert.match(finding.message, /one row per hit.*or write `No hits` when it makes none/);
  }
});

test('a renamed measured file counts at its old path', async () => {
  const renamed = { filename: 'src/old/budget.rs', status: 'renamed', previous_filename: 'src/rules/budget.rs' };
  assert.equal((await findings('', [renamed])).length, 1);
});

test('a row without a hit or a verdict that judges it fails', async () => {
  const result = await findings(
    table(
      '| piqueld | crates/daemon/src/main.rs | true positive |',
      '| piqueld | a.rs:1 | false positive |',
      '| piqueld | a.rs:1 | looks fine |',
      '| | a.rs:1 | true positive |',
      '| piqueld | a.rs:1 | true positive | extra |',
    ),
  );
  assert.equal(result.length, 5);
  assert.match(result[1].message, /row `\| piqueld \| a\.rs:1 \| false positive \|` doesn't read as a judged hit/);
});
