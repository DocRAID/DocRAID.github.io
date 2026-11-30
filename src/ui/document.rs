use crate::module::notion::{PostTable, PostText, TextKind, TextSpan};
use crate::theme;
use crate::width::{char_width, display_width, truncate_display};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use std::borrow::Cow;

#[derive(Default)]
pub(super) struct DocumentLine<'a> {
    pub line: Line<'a>,
    pub links: Vec<Link<'a>>,
    width: usize,
}

pub(super) struct Link<'a> {
    pub x: u16,
    pub width: u16,
    pub href: &'a str,
}

impl<'a> DocumentLine<'a> {
    fn push(&mut self, text: impl Into<Cow<'a, str>>, style: Style, href: Option<&'a str>) {
        let text = text.into();
        let width = display_width(&text) as u16;
        let x = self.width.min(usize::from(u16::MAX)) as u16;
        self.width += usize::from(width);
        if let Some(href) = href.filter(|_| width > 0) {
            if let Some(last) = self
                .links
                .last_mut()
                .filter(|last| last.href == href && last.x.saturating_add(last.width) == x)
            {
                last.width = last.width.saturating_add(width);
            } else {
                self.links.push(Link { x, width, href });
            }
        }
        if !text.is_empty() {
            self.line.spans.push(Span::styled(text, style));
        }
    }

    fn append(&mut self, other: Self) {
        let x = self.width.min(usize::from(u16::MAX)) as u16;
        self.width += other.width;
        self.line.spans.extend(other.line.spans);
        self.links.extend(other.links.into_iter().map(|mut link| {
            link.x = link.x.saturating_add(x);
            link
        }));
    }
}
fn owned_plain(text: String, width: u16, style: Style) -> Vec<DocumentLine<'static>> {
    plain(&text, width, style)
        .into_iter()
        .map(|line| {
            let mut owned = DocumentLine::default();
            for span in line.line.spans {
                owned.push(span.content.into_owned(), span.style, None);
            }
            owned
        })
        .collect()
}

fn base_style() -> Style {
    Style::new().fg(theme::FG).bg(theme::BG)
}

// Only destinations supported by the existing navigator become clickable.
fn safe_href(href: &str) -> Option<&str> {
    if href
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace() || ch == '\\')
    {
        return None;
    }
    (href.starts_with("https://")
        || href.starts_with("http://")
        || (href.starts_with('/') && !href.starts_with("//")))
    .then_some(href)
}

fn span_style(span: &TextSpan, mut style: Style) -> Style {
    if span.code {
        style = style.patch(theme::code_block_style());
    }
    for (enabled, modifier) in [
        (span.bold, Modifier::BOLD),
        (span.italic, Modifier::ITALIC),
        (span.underline, Modifier::UNDERLINED),
        (span.strike, Modifier::CROSSED_OUT),
    ] {
        if enabled {
            style = style.add_modifier(modifier);
        }
    }
    if span.href.is_some() {
        style = style.fg(theme::HOVER).add_modifier(Modifier::UNDERLINED);
    }
    style
}

fn wrap_runs<'a>(
    runs: impl IntoIterator<Item = (&'a str, Style, Option<&'a str>)>,
    width: u16,
    first: &str,
    continuation: &str,
) -> Vec<DocumentLine<'a>> {
    let width = usize::from(width.max(1));
    // Leave room for a wide character even when a deeply nested list is narrow.
    let first = truncate_display(first, width.saturating_sub(2));
    let continuation = truncate_display(continuation, width.saturating_sub(2));
    let new_line = |prefix: &str| {
        let mut line = DocumentLine::default();
        line.push(prefix.to_string(), base_style().fg(theme::DIM), None);
        line
    };
    let mut line = new_line(&first);
    let mut used = display_width(&first);
    let mut prefix_width = used;
    let mut lines = Vec::new();
    for (text, style, href) in runs {
        let mut start = 0;
        for (index, ch) in text.char_indices() {
            if ch == '\n' {
                line.push(&text[start..index], style, href);
                lines.push(line);
                line = new_line(&continuation);
                used = display_width(&continuation);
                prefix_width = used;
                start = index + ch.len_utf8();
                continue;
            }
            let char_width = char_width(ch);
            if used + char_width > width && used > prefix_width {
                line.push(&text[start..index], style, href);
                lines.push(line);
                line = new_line(&continuation);
                used = display_width(&continuation);
                prefix_width = used;
                start = index;
            }
            used += char_width;
        }
        line.push(&text[start..], style, href);
    }
    lines.push(line);
    lines
}

