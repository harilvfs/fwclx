use std::io::{self, IsTerminal};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;
use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
    MouseButton, MouseEvent, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Widget};
use ratatui::{Frame, Terminal};

use crate::pty::{PopupEvent, PtyPopup};
use crate::size::human;
use crate::target::Ctx;
use crate::targets;
use crate::theme::{self, Theme};

#[derive(Clone)]
struct Row {
    id:           String,
    name:         String,
    description:  String,
    bytes:        u64,
    privileged:   bool,
    safe_default: bool,
    warning:      Option<String>,
}

enum Msg {
    Row(Row),
    Done,
}

enum Mode {
    List,
    Filter(String),
    Confirm(String),
    Run(Box<PtyPopup>),
    Theme(usize),
}

struct App {
    ctx:           Ctx,
    rows:          Vec<Row>,
    visible:       Vec<usize>,
    selected:      usize,
    offset:        usize,
    filter:        String,
    mode:          Mode,
    theme:         Theme,
    rx:            Option<mpsc::Receiver<Msg>>,
    total_targets: usize,
    scanning:      bool,
    list_area:     Rect,
    last_click:    Option<(Instant, usize)>,
    quit:          bool,
}

impl App {
    fn new(ctx: Ctx) -> Self {
        let mut app = Self {
            ctx,
            rows: Vec::new(),
            visible: Vec::new(),
            selected: 0,
            offset: 0,
            filter: String::new(),
            mode: Mode::List,
            theme: theme::load(),
            rx: None,
            total_targets: 0,
            scanning: false,
            list_area: Rect::default(),
            last_click: None,
            quit: false,
        };
        app.rescan();
        app
    }

