use super::document::{self, DocumentLine};
use super::overlay::{self, ImageSlot};
use super::FrameCtx;
use crate::content::{self, CatalogStatus};
use crate::module::notion::{PostImage, PostSegment};
use crate::module::scraper::{same_page_id, tag_slug};
use crate::mouse::{list_row_y, CellSpan};
use crate::router::Router;
use crate::theme;
use crate::width::{display_width, truncate_display};
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, HighlightSpacing, List, ListState, Paragraph, Scrollbar,
    ScrollbarOrientation, ScrollbarState,
};
use ratatui::Frame;

/// Hide the tag/post sidebar below this many terminal columns.
const COMPACT_WIDTH: u16 = 72;
const COPY_LABEL: &str = " Copy ";
const COPIED_LABEL: &str = " Copied ";

pub fn render(ctx: &mut FrameCtx<'_>, frame: &mut Frame<'_>, area: Rect) {
    if is_compact(area) {
        if let Some(post_id) = ctx.router.post() {
            content::ensure_post(post_id);
            render_post_body(ctx, frame, area, true);
        } else {
            render_post_list(ctx, frame, area);
        }
        return;
    }

    let [sidebar, body] =
        Layout::horizontal([Constraint::Percentage(15), Constraint::Percentage(85)]).areas(area);

    if let Some(post_id) = ctx.router.post() {
        content::ensure_post(post_id);
        render_category_posts(ctx, frame, sidebar);
        render_post_body(ctx, frame, body, false);
    } else {
        render_tag_list(ctx, frame, sidebar);
        render_post_list(ctx, frame, body);
    }
}

fn is_compact(area: Rect) -> bool {
    area.width < COMPACT_WIDTH
}

fn status_placeholder() -> String {
    match content::catalog_status() {
        CatalogStatus::Loading => "(loading…)".to_string(),
        CatalogStatus::Error(err) => format!("(failed to load)\n{err}"),
        CatalogStatus::Ready => "(no posts)".to_string(),
    }
}

fn render_tag_list(ctx: &mut FrameCtx<'_>, frame: &mut Frame<'_>, area: Rect) {
    let tags_block = Block::bordered()
        .title("{{ tags }}")
        .title_alignment(Alignment::Center)
        .border_type(BorderType::Plain);

    let tags = content::tags();
    let labels: Vec<String> = if tags.is_empty() {
        vec![status_placeholder()]
    } else {
        tags.clone()
    };
    let tag_list = List::new(labels.iter().cloned())
        .block(tags_block)
        .bg(theme::BG)
        .highlight_style(Style::new().fg(theme::HOVER))
        .highlight_spacing(HighlightSpacing::Never);

    let selected_slug = ctx.router.slug();
    let mut hovered = None;
    let mut selected = None;
    ctx.nav_items.clear();
    for (index, tag) in tags.iter().enumerate() {
        let (y0, y1) = list_row_y(area, index, 1);
        if y0 >= area.y.saturating_add(area.height.saturating_sub(1)) {
            break;
        }
        let span = CellSpan::new(area.x, area.x.saturating_add(area.width), y0, y1);
        let href = Router::tag_href(tag);
        ctx.hits.add(span, href.clone());
        ctx.nav_items.push(href);
        if ctx.mouse.hits_rect(area) && ctx.mouse.hits(span) {
            hovered = Some(index);
        }
        if selected_slug == Some(tag_slug(tag).as_str()) {
            selected = Some(index);
        }
    }
    let mut tags_state = ListState::default();
    tags_state.select(hovered.or(ctx.list_selected).or(selected));

    frame.render_stateful_widget(tag_list, area, &mut tags_state);
}

fn filtered_posts(ctx: &FrameCtx<'_>) -> Vec<crate::module::notion::ContentPage> {
    let mut posts = content::posts(ctx.router.slug());
    if !ctx.filter.is_empty() {
        let needle = ctx.filter.to_lowercase();
        posts.retain(|post| post.title.to_lowercase().contains(&needle));
    }
    posts
}