fn wrap_spans<'a>(
    spans: &'a [TextSpan],
    width: u16,
    style: Style,
    first: &str,
    continuation: &str,
) -> Vec<DocumentLine<'a>> {
    wrap_runs(
        spans.iter().map(|span| {
            (
                span.text.as_str(),
                span_style(span, style),
                span.href.as_deref().and_then(safe_href),
            )
        }),
        width,
        first,
        continuation,
    )
}

pub(super) fn plain(text: &str, width: u16, style: Style) -> Vec<DocumentLine<'_>> {
    wrap_runs([(text, style, None)], width, "", "")
}

pub(super) fn rich(text: &PostText, width: u16) -> Vec<DocumentLine<'_>> {
    let (marker, continuation, style) = match text.kind {
        TextKind::Paragraph => (String::new(), String::new(), base_style()),
        TextKind::Heading(level) => {
            let marker = format!("{} ", "#".repeat(usize::from(level.clamp(1, 3))));
            let mut style = base_style().fg(theme::HOVER).add_modifier(Modifier::BOLD);
            if level == 1 {
                style = style.add_modifier(Modifier::UNDERLINED);
            }
            (marker.clone(), " ".repeat(marker.len()), style)
        }
        TextKind::Quote => (
            "│ ".into(),
            "│ ".into(),
            base_style().fg(theme::DIM).add_modifier(Modifier::ITALIC),
        ),
        TextKind::Callout => ("! ".into(), "│ ".into(), base_style().fg(Color::Yellow)),
        TextKind::Bullet => ("• ".into(), "  ".into(), base_style()),
        TextKind::Numbered(number) => {
            let marker = format!("{number}. ");
            let continuation = " ".repeat(marker.len());
            (marker, continuation, base_style())
        }
        TextKind::Todo(checked) => (
            if checked { "[x] " } else { "[ ] " }.into(),
            "    ".into(),
            base_style(),
        ),
        TextKind::Toggle => ("▸ ".into(), "  ".into(), base_style()),
    };
    let indent_width = usize::from(width).saturating_sub(display_width(&marker) + 2);
    let indent = " ".repeat(usize::from(text.depth).saturating_mul(2).min(indent_width));
    wrap_spans(
        &text.spans,
        width,
        style,
        &format!("{indent}{marker}"),
        &format!("{indent}{continuation}"),
    )
}

fn border(widths: &[u16], left: char, middle: char, right: char) -> DocumentLine<'static> {
    let mut text = left.to_string();
    for (index, width) in widths.iter().enumerate() {
        if index > 0 {
            text.push(middle);
        }
        text.push_str(&"─".repeat(usize::from(*width) + 2));
    }
    text.push(right);
    let mut line = DocumentLine::default();
    line.push(text, base_style().fg(theme::DIM), None);
    line
}

fn header_style() -> Style {
    base_style().fg(theme::HOVER).add_modifier(Modifier::BOLD)
}