    fn rescan(&mut self) {
        self.rows.clear();
        self.visible.clear();
        self.selected = 0;
        self.offset = 0;
        self.scanning = true;
        self.total_targets = targets::all().len();

        let (tx, rx) = mpsc::channel();
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            let all = targets::all();
            let expected = all.len();
            let (done_tx, done_rx) = mpsc::channel::<()>();

            for target in all {
                let tx = tx.clone();
                let ctx = ctx.clone();
                let done = done_tx.clone();
                thread::spawn(move || {
                    let row = match target.scan(&ctx) {
                        Ok(scan) => Row {
                            id:           target.id().to_string(),
                            name:         target.name().to_string(),
                            description:  target.description().to_string(),
                            bytes:        scan.bytes,
                            privileged:   target.privileged(&ctx),
                            safe_default: target.safe_default(),
                            warning:      target.warning().map(str::to_string),
                        },
                        Err(error) => Row {
                            id:           target.id().to_string(),
                            name:         target.name().to_string(),
                            description:  format!("scan failed: {error}"),
                            bytes:        0,
                            privileged:   target.privileged(&ctx),
                            safe_default: target.safe_default(),
                            warning:      target.warning().map(str::to_string),
                        },
                    };
                    let _ = tx.send(Msg::Row(row));
                    let _ = done.send(());
                });
            }

            drop(done_tx);
            for _ in 0..expected {
                if done_rx.recv().is_err() {
                    break;
                }
            }
            let _ = tx.send(Msg::Done);
        });
        self.rx = Some(rx);
    }

    fn poll_scan(&mut self) {
        let mut done = false;
        if let Some(rx) = &self.rx {
            while let Ok(message) = rx.try_recv() {
                match message {
                    Msg::Row(row) => self.rows.push(row),
                    Msg::Done => done = true,
                }
            }
        }
        if done {
            self.rx = None;
            self.scanning = false;
        }
        if !self.rows.is_empty() {
            self.recompute_visible();
        }
    }

    fn active_query(&self) -> String {
        match &self.mode {
            Mode::Filter(draft) => draft.clone(),
            _ => self.filter.clone(),
        }
    }

    fn selected_id(&self) -> Option<String> {
        self.visible
            .get(self.selected)
            .and_then(|&index| self.rows.get(index))
            .map(|row| row.id.clone())
    }

    fn recompute_visible(&mut self) {
        let keep = self.selected_id();
        let query = self.active_query().to_ascii_lowercase();

        self.visible = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                query.is_empty()
                    || row.id.to_ascii_lowercase().contains(&query)
                    || row.name.to_ascii_lowercase().contains(&query)
                    || row.description.to_ascii_lowercase().contains(&query)
            })
            .map(|(index, _)| index)
            .collect();

        if let Some(id) = keep
            && let Some(position) = self.visible.iter().position(|&index| self.rows[index].id == id)
        {
            self.selected = position;
        }

        if self.visible.is_empty() {
            self.selected = 0;
            self.offset = 0;
        } else {
            self.selected = self.selected.min(self.visible.len() - 1);
        }
    }

    fn totals(&self) -> u64 {
        self.rows.iter().filter(|row| row.safe_default).map(|row| row.bytes).sum()
    }

    fn move_selection(&mut self, delta: isize) {
        if self.visible.is_empty() {
            return;
        }
        let len = self.visible.len() as isize;
        self.selected = (self.selected as isize + delta).rem_euclid(len) as usize;
    }

    fn on_key(&mut self, key: KeyEvent) -> Result<()> {
        let mode = std::mem::replace(&mut self.mode, Mode::List);

        match mode {
            Mode::List => match key.code {
                KeyCode::Char('q') | KeyCode::Esc => self.quit = true,
                KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
                KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
                KeyCode::PageDown => self.move_selection(10),
                KeyCode::PageUp => self.move_selection(-10),
                KeyCode::Home | KeyCode::Char('g') => self.selected = 0,
                KeyCode::End | KeyCode::Char('G') => {
                    self.selected = self.visible.len().saturating_sub(1)
                }
                KeyCode::Char('r') => self.rescan(),
                KeyCode::Char('t') => {
                    self.mode = Mode::Theme(theme::index_of(self.theme.key));
                }
                KeyCode::Char('/') => {
                    let draft = self.filter.clone();
                    self.mode = Mode::Filter(draft);
                    self.recompute_visible();
                }
                KeyCode::Enter | KeyCode::Char('c') => {
                    if let Some(id) = self.selected_id() {
                        self.mode = Mode::Confirm(id);
                    }
                }
                _ => {}
            },
            Mode::Filter(draft) => match key.code {
                KeyCode::Enter => {
                    self.filter = draft;
                    self.recompute_visible();
                }
                KeyCode::Esc => {
                    // esc restores the filter that was active before editing
                    self.recompute_visible();
                }
                KeyCode::Backspace => {
                    let mut draft = draft;
                    draft.pop();
                    self.mode = Mode::Filter(draft);
                    self.recompute_visible();
                }
                KeyCode::Char(ch) => {
                    let mut draft = draft;
                    draft.push(ch);
                    self.mode = Mode::Filter(draft);
                    self.recompute_visible();
                }
                _ => {
                    self.mode = Mode::Filter(draft);
                }
            },
            Mode::Confirm(id) => match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') => match self.popup_for(&id) {
                    Ok(popup) => self.mode = Mode::Run(Box::new(popup)),
                    Err(_) => self.mode = Mode::List,
                },
                _ => self.mode = Mode::List,
            },
            Mode::Run(mut popup) => {
                if let PopupEvent::Close = popup.handle_key(key) {
                    self.mode = Mode::List;
                    self.rescan();
                } else {
                    self.mode = Mode::Run(popup);
                }
            }
            Mode::Theme(index) => {
                let len = theme::NAMES.len();
                match key.code {
                    KeyCode::Char('j') | KeyCode::Down => {
                        self.mode = Mode::Theme((index + 1) % len);
                    }
                    KeyCode::Char('k') | KeyCode::Up => {
                        self.mode = Mode::Theme((index + len - 1) % len);
                    }
                    KeyCode::Enter => {
                        let chosen = theme::from_name(theme::NAMES[index]);
                        theme::save(&chosen);
                        self.theme = chosen;
                        self.mode = Mode::List;
                    }
                    KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('t') => {
                        self.mode = Mode::List
                    }
                    _ => self.mode = Mode::Theme(index),
                }
            }
        }

        Ok(())
    }

    fn on_mouse(&mut self, mouse: MouseEvent) {
        match &mut self.mode {
            Mode::Run(popup) => match mouse.kind {
                MouseEventKind::ScrollUp => popup.scroll_up(3),
                MouseEventKind::ScrollDown => popup.scroll_down(3),
                _ => {}
            },
            Mode::Theme(index) => {
                let len = theme::NAMES.len();
                match mouse.kind {
                    MouseEventKind::ScrollUp => *index = (*index + len - 1) % len,
                    MouseEventKind::ScrollDown => *index = (*index + 1) % len,
                    _ => {}
                }
            }
            Mode::List | Mode::Filter(_) => match mouse.kind {
                MouseEventKind::ScrollUp => self.move_selection(-3),
                MouseEventKind::ScrollDown => self.move_selection(3),
                MouseEventKind::Down(MouseButton::Left) => {
                    if let Some(index) = self.row_at(mouse.column, mouse.row) {
                        let now = Instant::now();
                        let double = self
                            .last_click
                            .map(|(time, last)| {
                                last == index
                                    && now.duration_since(time) < Duration::from_millis(400)
                            })
                            .unwrap_or(false);

                        self.selected = index;
                        self.last_click = Some((now, index));

                        if double && let Some(id) = self.selected_id() {
                            self.mode = Mode::Confirm(id);
                        }
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn row_at(&self, column: u16, row: u16) -> Option<usize> {
        let inner = Rect {
            x:      self.list_area.x + 1,
            y:      self.list_area.y + 1,
            width:  self.list_area.width.saturating_sub(2),
            height: self.list_area.height.saturating_sub(2),
        };
        if column < inner.x
            || column >= inner.x + inner.width
            || row < inner.y
            || row >= inner.y + inner.height
        {
            return None;
        }
        let index = self.offset + (row - inner.y) as usize;
        if index < self.visible.len() { Some(index) } else { None }
    }

    fn popup_for(&self, id: &str) -> Result<PtyPopup> {
        let exe = std::env::current_exe()?;
        let mut args =
            vec!["clean".to_string(), id.to_string(), "--apply".to_string(), "--yes".to_string()];
        for root in &self.ctx.roots {
            args.push("--root".to_string());
            args.push(root.display().to_string());
        }
        PtyPopup::new(&exe.to_string_lossy(), &args, format!("fwclx clean {id}"), self.theme)
    }

    fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let details_height =
            self.details_height(area.width).min(area.height.saturating_sub(7).max(5));
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),
                Constraint::Min(3),
                Constraint::Length(details_height),
                Constraint::Length(1),
            ])
            .split(area);

        self.draw_header(frame, chunks[0]);
        self.draw_list(frame, chunks[1]);
        self.draw_info(frame, chunks[2]);
        self.draw_help(frame, chunks[3]);

        let list_bounds = self.list_area;
        match &mut self.mode {
            Mode::Confirm(id) => {
                let id = id.clone();
                self.draw_confirm(frame, &id);
            }
            Mode::Run(popup) => {
                let popup_area = popup_rect(list_bounds);
                popup.render(popup_area, frame.buffer_mut());
            }
            Mode::Theme(index) => {
                let index = *index;
                self.draw_theme_selector(frame, index);
            }
            _ => {}
        }
    }

    fn draw_header(&self, frame: &mut Frame, area: Rect) {
        let theme = &self.theme;
        let total = self.totals();
        let status = if self.scanning {
            format!("scanning {}/{}", self.rows.len(), self.total_targets)
        } else {
            format!("{} targets", self.rows.len())
        };
        let line = Line::from(vec![
            Span::styled(
                " fwclx ",
                Style::default()
                    .fg(theme.background)
                    .bg(theme.primary)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("  {} ", self.ctx.distro.pretty),
                Style::default().fg(theme.foreground),
            ),
            Span::styled(status, Style::default().fg(theme.secondary)),
            Span::raw("   "),
            Span::styled(
                format!("~{} reclaimable", human(total)),
                Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
            ),
        ]);
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme.secondary))
            .title_top(
                Line::from(Span::styled(
                    format!(" v{} ", env!("CARGO_PKG_VERSION")),
                    Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
                ))
                .right_aligned(),
            );
        frame.render_widget(Paragraph::new(line).block(block), area);
    }

    fn draw_list(&mut self, frame: &mut Frame, area: Rect) {
        self.list_area = area;
        let theme = self.theme;
        let inner_height = area.height.saturating_sub(2) as usize;

        if self.visible.is_empty() {
            self.selected = 0;
            self.offset = 0;
        } else {
            if self.selected < self.offset {
                self.offset = self.selected;
            }
            if inner_height > 0 && self.selected >= self.offset + inner_height {
                self.offset = self.selected + 1 - inner_height;
            }
        }

        let query = self.active_query();
        let start = self.offset.min(self.visible.len());
        let end = (self.offset + inner_height).min(self.visible.len());

        let items: Vec<ListItem> = self.visible[start..end]
            .iter()
            .enumerate()
            .map(|(offset, &index)| {
                let row = &self.rows[index];
                let selected = start + offset == self.selected;
                let base = if selected {
                    Style::default()
                        .fg(theme.background)
                        .bg(theme.primary)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                };
                let id_color = if selected { theme.background } else { theme.secondary };
                let name_color = if selected { theme.background } else { theme.foreground };
                let size_color = if selected { theme.background } else { theme.warning };

                let mut spans = vec![
                    Span::raw("  "),
                    Span::styled(format!("{:<11}", row.id), Style::default().fg(id_color)),
                    Span::raw(" "),
                ];

                spans.extend(highlight(&row.name, &query, base, name_color, &theme));
                spans.push(Span::raw(" ".repeat(28usize.saturating_sub(row.name.chars().count()))));

                let (label, color) = if row.privileged {
                    ("(root)  ", theme.warning)
                } else if !row.safe_default {
                    ("(opt-in)", theme.accent)
                } else {
                    ("(safe)  ", theme.success)
                };
                let tag_color = if selected { theme.background } else { color };
                spans.push(Span::styled(
                    label,
                    Style::default().fg(tag_color).add_modifier(Modifier::BOLD),
                ));
                spans.push(Span::styled(
                    format!("{:>10}", human(row.bytes)),
                    Style::default().fg(size_color).add_modifier(Modifier::BOLD),
                ));

                ListItem::new(Line::from(spans)).style(base)
            })
            .collect();

        let title = if let Mode::Filter(draft) = &self.mode {
            format!(" targets · filter: {}▏ ", draft)
        } else if self.filter.is_empty() {
            " targets ".to_string()
        } else {
            format!(" targets · filter: {} ", self.filter)
        };

        let list = List::new(items).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme.primary))
                .title(Line::styled(
                    title,
                    Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
                )),
        );
        frame.render_widget(list, area);
        self.paint_selection(frame);
    }

    fn paint_selection(&self, frame: &mut Frame) {
        if self.visible.is_empty() {
            return;
        }
        let area = self.list_area;
        if area.width < 4 || area.height < 3 {
            return;
        }
        let inner_height = area.height.saturating_sub(2) as usize;
        if self.selected < self.offset || self.selected - self.offset >= inner_height {
            return;
        }

        let y = area.y + 1 + (self.selected - self.offset) as u16;
        let left = area.x + 1;
        let right = area.x + area.width - 2;
        let style = Style::default().fg(self.theme.accent).bg(self.theme.primary);

        let buf = frame.buffer_mut();
        if let Some(cell) = buf.cell_mut((left, y)) {
            cell.set_symbol("▌").set_style(style);
        }
        if let Some(cell) = buf.cell_mut((right, y)) {
            cell.set_symbol("▐").set_style(style);
        }
    }

    fn selected_row(&self) -> Option<&Row> {
        self.visible.get(self.selected).and_then(|&index| self.rows.get(index))
    }

    fn details_height(&self, width: u16) -> u16 {
        let Some(row) = self.selected_row() else {
            return 5;
        };
        let inner_width = width.saturating_sub(2) as usize;
        let mut lines = 1 + wrap_text(&row.description, inner_width).len() + 1;
        if let Some(warning) = &row.warning {
            lines += wrap_text(&format!("warning: {warning}"), inner_width).len();
        }
        (lines as u16).saturating_add(2).max(5)
    }

    fn draw_info(&self, frame: &mut Frame, area: Rect) {
        let theme = &self.theme;
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme.secondary))
            .title(Line::styled(
                " details ",
                Style::default().fg(theme.secondary).add_modifier(Modifier::BOLD),
            ));
        let inner_width = area.width.saturating_sub(2) as usize;

        let lines =
            if let Some(row) = self.selected_row() {
                let (access, access_color) = if row.privileged {
                    ("needs root", theme.warning)
                } else {
                    ("runs as user", theme.success)
                };
                let mut meta = vec![
                    Span::styled("estimated: ", Style::default().fg(theme.secondary)),
                    Span::styled(
                        human(row.bytes),
                        Style::default().fg(theme.warning).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled("   ·   ", Style::default().fg(theme.secondary)),
                    Span::styled(
                        format!("{access} "),
                        Style::default().fg(access_color).add_modifier(Modifier::BOLD),
                    ),
                ];
                if !row.safe_default {
                    meta.push(Span::styled(
                        "· opt-in",
                        Style::default().fg(theme.accent).add_modifier(Modifier::BOLD),
                    ));
                }

                let mut lines = vec![Line::from(vec![
                    Span::styled(
                        row.name.clone(),
                        Style::default().fg(theme.foreground).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(format!("  ({})", row.id), Style::default().fg(theme.secondary)),
                ])];
                lines.extend(wrap_text(&row.description, inner_width).into_iter().map(|text| {
                    Line::from(Span::styled(text, Style::default().fg(theme.foreground)))
                }));
                lines.push(Line::from(meta));
                if let Some(warning) = &row.warning {
                    lines.extend(
                        wrap_text(&format!("warning: {warning}"), inner_width).into_iter().map(
                            |text| {
                                Line::from(Span::styled(
                                    text,
                                    Style::default().fg(theme.warning).add_modifier(Modifier::BOLD),
                                ))
                            },
                        ),
                    );
                }
                lines
            } else {
                vec![Line::from(Span::styled(
                    "no target selected",
                    Style::default().fg(theme.secondary),
                ))]
            };

        frame.render_widget(Paragraph::new(lines).block(block), area);
    }

    fn draw_help(&self, frame: &mut Frame, area: Rect) {
        let help = match self.mode {
            Mode::List => "  j/k move · Enter run · / filter · t theme · r rescan · q quit",
            Mode::Filter(_) => "  type to filter · Enter apply · Esc cancel",
            Mode::Confirm(_) => "  y run in popup terminal · n/Esc cancel",
            Mode::Run(_) => "  PgUp/PgDn scroll · Ctrl+C interrupt · Enter close when done",
            Mode::Theme(_) => "  j/k choose theme · Enter apply · t/Esc close",
        };
        let paragraph = Paragraph::new(help).style(Style::default().fg(self.theme.secondary));
        frame.render_widget(paragraph, area);
    }

    fn draw_confirm(&self, frame: &mut Frame, id: &str) {
        let theme = &self.theme;
        let Some(row) = self.rows.iter().find(|row| row.id == id) else {
            return;
        };

        let screen = frame.area();
        let width = (screen.width * 72 / 100).max(48).min(screen.width);
        let inner_width = width.saturating_sub(2) as usize;
        let mut lines = vec![
            Line::from(vec![
                Span::styled("Run cleanup for ", Style::default().fg(theme.secondary)),
                Span::styled(
                    row.name.clone(),
                    Style::default().fg(theme.foreground).add_modifier(Modifier::BOLD),
                ),
                Span::styled("?", Style::default().fg(theme.secondary)),
            ]),
            Line::raw(""),
            Line::from(vec![
                Span::styled("Estimated reclaim: ", Style::default().fg(theme.secondary)),
                Span::styled(
                    human(row.bytes),
                    Style::default().fg(theme.warning).add_modifier(Modifier::BOLD),
                ),
            ]),
            Line::raw(""),
            Line::from(Span::styled(
                "This deletes data and cannot be undone.",
                Style::default().fg(theme.error).add_modifier(Modifier::BOLD),
            )),
            Line::from(Span::styled(
                "The command runs live in a popup terminal.",
                Style::default().fg(theme.secondary),
            )),
            Line::raw(""),
            Line::from(vec![
                Span::styled(
                    " y ",
                    Style::default()
                        .fg(theme.background)
                        .bg(theme.success)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(" run      ", Style::default().fg(theme.foreground)),
                Span::styled(
                    " n ",
                    Style::default()
                        .fg(theme.background)
                        .bg(theme.secondary)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(" cancel", Style::default().fg(theme.foreground)),
            ]),
        ];
        if let Some(warning) = &row.warning {
            let warning_lines =
                wrap_text(&format!("Warning: {warning}"), inner_width).into_iter().map(|text| {
                    Line::from(Span::styled(
                        text,
                        Style::default().fg(theme.warning).add_modifier(Modifier::BOLD),
                    ))
                });
            lines.splice(6..6, warning_lines);
        }

        let height = (lines.len() as u16 + 2).max(6).min(screen.height);
        let area = Rect {
            x: screen.x + (screen.width - width) / 2,
            y: screen.y + (screen.height - height) / 2,
            width,
            height,
        };
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme.warning))
            .title(Line::styled(
                " confirm ",
                Style::default().fg(theme.warning).add_modifier(Modifier::BOLD),
            ));

        Clear.render(area, frame.buffer_mut());
        frame.render_widget(Paragraph::new(lines).block(block), area);
    }

    fn draw_theme_selector(&self, frame: &mut Frame, index: usize) {
        let theme = &self.theme;
        let screen = frame.area();
        let width = 56.min(screen.width);
        let height = (theme::NAMES.len() as u16 + 5).min(screen.height);
        let area = Rect {
            x: screen.x + (screen.width - width) / 2,
            y: screen.y + (screen.height - height) / 2,
            width,
            height,
        };
        Clear.render(area, frame.buffer_mut());

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme.primary))
            .title(Line::styled(
                " select theme ",
                Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
            ));
        let inner = block.inner(area);
        frame.render_widget(block, area);

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(1), Constraint::Min(3), Constraint::Length(1)])
            .split(inner);

        let current = Paragraph::new(Line::from(vec![
            Span::styled("current  ", Style::default().fg(theme.secondary)),
            Span::styled(
                theme.name,
                Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
            ),
        ]));
        frame.render_widget(current, chunks[0]);

        let items: Vec<ListItem> = theme::NAMES
            .iter()
            .enumerate()
            .map(|(i, key)| {
                let selected = i == index;
                let active = *key == theme.key;
                let style =
                    if selected { Style::default().bg(theme.primary) } else { Style::default() };
                let text = if selected { theme.background } else { theme.foreground };
                let mark = if active { "  (active)" } else { "" };
                ListItem::new(Line::from(vec![
                    Span::styled(
                        if selected { "▸ " } else { "  " },
                        Style::default().fg(if selected {
                            theme.background
                        } else {
                            theme.primary
                        }),
                    ),
                    Span::styled(
                        theme::display_name(key),
                        Style::default().fg(text).add_modifier(if selected {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                    ),
                    Span::styled(mark, Style::default().fg(theme.secondary)),
                ]))
                .style(style)
            })
            .collect();

        let list = List::new(items);
        let mut state = ListState::default();
        state.select(Some(index));
        frame.render_stateful_widget(list, chunks[1], &mut state);

        let help = Paragraph::new(Line::from(vec![
            Span::styled(" j/k ", Style::default().fg(theme.secondary)),
            Span::styled("choose", Style::default().fg(theme.foreground)),
            Span::styled("   Enter ", Style::default().fg(theme.success)),
            Span::styled("apply", Style::default().fg(theme.foreground)),
            Span::styled("   Esc ", Style::default().fg(theme.error)),
            Span::styled("cancel", Style::default().fg(theme.foreground)),
        ]));
        frame.render_widget(help, chunks[2]);
    }
}

