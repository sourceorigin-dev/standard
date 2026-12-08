'use strict';

const { PullRequest } = require('./pull-request.js');
const { Settings } = require('./settings.js');

/**
 * Stand-ins for what `actions/github-script` hands a script, for the tests:
 * `Fake.core()` records what a check reports, and `Fake.github(pr)` answers
 * the API calls with `pr`'s values.
 */
class Fake {
  /** A `core` recording annotations, the job summary and the failure. */
  static core() {
    const core = { errors: [], notices: [], failed: null, written: '' };
    let summary = '';
    core.error = (message, properties) => core.errors.push({ message, ...properties });
    core.notice = (message, properties) => core.notices.push({ message, ...properties });
    core.setFailed = (message) => {
      core.failed = message;
    };
    core.summary = {
      addHeading: (text) => ((summary += `### ${text}\n`), core.summary),
      addRaw: (text) => ((summary += `${text}\n`), core.summary),
      addCodeBlock: (text) => ((summary += `\`\`\`\n${text}\n\`\`\`\n`), core.summary),
      write: async () => {
        core.written = summary;
      },
    };
    return core;
  }

  /** A `github` and `context` for pull request number 1, from base commit
   * `base` to head commit `head`, with the fields of `pr` over a passing
   * default, `files[sha][path]` the text of each file, each `sha` there a
   * commit that exists, `changed` the files it changes, as `{ filename,
   * status, patch }`, `events` its issue events, as `Fake.labeled` makes
   * them, and `activity` the head repository's activity log, as `Fake.push`
   * makes its entries, which it lists newest first, or an HTTP status its
   * listing fails with. */
  static github(pr = {}, { files = {}, changed = [], events = [], activity = [] } = {}) {
    const data = {
      number: 1,
      title: 'feat: a change',
      body: '',
      labels: [],
      base: { sha: 'base' },
      head: { sha: 'head', ref: 'feature', repo: { owner: { login: 'o' }, name: 'r' } },
      ...pr,
    };
    const getContent = async ({ ref, path }) => {
      const text = files[ref]?.[path];
      if (text === undefined) throw Object.assign(new Error('Not Found'), { status: 404 });
      return { data: text };
    };
    return {
      github: {
        rest: {
          pulls: {
            get: async () => ({ data }),
            listFiles: async () => ({ data: changed }),
          },
          issues: { listEvents: async () => ({ data: events }) },
          repos: {
            getContent,
            getCommit: async ({ ref }) => {
              if (!files[ref]) throw Object.assign(new Error('No commit found'), { status: 404 });
              return { data: { sha: ref } };
            },
            listActivities: async ({ owner, repo, ref, per_page }) => {
              if (typeof activity === 'number') throw Object.assign(new Error('Forbidden'), { status: activity });
              const entries = activity
                .filter((entry) => entry.repo === `${owner}/${repo}` && entry.ref === ref)
                .sort((a, b) => Date.parse(b.timestamp) - Date.parse(a.timestamp));
              return { data: entries.slice(0, per_page) };
            },
          },
        },
        paginate: async (method, parameters) => (await method(parameters)).data,
      },
      context: { repo: { owner: 'o', repo: 'r' }, payload: { pull_request: { number: 1 } } },
    };
  }

  /** An entry of the head repository's activity log moving the head
   * branch to the head commit at `timestamp`, with the fields of
   * `overrides` over it. */
  static push(timestamp, overrides = {}) {
    return { activity_type: 'push', repo: 'o/r', ref: 'refs/heads/feature', after: 'head', timestamp, ...overrides };
  }

  /** An issue event of `login` adding the `approved-exception` label at
   * `created_at`. */
  static labeled(login, created_at) {
    return { event: 'labeled', label: { name: 'approved-exception' }, actor: { login }, created_at };
  }

  /** The pull request `Fake.github` describes, as a check receives it. */
  static async pr(pr = {}, options = {}) {
    return PullRequest.load(Fake.github(pr, options));
  }

  /** Settings from `toml`, the lines of a `[pr-checks]` table, as a
   * check receives them. */
  static settings(toml = '') {
    return new Settings(`[pr-checks]\n${toml}`, []);
  }
}

module.exports = { Fake };
