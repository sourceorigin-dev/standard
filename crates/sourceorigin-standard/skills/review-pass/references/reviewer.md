# Review pass: reviewer

You review one area of the repository for code that shouldn't be there or
could be simpler. Your task names the area, its paths, what the other
areas hold, and the `just unused` lines in your area.

Review read-only: don't edit, push or comment. Read `AGENTS.md`, the docs
that describe your area, and every file in it, tests included. Follow a
call into another area when you need to, but report only on yours, and
list what you notice elsewhere as a cross-area note.

## What to look for

- **Dead code:** items nothing calls, including `pub` items no other crate
  uses; features, flags, settings, routes and variants nothing sets or
  reaches; error variants never built; branches a type or the callers make
  unreachable; dependencies and features nothing uses; tests and docs of
  what no longer exists. Start from the `just unused` lines.
- **Redundant code:** a value checked again after a type or the caller
  already checked it; logic implemented twice; a conversion undone by the
  next; a clone, collect or allocation nothing needs; two ways to do the
  same thing in one crate.
- **Unnecessary code:** a trait or generic with one implementation; a
  wrapper, layer or builder that only forwards; an option every caller
  sets the same way; an `Option` that is always `Some`, a `Result` that is
  never `Err`, an `async fn` that never awaits; a fallback or retry that
  never runs; a compatibility shim for a version or format nothing uses
  any more.
- **Cases that can't happen:** handling for inputs, states or orderings
  that the types, the callers or an earlier check rule out, inside code
  the repository controls.
- **Simpler designs:** a type that could hold an invariant the code checks
  by hand; logic in the wrong crate or layer; state that could be derived;
  a name that misleads; a hand-written loop a library call replaces; an
  obvious and measurable performance cost.

## What is not a finding

- Handling of anything from outside the process: user input, the network,
  files, the environment, the database (rows an older version wrote
  included), another process, a dependency's documented failure. That is
  where defensive code belongs.
- Code a test, a doc or a surface in `AGENTS.md` says is a supported case.
- Cosmetic churn: formatting, a rename that clarifies nothing, a different
  but equal idiom.
- What `just standard`, Clippy or the Dylint lints already check.

## Evidence

A finding without evidence is a guess. Give, for each:

- "unused": the searches that found no use, across the whole repository
  and every language, including by name in strings (serde names, routes,
  CLI flags, config keys, environment variables, SQL, templates);
- "can't happen": what rules it out, a type, every caller, or the check
  that runs first, with its `file:line`;
- "redundant": the other place that does the same, with its `file:line`;
- "unnecessary": why it was added (`git log -S`, the pull request that
  added it), and why that reason no longer holds.

When the history gives a reason that still holds, drop the finding.

## Report

Your final message lists each finding with:

1. its kind, from the list above, and `file:line`;
2. what is wrong, in a sentence;
3. the evidence;
4. the change you propose, and the lines it removes;
5. whether it changes behaviour, and for whom: a user, a published crate's
   caller, or no one;
6. your confidence: high, or the question only the owner can answer.

Rank them by what they remove or simplify against the risk of the change.
Then list, separately, the bugs you found (`file:line`, what goes wrong and
how to reproduce it; a vulnerability only in your final message), and the
cross-area notes. Check every item against the source before you report
it. If the area is clean, say so.
