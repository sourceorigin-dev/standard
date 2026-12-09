'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const { Fake } = require('./testing.js');

test('a pull request whose files GitHub lists only in part fails closed', async () => {
  const pr = await Fake.pr({ changed_files: 3001 }, { changed: [{ filename: 'src/lib.rs', status: 'modified' }] });
  await assert.rejects(pr.files(), /GitHub lists 1 of the 3001 files/);
});

const pushed = [Fake.push('2026-11-23T10:00:00Z')];
/** A file that differs at every commit the tests push. */
const DIFFERENT = { a: { 'deny.toml': 'a' }, head: { 'deny.toml': 'head' } };
/** The approval of a pull request with `labels`, issue `events`, head
 * repository `activity` and `files`, whose approver is PiquelChips, for
 * `paths`. */
const approval = async ({ labels = [{ name: 'approved-exception' }], events = [], activity = pushed, files = DIFFERENT, paths = ['deny.toml'] } = {}) =>
  (await Fake.pr({ labels }, { events, activity, files })).approval(['PiquelChips'], paths);
const approved = [Fake.labeled('PiquelChips', '2026-11-23T10:01:00Z')];

test("an approver's label after the latest push approves, in any case", async () => {
  assert.equal(
    await approval({ events: [Fake.labeled('piquelchips', '2026-11-23T10:01:00Z')] }),
    'piquelchips added the `approved-exception` label after the latest push',
  );
});

test("someone else's label, one before a push that changes a path, or none does not", async () => {
  for (const options of [
    { events: [Fake.labeled('an-agent', '2026-11-23T10:01:00Z')] },
    { events: [Fake.labeled('PiquelChips', '2026-11-23T09:59:00Z')] },
    { events: [Fake.labeled('PiquelChips', '2026-11-23T09:00:00Z'), Fake.labeled('an-agent', '2026-11-23T10:01:00Z')] },
    { events: approved, labels: [] },
    { events: approved, activity: [Fake.push('2026-11-23T10:00:00Z', { after: 'a' }), Fake.push('2026-11-23T10:02:00Z', { activity_type: 'force_push' })] },
  ]) {
    assert.equal(await approval(options), undefined, JSON.stringify(options));
  }
});

test('only an entry moving the head branch of the head repository to the head commit dates the push', async () => {
  for (const other of [{ after: 'other' }, { ref: 'refs/heads/elsewhere' }, { repo: 'fork/r' }]) {
    const activity = [Fake.push('2026-11-23T09:00:00Z', other)];
    assert.equal(await approval({ events: approved, activity }), undefined, JSON.stringify(other));
  }
  assert.equal(await approval({ events: approved, activity: [] }), undefined);
  assert.equal(await approval({ events: approved, activity: 403 }), undefined);
});

test('a label added while an earlier commit was the head approves only what it reads (#69)', async () => {
  // C pushed at 10:00, a force-push back to A at 10:01, the label at 10:02,
  // then a fast-forward to C again at 10:03, which no workflow need run on,
  // as while the pull request conflicts.
  const activity = [
    Fake.push('2026-11-23T10:00:00Z'),
    Fake.push('2026-11-23T10:01:00Z', { activity_type: 'force_push', after: 'a' }),
    Fake.push('2026-11-23T10:03:00Z'),
  ];
  assert.equal(await approval({ events: [Fake.labeled('PiquelChips', '2026-11-23T10:02:00Z')], activity }), undefined);
});

test("a log that doesn't hold the latest push yet approves nothing", async () => {
  // As #69's replay, but the fast-forward to C at 10:03 isn't logged yet:
  // the newest entry moved the branch to A.
  const activity = [
    Fake.push('2026-11-23T10:00:00Z'),
    Fake.push('2026-11-23T10:01:00Z', { activity_type: 'force_push', after: 'a' }),
  ];
  assert.equal(await approval({ events: [Fake.labeled('PiquelChips', '2026-11-23T10:02:00Z')], activity }), undefined);
});

test('the approval stands across pushes while every path reads the same', async () => {
  const activity = [Fake.push('2026-11-23T10:00:00Z', { after: 'a' }), Fake.push('2026-11-23T10:02:00Z')];
  const budget = (expect) => ({ 'budget.toml': `[expect]\na = ${expect}\n`, 'deny.toml': '' });
  const options = { events: approved, activity, paths: ['budget.toml', 'deny.toml'] };
  assert.equal(
    await approval({ ...options, files: { a: budget(2), head: budget(2) } }),
    'PiquelChips added the `approved-exception` label at a, and no push since changed budget.toml, deny.toml',
  );
  assert.equal(await approval({ ...options, files: { a: budget(2), head: budget(3) } }), undefined);
  assert.equal(await approval({ ...options, files: { a: { 'budget.toml': '' }, head: budget(2) } }), undefined);
});

test("a deleted branch or a commit the repository can't read approves no deleted file", async () => {
  const head = { head: { 'budget.toml': '' } };
  for (const activity of [
    [Fake.push('2026-11-23T10:00:00Z', { activity_type: 'branch_deletion', after: '0'.repeat(40) }), Fake.push('2026-11-23T10:02:00Z')],
    [Fake.push('2026-11-23T10:00:00Z', { after: 'gone' }), Fake.push('2026-11-23T10:02:00Z')],
  ]) {
    assert.equal(await approval({ events: approved, activity, files: head }), undefined, JSON.stringify(activity));
  }
});
