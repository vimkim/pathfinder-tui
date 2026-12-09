# pathfinder-tui

`pafi` is a copy-first terminal UI for finding file paths, directory paths, and `path:line` references for AI coding agents. It succeeds `dirpick` with dual path and content filters, live syntax-highlighted previews, Korean and English UI support, and OSC 52 clipboard output.

## Why `pafi`

When prompting an AI coding agent in a terminal, you often know part of the file path and part of the text inside it. `pafi` shows both inputs together so you can narrow results in one pass and copy the exact reference to your clipboard.

### Example workflow

Suppose you want the line that runs tests inside a `justfile`:

1. Start `pafi` in your project directory.
2. Type `just` in **Path includes** (`경로·파일 포함`).
3. Press `Tab` and type `test` in **Content includes** (`문서 내용 포함`).
4. Inspect the matched line in the preview pane.
5. Press `Enter` to copy `justfile:2` over OSC 52 and see the clipboard confirmation banner.
6. Keep searching/copying as needed, then press `Ctrl-C` or `Ctrl-Q` to quit.

To copy multiple references in the order you selected them, mark items with `Ctrl-T` or `Space` in the results pane before pressing `Enter`.

## Installation

Build and install the `pafi` binary into `~/.local/bin`:

```sh
just sync
```

You can also install directly with Cargo:

```sh
cargo install --locked --path . --bin pafi
```

## Usage

```sh
pafi [OPTIONS] [DIR]
```

`DIR` defaults to the current working directory.

### CLI flags

| Flag | Description |
| --- | --- |
| `--lang ko` or `--lang en` | Override UI language detection from `LC_ALL`, `LC_MESSAGES`, and `LANG`. |
| `--rel` | Format copied paths relative to the search root. This is the default. |
| `--abs` | Format copied paths as absolute paths. |
| `--print` | Write the last copied references to stdout on exit. |
| `--quiet` | Suppress the stderr copy summary on exit. |
| `-V`, `--version` | Print the package version. |
| `-h`, `--help` | Print CLI help. |

## Keybindings

| Key | Action |
| --- | --- |
| `Tab`, `Shift-Tab` | Cycle focus across visible inputs and the results list. |
| `Up`, `Down`, `Ctrl-P`, `Ctrl-N` | Move the highlighted result from any focus. |
| `j`, `k`, `/` | Move down, move up, or jump to **Path includes** when results are focused. |
| `Space`, `Ctrl-T` | Toggle a multi-select mark (`Space` works in results, `Ctrl-T` works anywhere). |
| `PageUp`, `PageDown` | Scroll the syntax-highlighted preview pane. |
| `Enter` | Copy `path:line` for content matches or `path` for file matches to clipboard. |
| `Ctrl-F` | Copy file paths only to clipboard. |
| `Ctrl-D` | Copy deduplicated parent directory paths to clipboard. |
| `Ctrl-J`, `e` | Open the highlighted file (at its matched line) in `$VISUAL` / `$EDITOR` (`e` works in results) and return to `pafi` on exit. |
| `Ctrl-O` | Toggle the drawer for path excludes, content excludes, search folder, and options. |
| `Ctrl-E` | Toggle literal smart-case matching and regex smart-case matching. |
| `Ctrl-R` | Toggle relative and absolute path formatting. |
| `Ctrl-G` | Open `yazi` to pick a new search folder. |
| `Ctrl-V` | Toggle hidden files. |
| `Ctrl-X` | Toggle gitignored files. |
| `Ctrl-L` | Toggle Korean and English labels. |
| `F1`, `?` | Toggle keyboard help (`?` works when results are focused). |
| `Ctrl-C`, `Ctrl-Q` | Quit `pafi`. |

## Search rules

- **Literal mode.** By default, whitespace separates tokens. Include inputs require all tokens (`AND`), and exclude inputs reject any matching token (`OR`).
- **Regex mode.** Press `Ctrl-E` to compile the full input string as a regular expression.
- **Smart-case.** Matching is case-insensitive unless the token or regex contains an uppercase letter.
- **Content excludes.** Any line matching **Content excludes** rejects the entire file, even when **Content includes** is empty.
- **Clipboard transport.** Copy actions emit OSC 52 sequences directly to `/dev/tty` and never shell out to `xclip` or `xsel`.
