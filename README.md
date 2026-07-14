# spark

*Render Markdown beautifully in your terminal — instantly.*

`spark` is a non-interactive renderer: it reads a Markdown file (or stdin),
wraps it to your terminal width, and prints fully ANSI-colored output. It pages
through `less` when the output is long, and `--watch` re-renders live as the
file changes — perfect as a side preview while you edit in another editor.

Built with [pulldown-cmark](https://crates.io/crates/pulldown-cmark) and
[syntect](https://crates.io/crates/syntect).

## Features

- 24-bit ANSI color, word-wrapped to the terminal width
- Syntax-highlighted code blocks, tables, task lists, footnotes, links, images
- Reads **stdin** or a file; pipes cleanly (`spark README.md | less -R`)
- **`--watch`**: live re-render on file change until Ctrl+C
- `--light` theme, `-w WIDTH` to force a width, `-p` to page

## Install

```bash
cargo install --path .
```

## Usage

```bash
spark README.md                       # pretty-print to stdout
cat *.md | spark                      # from stdin
spark --watch notes.md                # live preview (re-renders on save)
spark -w 80 -l CHANGELOG.md | less -R # forced width, light theme, paged
```

## Status

~2.6 MB binary, ~10 ms startup. Robust on empty/zero-byte/huge-line inputs.

License: MIT.
