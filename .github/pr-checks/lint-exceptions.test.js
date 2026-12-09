'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const lintExceptions = require('./lint-exceptions.js');
const { Settings } = require('./settings.js');
const { Fake } = require('./testing.js');

const file = (filename, status = 'modified', previous_filename) => ({ filename, status, previous_filename });
const lines = (findings) =>
  findings.map(({ path, line, message }) => `${path}:${line ?? ''} ${message.split(' A loosened rule')[0]}`);
const findings = async (changed, files = {}, settings = '') =>
  lines(await lintExceptions.findings(await Fake.pr({}, { changed, files }), Fake.settings(settings)));

test('any change to a rule file needs approval, unparsed', async () => {
  assert.deepEqual(
    await findings([file('clippy.toml'), file('deny.toml', 'removed'), file('crates/a/.clippy.toml', 'added'), file('src/lib.rs')]),
    [
      'clippy.toml: this changes clippy.toml, which sets how the rules apply.',
      'deny.toml: this deletes deny.toml, which sets how the rules apply.',
      'crates/a/.clippy.toml: this adds .clippy.toml, which sets how the rules apply.',
    ],
  );
});

test("a change to standard.toml needs approval, and its [pr-checks] must read", async () => {
  const head = { 'standard.toml': '[pr-checks]\nscopes = ["a"]' };
  assert.deepEqual(await findings([file('standard.toml')], { head }), [
    'standard.toml: this changes standard.toml, which sets how the rules apply.',
  ]);
  await assert.rejects(
    findings([file('standard.toml')], { head: { 'standard.toml': '[pr-checks]\nscope = 1' } }),
    /standard\.toml:2: `scope` of `\[pr-checks\]`/,
  );
});

const STANDARD = `unsafe-modules = ["a::ffi"]

[deviations]
doc-length = "long docs"
rust-comments = { reason = "vendored", paths = ["src/a.rs", "src/b.rs"], crates = ["a", "b"] }

[deviations.budget]
reason = "generated"
paths = ["budget.toml"]

[pr-checks]
scopes = ["a"]
enforce-lint-exceptions = false
frozen-files = ["migrations/*.sql"]

[pr-checks.deviations]
pr-title = "a bot names its own"
`;

/** What changing STANDARD's `from` to `to` finds, or what a standard.toml
 * of `to` changed from `from` finds when `from` is a whole file. */
const changes = async (from, to, whole = false) => {
  const [base, head] = whole ? [from, to] : [STANDARD, STANDARD.replace(from, to)];
  assert.ok(whole || STANDARD.includes(from), from);
  const pr = await Fake.pr({}, { changed: [file('standard.toml')], files: { base: { 'standard.toml': base }, head: { 'standard.toml': head } } });
  return lines(await lintExceptions.findings(pr, new Settings('', ['pr-title', 'pr-body'])));
};
const loosens = ['standard.toml: this changes standard.toml, which sets how the rules apply.'];

test('a change that only tightens standard.toml needs no approval', async () => {
  for (const [from, to] of [
    ['doc-length = "long docs"\n', ''],
    ['[deviations.budget]\nreason = "generated"\npaths = ["budget.toml"]\n', ''],
    ['pr-title = "a bot names its own"\n', ''],
    ['paths = ["src/a.rs", "src/b.rs"]', 'paths = ["src/b.rs"]'],
    ['crates = ["a", "b"]', 'crates = []'],
    ['reason = "vendored"', 'reason = "vendored code, until #12 lands"'],
    ['"long docs"', '"generated docs"'],
    ['paths = ["budget.toml"]', 'paths = [\n  "budget.toml",\n]'],
  ]) {
    assert.deepEqual(await changes(from, to), [], `${from} -> ${to}`);
  }
});

test('a change to standard.toml that loosens it, or does anything else, needs approval', async () => {
  for (const [from, to] of [
    ['doc-length = "long docs"\n', 'doc-length = "long docs"\nwording = "quoted"\n'],
    ['paths = ["src/a.rs", "src/b.rs"]', 'paths = ["src/a.rs", "src/b.rs", "src/c.rs"]'],
    ['paths = ["src/a.rs", "src/b.rs"]', 'paths = ["src/a.rs", "src/c.rs"]'],
    ['doc-length = "long docs"\n', 'wording = "quoted"\n'],
    ['crates = ["a", "b"]', 'crates = ["a", "c"]'],
    ['[deviations.budget]\nreason = "generated"\npaths = ["budget.toml"]\n', '[deviations]\nbudget = "generated"\n'],
    ['doc-length = "long docs"', 'doc-length = { reason = "long docs", paths = ["src/a.rs"] }'],
    ['unsafe-modules = ["a::ffi"]', 'unsafe-modules = ["a::ffi", "b::ffi"]'],
    ['unsafe-modules = ["a::ffi"]', 'unsafe-modules = []'],
    ['unsafe-modules = ["a::ffi"]', 'unsafe-modules = ["a::ffi"]\nci-watchers = ["fail-fast"]'],
    ['scopes = ["a"]', 'scopes = ["a", "b"]'],
    ['pr-title = "a bot names its own"\n', 'pr-title = "a bot names its own"\npr-body = "too"\n'],
    ['[deviations]\n', '[deviations]\nnot a setting\n'],
  ]) {
    assert.deepEqual(await changes(from, to), loosens, `${from} -> ${to}`);
  }
  assert.deepEqual(await changes('', STANDARD, true), loosens);
  assert.deepEqual(await changes('[deviations]\nwording = "x"\nnot a setting\n', '', true), loosens);
  assert.deepEqual(
    await findings([file('standard.toml', 'added')], { head: { 'standard.toml': '' } }),
    ['standard.toml: this adds standard.toml, which sets how the rules apply.'],
  );
});

