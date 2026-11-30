# tui_blog

Personal technical blog rendered in the browser as a [Ratatui](https://ratatui.rs/) TUI via [Ratzilla](https://github.com/orhun/ratzilla). Hosted on GitHub Pages. Posts are read from public [Notion](https://www.notion.so/) pages listed in `notion.json`.

Live: <https://docraid.github.io/>

## Run locally

Needs a Rust toolchain with the `wasm32-unknown-unknown` target and [Trunk](https://trunkrs.dev/) 0.21.x.

```bash
rustup target add wasm32-unknown-unknown
trunk serve
```

The WASM app loads the post list and bodies from `localStorage` when present, then recrawls Notion on each page load and once a minute to refresh the cache. If `localStorage` is empty it crawls immediately and saves the result. If the cache cannot be written (quota, private mode, …) it crawls on every load and skips saving.

```bash
trunk build --release
```

## Content

`notion.json` lists public Notion site URLs:

| `role` | Meaning |
| --- | --- |
| `tags` | A page whose H2 / sub-header blocks are tags; nested pages (including inside toggles) become posts |
| `about` | Optional page whose body is shown on `/about` |

Post titles may end with ` - YYYY.MM.DD` (dots, dashes, or slashes). That date is used for “recent posts” sorting and the list label.

Notion body formatting is preserved: headings, bold/italic/underlined/struck text, inline code, links, nested lists, quotes, callouts, dividers, and tables. Tables retain Notion's column order and wrap cell contents; narrow screens show labeled rows instead of squeezing columns. Code blocks keep indentation and copying, and images remain DOM overlays.

The browser renders Notion blocks and annotations, not arbitrary HTML. Existing plain-text caches stay readable and gain formatting after a successful live refresh; no cache clearing is required.

The DOM grid uses fixed 10×20 CSS-pixel cells (wide glyphs span two cells), matching Ratzilla's viewport sizing. Bold/italic styling must not change cell widths. Wide-cell classes are recalculated after text updates so scrolling and resizing cannot retain stale widths.

## Keyboard

| Key | Action |
| --- | --- |
| `j` / `k` or arrows | Scroll, or move the blog list |
| `d` / `u` or PageDown / PageUp | Jump |
| `g` / `G` or Home / End | Top / bottom |
| Enter | Open the selected list row |
| Esc / `q` / Backspace | Back |
| `/` | Filter posts (on the blog list) |
| Tab / Shift+Tab | Cycle Intro / Blog / About |
| `1` `2` `3` | Intro / Blog / About |

On a phone, drag to scroll. Tapping still follows hover/click targets.

## Deploy

Pushes to `main` run format, clippy, and tests, build with Trunk, copy `index.html` to `404.html` (so `/about` and `/blog/...` work on GitHub Pages), and publish.

## License

Copyright (c) DocRAID <l01062506145@gmail.com>

This project is licensed under the MIT license ([LICENSE] or <http://opensource.org/licenses/MIT>)

The bundled Fira Code Regular font is licensed under the SIL Open Font License 1.1.

The bundled D2Coding Hangul subset is licensed under the SIL Open Font License 1.1 (NAVER Corporation, Reserved Font Name D2Coding).

[LICENSE]: ./LICENSE
