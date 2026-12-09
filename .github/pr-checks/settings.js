'use strict';

const frozenFiles = require('./frozen-files.js');
const { Toml } = require('./toml.js');

/** Where the settings live: the `[pr-checks]` table of the repository's
 * standard.toml. */
const PATH = 'standard.toml';

/**
 * How a repository applies the pull request checks: the `[pr-checks]`
 * table of its standard.toml, read at the pull request's base, so a pull
 * request can't loosen the checks it is checked by. `load` reads it
 * through the API; tests build one from text.
 */
class Settings {
  /** The ways a setting's value may change without loosening it: each
   * takes the value before and after a change, and says whether the change
   * keeps or tightens it. */
  static ORDER = {
    same: (was, now) => JSON.stringify(was) === JSON.stringify(now),
    fewer: (was, now) => now.every((item) => was.includes(item)),
    more: (was, now) => was.every((item) => now.includes(item)),
    on: (was, now) => now || !was,
  };

  /** What each way of reading a value expects, for a value it can't read. */
  static EXPECTED = {
    string: 'a string',
    boolean: 'a boolean',
    strings: 'an array of strings',
    globs: 'an array of globs frozen-files can match with',
  };

  /** Each key of `[pr-checks]`, with how its value reads, its default and
   * the `ORDER` its value tightens in. Its property is its name in camel
   * case: `issue-prefix`, `issuePrefix`. */
  static KEYS = {
    scopes: { read: 'strings', default: [], stricter: Settings.ORDER.fewer },
    'issue-prefix': { read: 'string', default: '#', stricter: Settings.ORDER.same },
    approvers: { read: 'strings', default: [], stricter: Settings.ORDER.same },
    'enforce-lint-exceptions': { read: 'boolean', default: true, stricter: Settings.ORDER.on },
    'frozen-files': { read: 'globs', default: [], stricter: Settings.ORDER.same },
    'measured-paths': { read: 'globs', default: [], stricter: Settings.ORDER.more },
  };

  /** Reads `text`, a standard.toml or `null` for none; `known` are the
   * check names a deviation may name. Throws on a key or value it can't
   * read, or a form of `pr-checks` it doesn't, naming its line. */
  constructor(text, known) {
    for (const [key, { default: value }] of Object.entries(Settings.KEYS)) {
      this[Settings.property(key)] = value;
    }
    /** The check names a deviation may name. */
    this.known = known;
    /** Each check the repository departs from, with its reason. */
    this.deviations = new Map();
    for (const { table, key, value, line } of new Toml(text ?? '').entries) {
      const fail = (expected) => {
        throw new Error(`${PATH}:${line}: \`${key}\` of \`[${table}]\` must be ${expected}`);
      };
      const path = table ? `${table}.${key}` : key;
      if (path !== 'pr-checks' && !path.startsWith('pr-checks.')) continue;
      if (key.includes('.') || !['pr-checks', 'pr-checks.deviations'].includes(table)) {
        throw new Error(
          `${PATH}:${line}: write \`${path}\` as a key under a \`[pr-checks]\` or ` +
            '`[pr-checks.deviations]` header, which the checks read',
        );
      }
      if (table === 'pr-checks') {
        const spec = Object.hasOwn(Settings.KEYS, key) ? Settings.KEYS[key] : undefined;
        if (!spec) fail(`one of ${Object.keys(Settings.KEYS).join(', ')}, or the \`deviations\` table`);
        const read = Settings.read(spec.read, value);
        if (read === null) fail(Settings.EXPECTED[spec.read]);
        this[Settings.property(key)] = read;
      } else if (table === 'pr-checks.deviations') {
        const reason = Toml.string(value);
        if (!known.includes(key) || !reason?.trim()) {
          fail(`one of ${known.join(', ')}, given as \`${key} = "<why the repository departs from it>"\``);
        }
        this.deviations.set(key, reason);
      }
    }
  }

  /** The settings at the pull request's base commit. */
  static async load(pr, known) {
    return new Settings(await pr.fileAt(pr.base, PATH), known);
  }

  /** Whether `next`, these settings after a change, keeps or tightens each
   * key, defaults counting: fewer `scopes`, more `measured-paths`,
   * `enforce-lint-exceptions` turned on; `approvers`, `issue-prefix` and
   * `frozen-files` unchanged.
   * Deviations don't count. */
  tightenedBy(next) {
    return Object.entries(Settings.KEYS).every(([key, { stricter }]) => {
      const property = Settings.property(key);
      return stricter(this[property], next[property]);
    });
  }

  /** A value as `kind` reads it, or `null` when it isn't one. `globs` are
   * strings that `frozenFiles.pattern` compiles. */
  static read(kind, value) {
    if (kind === 'string') return Toml.string(value);
    if (kind === 'globs') {
      const globs = Settings.read('strings', value);
      return globs?.every(Settings.compiles) ? globs : null;
    }
    if (kind === 'boolean') return value === 'true' ? true : value === 'false' ? false : null;
    if (!value.startsWith('[')) return null;
    const items = Toml.items(value).map((item) => Toml.string(item));
    return items.includes(null) ? null : items;
  }

  /** Whether `glob` compiles as a frozen-files pattern. */
  static compiles(glob) {
    try {
      frozenFiles.pattern(glob);
      return true;
    } catch {
      return false;
    }
  }

  /** A key's property: its name in camel case. */
  static property(key) {
    return key.replace(/-(\w)/g, (_, letter) => letter.toUpperCase());
  }
}

module.exports = { Settings, PATH };