test('a [pr-checks] setting moved to its stricter side needs no approval, one moved back or beside it does', async () => {
  for (const [from, to] of [
    ['enforce-lint-exceptions = false', 'enforce-lint-exceptions = true'],
    ['enforce-lint-exceptions = false\n', ''],
    ['scopes = ["a"]', 'scopes = []'],
    ['frozen-files = ["migrations/*.sql"]', 'frozen-files = ["migrations/*.sql"]\nmeasured-paths = ["src/rules/*.rs"]'],
    ['scopes = ["a"]\nenforce-lint-exceptions = false', 'scopes = []\nenforce-lint-exceptions = true\napprovers = []'],
  ]) {
    assert.deepEqual(await changes(from, to), [], `${from} -> ${to}`);
  }
  for (const [from, to] of [
    ['frozen-files = ["migrations/*.sql"]', 'frozen-files = []'],
    ['frozen-files = ["migrations/*.sql"]', 'frozen-files = ["migrations/*.sql", "schema.sql"]'],
    ['scopes = ["a"]', 'scopes = ["a"]\nissue-prefix = "PQD-"'],
    ['scopes = ["a"]\nenforce-lint-exceptions = false', 'scopes = ["a", "b"]\nenforce-lint-exceptions = true'],
    ['enforce-lint-exceptions = false', 'enforce-lint-exceptions = true\napprovers = ["an-agent"]'],
  ]) {
    assert.deepEqual(await changes(from, to), loosens, `${from} -> ${to}`);
  }
  const measured = (globs) => `[pr-checks]\nmeasured-paths = ${JSON.stringify(globs)}\n`;
  assert.deepEqual(await changes(measured(['src/rules/*.rs', 'lints/*.rs']), measured(['lints/*.rs']), true), loosens);
  const enforced = STANDARD.replace('enforce-lint-exceptions = false', 'enforce-lint-exceptions = true');
  assert.deepEqual(await changes(enforced, STANDARD, true), loosens);
  assert.deepEqual(await changes('[deviations.wording]\nreason = "r"\n', '[deviations]\nwording = "r"\n', true), loosens);
  const approvers = (list) => `[pr-checks]\napprovers = ${JSON.stringify(list)}\n`;
  assert.deepEqual(await changes(approvers(['owner', 'bot']), approvers(['bot']), true), loosens);
});

test('a path that reads differently in TOML than as written needs approval', async () => {
  const scoped = (path) => `[deviations.wording]\nreason = "r"\npaths = [${path}]\n`;
  assert.deepEqual(await changes(scoped('"docs/two  words.md"'), scoped('"docs/two words.md"'), true), loosens);
  assert.deepEqual(await changes(scoped("'gen/\\U0000002A.rs'"), scoped('"gen/\\U0000002A.rs"'), true), loosens);
});

test('a string that closes on extra quotes hides nothing after it', async () => {
  const base = '[deviations]\nbudget = "generated"\n\n[pr-checks]\nfrozen-files = ["migrations/*.sql"]\n';
  const head =
    '[pr-checks]\nfrozen-files = ["migrations/*.sql", \'\'\'a\'\'\'\']\n\n' +
    '[deviations]\nbudget = "generated"\ndoc-length = \'\'\'x\'\'\'\n';
  assert.deepEqual(await changes(base, head, true), loosens);
});

test("a manifest's allowed lints are budget.toml's to count, so only its raise needs approval", async () => {
  const base = { 'budget.toml': '[allow]\n"Cargo.toml" = 1\n' };
  const head = { 'budget.toml': '[allow]\n"Cargo.toml" = 2\n' };
  assert.deepEqual(await findings([file('Cargo.toml'), file('crates/a/Cargo.toml', 'added')]), []);
  assert.deepEqual(await findings([file('budget.toml')], { base, head }), [
    'budget.toml:2 this raises `allow.Cargo.toml` to 2.',
  ]);
});

test("Cargo's and Dylint's configuration and a rule file renamed away need approval", async () => {
  assert.deepEqual(
    await findings([file('.cargo/config.toml', 'added'), file('dylint.toml'), file('docs/old-clippy.txt', 'renamed', 'clippy.toml')]),
    [
      '.cargo/config.toml: this adds .cargo/config.toml, which sets how the rules apply.',
      'dylint.toml: this changes dylint.toml, which sets how the rules apply.',
      'docs/old-clippy.txt: this renames clippy.toml, which sets how the rules apply.',
    ],
  );
});

