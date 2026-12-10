<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/readme/hero-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/readme/hero-light.svg">
    <img src="./assets/readme/hero-light.svg" width="100%" alt="pathfinder-tui (pafi): filter files by path and content, then copy path:line references">
  </picture>
</p>

<p align="center"><strong>English</strong> · <a href="./README.ko.md">한국어</a></p>

`pafi` is a terminal UI that finds file paths, directory paths, and `path:line` references, then copies them to the clipboard for an AI coding agent prompt. You type part of the path and part of the file content in two inputs, and the list narrows as you type.

## How it works

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/readme/how-it-works-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/readme/how-it-works-light.svg">
    <img src="./assets/readme/how-it-works-light.svg" width="100%" alt="pafi data flow: filter inputs, search worker, path match and content scan, result list, then clipboard, preview pane, or editor">
  </picture>
</p>

Each keystroke in a filter input schedules a search 30 ms later, and a background worker runs only the newest query. The worker walks the folder in parallel with the `ignore` crate, which skips hidden and gitignored files by default, and checks each relative path against the path filters. When a content filter is set, the worker also reads each remaining text file line by line and returns `path:line` hits.

The result list holds at most 2000 items. The preview pane shows the highlighted item with syntax colors. `Enter` writes the selected reference to the terminal as an OSC 52 sequence, and `Ctrl-J` opens the file at that line in `$VISUAL` or `$EDITOR`.

## Quickstart

```sh
git clone https://github.com/vimkim/pathfinder-tui
cd pathfinder-tui
just sync
```

`just sync` installs `pafi` into `~/.local/bin`. Run `pafi` in a project directory, or run `just --choose` to pick another recipe.

## Usage

```sh
pafi [OPTIONS] [DIR]
```

`DIR` defaults to the current working directory.

### Example

To copy the line in a `justfile` that runs `cargo test`:

1. Start `pafi` in the project directory.
2. Type `just` in **Path includes** (`경로·파일 포함`).
3. Press `Tab` and type `cargo test` in **Content includes** (`문서 내용 포함`).
4. Check the matched line in the preview pane.
5. Press `Enter`. `pafi` copies a reference such as `justfile:25` and shows a confirmation banner.
6. Keep searching and copying, then press `Ctrl-C` or `Ctrl-Q` to quit.

To copy several references in the order you picked them, mark items with `Ctrl-T` or `Space` in the results pane, then press `Enter`.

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
- **Skipped files.** Content search skips files over 2 MiB, files with a NUL byte in the first 8 KiB, and files that are not UTF-8. It keeps at most 50 matching lines per file.
- **Clipboard transport.** Copy actions write OSC 52 sequences directly to `/dev/tty` and never call `xclip` or `xsel`, so copying also works over SSH in terminals that support OSC 52.

## Development

```sh
just check            # cargo fmt --check, cargo test, then cargo clippy with -D warnings
just run --lang en .  # run pafi from this checkout
just readme-diagrams  # regenerate assets/readme/how-it-works-*.svg
```

`just readme-diagrams` rebuilds the diagram from `assets/readme/source/how-it-works.json` with the Archify skill. Set `ARCHIFY` to the skill directory if it is not at `~/.claude/skills/archify`.
