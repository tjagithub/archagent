# Milestone 4: Markdown

Status: done but for the leftovers below, ADR 17. Steps 1 to 5 are built: (`markdown:skill`, `markdown:changelog`, `markdown:adr`, `markdown:llms`, `markdown:agent-file`, `markdown:template`, `markdown:site`); step 4 is done except kramdown/YAML config narrowing and Hugo and Quarto trials. Quarto cross-references wait. No Obsidian vault was at hand, so Obsidian rests on its help
pages and the fixtures.

1. `lang-md`: a parser trial (markdown-rs, comrak) on these docs and an Obsidian vault; facts and syntax uses;
   `markdown:structure`.
2. Dialects `commonmark`, `gfm`, `github`, `obsidian`, `agent`: the matrix with a fixture per feature, detection,
   the intersection for two renderers; `markdown:dialect` in `edit.check`.
3. `markdown:links`, with Obsidian's resolution and `@path` imports.
4. `mdx`, `pandoc`, `quarto`, `hugo`, `jekyll` from their config; a trial on a real site.
5. Kinds: ADR, CHANGELOG, `SKILL.md`, `AGENTS.md`/`CLAUDE.md`, `llms.txt`; then LICENSE, CODE_OF_CONDUCT and site
   frontmatter.

## To check sometime

- Step 4 leftovers: kramdown and YAML config narrowing; trials on real Hugo and Quarto sites.
- Step 5: Astro and Hugo frontmatter schemas; extensionless `LICENSE` and `COPYING` (the adapter does not read them).
