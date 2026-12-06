'use strict';

/**
 * Just enough TOML for the pull request checks, without a dependency: each
 * key with its table and raw value, so a check can compare a manifest before
 * and after a pull request. Values stay raw text; `string` and `items` read
 * the ones a check needs.
 */
class Toml {
  /** Reads `text`, which needn't be valid TOML: what can't be read is skipped. */
  constructor(text) {
    /** Each `key = value`: `{ table, key, value, line, section }`, where
     * `section` counts the table headers before it, so the entries of one
     * `[[array.table]]` element share it. Dotted keys stay joined: `a.b`. */
    this.entries = [];
    /** The line of each statement it couldn't read as a header or a
     * `key = value`, or with a string left open, for a check that must
     * fail closed on it. */
    this.unread = [];
    let table = '';
    let section = 0;
    for (const { text: statement, line, unterminated } of Toml.statements(text)) {
      if (unterminated) {
        this.unread.push(line);
        continue;
      }
      if (statement.startsWith('[')) {
        table = Toml.key(statement.replace(/^\[\[?|\]?\]$/g, ''));
        section += 1;
        continue;
      }
      const equals = Toml.find(statement, '=');
      if (equals < 0) {
        this.unread.push(line);
        continue;
      }
      this.entries.push({
        table,
        key: Toml.key(statement.slice(0, equals)),
        value: statement.slice(equals + 1).trim(),
        line,
        section,
      });
    }
  }

  /** The entries of `table`, such as `workspace.dependencies`. */
  table(name) {
    return this.entries.filter((entry) => entry.table === name);
  }

  /** The value of a string as TOML 1.1 reads it, or `null` for any other
   * value and for a basic string with an escape TOML doesn't have. A
   * multi-line string drops the newline right after its opening quotes and
   * reads CRLF as LF. */
  static string(value) {
    for (const quote of ['"""', "'''", '"', "'"]) {
      if (value.length >= 2 * quote.length && value.startsWith(quote) && value.endsWith(quote)) {
        let inner = value.slice(quote.length, -quote.length);
        if (quote.length === 3) inner = inner.replace(/\r\n/g, '\n').replace(/^\n/, '');
        return quote[0] === "'" ? inner : Toml.unescape(inner);
      }
    }
    return null;
  }

  /** The single-character escapes of a basic string, by the letter after
   * the backslash. */
  static ESCAPES = { b: '\b', t: '\t', n: '\n', f: '\f', r: '\r', e: '\x1b', '"': '"', '\\': '\\' };