pub(super) fn table(table: &PostTable, width: u16) -> Vec<DocumentLine<'_>> {
    let columns = table.rows.iter().map(Vec::len).max().unwrap_or(0);
    if columns == 0 {
        return Vec::new();
    }
    let overhead = columns.saturating_mul(3).saturating_add(1);
    if usize::from(width) < columns.saturating_mul(12).saturating_add(overhead) {
        return stacked_table(table, width, columns);
    }
    let mut widths = vec![12_u16; columns];
    let desired: Vec<usize> = (0..columns)
        .map(|column| {
            table
                .rows
                .iter()
                .filter_map(|row| row.get(column))
                .map(|cell| {
                    cell.iter()
                        .map(|span| display_width(&span.text))
                        .sum::<usize>()
                })
                .max()
                .unwrap_or(0)
                .max(12)
        })
        .collect();
    let mut remaining = usize::from(width) - overhead - columns * 12;
    while remaining > 0 {
        let mut changed = false;
        for (column, width) in widths.iter_mut().enumerate() {
            if remaining > 0 && usize::from(*width) < desired[column] {
                *width += 1;
                remaining -= 1;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let mut lines = vec![border(&widths, '┌', '┬', '┐')];
    for (row_index, row) in table.rows.iter().enumerate() {
        if row_index > 0 {
            lines.push(border(&widths, '├', '┼', '┤'));
        }
        let mut cells: Vec<Vec<DocumentLine<'_>>> = (0..columns)
            .map(|column| {
                let style = if (table.column_header && row_index == 0)
                    || (table.row_header && column == 0)
                {
                    header_style()
                } else {
                    base_style()
                };
                wrap_spans(
                    row.get(column).map(Vec::as_slice).unwrap_or(&[]),
                    widths[column],
                    style,
                    "",
                    "",
                )
            })
            .collect();
        let height = cells.iter().map(Vec::len).max().unwrap_or(1);
        for row_line in 0..height {
            let mut line = DocumentLine::default();
            line.push("│ ", base_style().fg(theme::DIM), None);
            for (column, cell) in cells.iter_mut().enumerate() {
                let content = cell
                    .get_mut(row_line)
                    .map(std::mem::take)
                    .unwrap_or_default();
                let used = content.line.width();
                line.append(content);
                line.push(
                    " ".repeat(usize::from(widths[column]).saturating_sub(used)),
                    base_style(),
                    None,
                );
                line.push(
                    if column + 1 == columns {
                        " │"
                    } else {
                        " │ "
                    },
                    base_style().fg(theme::DIM),
                    None,
                );
            }
            lines.push(line);
        }
    }
    lines.push(border(&widths, '└', '┴', '┘'));
    lines
}

fn stacked_table(table: &PostTable, width: u16, columns: usize) -> Vec<DocumentLine<'_>> {
    let mut lines = Vec::new();
    let data_start = usize::from(table.column_header && table.rows.len() > 1);
    for (row_index, row) in table.rows.iter().enumerate().skip(data_start) {
        lines.extend(owned_plain(
            format!("┌ row {}", row_index + 1 - data_start),
            width,
            header_style(),
        ));
        for column in 0..columns {
            if table.column_header && data_start > 0 {
                lines.extend(wrap_spans(
                    table.rows[0].get(column).map(Vec::as_slice).unwrap_or(&[]),
                    width,
                    header_style(),
                    "│ ",
                    "│ ",
                ));
            } else {
                lines.extend(owned_plain(
                    format!("│ Column {}", column + 1),
                    width,
                    header_style(),
                ));
            }
            lines.extend(wrap_spans(
                row.get(column).map(Vec::as_slice).unwrap_or(&[]),
                width,
                if table.row_header && column == 0 {
                    header_style()
                } else {
                    base_style()
                },
                "│   ",
                "│   ",
            ));
        }
        let mut bottom = DocumentLine::default();
        bottom.push(
            format!("└{}", "─".repeat(usize::from(width.saturating_sub(1)))),
            base_style().fg(theme::DIM),
            None,
        );
        lines.push(bottom);
    }
    lines
}

pub(super) fn divider(width: u16) -> Vec<DocumentLine<'static>> {
    let mut line = DocumentLine::default();
    line.push(
        "─".repeat(usize::from(width)),
        base_style().fg(theme::DIM),
        None,
    );
    vec![line]
}

