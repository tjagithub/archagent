# Finding messages

How a finding is worded. The reader is an agent or a tired person who has seen many of them. Adapted from the
[rustc diagnostics guide](https://rustc-dev-guide.rust-lang.org/diagnostics.html); STE100 gives the sentence habits.

## Shape

| Part | Holds |
|---|---|
| first line | `path:line` and what is true, at the smallest span that shows it, then the finding's name in brackets |
| `also` | other places with the same cause, and whether they block |
| `clear` | the condition that clears the finding |
| `key` | the finding's ID |

## Rules

- Keep facts and advice apart. The first line and `also` hold facts only.
- `clear` states a condition, not a design. Name a step only when it is the single mechanical answer.
- Report one cause once, with its places listed, not once per place.
- Say exactly what is wrong: "`parse` returns `any`", not "`parse` is `any`".
- Use plain words in short sentences. Give a word one meaning: layer, import, clear, block.
- Ask no questions ("did you mean"), and do not point with "the following" or "as shown".
- Do not predict what an edit will do ("one change could clear all four").
- Advice that fits every finding belongs in the session-start text, said once.
- Put the long explanation of a rule in one place, not in each finding: `archagent explain` (`crates/core/src/names/`).
- Name a finding as rustc names a lint: a plural that reads after "allow" (`skipped-headings`). No numbers, no severity.

```text
src/core/invoice.ts:6  `parse` from 'foobar' returns `any`. `core` requires strict types.
  also   core/pay.ts:6, core/refund.ts:6  (same `parse`; existing, so they do not block you)
  clear  what `core` receives from `parse` has a type that is not `any`
```

`types:any-crossing` follows this shape in one line per finding, without grouping the places of one cause.

## Not yet so

- Findings print `see` and `fix`, not `also` and `clear`, and many `fix` lines name one design.
- The session-start text and edit refusals say that archagent names a fix.
- No test holds messages to these rules.