  /** A basic string's text with its escapes decoded: the single-character
   * ones, `\xHH`, `\uHHHH`, `\UHHHHHHHH`, and a backslash ending a line,
   * which drops the whitespace after it. `null` for any other escape or a
   * code point that isn't a Unicode scalar value. */
  static unescape(text) {
    let valid = true;
    const decoded = text.replace(
      /\\(?:([btnfre"\\])|x([0-9a-fA-F]{2})|u([0-9a-fA-F]{4})|U([0-9a-fA-F]{8})|[ \t]*\n\s*|([^]?))/g,
      (_, single, ...hex) => {
        if (single) return Toml.ESCAPES[single];
        const digits = hex.slice(0, 3).find((code) => code !== undefined);
        if (digits === undefined) {
          if (hex[3] === undefined) return '';
          valid = false;
          return '';
        }
        const point = parseInt(digits, 16);
        if (point > 0x10ffff || (point >= 0xd800 && point <= 0xdfff)) valid = false;
        return valid ? String.fromCodePoint(point) : '';
      },
    );
    return valid ? decoded : null;
  }

  /** The elements of an array, or the `key = value` pairs of an inline
   * table, each as raw text with its spacing squeezed. */
  static items(value) {
    const items = [];
    let current = '';
    let depth = 0;
    for (const { c, quoted } of Toml.characters(value.trim().replace(/^[[{]|[\]}]$/g, ''))) {
      if (!quoted && (c === '[' || c === '{')) depth += 1;
      if (!quoted && (c === ']' || c === '}')) depth -= 1;
      if (!quoted && depth === 0 && c === ',') {
        items.push(current);
        current = '';
      } else {
        current += c;
      }
    }
    items.push(current);
    return items.map(Toml.squeeze).filter(Boolean);
  }

  /** `text` with each run of whitespace outside strings squeezed to one
   * space, and trimmed; whitespace inside a string stays as written. */
  static squeeze(text) {
    let squeezed = '';
    let space = false;
    for (const { c, quoted } of Toml.characters(text)) {
      if (!quoted && !c.trim()) {
        space = true;
        continue;
      }
      if (space && squeezed) squeezed += ' ';
      squeezed += c;
      space = false;
    }
    return squeezed;
  }

  /** A key or table name, its dotted parts trimmed and unquoted. */
  static key(text) {
    const parts = [];
    let current = '';
    for (const { c, quoted } of Toml.characters(text)) {
      if (!quoted && c === '.') {
        parts.push(current);
        current = '';
      } else {
        current += c;
      }
    }
    parts.push(current);
    return parts.map((part) => Toml.string(part.trim()) ?? part.trim()).join('.');
  }

  /** Where `char` first appears outside strings in `text`, or -1. */
  static find(text, char) {
    let index = 0;
    for (const { c, quoted } of Toml.characters(text)) {
      if (!quoted && c === char) return index;
      index += c.length;
    }
    return -1;
  }

  /** Each statement (a header or a key and its value, which may span lines
   * inside brackets), with comments dropped, the line it starts on, and
   * whether a single-line string in it runs past its line. */
  static *statements(text) {
    let current = '';
    let start = 1;
    let line = 1;
    let depth = 0;
    let unterminated = false;
    for (const { c, quoted, unterminated: open } of Toml.characters(text)) {
      if (c === '\n') line += 1;
      unterminated ||= Boolean(open);
      if (!quoted && c === '\n' && depth <= 0) {
        if (current.trim()) yield { text: current.trim(), line: start, unterminated };
        current = '';
        depth = 0;
        unterminated = false;
        continue;
      }
      if (!quoted && (c === '[' || c === '{')) depth += 1;
      if (!quoted && (c === ']' || c === '}')) depth -= 1;
      if (!current.trim() && c.trim()) start = line;
      current += c === '\n' && !quoted ? ' ' : c;
    }
    if (current.trim()) yield { text: current.trim(), line: start, unterminated };
  }

  /** How many times `c` repeats from `i` in `text`, up to `most`. */
  static run(text, i, c, most) {
    let count = 0;
    while (count < most && text[i + count] === c) count += 1;
    return count;
  }

  /** Each character of `text` outside comments, and whether it sits in a
   * string. A multi-line string's closing quotes take up to two more of its
   * quote, as TOML's do. A newline ends a single-line string, so bad input
   * can't swallow the rest of the file, and is marked `unterminated`. */
  static *characters(text) {
    let quote = null;
    for (let i = 0; i < text.length; i += 1) {
      const c = text[i];
      if (quote) {
        if (c === '\\' && quote[0] === '"' && i + 1 < text.length && !(quote.length === 1 && text[i + 1] === '\n')) {
          yield { c: c + text[i + 1], quoted: true };
          i += 1;
        } else if (text.startsWith(quote, i)) {
          const extra = quote.length === 3 ? Toml.run(text, i + 3, c, 2) : 0;
          yield { c: c.repeat(extra) + quote, quoted: true };
          i += extra + quote.length - 1;
          quote = null;
        } else if (c === '\n' && quote.length === 1) {
          quote = null;
          yield { c, quoted: false, unterminated: true };
        } else {
          yield { c, quoted: true };
        }
      } else if (c === '"' || c === "'") {
        quote = text.startsWith(c.repeat(3), i) ? c.repeat(3) : c;
        yield { c: quote, quoted: true };
        i += quote.length - 1;
      } else if (c === '#') {
        while (i + 1 < text.length && text[i + 1] !== '\n') i += 1;
      } else {
        yield { c, quoted: false };
      }
    }
  }
}

module.exports = { Toml };