pub(super) fn code(text: &str, width: u16) -> Vec<DocumentLine<'_>> {
    let style = theme::code_block_style();
    let inner_width = width.saturating_sub(2);
    let mut top = DocumentLine::default();
    top.push(
        format!("┌{}┐", "─".repeat(usize::from(inner_width))),
        style,
        None,
    );
    let mut lines = vec![top];
    for content in plain(text, inner_width, style) {
        let mut line = DocumentLine::default();
        line.push("│", style, None);
        let used = content.line.width();
        line.append(content);
        line.push(
            " ".repeat(usize::from(inner_width).saturating_sub(used)),
            style,
            None,
        );
        line.push("│", style, None);
        lines.push(line);
    }
    let mut bottom = DocumentLine::default();
    bottom.push(
        format!("└{}┘", "─".repeat(usize::from(inner_width))),
        style,
        None,
    );
    lines.push(bottom);
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::layout::Rect;
    use ratatui::Terminal;

    fn span(text: &str) -> TextSpan {
        TextSpan {
            text: text.into(),
            ..TextSpan::default()
        }
    }

    fn output(lines: &[DocumentLine<'_>]) -> Vec<String> {
        lines
            .iter()
            .map(|line| {
                line.line
                    .spans
                    .iter()
                    .map(|span| span.content.as_ref())
                    .collect()
            })
            .collect()
    }

    fn comparison_table() -> PostTable {
        PostTable {
            column_header: true,
            row_header: true,
            rows: vec![
                vec![
                    vec![span("Perspective")],
                    vec![span("Oracle")],
                    vec![span("MySQL")],
                ],
                vec![
                    vec![span("한글비교기준")],
                    vec![span("complete Oracle content")],
                    vec![span("MySQL full value")],
                ],
                vec![vec![span("empty cells")], vec![], vec![span("final cell")]],
            ],
        }
    }

    #[test]
    fn rich_marks_and_headings_reach_backend_cells() {
        let text = PostText {
            kind: TextKind::Paragraph,
            depth: 0,
            spans: vec![TextSpan {
                text: "styled".into(),
                bold: true,
                italic: true,
                underline: true,
                strike: true,
                code: true,
                href: None,
            }],
        };
        let heading = PostText {
            kind: TextKind::Heading(1),
            spans: vec![span("Heading")],
            depth: 0,
        };
        let lines = rich(&text, 30);
        let heading_lines = rich(&heading, 30);
        let mut terminal = Terminal::new(TestBackend::new(30, 2)).unwrap();
        terminal
            .draw(|frame| {
                frame.render_widget(&lines[0].line, Rect::new(0, 0, 30, 1));
                frame.render_widget(&heading_lines[0].line, Rect::new(0, 1, 30, 1));
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let styled = &buffer[(0, 0)];
        assert!(styled.modifier.contains(
            Modifier::BOLD | Modifier::ITALIC | Modifier::UNDERLINED | Modifier::CROSSED_OUT
        ));
        assert_eq!(styled.bg, theme::code_block_style().bg.unwrap());
        let heading = &buffer[(2, 1)];
        assert!(heading
            .modifier
            .contains(Modifier::BOLD | Modifier::UNDERLINED));
        assert_eq!(heading.fg, theme::HOVER);
    }

    #[test]
    fn grid_preserves_column_order_empty_cells_and_all_wrapped_content() {
        let table_data = comparison_table();
        let lines = table(&table_data, 52);
        let rows = output(&lines);
        assert!(rows[0].starts_with('┌'));
        let header = &rows[1];
        assert!(header.find("Perspective").unwrap() < header.find("Oracle").unwrap());
        assert!(header.find("Oracle").unwrap() < header.find("MySQL").unwrap());
        let joined: String = rows
            .iter()
            .flat_map(|row| row.chars())
            .filter(|ch| !ch.is_whitespace() && !"│─┌┬┐├┼┤└┴┘".contains(*ch))
            .collect();
        assert!(joined.contains("한글비교기준"));
        // Read each physical column independently: wrapped rows interleave cells.
        for (column, expected) in [(1, "completeOraclecontent"), (2, "MySQLfullvalue")] {
            let value: String = rows
                .iter()
                .filter(|row| row.starts_with("│ "))
                .skip(1)
                .filter_map(|row| row.split('│').nth(column + 1))
                .flat_map(str::chars)
                .filter(|ch| !ch.is_whitespace())
                .collect();
            assert!(value.contains(expected), "{value}");
        }
        assert!(joined.contains("finalcell"));
        assert!(lines[1]
            .line
            .spans
            .iter()
            .any(|span| span.content.contains("Oracle")
                && span.style.add_modifier.contains(Modifier::BOLD)));
        assert!(lines.iter().all(|line| line.line.width() <= 52));
    }

    #[test]
    fn narrow_stacked_table_preserves_labels_and_korean_content() {
        let table_data = comparison_table();
        let lines = table(&table_data, 35);
        let rows = output(&lines);
        let compact: String = rows
            .iter()
            .flat_map(|row| row.chars())
            .filter(|ch| !ch.is_whitespace() && !"│─┌└".contains(*ch))
            .collect();
        assert!(compact
            .contains("Perspective한글비교기준OraclecompleteOraclecontentMySQLMySQLfullvalue"));
        assert!(compact.contains("PerspectiveemptycellsOracleMySQLfinalcell"));
        assert!(lines.iter().all(|line| line.line.width() <= 35));
    }

    #[test]
    fn korean_wrapping_and_hanging_indent_keep_every_character() {
        let text = PostText {
            kind: TextKind::Bullet,
            depth: 1,
            spans: vec![span("한글비교한글비교")],
        };
        let lines = rich(&text, 10);
        assert_eq!(output(&lines), ["  • 한글비", "    교한글", "    비교"]);
        assert!(lines.iter().all(|line| line.line.width() <= 10));
    }

    #[test]
    fn wrapped_links_keep_display_offsets_and_reject_unsafe_schemes() {
        let text = PostText {
            kind: TextKind::Paragraph,
            depth: 0,
            spans: vec![
                span("한글"),
                TextSpan {
                    text: "abcdef".into(),
                    href: Some("https://example.com".into()),
                    ..TextSpan::default()
                },
            ],
        };
        let lines = rich(&text, 8);
        assert_eq!(lines[0].links[0].x, 4);
        assert_eq!(lines[0].links[0].width, 4);
        assert_eq!(lines[1].links[0].x, 0);
        assert_eq!(lines[1].links[0].width, 2);
        for href in [
            "javascript:alert(1)",
            "data:text/html,hi",
            "//evil.test",
            "/\\evil.test",
            "https://good.test\n",
        ] {
            assert!(safe_href(href).is_none(), "{href}");
        }
        assert_eq!(safe_href("/blog/DB/post"), Some("/blog/DB/post"));
    }
}