fn render_post_list(ctx: &mut FrameCtx<'_>, frame: &mut Frame<'_>, area: Rect) {
    let posts = filtered_posts(ctx);
    let inner_width = area.width.saturating_sub(2);
    let labels: Vec<String> = if posts.is_empty() {
        vec![if ctx.filter.is_empty() {
            status_placeholder()
        } else {
            "(no matches)".to_string()
        }]
    } else {
        posts
            .iter()
            .map(|post| format_post_label(&post.title, inner_width))
            .collect()
    };

    let title = if ctx.filter_open {
        format!("{{ {} }}  /{}_", ctx.router.title(), ctx.filter)
    } else if !ctx.filter.is_empty() {
        format!("{{ {} }}  /{}", ctx.router.title(), ctx.filter)
    } else {
        format!("{{ {} }}", ctx.router.title())
    };

    let body_block = Block::bordered()
        .title(title)
        .title_alignment(Alignment::Center)
        .border_type(BorderType::Plain);

    let post_list = List::new(labels)
        .block(body_block)
        .bg(theme::BG)
        .highlight_style(Style::new().fg(theme::HOVER))
        .highlight_spacing(HighlightSpacing::Never);

    let mut posts_state = ListState::default();
    ctx.nav_items.clear();
    if !posts.is_empty() {
        for (index, post) in posts.iter().enumerate() {
            let (y0, y1) = list_row_y(area, index, 1);
            let span = CellSpan::new(area.x, area.x.saturating_add(area.width), y0, y1);
            ctx.hits.add(span, post.href.clone());
            ctx.nav_items.push(post.href.clone());
            if ctx.mouse.hits_rect(area) && ctx.mouse.hits(span) {
                posts_state.select(Some(index));
            }
        }
        if posts_state.selected().is_none() {
            posts_state.select(ctx.list_selected);
        }
    }

    frame.render_stateful_widget(post_list, area, &mut posts_state);
}

fn render_category_posts(ctx: &mut FrameCtx<'_>, frame: &mut Frame<'_>, area: Rect) {
    let posts = content::posts(ctx.router.slug());
    let inner_width = area.width.saturating_sub(2);
    let labels: Vec<String> = if posts.is_empty() {
        vec![status_placeholder()]
    } else {
        posts
            .iter()
            .map(|post| format_post_label(&post.title, inner_width))
            .collect()
    };

    let list = List::new(labels)
        .block(
            Block::bordered()
                .title("{{ posts }}")
                .title_alignment(Alignment::Center)
                .border_type(BorderType::Plain),
        )
        .bg(theme::BG)
        .highlight_style(Style::new().fg(theme::HOVER))
        .highlight_spacing(HighlightSpacing::Never);

    let selected_post = ctx.router.post();
    let mut hovered = None;
    let mut selected = None;
    ctx.nav_items.clear();
    for (index, post) in posts.iter().enumerate() {
        let (y0, y1) = list_row_y(area, index, 1);
        let span = CellSpan::new(area.x, area.x.saturating_add(area.width), y0, y1);
        ctx.hits.add(span, post.href.clone());
        ctx.nav_items.push(post.href.clone());
        if ctx.mouse.hits_rect(area) && ctx.mouse.hits(span) {
            hovered = Some(index);
        }
        if selected_post.is_some_and(|id| same_page_id(id, &post.id)) {
            selected = Some(index);
        }
    }
    let mut state = ListState::default();
    state.select(hovered.or(ctx.list_selected).or(selected));
    frame.render_stateful_widget(list, area, &mut state);
}