fn wrap_text(text: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return vec![text.to_string()];
    }
    let mut lines = Vec::new();
    let mut current = String::new();

    for word in text.split_whitespace() {
        let word_len = word.chars().count();
        if current.is_empty() {
            if word_len <= width {
                current.push_str(word);
            } else {
                let mut chunk = String::new();
                for ch in word.chars() {
                    chunk.push(ch);
                    if chunk.chars().count() == width {
                        lines.push(std::mem::take(&mut chunk));
                    }
                }
                current = chunk;
            }
            continue;
        }
        if current.chars().count() + 1 + word_len <= width {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(std::mem::take(&mut current));
            if word_len <= width {
                current.push_str(word);
            } else {
                let mut chunk = String::new();
                for ch in word.chars() {
                    chunk.push(ch);
                    if chunk.chars().count() == width {
                        lines.push(std::mem::take(&mut chunk));
                    }
                }
                current = chunk;
            }
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn highlight(
    text: &str,
    query: &str,
    base: Style,
    plain: Color,
    theme: &Theme,
) -> Vec<Span<'static>> {
    let base = base.fg(plain);
    if query.is_empty() {
        return vec![Span::styled(text.to_string(), base)];
    }

    let lowered = text.to_lowercase();
    let needle = query.to_lowercase();
    // skip highlighting when lowercasing changes byte offsets
    if lowered.len() != text.len() || needle.is_empty() {
        return vec![Span::styled(text.to_string(), base)];
    }

    let highlight =
        Style::default().fg(theme.background).bg(theme.accent).add_modifier(Modifier::BOLD);

    let mut spans = Vec::new();
    let mut cursor = 0;
    while let Some(found) = lowered[cursor..].find(&needle) {
        let start = cursor + found;
        let end = start + needle.len();
        if start > cursor {
            spans.push(Span::styled(text[cursor..start].to_string(), base));
        }
        spans.push(Span::styled(text[start..end].to_string(), highlight));
        cursor = end;
    }
    if cursor < text.len() {
        spans.push(Span::styled(text[cursor..].to_string(), base));
    }
    if spans.is_empty() {
        spans.push(Span::styled(text.to_string(), base));
    }
    spans
}

fn popup_rect(area: Rect) -> Rect {
    let width = (area.width * 76 / 100).clamp(56, 96).min(area.width);
    let height = (area.height * 58 / 100).clamp(12, 24).min(area.height);
    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

fn install_panic_hook() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let original = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let _ = disable_raw_mode();
            let _ = execute!(io::stdout(), DisableMouseCapture, LeaveAlternateScreen);
            original(info);
        }));
    });
}

