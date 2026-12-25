use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

#[derive(Clone, Copy)]
pub struct ScrollbarStyle {
    pub ascii: bool,
    pub track: Style,
    pub thumb: Style,
    pub arrow: Style,
}

/// render a vertical scrollbar with arrows and a proportional thumb
/// thumb length reflects the visible fraction of the content
/// position maps to `0..=max_scroll`
/// hidden when everything fits
pub fn render_vertical(
    buf: &mut Buffer,
    area: Rect,
    content_len: usize,
    viewport_len: usize,
    position: usize,
    style: ScrollbarStyle,
) {
    if area.width == 0 || area.height == 0 || viewport_len == 0 {
        return;
    }
    let content = content_len.max(1);
    if content <= viewport_len {
        return;
    }

    let height = area.height as usize;
    let arrows = height >= 3;
    let track_len = if arrows { height - 2 } else { height };
    if track_len == 0 {
        return;
    }

    let viewport = viewport_len.min(content);
    let thumb_len = if track_len == 1 {
        1
    } else {
        ((viewport * track_len + content / 2) / content).clamp(1, track_len - 1)
    };
    let max_scroll = content - viewport;
    let scroll = position.min(max_scroll);
    let movable = track_len - thumb_len;
    let thumb_start = if max_scroll == 0 { 0 } else { scroll.saturating_mul(movable) / max_scroll };

    let x = area.x + area.width - 1;
    let top = area.y;
    let write = |buf: &mut Buffer, y: u16, symbol: &str, style: Style| {
        if let Some(cell) = buf.cell_mut((x, y)) {
            cell.reset();
            cell.set_symbol(symbol);
            cell.set_style(style);
        }
    };

    let (up, down, track, thumb) =
        if style.ascii { ("^", "v", "|", "#") } else { ("▲", "▼", "│", "█") };
    let track_start = if arrows { 1 } else { 0 };

    for row in 0..height {
        let y = top + row as u16;
        if arrows && row == 0 {
            write(buf, y, up, style.arrow);
        } else if arrows && row == height - 1 {
            write(buf, y, down, style.arrow);
        } else {
            write(buf, y, track, style.track);
        }
    }

    let thumb_end = (track_start + thumb_start + thumb_len).min(height);
    for row in (track_start + thumb_start)..thumb_end {
        write(buf, top + row as u16, thumb, style.thumb);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::{Color, Modifier};

    fn render(content: usize, viewport: usize, position: usize) -> Vec<String> {
        let area = Rect::new(0, 0, 1, 10);
        let mut buf = Buffer::empty(area);
        let style = ScrollbarStyle {
            ascii: true,
            track: Style::default().fg(Color::Gray),
            thumb: Style::default().fg(Color::White),
            arrow: Style::default().fg(Color::Yellow),
        };
        render_vertical(&mut buf, area, content, viewport, position, style);
        (0..area.height).map(|y| buf[(0, y)].symbol().to_string()).collect()
    }

    #[test]
    fn hidden_when_content_fits() {
        assert_eq!(render(10, 10, 0), vec![" "; 10]);
        assert_eq!(render(8, 10, 0), vec![" "; 10]);
    }

    #[test]
    fn arrows_and_proportional_thumb() {
        let top = render(40, 8, 0);
        assert_eq!(top[0], "^");
        assert_eq!(top[9], "v");
        assert_eq!(top[1], "#");
        assert_eq!(top[2], "#");
        assert!(top[3..9].iter().all(|c| c == "|"));

        let bottom = render(40, 8, 32);
        assert_eq!(bottom[0], "^");
        assert_eq!(bottom[9], "v");
        assert!(bottom[1..7].iter().all(|c| c == "|"));
        assert_eq!(bottom[7], "#");
        assert_eq!(bottom[8], "#");

        let short = render(12, 8, 0);
        let thumb_len = short.iter().filter(|c| *c == "#").count();
        let long = render(400, 8, 0);
        let long_thumb_len = long.iter().filter(|c| *c == "#").count();
        assert!(thumb_len > long_thumb_len, "{thumb_len} <= {long_thumb_len}");
    }

    #[test]
    fn thumb_moves_from_top_to_bottom_with_scroll() {
        let top = render(40, 8, 0);
        let middle = render(40, 8, 16);
        let bottom = render(40, 8, 32);
        assert_eq!(top[1..3], ["#", "#"]);
        assert_eq!(middle[4..6], ["#", "#"]);
        assert_eq!(bottom[7..9], ["#", "#"]);
        assert!(top[3..9].iter().all(|c| c == "|"));
        assert!(bottom[1..7].iter().all(|c| c == "|"));
        assert_eq!(render(40, 8, 999), bottom);
    }

    #[test]
    fn unicode_glyphs_and_existing_style_cleanup() {
        let area = Rect::new(0, 0, 1, 4);
        let mut buf = Buffer::empty(area);
        for y in 0..4 {
            let cell = buf.cell_mut((0, y)).unwrap();
            cell.set_symbol("X");
            cell.set_style(Style::default().fg(Color::Red).bg(Color::Blue).reversed());
        }
        render_vertical(
            &mut buf,
            area,
            20,
            4,
            0,
            ScrollbarStyle {
                ascii: false,
                track: Style::default(),
                thumb: Style::default(),
                arrow: Style::default(),
            },
        );
        let symbols: Vec<&str> = (0..4).map(|y| buf[(0, y)].symbol()).collect();
        assert_eq!(symbols, ["▲", "█", "│", "▼"]);
        for y in 0..4 {
            let cell = &buf[(0, y)];
            assert_ne!(cell.bg, Color::Blue);
            assert!(!cell.modifier.contains(Modifier::REVERSED));
        }
    }

    #[test]
    fn short_area_without_arrows() {
        let area = Rect::new(0, 0, 1, 2);
        let mut buf = Buffer::empty(area);
        let style = ScrollbarStyle {
            ascii: true,
            track: Style::default(),
            thumb: Style::default(),
            arrow: Style::default(),
        };
        render_vertical(&mut buf, area, 20, 2, 0, style);
        assert_eq!(buf[(0, 0)].symbol(), "#");
        assert_eq!(buf[(0, 1)].symbol(), "|");
    }
}
