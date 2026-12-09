'use strict';

const frozenFiles = require('./frozen-files.js');
const prBody = require('./pr-body.js');

/** A line under the section that says the change makes no hit. */
const NO_HITS = /^no hits(?![a-z0-9])/i;

/** The Markdown around a line's or a cell's words, each with what
 * replaces it: a link becomes its text, and code spans, a list marker and
 * emphasis go. */
const MARKUP = [
  [/\[([^\]]*)\]\([^)]*\)/g, '$1'],
  [/`/g, ''],
  [/^(?:[-*+]|\d+[.)])\s+/, ''],
  [/^[*_]+|[*_]+$/g, ''],
];

/** A table row's cell that only aligns its column, under the header. */
const DIVIDER = /^:?-+:?$/;

/** A hit: a path and its line, and optionally a column. */
const HIT = /\S:\d+(:\d+)?$/;

/** A verdict: a true positive, or a false positive and what the pull
 * request does about it. */
const VERDICT = /^(true positive|false positive:\s*\S.*)$/i;

/** The row the template shows, which each hit follows. */
const ROW = '`| <repository> | <file>:<line> | true positive |` or `… | false positive: <what this pull request does about it> |`';

/**
 * A pull request that changes a file matching a glob of `measured-paths`
 * under `[pr-checks]`, such as a rule's or a lint's source, lists every hit
 * the change adds or removes on the repositories it runs on, and judges
 * it, in a `## Measured` section of its description: one table row per
 * hit, or a `No hits` line. So the author sees every false positive before
 * it ships. Deleting such a file makes no hit, so needs neither.
 */
const measured = {
  name: 'measured',

  async findings(pr, settings) {
    if (!settings.measuredPaths.length) return [];
    const globs = settings.measuredPaths.map((glob) => [glob, frozenFiles.pattern(glob)]);
    const glob = (path) => globs.find(([, pattern]) => path && pattern.test(path))?.[0];
    const file = (await pr.files()).find(
      ({ path, previous, status }) => status !== 'removed' && (glob(path) ?? glob(previous)),
    );
    if (!file) return [];
    const source = `\`${file.path}\`, under \`${glob(file.path) ?? glob(file.previous)}\``;
    const lines = prBody.headed(prBody.sections(pr.body), prBody.MEASURED).flatMap((section) => section.lines);
    const rows = measured.rows(lines);
    if (!rows.length && lines.some((line) => NO_HITS.test(measured.plain(line)))) return [];
    if (!rows.length) {
      return [
        {
          message:
            `this changes a measured file (${source} of \`[pr-checks] measured-paths\`), but the description ` +
            `lists no hit: run the change on each repository it applies to and, under \`## ${prBody.MEASURED}\`, ` +
            `add a \`| Repository | Hit (file:line) | Verdict |\` table with one row per hit, each ${ROW}, ` +
            `or write \`No hits\` when it makes none.`,
        },
      ];
    }
    return rows
      .filter((cells) => !measured.judged(cells))
      .map((cells) => ({
        message:
          `the \`## ${prBody.MEASURED}\` row \`| ${cells.join(' | ')} |\` doesn't read as a judged hit: ` +
          `write it as ${ROW}.`,
      }));
  },

  /** The cells of each table row of `lines`, but each table's header. */
  rows(lines) {
    const rows = [];
    for (const line of lines.filter((text) => text.startsWith('|'))) {
      const cells = line.replace(/^\||\|$/g, '').split('|').map((cell) => cell.trim());
      if (cells.every((cell) => DIVIDER.test(cell))) rows.pop();
      else rows.push(cells);
    }
    return rows;
  },

  /** Whether a row names a repository, a hit in it and a verdict on it. */
  judged(cells) {
    const [repository, hit, verdict] = cells.map((cell) => measured.plain(cell));
    return cells.length === 3 && Boolean(repository) && HIT.test(hit) && VERDICT.test(verdict);
  },

  /** `text`, a line or a cell, without its `MARKUP`. */
  plain(text) {
    return MARKUP.reduce((plain, [markup, words]) => plain.replace(markup, words), text).trim();
  },
};

module.exports = measured;