fn render_post_body(ctx: &mut FrameCtx<'_>, frame: &mut Frame<'_>, area: Rect, compact: bool) {
    let post_id = ctx.router.post().unwrap_or("");
    let title = content::posts(ctx.router.slug())
        .into_iter()
        .find(|post| same_page_id(&post.id, post_id))
        .map(|post| post.title)
        .unwrap_or_else(|| "post".to_string());

    let mut outer = Block::bordered()
        .title(format!("{{ {title} }}"))
        .title_alignment(Alignment::Center)
        .border_type(BorderType::Plain)
        .fg(theme::FG)
        .bg(theme::BG);
    if compact {
        if let Some(back) = ctx.router.parent_href() {
            let back_label = " back ";
            let span = CellSpan::new(
                area.x.saturating_add(1),
                area.x.saturating_add(1 + back_label.len() as u16),
                area.y,
                area.y.saturating_add(1),
            );
            ctx.hits.add(span, back);
            outer = outer.title(Line::from(Span::styled(
                back_label,
                if ctx.mouse.hits(span) {
                    Style::new().fg(theme::HOVER)
                } else {
                    Style::new().fg(theme::DIM)
                },
            )));
        }
    }
    let inner = outer.inner(area);
    frame.render_widget(outer, area);

    match content::post_state(post_id) {
        None => {
            ctx.report_scroll(0, inner.height);
            frame.render_widget(
                Paragraph::new("(loading…)").fg(theme::FG).bg(theme::BG),
                inner,
            );
        }
        Some(Err(err)) => {
            ctx.report_scroll(0, inner.height);
            frame.render_widget(
                Paragraph::new(format!("(failed to load)\n{err}\nretrying…"))
                    .fg(theme::FG)
                    .bg(theme::BG),
                inner,
            );
        }
        Some(Ok(segments)) if segments.is_empty() => {
            ctx.report_scroll(0, inner.height);
            frame.render_widget(
                Paragraph::new("(no content)").fg(theme::FG).bg(theme::BG),
                inner,
            );
        }
        Some(Ok(segments)) => render_segments(ctx, frame, inner, &segments),
    }
}

fn render_segments(
    ctx: &mut FrameCtx<'_>,
    frame: &mut Frame<'_>,
    inner: Rect,
    segments: &[PostSegment],
) {
    let body_area = Rect {
        width: inner.width.saturating_sub(1),
        ..inner
    };
    let prepared: Vec<_> = segments
        .iter()
        .map(|segment| prepare_segment(segment, body_area.width))
        .collect();
    let content_height = prepared
        .iter()
        .enumerate()
        .fold(0_u16, |height, (index, segment)| {
            height
                .saturating_add(u16::from(index > 0))
                .saturating_add(segment.height)
        });
    let viewport = inner.height;
    ctx.report_scroll(content_height, viewport);
    let offset = ctx.scroll.min(content_height.saturating_sub(viewport));

    let mut cursor = 0_u16;
    for (index, (segment, prepared)) in segments.iter().zip(&prepared).enumerate() {
        if index > 0 {
            cursor = cursor.saturating_add(1);
        }
        let content_y = cursor;
        let height = prepared.height;
        cursor = cursor.saturating_add(height);
        let Some(dest) = visible_rect(body_area, content_y, height, offset, viewport) else {
            continue;
        };
        let skip = offset.saturating_sub(content_y);
        match segment {
            PostSegment::Text(_)
            | PostSegment::RichText(_)
            | PostSegment::Table(_)
            | PostSegment::Divider => {
                render_document_lines(ctx, frame, dest, &prepared.lines, skip);
            }
            PostSegment::Code(code) => {
                render_code_block(ctx, frame, dest, code, skip, &prepared.lines);
            }
            PostSegment::Image(image) => {
                render_image_block(frame, dest, image, content_y, offset, body_area);
            }
        }
    }

    if content_height > viewport {
        let mut state = ScrollbarState::new(content_height.saturating_sub(viewport) as usize)
            .position(offset as usize);
        frame.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight).style(Style::new().fg(theme::DIM)),
            inner,
            &mut state,
        );
    }
}

struct PreparedSegment<'a> {
    lines: Vec<DocumentLine<'a>>,
    height: u16,
}