test('a budget ceiling that rises or appears needs approval, one that falls not', async () => {
  const base = { 'budget.toml': '[expect]\na = 3\nb = 2\n' };
  const head = { 'budget.toml': '[expect]\na = 4\nb = 1\n\n[invariant]\na = 1\n' };
  assert.deepEqual(await findings([file('budget.toml')], { base, head }), [
    'budget.toml:2 this raises `expect.a` to 4.',
    'budget.toml:6 this adds `invariant.a` to 1.',
  ]);
});

test('a budget.toml that is not tables of whole numbers fails closed', async () => {
  for (const text of ['a = 1', '[expect]\na = "3"', '[expect]\na = 1.5']) {
    const result = await findings([file('budget.toml')], { base: { 'budget.toml': '' }, head: { 'budget.toml': text } });
    assert.match(result[0], /^budget\.toml: this changes budget\.toml in a form other than tables of whole numbers/, text);
  }
});

test('each finding says who may approve it', async () => {
  const [finding] = await lintExceptions.findings(
    await Fake.pr({}, { changed: [file('deny.toml')] }),
    Fake.settings('approvers = ["PiquelChips"]'),
  );
  assert.match(finding.message, /needs the `approved-exception` label, added by an approver .*: PiquelChips\), which stands until a file this check flags, or one whose exceptions this pull request changes, changes again/);
});

const pushed = [Fake.push('2026-11-23T10:00:00Z')];
/** A flagged file that differs at every commit the tests push. */
const DIFFERENT = { a: { 'deny.toml': 'a' }, head: { 'deny.toml': 'head' } };
const waiver = async ({ labels = [{ name: 'approved-exception' }], events = [], activity = pushed, files = DIFFERENT, changed = [], flagged = ['deny.toml'], settings = 'approvers = ["PiquelChips"]' } = {}) =>
  lintExceptions.waiver(await Fake.pr({ labels }, { events, activity, files, changed }), Fake.settings(settings), flagged.map((path) => ({ path })));
const approved = [Fake.labeled('PiquelChips', '2026-11-23T10:01:00Z')];

test("an approver's label after the latest push allows the exceptions, in any case", async () => {
  assert.equal(
    await waiver({ events: [Fake.labeled('piquelchips', '2026-11-23T10:01:00Z')] }),
    'piquelchips added the `approved-exception` label after the latest push',
  );
});

test("someone else's label, one before a push that changes a flagged file, or none does not", async () => {
  for (const options of [
    { events: [Fake.labeled('an-agent', '2026-11-23T10:01:00Z')] },
    { events: [Fake.labeled('PiquelChips', '2026-11-23T09:59:00Z')] },
    { events: [Fake.labeled('PiquelChips', '2026-11-23T09:00:00Z'), Fake.labeled('an-agent', '2026-11-23T10:01:00Z')] },
    { events: approved, labels: [] },
    { events: approved, activity: [Fake.push('2026-11-23T10:00:00Z', { after: 'a' }), Fake.push('2026-11-23T10:02:00Z', { activity_type: 'force_push' })] },
  ]) {
    assert.equal(await waiver(options), undefined, JSON.stringify(options));
  }
});

test('a push that swaps an approved exception for another at the same count needs the label again', async () => {
  const activity = [Fake.push('2026-11-23T10:00:00Z', { after: 'a' }), Fake.push('2026-11-23T10:02:00Z')];
  const changed = [{ filename: 'src/lib.rs', status: 'modified', patch: '@@ -1 +1,2 @@\n+#[expect(unsafe_code, reason = "x")]\n fn f() {}' }];
  const at = (expect) => ({ 'budget.toml': '[expect]\na = 1\n', 'src/lib.rs': `#[expect(${expect})]\nfn f() {}` });
  const options = { events: approved, activity, changed, flagged: ['budget.toml'] };
  assert.equal(await waiver({ ...options, files: { a: at('clippy::unwrap_used'), head: at('unsafe_code') } }), undefined);
  assert.match(await waiver({ ...options, files: { a: at('unsafe_code'), head: at('unsafe_code') } }), /changed budget.toml, src\/lib.rs$/);
  const inside = [{ filename: 'src/lib.rs', status: 'modified', patch: '@@ -1,4 +1,5 @@\n #[expect(\n+    unsafe_code,\n     clippy::panic,\n     reason = "x"\n )]' }];
  assert.equal(await waiver({ ...options, changed: inside, files: { a: at('unsafe_code'), head: at('dead_code') } }), undefined);
  const trailing = [{ filename: 'src/lib.rs', status: 'modified', patch: '@@ -1 +1 @@\n-let x = v[0];\n+let x = v[0]; // INVARIANT: v is never empty' }];
  assert.equal(await waiver({ ...options, changed: trailing, files: { a: at('unsafe_code'), head: at('dead_code') } }), undefined);
});

test('report-only mode allows the exceptions', async () => {
  assert.match(await waiver({ labels: [], settings: 'enforce-lint-exceptions = false' }), /report-only mode/);
});