pub fn run(ctx: &Ctx) -> Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        anyhow::bail!("`fwclx tui` needs an interactive terminal");
    }

    install_panic_hook();

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = match Terminal::new(backend) {
        Ok(terminal) => terminal,
        Err(error) => {
            let _ = disable_raw_mode();
            return Err(error.into());
        }
    };

    let mut app = App::new(ctx.clone());
    let result = event_loop(&mut terminal, &mut app);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), DisableMouseCapture, LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    result
}

fn event_loop(terminal: &mut Terminal<CrosstermBackend<io::Stdout>>, app: &mut App) -> Result<()> {
    while !app.quit {
        app.poll_scan();
        terminal.draw(|frame| app.draw(frame))?;

        let follow_output = matches!(app.mode, Mode::Run(_));
        let timeout = if follow_output || app.scanning {
            Duration::from_millis(50)
        } else {
            Duration::from_millis(150)
        };

        if event::poll(timeout)? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => app.on_key(key)?,
                Event::Mouse(mouse) => app.on_mouse(mouse),
                Event::Resize(..) => {}
                _ => {}
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_text_without_losing_words() {
        let lines = wrap_text("one two three four five", 10);
        assert_eq!(
            lines,
            vec!["one two".to_string(), "three four".to_string(), "five".to_string()]
        );
        let lines = wrap_text("abcdefghij", 4);
        assert_eq!(lines, vec!["abcd".to_string(), "efgh".to_string(), "ij".to_string()]);
        assert_eq!(wrap_text("", 10), vec![String::new()]);
    }
}