fn prepare_segment(segment: &PostSegment, width: u16) -> PreparedSegment<'_> {
    let lines = match segment {
        PostSegment::Text(text) => {
            document::plain(text, width, Style::new().fg(theme::FG).bg(theme::BG))
        }
        PostSegment::RichText(text) => document::rich(text, width),
        PostSegment::Table(table) => document::table(table, width),
        PostSegment::Divider => document::divider(width),
        PostSegment::Code(code) => document::code(code, width),
        PostSegment::Image(image) => {
            return PreparedSegment {
                lines: Vec::new(),
                height: image_inner_rows(width, image).saturating_add(2),
            }
        }
    };
    let height = lines.len().min(usize::from(u16::MAX)) as u16;
    PreparedSegment { lines, height }
}

fn render_document_lines(
    ctx: &mut FrameCtx<'_>,
    frame: &mut Frame<'_>,
    area: Rect,
    lines: &[DocumentLine<'_>],
    skip: u16,
) {
    for (row, line) in lines
        .iter()
        .skip(usize::from(skip))
        .take(usize::from(area.height))
        .enumerate()
    {
        let y = area.y.saturating_add(row as u16);
        frame.render_widget(&line.line, Rect::new(area.x, y, area.width, 1));
        for link in &line.links {
            let width = link.width.min(area.width.saturating_sub(link.x));
            if width > 0 {
                ctx.hits.add(
                    CellSpan::new(
                        area.x.saturating_add(link.x),
                        area.x.saturating_add(link.x + width),
                        y,
                        y.saturating_add(1),
                    ),
                    link.href,
                );
            }
        }
    }
}

fn visible_rect(
    area: Rect,
    content_y: u16,
    height: u16,
    offset: u16,
    viewport: u16,
) -> Option<Rect> {
    let start = content_y.max(offset);
    let end = content_y
        .saturating_add(height)
        .min(offset.saturating_add(viewport));
    if end <= start {
        return None;
    }
    Some(Rect {
        x: area.x,
        y: area.y.saturating_add(start.saturating_sub(offset)),
        width: area.width,
        height: end.saturating_sub(start),
    })
}

#[cfg(test)]
fn segment_height(segment: &PostSegment, width: u16) -> u16 {
    prepare_segment(segment, width).height
}

const IMAGE_MIN_ROWS: u16 = 3;
const IMAGE_MAX_ROWS: u16 = 24;

fn image_inner_rows(width: u16, image: &PostImage) -> u16 {
    let inner_w = width.saturating_sub(2).max(1);
    let aspect = match (image.width, image.height) {
        (Some(w), Some(h)) if w > 0 => h as f32 / w as f32,
        _ => 9.0 / 16.0,
    };
    let (cell_w, cell_h) = crate::mouse::cell_size_px();
    let height_px = f32::from(inner_w) * cell_w * aspect;
    let rows = (height_px / cell_h.max(1.0)).ceil() as u16;
    rows.clamp(IMAGE_MIN_ROWS, IMAGE_MAX_ROWS)
}

fn render_image_block(
    frame: &mut Frame<'_>,
    area: Rect,
    image: &PostImage,
    content_y: u16,
    offset: u16,
    clip: Rect,
) {
    let title = if image.alt.is_empty() {
        "image".to_string()
    } else {
        truncate_display(&image.alt, area.width.saturating_sub(4) as usize)
    };
    let style = Style::new().fg(theme::DIM).bg(theme::BG);
    frame.render_widget(
        Block::bordered()
            .border_type(BorderType::Plain)
            .border_style(style)
            .title(title)
            .style(style),
        area,
    );

    let inner_h = image_inner_rows(clip.width, image);
    let inner_w = clip.width.saturating_sub(2);
    if inner_h == 0 || inner_w == 0 {
        return;
    }
    overlay::push(ImageSlot {
        src: image.src.clone(),
        alt: image.alt.clone(),
        clip,
        x: 1,
        y: i32::from(content_y) - i32::from(offset) + 1,
        width: inner_w,
        height: inner_h,
    });
}

fn render_code_block(
    ctx: &mut FrameCtx<'_>,
    frame: &mut Frame<'_>,
    area: Rect,
    code: &str,
    skip: u16,
    lines: &[DocumentLine<'_>],
) {
    let style = theme::code_block_style();
    let copy_label = if ctx.copied { COPIED_LABEL } else { COPY_LABEL };
    let copy_hovered = copy_hit_span(area)
        .map(|span| ctx.mouse.hits(span))
        .unwrap_or(false);
    let copy_style = if copy_hovered || ctx.copied {
        Style::new().fg(theme::BG).bg(theme::HOVER)
    } else {
        Style::new()
            .fg(theme::DIM)
            .bg(style.bg.unwrap_or(theme::BG))
    };

    render_document_lines(ctx, frame, area, lines, skip);
    if skip == 0 {
        frame.render_widget(
            Paragraph::new("code").style(style),
            Rect::new(
                area.x.saturating_add(1),
                area.y,
                area.width.saturating_sub(2).min(4),
                1,
            ),
        );
        if let Some(span) = copy_hit_span(area) {
            ctx.hits.add_copy(span, code.to_string());
            frame.render_widget(
                Paragraph::new(copy_label).style(copy_style),
                Rect::new(span.x0, span.y0, span.x1 - span.x0, 1),
            );
        }
    }
}

fn copy_hit_span(area: Rect) -> Option<CellSpan> {
    if area.width < 8 || area.height == 0 {
        return None;
    }
    let width = COPY_LABEL.len() as u16;
    let x1 = area.x.saturating_add(area.width).saturating_sub(1);
    let x0 = x1.saturating_sub(width);
    Some(CellSpan::new(x0, x1, area.y, area.y.saturating_add(1)))
}

/// Split `Title - date` so the date is shown as `(date)` on the right.
fn format_post_label(title: &str, width: u16) -> String {
    let width = width as usize;
    if width == 0 {
        return String::new();
    }
    let Some((name, date)) = content::split_trailing_date(title) else {
        return truncate_display(title, width);
    };
    let right = format!("({date})");
    let right_w = display_width(&right);
    if right_w >= width {
        return truncate_display(&right, width);
    }
    let name_budget = width.saturating_sub(right_w + 1);
    let name_part = if display_width(name) <= name_budget {
        name.to_string()
    } else {
        truncate_display(name, name_budget)
    };
    let pad = width.saturating_sub(display_width(&name_part) + right_w);
    format!("{name_part}{:pad$}{right}", "")
}

#[cfg(test)]
mod tests {
    use super::{format_post_label, image_inner_rows, segment_height};
    use crate::content::split_trailing_date;
    use crate::module::notion::{PostImage, PostSegment};
    use crate::ui::overlay;
    use ratatui::layout::Rect;

    #[test]
    fn splits_date_after_dash() {
        assert_eq!(
            split_trailing_date("TEST-contents - 2025.12.12"),
            Some(("TEST-contents", "2025.12.12"))
        );
        assert_eq!(split_trailing_date("TEST-contents"), None);
    }

    #[test]
    fn visible_slice_clips_to_viewport() {
        let area = Rect::new(0, 10, 20, 8);
        let dest = super::visible_rect(area, 12, 6, 10, 8).unwrap();
        assert_eq!(dest.y, 12);
        assert_eq!(dest.height, 6);
        assert!(super::visible_rect(area, 0, 2, 10, 8).is_none());
    }

    #[test]
    fn wraps_date_and_right_aligns() {
        let label = format_post_label("TEST-contents - 2025.12.12", 40);
        assert!(label.starts_with("TEST-contents"));
        assert!(label.ends_with("(2025.12.12)"));
        assert_eq!(crate::width::display_width(&label), 40);
        assert!(!label.contains(" - "));
    }

    #[test]
    fn korean_label_fits_display_width() {
        let label = format_post_label("한글제목 - 2025.12.12", 24);
        assert!(label.ends_with("(2025.12.12)"));
        assert_eq!(crate::width::display_width(&label), 24);
    }

    #[test]
    fn korean_label_truncates_long_titles() {
        let label = format_post_label("한글제목이아주깁니다 - 2025.12.12", 18);
        assert!(label.ends_with("(2025.12.12)"));
        assert_eq!(crate::width::display_width(&label), 18);
        assert!(label.contains('…'));
    }

    #[test]
    fn text_height_includes_wrap() {
        let segment = PostSegment::Text("abcdefghij".into());
        assert_eq!(segment_height(&segment, 5), 2);
    }

    #[test]
    fn korean_text_height_counts_double_width() {
        let segment = PostSegment::Text("한글한글".into());
        assert_eq!(segment_height(&segment, 4), 2);
        assert_eq!(segment_height(&segment, 8), 1);
    }

    #[test]
    fn image_height_uses_aspect_and_border() {
        let image = PostImage {
            src: "https://example.com/pic.png".into(),
            alt: "pic.png".into(),
            width: Some(676),
            height: Some(312),
        };
        let inner = image_inner_rows(40, &image);
        assert!(inner >= super::IMAGE_MIN_ROWS);
        assert!(inner <= super::IMAGE_MAX_ROWS);
        assert_eq!(
            segment_height(&PostSegment::Image(image), 40),
            inner.saturating_add(2)
        );
    }

    #[test]
    fn image_block_registers_overlay_slot() {
        overlay::begin_frame();
        let image = PostImage {
            src: "https://example.com/pic.png".into(),
            alt: "pic.png".into(),
            width: Some(100),
            height: Some(50),
        };
        let backend = ratatui::backend::TestBackend::new(40, 20);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                super::render_image_block(
                    frame,
                    Rect::new(0, 2, 30, 8),
                    &image,
                    2,
                    0,
                    Rect::new(0, 0, 30, 20),
                );
            })
            .unwrap();
        let slots = overlay::slots();
        assert_eq!(slots.len(), 1);
        assert_eq!(slots[0].src, "https://example.com/pic.png");
        assert_eq!(slots[0].x, 1);
        assert_eq!(slots[0].y, 3);
        assert_eq!(slots[0].width, 28);
        overlay::begin_frame();
    }
    fn rich_test_span(text: &str) -> crate::module::notion::TextSpan {
        crate::module::notion::TextSpan {
            text: text.into(),
            ..Default::default()
        }
    }

    fn render_test_segments(
        segments: &[PostSegment],
        width: u16,
        height: u16,
        scroll: u16,
    ) -> (ratatui::buffer::Buffer, crate::mouse::HitMap, (u16, u16)) {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
        let router = crate::router::Router::parse("/blog/DB/post");
        let mouse = crate::mouse::MouseState::default();
        let mut hits = crate::mouse::HitMap::default();
        let mut nav_items = Vec::new();
        let mut metrics = (0, 0);
        terminal
            .draw(|frame| {
                let mut ctx = crate::ui::FrameCtx {
                    router: &router,
                    mouse: &mouse,
                    hits: &mut hits,
                    scroll,
                    scroll_metrics: Some(&mut metrics),
                    list_selected: None,
                    nav_items: &mut nav_items,
                    filter: "",
                    filter_open: false,
                    copied: false,
                };
                super::render_segments(&mut ctx, frame, Rect::new(0, 0, width, height), segments);
            })
            .unwrap();
        (terminal.backend().buffer().clone(), hits, metrics)
    }

    #[test]
    fn scrolled_tables_draw_exact_prepared_rows_without_losing_cells() {
        use crate::module::notion::PostTable;
        let segment = PostSegment::Table(PostTable {
            column_header: true,
            row_header: false,
            rows: vec![
                vec![
                    vec![rich_test_span("Oracle")],
                    vec![rich_test_span("MySQL")],
                ],
                vec![
                    vec![rich_test_span("한글긴내용모두보존")],
                    vec![rich_test_span("all long cell contents survive scrolling")],
                ],
            ],
        });
        for width in [19, 45] {
            let prepared = super::prepare_segment(&segment, width - 1);
            for offset in 0..=prepared.height.saturating_sub(3) {
                let (buffer, _, metrics) =
                    render_test_segments(std::slice::from_ref(&segment), width, 3, offset);
                assert_eq!(metrics, (prepared.height, 3));
                let mut expected = ratatui::buffer::Buffer::empty(Rect::new(0, 0, width - 1, 3));
                for (row, line) in prepared
                    .lines
                    .iter()
                    .skip(usize::from(offset))
                    .take(3)
                    .enumerate()
                {
                    use ratatui::widgets::Widget;
                    (&line.line).render(Rect::new(0, row as u16, width - 1, 1), &mut expected);
                }
                for y in 0..3 {
                    for x in 0..width - 1 {
                        assert_eq!(
                            buffer[(x, y)].symbol(),
                            expected[(x, y)].symbol(),
                            "width={width} offset={offset} x={x} y={y}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn rich_links_register_only_visible_safe_wrapped_hit_regions() {
        use crate::module::notion::{PostText, TextKind, TextSpan};
        let linked = |text: &str, href: &str| TextSpan {
            text: text.into(),
            href: Some(href.into()),
            ..Default::default()
        };
        let segment = PostSegment::RichText(PostText {
            kind: TextKind::Paragraph,
            depth: 0,
            spans: vec![
                rich_test_span("한글"),
                linked("abcdefgh", "https://example.com"),
                linked("unsafe", "javascript:alert(1)"),
            ],
        });
        let (_, hits, _) = render_test_segments(std::slice::from_ref(&segment), 9, 4, 0);
        assert_eq!(hits.href_at((45, 5)), Some("https://example.com"));
        assert_eq!(hits.href_at((5, 25)), Some("https://example.com"));
        assert_eq!(hits.href_at((5, 5)), None);
        assert!(hits
            .hrefs()
            .iter()
            .all(|href| *href == "https://example.com"));
        let (_, scrolled, _) = render_test_segments(&[segment], 9, 1, 1);
        assert_eq!(scrolled.href_at((5, 5)), Some("https://example.com"));
        assert_eq!(scrolled.href_at((45, 5)), None);
    }

    #[test]
    fn code_copy_keeps_original_text_and_scroll_does_not_repeat_header() {
        let code = "한글code\nsecond";
        let segment = PostSegment::Code(code.into());
        let (_, hits, _) = render_test_segments(std::slice::from_ref(&segment), 15, 8, 0);
        assert!(
            matches!(hits.action_at((85, 5)), Some(crate::mouse::HitAction::Copy(text)) if text == code)
        );
        let (buffer, scrolled_hits, metrics) = render_test_segments(&[segment], 15, 2, 1);
        assert_eq!(metrics, (4, 2));
        assert_eq!(buffer[(0, 0)].symbol(), "│");
        assert_eq!(buffer[(1, 0)].symbol(), "한");
        assert_eq!(buffer[(1, 1)].symbol(), "s");
        assert!(scrolled_hits.action_at((85, 5)).is_none());
    }

    #[test]
    fn paragraphs_and_dividers_have_distinct_rows_and_spacing() {
        let segments = [
            PostSegment::Text("first".into()),
            PostSegment::Divider,
            PostSegment::RichText(crate::module::notion::PostText {
                kind: crate::module::notion::TextKind::Heading(2),
                depth: 0,
                spans: vec![rich_test_span("second")],
            }),
        ];
        let (buffer, _, metrics) = render_test_segments(&segments, 20, 7, 0);
        assert_eq!(metrics, (5, 7));
        for (y, expected) in [(0, "f"), (1, " "), (2, "─"), (3, " "), (4, "#")] {
            assert_eq!(buffer[(0, y)].symbol(), expected);
        }
    }
}
