# 17. Markdown rules by dialect and kind

- Status: proposed
- Date: 2026-12-12

> In the context of Markdown that agents write for many renderers, facing syntax that one renderer shows and another prints as literal text or rejects, and prose checks that cannot tell the renderers apart, we decided for a `lang-md` adapter that records each syntax feature a file uses, a dialect per file taken from where it is rendered, and rules that compare the two, with schemas per document kind after that, and neglected phrase lists and one Markdown flavour for every file, to achieve findings such as "a fold marker on a callout does not render on GitHub; this file is GitHub Markdown", accepting a feature matrix per renderer that must be verified and kept current.

## Context

Agents write Markdown for a known reader: a README on GitHub, notes in an Obsidian vault, pages in Hugo, Jekyll or
Astro, papers through Pandoc or Quarto, `CLAUDE.md`, `AGENTS.md` and `SKILL.md` read raw by a harness, and
`llms.txt` read by a model. The flavours share CommonMark and differ past it:

- `[[Note]]`, `![[img.png]]`, `==mark==` and `%%comment%%` are Obsidian. GitHub prints them as text, so a
  `%%` comment becomes visible.
- One callout, three syntaxes: `> [!NOTE]` is a GitHub alert (five types); Obsidian reads the same marker with more
  types, a title and a fold marker (`[!tip]-`); Pandoc and Quarto use a fenced div (`::: {.callout-note}`).
- In MDX, `<!-- -->` is a syntax error (`{/* */}` instead), autolinks and indented code are not supported, and a
  bare `<` or `{` in prose starts JSX or an expression.
- Pandoc adds citations (`[@key]`), grid tables, definition lists and attributes (`{#id .class}`). Quarto adds
  executable cells (```` ```{python} ````), cross-references (`@fig-x`) and shortcodes, which share Hugo's `{{< >}}`.
- Jekyll runs Liquid (`{{ }}`, `{% %}`) before Markdown. Hugo shortcodes are literal text elsewhere.

A few of these fail loud (an MDX build error). Most fail silent: the file looks right in an editor and renders wrong.
A prose checker such as be-concise reads the text without knowing where it goes, and ADR 2 keeps fuzzy checks such
as phrase lists out of the enforced rules.

## Decision

### Facts

- New crate `lang-md` (layer `lang`). One parse with every extension on records the frontmatter (format, values,
  spans), headings (level, text, anchor), links (file, heading, URL, wikilink, embed, block reference, `@path`
  import), code fences with their language, and each **syntax use**: a feature ID and its span, such as
  `gfm.table`, `github.alert`, `obsidian.callout.fold`, `obsidian.wikilink`, `pandoc.citation`,
  `pandoc.div`, `quarto.cell`, `mdx.jsx`, `liquid.tag`, `shortcode`, `html.comment`, `math.inline`.
- Parsed as Markdown: `.md`, `.markdown`, `.mdx`, `.qmd`, `llms.txt` and `llms-full.txt`.
- The first step tries markdown-rs (`markdown` 1.0: mdast with positions, GFM, math, frontmatter, MDX) and comrak
  1.4 (wikilinks and alerts built in) on this repository's docs and on an Obsidian vault. Syntax neither parses
  (block IDs, `%%`, citations, fenced divs, Liquid, shortcodes) is a scan over the text the tree leaves.

### Dialects

- A dialect is a renderer profile: the feature IDs it renders. Built in: `commonmark`, `gfm` (the spec),
  `github` (gfm, plus alerts, footnotes, math and Mermaid as github.com renders them), `obsidian`, `mdx`,
  `pandoc`, `quarto`, `hugo` (Goldmark), `jekyll` (kramdown), and `agent` (read raw by a harness or a model:
  CommonMark, plus `@path` imports in `CLAUDE.md`).
- The matrix is data in the crate. Each entry names the renderer version and the document it comes from, and each
  feature has a fixture. It changes in a reviewed commit, like a rule.
- A file's dialect comes from where it is rendered, first match wins:
  1. a `[[markdown]]` block in `archagent.toml` (glob, dialect);
  2. the renderer's config: a vault (`.obsidian/`), Quarto (`_quarto.yml`, `.qmd`), Hugo (`hugo.toml`
     `markup.goldmark`), Jekyll (`_config.yml` `markdown`, `kramdown.input`), Astro (`astro.config.*`, read with
     the TS adapter: `.mdx`, remark plugins);
  3. agent files by name: `CLAUDE.md`, `AGENTS.md`, `SKILL.md`, `llms.txt`;
  4. otherwise `github` when the remote is on GitHub, else `gfm`.
- The renderer's config narrows its profile: a Goldmark extension turned off removes its features.
- A file with two renderers (a vault in a GitHub repository, Hugo docs also read on GitHub) gets the intersection of
  both: strict first. Config can name one renderer as the only one.

### Rules

- `markdown:dialect` (enforce): a syntax use the file's dialect does not render. The fix names the equivalent
  when there is one: wikilink to relative link, `%%` to `<!-- -->`, callout to alert or fenced div for the
  shared types, `<!-- -->` to `{/* */}` in MDX.
- `markdown:links` (enforce): file links, heading anchors (the dialect's slug rules), wikilinks and embeds
  (Obsidian's resolution), Quarto cross-references and `@path` imports resolve.
- `markdown:structure` (warn): the frontmatter parses, one H1, no skipped heading levels.
- Kinds come after the dialects, each its own module so a repository can turn one off: ADR, CHANGELOG (Keep a
  Changelog), `SKILL.md` (Agent Skills frontmatter), `AGENTS.md` and `CLAUDE.md`, `llms.txt` (llmstxt.org),
  LICENSE and CODE_OF_CONDUCT (known texts), and site frontmatter (Astro's zod schema, Jekyll post dates).
  A kind is found by path and config, as a dialect is.
- `dialect` and the frontmatter checks judge only the written text, so `edit.check` refuses them before the write,
  like `layers`. `links` waits for the stop: the target can be written later in the same task.
- Out of scope: prose style, phrase lists and dashes, which stay with prose checkers (ADR 2).

## Consequences

- An agent hears "this file is GitHub Markdown: `[[Note]]` is literal text; use `[Note](Note.md)`" before the
  text is written.
- The matrix is the cost. Renderers change (GitHub added math in 2022 and alerts in 2023), so entries carry a
  version and a source, and fixtures catch a parser upgrade that reads a feature differently.
- A file read by two renderers loses what only one of them shows, until config names one.
- Liquid typed by mistake in a Jekyll page is not found: the rule cannot tell it from intended Liquid.
- archagent's own docs come under these rules; they are the first test.
