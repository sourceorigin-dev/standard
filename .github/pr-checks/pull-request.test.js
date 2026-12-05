'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const { Fake } = require('./testing.js');

test('a pull request whose files GitHub lists only in part fails closed', async () => {
  const pr = await Fake.pr({ changed_files: 3001 }, { changed: [{ filename: 'tests/a.rs', status: 'added' }] });
  await assert.rejects(pr.files(), /GitHub lists 1 of the 3001 files/);
});

const pushed = [Fake.push('2026-11-23T10:00:00Z')];
const labeled = (login, created_at) => ({ event: 'labeled', label: { name: 'approved-exception' }, actor: { login }, created_at });
/** The approval of a pull request with `labels`, issue `events` and head
 * repository `activity`, whose approver is PiquelChips. */
const approval = async ({ labels = [{ name: 'approved-exception' }], events = [], activity = pushed } = {}) =>
  (await Fake.pr({ labels }, { events, activity })).approval(['PiquelChips']);
const approved = [labeled('PiquelChips', '2026-11-23T10:01:00Z')];

test("an approver's label after the latest push approves, in any case", async () => {
  assert.equal(
    await approval({ events: [labeled('piquelchips', '2026-11-23T10:01:00Z')] }),
    'piquelchips added the `approved-exception` label after the latest push',
  );
});

test("someone else's label, one before the latest push, or none does not", async () => {
  for (const options of [
    { events: [labeled('an-agent', '2026-11-23T10:01:00Z')] },
    { events: [labeled('PiquelChips', '2026-11-23T09:59:00Z')] },
    { events: [labeled('PiquelChips', '2026-11-23T09:00:00Z'), labeled('an-agent', '2026-11-23T10:01:00Z')] },
    { events: approved, labels: [] },
    { events: approved, activity: [...pushed, Fake.push('2026-11-23T10:02:00Z', { activity_type: 'force_push' })] },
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

test('a commit pushed again after the label needs the label again (#69)', async () => {
  // C pushed at 10:00, a force-push back to A at 10:01, the label at 10:02,
  // then a fast-forward to C again at 10:03, which no workflow need run on,
  // as while the pull request conflicts.
  const activity = [
    Fake.push('2026-11-23T10:00:00Z'),
    Fake.push('2026-11-23T10:01:00Z', { activity_type: 'force_push', after: 'a' }),
    Fake.push('2026-11-23T10:03:00Z'),
  ];
  assert.equal(await approval({ events: [labeled('PiquelChips', '2026-11-23T10:02:00Z')], activity }), undefined);
});

test("a log that doesn't hold the latest push yet approves nothing", async () => {
  // As #69's replay, but the fast-forward to C at 10:03 isn't logged yet:
  // the newest entry moved the branch to A.
  const activity = [
    Fake.push('2026-11-23T10:00:00Z'),
    Fake.push('2026-11-23T10:01:00Z', { activity_type: 'force_push', after: 'a' }),
  ];
  assert.equal(await approval({ events: [labeled('PiquelChips', '2026-11-23T10:02:00Z')], activity }), undefined);
});
