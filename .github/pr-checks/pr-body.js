'use strict';

/** Where the repository's pull request template lives. */
const TEMPLATE = '.github/pull_request_template.md';

/** The words that make GitHub or Linear close an issue a description names. */
const CLOSING = ['close', 'closes', 'closed', 'fix', 'fixes', 'fixed', 'resolve', 'resolves', 'resolved'];

/**
 * G3 and G7: the description has every heading of the repository's pull
 * request template, each with something under it besides the template's
 * comments, but `## Measured`, which `measured` checks. An issue link is
 * optional; one that closes an issue is `Fixes <prefix><number>`, in the
 * form the repository's issues take.
 */
const prBody = {
  name: 'pr-body',

  /** The template's heading that only the `measured` check requires, of
   * the pull requests it applies to. */
  MEASURED: 'Measured',

  async findings(pr, settings) {
    const template = await pr.fileAt(pr.base, TEMPLATE);
    if (template === null) {
      return [
        {
          path: TEMPLATE,
          message: `the repository has no pull request template, whose headings a description follows: add one with \`## What and why\` and \`## Testing\``,
        },
      ];
    }
    const missing = prBody.missing(template, pr.body).map((heading) => ({
      message:
        `the description has nothing under \`${heading}\`: fill in every heading of ${TEMPLATE}, ` +
        `saying what was wrong, what changes and how it was tested, including what wasn't.`,
    }));
    const links = prBody.wrongLinks(pr.body, settings.issuePrefix).map((link) => ({
      message:
        `\`${link}\` closes an issue in another form than this repository's: write ` +
        `\`Fixes ${settings.issuePrefix}<number>\` to close it, or \`Part of ${settings.issuePrefix}<number>\` ` +
        `to only link it.`,
    }));
    return [...missing, ...links];
  },

  /** The template's headings that `body` lacks or leaves empty, but
   * `MEASURED`. */
  missing(template, body) {
    const sections = prBody.sections(body);
    return prBody
      .sections(template)
      .map(({ heading }) => heading)
      .filter((heading) => !prBody.same(heading, prBody.MEASURED) && !prBody.filled(sections, heading));
  },

  /** Whether `sections`, as `sections` reads a body, hold `heading`, in
   * any case, with text under it. */
  filled(sections, heading) {
    return prBody.headed(sections, heading).some(({ text }) => text);
  },

  /** The sections of `sections` headed `heading`, in any case. */
  headed(sections, heading) {
    return sections.filter((section) => prBody.same(section.heading, heading));
  },

  /** Whether headings `one` and `other` are the same, in any case. */
  same(one, other) {
    return one.toLowerCase() === other.toLowerCase();
  },

  /** Each heading of `markdown` and what is under it, its subsections'
   * included, without HTML comments: `lines`, each trimmed, not blank and
   * outside code fences, and `text`, every line joined, fenced ones
   * included. A line in a code fence is never a heading. */
  sections(markdown) {
    const sections = [];
    let fenced = false;
    for (const line of prBody.prose(markdown).split(/\r?\n/)) {
      const fence = /^\s*(```|~~~)/.test(line);
      if (fence) fenced = !fenced;
      const heading = !fenced && /^(#{1,6})\s+(.+?)[\s#]*$/.exec(line);
      if (heading) sections.push({ level: heading[1].length, heading: heading[2], lines: [], text: '' });
      else if (sections.length && line.trim()) {
        sections.at(-1).text += line.trim();
        if (!fence && !fenced) sections.at(-1).lines.push(line.trim());
      }
    }
    return sections.map((section, index) => {
      let { lines, text } = section;
      for (const next of sections.slice(index + 1)) {
        if (next.level <= section.level) break;
        lines = [...lines, next.heading, ...next.lines];
        text += next.heading + next.text;
      }
      return { heading: section.heading, lines, text };
    });
  },

  /** `markdown` without its HTML comments, which hold a template's prompts. */
  prose(markdown) {
    return markdown.replace(/<!--[\s\S]*?(-->|$)/g, '');
  },

  /** The closing references in `body` that aren't `Fixes <prefix><n>`.
   * A reference is an issue in GitHub's form or the repository's, so
   * `fixes UTF-8` or `resolves CVE-2024-1` aren't; those in code, which
   * closes nothing, don't count. */
  wrongLinks(body, prefix) {
    const escaped = prefix.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    const issues = ['#\\d+', '[\\w.-]+/[\\w.-]+#\\d+', 'https://github\\.com/[\\w.-]+/[\\w.-]+/issues/\\d+'];
    if (prefix !== '#') issues.push(`${escaped}\\d+`);
    const reference = new RegExp(`\\b([A-Za-z]+):?\\s+(${issues.join('|')})(?![\\w-])`, 'g');
    const form = new RegExp(`^${escaped}\\d+$`);
    const text = prBody.prose(body).replace(/^\s*(```|~~~)[\s\S]*?^\s*\1/gm, '').replace(/`[^`\n]*`/g, '');
    return [...text.matchAll(reference)]
      .filter(([, keyword]) => CLOSING.includes(keyword.toLowerCase()))
      .filter(([, keyword, issue]) => keyword.toLowerCase() !== 'fixes' || !form.test(issue))
      .map(([link]) => link.replace(/\s+/g, ' '));
  },
};

module.exports = prBody;
