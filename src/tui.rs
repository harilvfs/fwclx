use std::collections::BTreeSet;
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
use crate::target::{Category, Ctx};
use crate::theme::{self, Theme};
use crate::{scroll, targets};

pub struct Options {
    pub no_mouse: bool,
    pub ascii:    bool,
    pub category: Option<Category>,
}

#[derive(Clone)]
struct Row {
    id:           String,
    name:         String,
    description:  String,
    bytes:        u64,
    privileged:   bool,
    safe_default: bool,
    warning:      Option<String>,
    category:     Category,
    tags:         &'static [&'static str],
}

enum Msg {
    Row(Row),
    Done,
}

#[derive(Clone)]
struct Preview {
    total: u64,
    lines: Vec<String>,
}

#[derive(Clone)]
enum PreviewState {
    Loading,
    Ready(Preview),
    Failed(String),
}

#[derive(Clone)]
struct ConfirmState {
    ids:     Vec<String>,
    preview: PreviewState,
}

#[derive(Clone, Copy)]
enum SortMode {
    Size,
    Name,
    Id,
    Category,
}

impl SortMode {
    fn next(self) -> Self {
        match self {
            SortMode::Size => SortMode::Name,
            SortMode::Name => SortMode::Id,
            SortMode::Id => SortMode::Category,
            SortMode::Category => SortMode::Size,
        }
    }

    fn label(self) -> &'static str {
        match self {
            SortMode::Size => "size",
            SortMode::Name => "name",
            SortMode::Id => "id",
            SortMode::Category => "category",
        }
    }
}

enum Mode {
    List,
    Filter(String),
    Confirm(ConfirmState),
    Run(Box<PtyPopup>),
    Theme(usize),
    Help,
}

#[derive(Clone, Copy)]
enum HelpKind {
    Header,
    Key,
    NavKey,
    Body,
    Blank,
}

struct App {
    ctx:                Ctx,
    rows:               Vec<Row>,
    visible:            Vec<usize>,
    selected:           usize,
    offset:             usize,
    filter:             String,
    mode:               Mode,
    theme:              Theme,
    rx:                 Option<mpsc::Receiver<Msg>>,
    preview_rx:         Option<mpsc::Receiver<Result<Preview, String>>>,
    total_targets:      usize,
    scanning:           bool,
    list_area:          Rect,
    last_click:         Option<(Instant, usize)>,
    quit:               bool,
    selected_ids:       BTreeSet<String>,
    multi_select:       bool,
    sort:               SortMode,
    show_opt_in:        bool,
    show_root:          bool,
    category:           Option<Category>,
    ascii:              bool,
    help_scroll:        u16,
    help_max_scroll:    u16,
    confirm_scroll:     u16,
    confirm_max_scroll: u16,
}

impl App {
    fn new(ctx: Ctx, options: Options) -> Self {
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
            preview_rx: None,
            total_targets: 0,
            scanning: false,
            list_area: Rect::default(),
            last_click: None,
            quit: false,
            selected_ids: BTreeSet::new(),
            multi_select: false,
            sort: SortMode::Size,
            show_opt_in: true,
            show_root: true,
            category: options.category,
            ascii: options.ascii,
            help_scroll: 0,
            help_max_scroll: 0,
            confirm_scroll: 0,
            confirm_max_scroll: 0,
        };
        app.rescan();
        app
    }

    fn sep(&self) -> &'static str {
        if self.ascii { " | " } else { " · " }
    }

    fn dot(&self) -> &'static str {
        if self.ascii { " | " } else { " · " }
    }

    fn scrollbar_style(&self, thumb: Color) -> scroll::ScrollbarStyle {
        scroll::ScrollbarStyle {
            ascii: self.ascii,
            track: Style::default().fg(self.theme.secondary),
            thumb: Style::default().fg(thumb).add_modifier(Modifier::BOLD),
            arrow: Style::default().fg(self.theme.secondary).add_modifier(Modifier::BOLD),
        }
    }

    fn border_set(&self) -> ratatui::symbols::border::Set<'_> {
        if self.ascii {
            ratatui::symbols::border::Set {
                top_left:          "+",
                top_right:         "+",
                bottom_left:       "+",
                bottom_right:      "+",
                vertical_left:     "|",
                vertical_right:    "|",
                horizontal_top:    "-",
                horizontal_bottom: "-",
            }
        } else {
            ratatui::symbols::border::PLAIN
        }
    }

    fn rescan(&mut self) {
        self.rows.clear();
        self.visible.clear();
        self.selected = 0;
        self.offset = 0;
        self.selected_ids.clear();
        self.multi_select = false;
        self.scanning = true;

        let ctx = self.ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);

        let all: Vec<_> = targets::all()
            .into_iter()
            .filter(|target| !ctx.disabled_targets.contains(&target.id().to_string()))
            .collect();
        self.total_targets = all.len();

        thread::spawn(move || {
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
                            category:     target.category(),
                            tags:         target.tags(),
                        },
                        Err(error) => Row {
                            id:           target.id().to_string(),
                            name:         target.name().to_string(),
                            description:  format!("scan failed: {error}"),
                            bytes:        0,
                            privileged:   target.privileged(&ctx),
                            safe_default: target.safe_default(),
                            warning:      target.warning().map(str::to_string),
                            category:     target.category(),
                            tags:         target.tags(),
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
        self.poll_preview();
    }

    fn poll_preview(&mut self) {
        let Some(rx) = &self.preview_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(result) => {
                self.preview_rx = None;
                if let Mode::Confirm(state) = &mut self.mode {
                    state.preview = match result {
                        Ok(preview) => PreviewState::Ready(preview),
                        Err(error) => PreviewState::Failed(error),
                    };
                }
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.preview_rx = None;
                if let Mode::Confirm(state) = &mut self.mode
                    && matches!(state.preview, PreviewState::Loading)
                {
                    state.preview = PreviewState::Failed("preview unavailable".into());
                }
            }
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
        let show_opt_in = self.show_opt_in;
        let show_root = self.show_root;
        let category = self.category;

        let mut visible: Vec<usize> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                (show_opt_in || row.safe_default)
                    && (show_root || !row.privileged)
                    && category.is_none_or(|category| row.category == category)
                    && (query.is_empty()
                        || row.id.to_ascii_lowercase().contains(&query)
                        || row.name.to_ascii_lowercase().contains(&query)
                        || row.description.to_ascii_lowercase().contains(&query)
                        || row.category.as_str().contains(&query)
                        || row.tags.iter().any(|tag| tag.to_ascii_lowercase().contains(&query)))
            })
            .map(|(index, _)| index)
            .collect();

        let rows = &self.rows;
        match self.sort {
            SortMode::Size => visible.sort_by(|&left, &right| {
                rows[right]
                    .bytes
                    .cmp(&rows[left].bytes)
                    .then_with(|| rows[left].id.cmp(&rows[right].id))
            }),
            SortMode::Name => visible.sort_by(|&left, &right| {
                rows[left].name.to_ascii_lowercase().cmp(&rows[right].name.to_ascii_lowercase())
            }),
            SortMode::Id => visible.sort_by(|&left, &right| rows[left].id.cmp(&rows[right].id)),
            SortMode::Category => visible.sort_by(|&left, &right| {
                rows[left]
                    .category
                    .cmp(&rows[right].category)
                    .then_with(|| rows[right].bytes.cmp(&rows[left].bytes))
                    .then_with(|| rows[left].id.cmp(&rows[right].id))
            }),
        }
        self.visible = visible;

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

    fn selected_total(&self) -> u64 {
        self.rows
            .iter()
            .filter(|row| self.selected_ids.contains(&row.id))
            .map(|row| row.bytes)
            .sum()
    }

    fn move_selection(&mut self, delta: isize) {
        if self.visible.is_empty() {
            return;
        }
        let len = self.visible.len() as isize;
        self.selected = (self.selected as isize + delta).rem_euclid(len) as usize;
    }

    fn toggle_multi_select(&mut self) {
        self.multi_select = !self.multi_select;
        if !self.multi_select {
            self.selected_ids.clear();
        }
    }

    fn toggle_selection(&mut self) {
        if let Some(id) = self.selected_id()
            && !self.selected_ids.remove(&id)
        {
            self.selected_ids.insert(id);
        }
    }

    fn select_all_safe(&mut self) {
        for &index in &self.visible {
            if let Some(row) = self.rows.get(index)
                && row.safe_default
            {
                self.selected_ids.insert(row.id.clone());
            }
        }
    }

    fn cycle_category(&mut self) {
        let order = Category::ALL;
        self.category = match self.category {
            None => Some(order[0]),
            Some(current) => {
                let position = order.iter().position(|category| *category == current).unwrap_or(0);
                if position + 1 >= order.len() { None } else { Some(order[position + 1]) }
            }
        };
        self.recompute_visible();
    }

    fn context_args(ctx: &Ctx) -> Vec<String> {
        let mut args = Vec::new();
        for root in &ctx.roots {
            args.push("--root".to_string());
            args.push(root.display().to_string());
        }
        for exclude in &ctx.excludes {
            args.push("--exclude".to_string());
            args.push(exclude.clone());
        }
        if let Some(older_than) = ctx.older_than {
            args.push("--older-than".to_string());
            args.push(format!("{}s", older_than.as_secs()));
        }
        if let Some(keep) = ctx.keep {
            args.push("--keep".to_string());
            args.push(keep.to_string());
        }
        if ctx.trash {
            args.push("--trash".to_string());
        }
        args
    }

    fn start_confirm(&mut self, ids: Vec<String>) {
        let mut scan_args = vec!["scan".to_string(), "--json".to_string()];
        scan_args.extend(ids.iter().cloned());
        scan_args.extend(Self::context_args(&self.ctx));
        let mut clean_args = vec!["clean".to_string()];
        clean_args.extend(ids.iter().cloned());
        clean_args.push("--json".to_string());
        clean_args.push("--no-history".to_string());
        clean_args.extend(Self::context_args(&self.ctx));

        let (tx, rx) = mpsc::channel();
        self.preview_rx = Some(rx);

        thread::spawn(move || {
            let result = (|| -> Result<Preview, String> {
                let exe = std::env::current_exe().map_err(|error| error.to_string())?;
                let scan_output = std::process::Command::new(&exe)
                    .args(&scan_args)
                    .output()
                    .map_err(|error| error.to_string())?;
                if !scan_output.status.success() {
                    let stderr = String::from_utf8_lossy(&scan_output.stderr).trim().to_string();
                    return Err(if stderr.is_empty() {
                        format!("scan preview failed ({})", scan_output.status)
                    } else {
                        stderr
                    });
                }
                let scan_value: serde_json::Value = serde_json::from_slice(&scan_output.stdout)
                    .map_err(|error| error.to_string())?;
                let clean_output = std::process::Command::new(&exe)
                    .args(&clean_args)
                    .output()
                    .map_err(|error| error.to_string())?;
                if !clean_output.status.success() {
                    let stderr = String::from_utf8_lossy(&clean_output.stderr).trim().to_string();
                    return Err(if stderr.is_empty() {
                        format!("cleanup preview failed ({})", clean_output.status)
                    } else {
                        stderr
                    });
                }
                let clean_value: serde_json::Value = serde_json::from_slice(&clean_output.stdout)
                    .map_err(|error| error.to_string())?;
                let total = clean_value["total_freed"].as_u64().unwrap_or(0);
                let mut lines = Vec::new();
                for target in scan_value.as_array().into_iter().flatten() {
                    let name = target["name"].as_str().unwrap_or("target");
                    let id = target["id"].as_str().unwrap_or("");
                    let bytes = target["bytes"].as_u64().unwrap_or(0);
                    lines.push(format!("{name} ({id}): {} found", human(bytes)));
                    for detail in target["details"].as_array().into_iter().flatten() {
                        if let Some(detail) = detail.as_str() {
                            lines.push(format!("  {detail}"));
                        }
                    }
                }
                lines.push("".to_string());
                lines.push("Planned cleanup actions:".to_string());
                for target in clean_value["targets"].as_array().into_iter().flatten() {
                    let name = target["name"].as_str().unwrap_or("target");
                    let id = target["id"].as_str().unwrap_or("");
                    let freed = target["freed"].as_u64().unwrap_or(0);
                    lines.push(format!("{name} ({id}): {}", human(freed)));
                    for action in target["actions"].as_array().into_iter().flatten() {
                        if let Some(action) = action.as_str() {
                            lines.push(format!("  {action}"));
                        }
                    }
                }
                Ok(Preview { total, lines })
            })();
            let _ = tx.send(result);
        });

        self.confirm_scroll = 0;
        self.confirm_max_scroll = 0;
        self.mode = Mode::Confirm(ConfirmState { ids, preview: PreviewState::Loading });
    }

    fn on_key(&mut self, key: KeyEvent) -> Result<()> {
        let mode = std::mem::replace(&mut self.mode, Mode::List);

        match mode {
            Mode::List => match key.code {
                KeyCode::Char('q') => {
                    if self.multi_select {
                        self.toggle_multi_select();
                    } else {
                        self.quit = true;
                    }
                }
                KeyCode::Esc => {
                    if self.multi_select {
                        self.toggle_multi_select();
                    } else if !self.filter.is_empty() {
                        self.filter.clear();
                        self.recompute_visible();
                    } else {
                        self.quit = true;
                    }
                }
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
                KeyCode::Char('?') => {
                    self.help_scroll = 0;
                    self.mode = Mode::Help;
                }
                KeyCode::Char('m') => self.toggle_multi_select(),
                KeyCode::Char('s') => {
                    self.sort = self.sort.next();
                    self.recompute_visible();
                }
                KeyCode::Char('o') => {
                    self.show_opt_in = !self.show_opt_in;
                    self.recompute_visible();
                }
                KeyCode::Char('R') => {
                    self.show_root = !self.show_root;
                    self.recompute_visible();
                }
                KeyCode::Char('C') => self.cycle_category(),
                KeyCode::Char(' ') if self.multi_select => self.toggle_selection(),
                KeyCode::Char('A') if self.multi_select => self.select_all_safe(),
                KeyCode::Char('x') | KeyCode::Char('X') if self.multi_select => {
                    self.selected_ids.clear();
                }
                KeyCode::Char('/') => {
                    let draft = self.filter.clone();
                    self.mode = Mode::Filter(draft);
                    self.recompute_visible();
                }
                KeyCode::Enter | KeyCode::Char('c') => {
                    let ids: Vec<String> = if self.multi_select {
                        if self.selected_ids.is_empty() {
                            Vec::new()
                        } else {
                            self.selected_ids.iter().cloned().collect()
                        }
                    } else {
                        self.selected_id().into_iter().collect()
                    };
                    if !ids.is_empty() {
                        self.start_confirm(ids);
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
            Mode::Confirm(state) => match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') => match self.popup_for(&state.ids, true) {
                    Ok(popup) => self.mode = Mode::Run(Box::new(popup)),
                    Err(error) => {
                        self.mode = Mode::Confirm(ConfirmState {
                            ids:     state.ids.clone(),
                            preview: PreviewState::Failed(error.to_string()),
                        });
                    }
                },
                KeyCode::Char('p') | KeyCode::Char('P') => {
                    match self.popup_for(&state.ids, false) {
                        Ok(popup) => self.mode = Mode::Run(Box::new(popup)),
                        Err(error) => {
                            self.mode = Mode::Confirm(ConfirmState {
                                ids:     state.ids.clone(),
                                preview: PreviewState::Failed(error.to_string()),
                            });
                        }
                    }
                }
                KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Char('q') => {
                    self.confirm_scroll = 0;
                    self.confirm_max_scroll = 0;
                    self.mode = Mode::List;
                }
                KeyCode::Char('j') | KeyCode::Down => {
                    self.confirm_scroll = (self.confirm_scroll + 1).min(self.confirm_max_scroll);
                    self.mode = Mode::Confirm(state);
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    self.confirm_scroll = self.confirm_scroll.saturating_sub(1);
                    self.mode = Mode::Confirm(state);
                }
                KeyCode::PageDown => {
                    self.confirm_scroll = (self.confirm_scroll + 10).min(self.confirm_max_scroll);
                    self.mode = Mode::Confirm(state);
                }
                KeyCode::PageUp => {
                    self.confirm_scroll = self.confirm_scroll.saturating_sub(10);
                    self.mode = Mode::Confirm(state);
                }
                KeyCode::Home => {
                    self.confirm_scroll = 0;
                    self.mode = Mode::Confirm(state);
                }
                KeyCode::End => {
                    self.confirm_scroll = self.confirm_max_scroll;
                    self.mode = Mode::Confirm(state);
                }
                _ => self.mode = Mode::Confirm(state),
            },
            Mode::Run(mut popup) => {
                if let PopupEvent::Close = popup.handle_key(key) {
                    self.selected_ids.clear();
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
            Mode::Help => match key.code {
                KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('?') => {
                    self.help_scroll = 0;
                    self.help_max_scroll = 0;
                    self.mode = Mode::List;
                }
                KeyCode::Char('j') | KeyCode::Down => {
                    self.help_scroll = (self.help_scroll + 1).min(self.help_max_scroll);
                    self.mode = Mode::Help;
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    self.help_scroll = self.help_scroll.saturating_sub(1);
                    self.mode = Mode::Help;
                }
                KeyCode::PageDown => {
                    self.help_scroll = (self.help_scroll + 10).min(self.help_max_scroll);
                    self.mode = Mode::Help;
                }
                KeyCode::PageUp => {
                    self.help_scroll = self.help_scroll.saturating_sub(10);
                    self.mode = Mode::Help;
                }
                KeyCode::Home => {
                    self.help_scroll = 0;
                    self.mode = Mode::Help;
                }
                KeyCode::End => {
                    self.help_scroll = self.help_max_scroll;
                    self.mode = Mode::Help;
                }
                _ => self.mode = Mode::Help,
            },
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
            Mode::Confirm(_) => match mouse.kind {
                MouseEventKind::ScrollUp => {
                    self.confirm_scroll = self.confirm_scroll.saturating_sub(3);
                }
                MouseEventKind::ScrollDown => {
                    self.confirm_scroll = (self.confirm_scroll + 3).min(self.confirm_max_scroll);
                }
                _ => {}
            },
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

                        if double
                            && !self.multi_select
                            && let Some(id) = self.selected_id()
                        {
                            self.start_confirm(vec![id]);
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

    fn popup_for(&self, ids: &[String], apply: bool) -> Result<PtyPopup> {
        let exe = std::env::current_exe()?;
        let mut args = vec!["clean".to_string()];
        args.extend(ids.iter().cloned());
        if apply {
            args.push("--apply".to_string());
            args.push("--yes".to_string());
        }
        args.extend(Self::context_args(&self.ctx));
        let title = if ids.len() == 1 {
            format!("fwclx clean {}", ids[0])
        } else {
            format!("fwclx clean {} targets{}", ids.len(), if apply { "" } else { " (dry-run)" })
        };
        PtyPopup::new(&exe.to_string_lossy(), &args, title, self.theme, self.ascii)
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
        let overlay_bounds = if list_bounds.height > 0 { list_bounds } else { area };
        let mode = std::mem::replace(&mut self.mode, Mode::List);
        match mode {
            Mode::Confirm(state) => {
                self.draw_confirm(frame, &state);
                self.mode = Mode::Confirm(state);
            }
            Mode::Run(mut popup) => {
                let popup_area = popup_rect(overlay_bounds);
                popup.render(popup_area, frame.buffer_mut());
                self.mode = Mode::Run(popup);
            }
            Mode::Theme(index) => {
                self.draw_theme_selector(frame, index);
                self.mode = Mode::Theme(index);
            }
            Mode::Help => {
                self.draw_help_overlay(frame);
                self.mode = Mode::Help;
            }
            other => self.mode = other,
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
        let brand = if self.ascii { " (*) fwclx " } else { " \u{f31a} fwclx " };
        let mut spans = vec![
            Span::styled(
                brand,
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
        ];
        if self.multi_select {
            spans.push(Span::raw("   "));
            spans.push(Span::styled(
                format!(
                    "multi-select: {} selected (~{})",
                    self.selected_ids.len(),
                    human(self.selected_total())
                ),
                Style::default().fg(theme.accent).add_modifier(Modifier::BOLD),
            ));
        }
        let line = Line::from(spans);
        let block = Block::default()
            .borders(Borders::ALL)
            .border_set(self.border_set())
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
                let marked = self.selected_ids.contains(&row.id);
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
                let mark_color = if selected {
                    theme.background
                } else if marked {
                    theme.success
                } else {
                    theme.secondary
                };

                let mut spans = vec![Span::raw(" ")];
                if self.multi_select {
                    spans.push(Span::styled(
                        if marked { "[x] " } else { "[ ] " },
                        Style::default().fg(mark_color).add_modifier(Modifier::BOLD),
                    ));
                }
                spans.push(Span::styled(format!("{:<11}", row.id), Style::default().fg(id_color)));
                spans.push(Span::raw(" "));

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

        let mut title_bits = vec!["targets".to_string()];
        if self.multi_select {
            title_bits.push(format!("multi-select: {} selected", self.selected_ids.len()));
        }
        if let Some(category) = self.category {
            title_bits.push(format!("category: {}", category.as_str()));
        }
        if !self.show_opt_in {
            title_bits.push("opt-in hidden".into());
        }
        if !self.show_root {
            title_bits.push("root hidden".into());
        }
        title_bits.push(format!("sort: {}", self.sort.label()));
        let sep = self.sep();
        let title = if let Mode::Filter(draft) = &self.mode {
            let cursor = if self.ascii { "_" } else { "▏" };
            format!(" targets{}filter: {draft}{cursor} ", self.sep())
        } else if self.filter.is_empty() {
            format!(" {} ", title_bits.join(sep))
        } else {
            format!(" {}{}filter: {} ", title_bits.join(sep), sep, self.filter)
        };

        let scroll_needed = self.visible.len() > inner_height && inner_height > 0;
        let block = Block::default()
            .borders(Borders::ALL)
            .border_set(self.border_set())
            .border_style(Style::default().fg(theme.primary))
            .title(Line::styled(
                title,
                Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
            ));
        let inner = block.inner(area);
        frame.render_widget(block, area);
        let content_width = inner.width.saturating_sub(u16::from(scroll_needed));
        let content_area = Rect { width: content_width, ..inner };
        frame.render_widget(List::new(items), content_area);
        if scroll_needed && inner.width > 0 {
            let scroll_area = Rect {
                x:      inner.x + inner.width - 1,
                y:      inner.y,
                width:  1,
                height: inner.height,
            };
            scroll::render_vertical(
                frame.buffer_mut(),
                scroll_area,
                self.visible.len(),
                inner_height,
                self.offset,
                self.scrollbar_style(theme.accent),
            );
        }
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

        let scroll_needed = self.visible.len() > inner_height && inner_height > 0;
        let y = area.y + 1 + (self.selected - self.offset) as u16;
        let left = area.x + 1;
        let right = area.x + area.width - if scroll_needed { 3 } else { 2 };
        let style = Style::default().fg(self.theme.accent).bg(self.theme.primary);

        let buf = frame.buffer_mut();
        if let Some(cell) = buf.cell_mut((left, y)) {
            cell.set_symbol(if self.ascii { ">" } else { "▌" }).set_style(style);
        }
        if let Some(cell) = buf.cell_mut((right, y)) {
            cell.set_symbol(if self.ascii { "<" } else { "▐" }).set_style(style);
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
        let mut lines = 1 + wrap_text(&row.description, inner_width).len() + 2;
        if let Some(warning) = &row.warning {
            lines += wrap_text(&format!("warning: {warning}"), inner_width).len();
        }
        (lines as u16).saturating_add(2).max(5)
    }

    fn draw_info(&self, frame: &mut Frame, area: Rect) {
        let theme = &self.theme;
        let block = Block::default()
            .borders(Borders::ALL)
            .border_set(self.border_set())
            .border_style(Style::default().fg(theme.secondary))
            .title(Line::styled(
                " details ",
                Style::default().fg(theme.secondary).add_modifier(Modifier::BOLD),
            ));
        let inner_width = area.width.saturating_sub(2) as usize;

        let lines = if let Some(row) = self.selected_row() {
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
                Span::styled(format!("   {}   ", self.dot()), Style::default().fg(theme.secondary)),
                Span::styled(
                    format!("{access} "),
                    Style::default().fg(access_color).add_modifier(Modifier::BOLD),
                ),
            ];
            if !row.safe_default {
                meta.push(Span::styled(
                    format!("{} opt-in", self.dot()),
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
            lines.extend(
                wrap_text(&row.description, inner_width).into_iter().map(|text| {
                    Line::from(Span::styled(text, Style::default().fg(theme.foreground)))
                }),
            );
            let mut tags_line = vec![
                Span::styled("category: ", Style::default().fg(theme.secondary)),
                Span::styled(
                    row.category.label(),
                    Style::default().fg(theme.accent).add_modifier(Modifier::BOLD),
                ),
            ];
            if !row.tags.is_empty() {
                tags_line.push(Span::styled(
                    format!("   {}   tags: ", self.dot()),
                    Style::default().fg(theme.secondary),
                ));
                tags_line
                    .push(Span::styled(row.tags.join(", "), Style::default().fg(theme.foreground)));
            }
            lines.push(Line::from(tags_line));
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
        let help: String = match self.mode {
            Mode::List if self.multi_select => {
                if self.ascii {
                    "  MULTI | Space select | A all | x clear | Enter run | Esc exit | ? help"
                        .to_string()
                } else {
                    "  MULTI · Space select · A all · x clear · Enter run · Esc exit · ? help"
                        .to_string()
                }
            }
            Mode::List if !self.filter.is_empty() => {
                if self.ascii {
                    "  j/k move | Enter run | Esc clear filter | ? help | q quit".to_string()
                } else {
                    "  j/k move · Enter run · Esc clear filter · ? help · q quit".to_string()
                }
            }
            Mode::List => {
                if self.ascii {
                    "  j/k move | Enter run | m multi-select | / filter | s sort | ? help | q quit"
                        .to_string()
                } else {
                    "  j/k move · Enter run · m multi-select · / filter · s sort · ? help · q quit"
                        .to_string()
                }
            }
            Mode::Filter(_) => {
                if self.ascii {
                    "  type to filter | Enter apply | Esc cancel".to_string()
                } else {
                    "  type to filter · Enter apply · Esc cancel".to_string()
                }
            }
            Mode::Confirm(_) if self.confirm_max_scroll > 0 => {
                if self.ascii {
                    if area.width >= 80 {
                        "  j/k or PgUp/PgDn scroll | y apply | p dry-run popup | n/Esc cancel"
                            .to_string()
                    } else {
                        "  j/k scroll | y apply | p dry-run | n/Esc cancel".to_string()
                    }
                } else if area.width >= 80 {
                    "  j/k or PgUp/PgDn scroll · y apply · p dry-run popup · n/Esc cancel"
                        .to_string()
                } else {
                    "  j/k scroll · y apply · p dry-run · n/Esc cancel".to_string()
                }
            }
            Mode::Confirm(_) => {
                if self.ascii {
                    "  y apply | p dry-run popup | n/Esc cancel".to_string()
                } else {
                    "  y apply · p dry-run popup · n/Esc cancel".to_string()
                }
            }
            Mode::Run(_) => {
                if self.ascii {
                    "  PgUp/PgDn scroll | Ctrl+C interrupt | Enter close when done".to_string()
                } else {
                    "  PgUp/PgDn scroll · Ctrl+C interrupt · Enter close when done".to_string()
                }
            }
            Mode::Theme(_) => {
                if self.ascii {
                    "  j/k choose theme | Enter apply | t/Esc close".to_string()
                } else {
                    "  j/k choose theme · Enter apply · t/Esc close".to_string()
                }
            }
            Mode::Help => {
                if self.ascii {
                    "  j/k scroll | PgUp/PgDn page | q/Esc/? close".to_string()
                } else {
                    "  j/k scroll · PgUp/PgDn page · q/Esc/? close".to_string()
                }
            }
        };
        let paragraph = Paragraph::new(help).style(Style::default().fg(self.theme.secondary));
        frame.render_widget(paragraph, area);
    }

    fn draw_help_overlay(&mut self, frame: &mut Frame) {
        let theme = self.theme;
        let screen = frame.area();
        let width = (screen.width * 62 / 100).clamp(64, 76).min(screen.width);
        let height = (screen.height * 62 / 100).clamp(10, 19).min(screen.height);
        let area = Rect {
            x: screen.x + (screen.width - width) / 2,
            y: screen.y + (screen.height - height) / 2,
            width,
            height,
        };

        use HelpKind::{Blank, Body, Header, Key, NavKey};
        let sort_action = if self.ascii {
            "cycle sort size name id category"
        } else {
            "cycle sort size → name → id → category"
        };
        let entries: Vec<(HelpKind, &str, &str)> = vec![
            (Header, "navigation", ""),
            (NavKey, "j/k or Up/Down", "move selection"),
            (NavKey, "PgUp/PgDn", "jump ten rows"),
            (NavKey, "g/G or Home/End", "jump to top or bottom"),
            (NavKey, "click / wheel", "select, scroll, or double-click run"),
            (Blank, "", ""),
            (Header, "actions", ""),
            (Key, "Enter / c", "run current target or selected targets"),
            (Key, "/", "filter id name description category tag"),
            (Key, "s", sort_action),
            (Key, "C", "cycle category filter"),
            (Key, "o", "show or hide opt-in targets"),
            (Key, "R", "show or hide root targets"),
            (Key, "r", "rescan targets"),
            (Key, "t", "open theme selector"),
            (Key, "?", "open this help"),
            (Key, "q / Esc", "quit fwclx (esc clears filter first)"),
            (Blank, "", ""),
            (Header, "multi-select", ""),
            (Key, "m", "toggle multi-select mode (off by default)"),
            (Key, "Space", "toggle current selection in multi mode"),
            (Key, "A", "select visible safe-default targets"),
            (Key, "x / X", "clear selected targets"),
            (Key, "Enter", "run selected targets (needs one)"),
            (Key, "Esc / q", "exit multi-select and clear selection"),
            (Blank, "", ""),
            (Header, "confirmation and popup", ""),
            (Key, "y", "apply cleanup after confirmation"),
            (Key, "p", "open full dry-run popup in confirm"),
            (Key, "n / Esc", "cancel confirmation"),
            (Key, "j/k / PgUp/PgDn", "scroll confirm details or use wheel"),
            (Key, "PgUp/PgDn", "scroll popup terminal"),
            (Key, "Ctrl+C", "interrupt running cleanup"),
            (Key, "Enter", "close finished popup"),
            (Blank, "", ""),
            (Header, "legend", ""),
            (NavKey, "[x]", "selected target in multi-select mode"),
        ];

        let style_for = |kind: HelpKind| match kind {
            Header => Style::default().fg(theme.warning).add_modifier(Modifier::BOLD),
            Key | NavKey => Style::default().fg(theme.foreground).add_modifier(Modifier::BOLD),
            Body => Style::default().fg(theme.foreground),
            Blank => Style::default(),
        };
        let lines: Vec<Line> = entries
            .into_iter()
            .map(|(kind, key, action)| match kind {
                Header => Line::from(Span::styled(
                    format!(" {key}"),
                    Style::default().fg(theme.warning).add_modifier(Modifier::BOLD),
                )),
                Blank => Line::from(""),
                Body => Line::from(Span::styled(action.to_string(), style_for(kind))),
                Key | NavKey => Line::from(vec![
                    Span::styled(format!(" {key:<16} "), style_for(kind)),
                    Span::styled(format!("  {action}"), style_for(Body)),
                ]),
            })
            .collect();

        Clear.render(area, frame.buffer_mut());
        let block = Block::default()
            .borders(Borders::ALL)
            .border_set(self.border_set())
            .border_style(Style::default().fg(theme.primary))
            .title(Line::styled(
                " keyboard shortcuts ",
                Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
            ));
        let inner = block.inner(area);
        frame.render_widget(block, area);

        let max_scroll = (lines.len() as u16).saturating_sub(inner.height);
        self.help_max_scroll = max_scroll;
        self.help_scroll = self.help_scroll.min(max_scroll);

        let help_len = lines.len();
        let content_area = inner;
        let content_width = content_area.width.saturating_sub(u16::from(max_scroll > 0));
        let text_area = Rect { width: content_width, ..content_area };
        let content = Paragraph::new(lines).scroll((self.help_scroll, 0));
        frame.render_widget(content, text_area);
        if max_scroll > 0 && content_area.width > 0 {
            let scroll_area = Rect {
                x:      content_area.x + content_area.width - 1,
                y:      content_area.y,
                width:  1,
                height: content_area.height,
            };
            scroll::render_vertical(
                frame.buffer_mut(),
                scroll_area,
                help_len,
                content_area.height as usize,
                self.help_scroll as usize,
                self.scrollbar_style(theme.accent),
            );
        }
    }

    fn draw_confirm(&mut self, frame: &mut Frame, state: &ConfirmState) {
        let theme = self.theme;
        let rows: Vec<&Row> =
            state.ids.iter().filter_map(|id| self.rows.iter().find(|row| &row.id == id)).collect();
        if rows.is_empty() && state.ids.is_empty() {
            return;
        }

        let screen = frame.area();
        let bounds = if self.list_area.height > 0 { self.list_area } else { screen };
        let width = (screen.width * 72 / 100).clamp(54, 84).min(screen.width);
        let height = (bounds.height * 74 / 100).clamp(10, 19).min(bounds.height);
        let text_width = width.saturating_sub(3) as usize;
        let estimated: u64 = rows.iter().map(|row| row.bytes).sum();
        let title =
            if rows.len() == 1 { rows[0].name.clone() } else { format!("{} targets", rows.len()) };

        let mut body = vec![
            Line::from(vec![
                Span::styled("Run cleanup for ", Style::default().fg(theme.secondary)),
                Span::styled(
                    title,
                    Style::default().fg(theme.foreground).add_modifier(Modifier::BOLD),
                ),
                Span::styled("?", Style::default().fg(theme.secondary)),
            ]),
            Line::raw(""),
        ];
        for row in rows.iter().take(6) {
            body.push(Line::from(vec![
                Span::styled(
                    if self.ascii { "  - " } else { "  • " },
                    Style::default().fg(theme.secondary),
                ),
                Span::styled(row.name.clone(), Style::default().fg(theme.foreground)),
                Span::styled(
                    format!(" ({})  {}", row.id, human(row.bytes)),
                    Style::default().fg(theme.secondary),
                ),
            ]));
        }
        if rows.len() > 6 {
            body.push(Line::from(Span::styled(
                format!("  {} and {} more", if self.ascii { "..." } else { "…" }, rows.len() - 6),
                Style::default().fg(theme.secondary),
            )));
        }
        body.push(Line::raw(""));
        body.push(Line::from(vec![
            Span::styled("Estimated reclaim: ", Style::default().fg(theme.secondary)),
            Span::styled(
                human(estimated),
                Style::default().fg(theme.warning).add_modifier(Modifier::BOLD),
            ),
        ]));

        body.push(Line::raw(""));
        match &state.preview {
            PreviewState::Loading => {
                body.push(Line::from(Span::styled(
                    if self.ascii {
                        "Loading dry-run preview..."
                    } else {
                        "Loading dry-run preview…"
                    },
                    Style::default().fg(theme.secondary),
                )));
            }
            PreviewState::Failed(error) => {
                body.push(Line::from(Span::styled(
                    format!("Preview unavailable: {error}"),
                    Style::default().fg(theme.warning),
                )));
            }
            PreviewState::Ready(preview) => {
                body.push(Line::from(Span::styled(
                    format!("Planned actions (dry-run planned reclaim: {}):", human(preview.total)),
                    Style::default().fg(theme.secondary).add_modifier(Modifier::BOLD),
                )));
                for line in &preview.lines {
                    for wrapped in wrap_text(line, text_width) {
                        body.push(Line::from(Span::styled(
                            wrapped,
                            Style::default().fg(theme.foreground),
                        )));
                    }
                }
                if preview.lines.is_empty() {
                    body.push(Line::from(Span::styled(
                        "  (no actions planned)",
                        Style::default().fg(theme.secondary),
                    )));
                }
            }
        }

        let warnings: Vec<&str> = rows.iter().filter_map(|row| row.warning.as_deref()).collect();
        if !warnings.is_empty() {
            body.push(Line::raw(""));
            for warning in warnings.into_iter().take(2) {
                for wrapped in wrap_text(&format!("Warning: {warning}"), text_width) {
                    body.push(Line::from(Span::styled(
                        wrapped,
                        Style::default().fg(theme.warning).add_modifier(Modifier::BOLD),
                    )));
                }
            }
        }

        let area = Rect {
            x: screen.x + (screen.width - width) / 2,
            y: bounds.y + (bounds.height - height) / 2,
            width,
            height,
        };
        let block = Block::default()
            .borders(Borders::ALL)
            .border_set(self.border_set())
            .border_style(Style::default().fg(theme.warning))
            .title(Line::styled(
                " confirm ",
                Style::default().fg(theme.warning).add_modifier(Modifier::BOLD),
            ));

        Clear.render(area, frame.buffer_mut());
        let inner = block.inner(area);
        frame.render_widget(block, area);

        let footer_height = if inner.height >= 5 { 4 } else { inner.height.min(3) };
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(1), Constraint::Length(footer_height)])
            .split(inner);
        let body_height = chunks[0].height as usize;
        self.confirm_max_scroll =
            body.len().saturating_sub(body_height).min(u16::MAX as usize) as u16;
        self.confirm_scroll = self.confirm_scroll.min(self.confirm_max_scroll);

        let apply_warning = Line::from(Span::styled(
            "Applying deletes data and cannot be undone.",
            Style::default().fg(theme.error).add_modifier(Modifier::BOLD),
        ));
        let actions = Line::from(vec![
            Span::styled(
                " y ",
                Style::default()
                    .fg(theme.background)
                    .bg(theme.success)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" apply      ", Style::default().fg(theme.foreground)),
            Span::styled(
                " p ",
                Style::default().fg(theme.background).bg(theme.accent).add_modifier(Modifier::BOLD),
            ),
            Span::styled(" dry-run    ", Style::default().fg(theme.foreground)),
            Span::styled(
                " n ",
                Style::default()
                    .fg(theme.background)
                    .bg(theme.secondary)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" cancel", Style::default().fg(theme.foreground)),
        ]);
        let footer_lines = if footer_height >= 4 {
            vec![Line::raw(""), apply_warning, Line::raw(""), actions]
        } else if footer_height >= 3 {
            vec![Line::raw(""), apply_warning, actions]
        } else if footer_height >= 2 {
            vec![apply_warning, actions]
        } else {
            vec![actions]
        };

        let body_area = chunks[0];
        let body_len = body.len();
        let body_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Min(1), Constraint::Length(1)])
            .split(body_area);
        frame.render_widget(Paragraph::new(body).scroll((self.confirm_scroll, 0)), body_chunks[0]);
        if self.confirm_max_scroll > 0 && body_chunks[1].width > 0 && body_chunks[1].height > 0 {
            scroll::render_vertical(
                frame.buffer_mut(),
                body_chunks[1],
                body_len,
                body_height,
                self.confirm_scroll as usize,
                self.scrollbar_style(theme.accent),
            );
        }
        frame.render_widget(Paragraph::new(footer_lines), chunks[1]);
    }

    fn draw_theme_selector(&self, frame: &mut Frame, index: usize) {
        let theme = &self.theme;
        let screen = frame.area();
        let bounds = if self.list_area.height > 0 { self.list_area } else { screen };
        let area = centered_rect(bounds, 56, theme::NAMES.len() as u16 + 5);
        Clear.render(area, frame.buffer_mut());

        let block = Block::default()
            .borders(Borders::ALL)
            .border_set(self.border_set())
            .border_style(Style::default().fg(theme.primary))
            .title(Line::styled(
                " select theme ",
                Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
            ));
        let inner = block.inner(area);
        frame.render_widget(block, area);

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(1), Constraint::Min(1), Constraint::Length(1)])
            .split(inner);
        let (current_area, list_area, help_area) = if inner.height >= 3 {
            (Some(chunks[0]), chunks[1], Some(chunks[2]))
        } else {
            (None, inner, None)
        };

        let current = Paragraph::new(Line::from(vec![
            Span::styled("current  ", Style::default().fg(theme.secondary)),
            Span::styled(
                theme.name,
                Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
            ),
        ]));
        if let Some(area) = current_area {
            frame.render_widget(current, area);
        }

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
                let mark_color = if selected { theme.background } else { theme.secondary };
                ListItem::new(Line::from(vec![
                    Span::styled(
                        if selected { if self.ascii { "> " } else { "▸ " } } else { "  " },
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
                    Span::styled(mark, Style::default().fg(mark_color)),
                ]))
                .style(style)
            })
            .collect();

        let list = List::new(items);
        let mut state = ListState::default();
        state.select(Some(index));
        let list_height = list_area.height as usize;
        let scroll_needed = theme::NAMES.len() > list_height && list_height > 0;
        let content_width = list_area.width.saturating_sub(u16::from(scroll_needed));
        let content_area = Rect { width: content_width, ..list_area };
        frame.render_stateful_widget(list, content_area, &mut state);
        if scroll_needed && list_area.width > 0 {
            let scroll_area = Rect {
                x:      list_area.x + list_area.width - 1,
                y:      list_area.y,
                width:  1,
                height: list_area.height,
            };
            scroll::render_vertical(
                frame.buffer_mut(),
                scroll_area,
                theme::NAMES.len(),
                list_height,
                state.offset(),
                self.scrollbar_style(theme.accent),
            );
        }

        let help = Paragraph::new(Line::from(vec![
            Span::styled(" j/k ", Style::default().fg(theme.secondary)),
            Span::styled("choose", Style::default().fg(theme.foreground)),
            Span::styled("   Enter ", Style::default().fg(theme.success)),
            Span::styled("apply", Style::default().fg(theme.foreground)),
            Span::styled("   Esc ", Style::default().fg(theme.error)),
            Span::styled("cancel", Style::default().fg(theme.foreground)),
        ]));
        if let Some(area) = help_area {
            frame.render_widget(help, area);
        }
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

fn centered_rect(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

fn popup_rect(area: Rect) -> Rect {
    let width = (area.width * 76 / 100).clamp(56, 96);
    let height = (area.height * 58 / 100).clamp(12, 24);
    centered_rect(area, width, height)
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

pub fn run(ctx: &Ctx, options: Options) -> Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        anyhow::bail!(
            "`fwclx tui` needs an interactive terminal; try `fwclx scan` or `fwclx clean` instead"
        );
    }
    if std::env::var("TERM").is_ok_and(|term| term == "dumb") {
        anyhow::bail!(
            "`fwclx tui` needs a capable terminal (TERM=dumb); try `fwclx scan` or `fwclx clean` instead"
        );
    }

    let no_mouse = options.no_mouse;
    install_panic_hook();

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    if !no_mouse {
        execute!(stdout, EnableMouseCapture)?;
    }
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = match Terminal::new(backend) {
        Ok(terminal) => terminal,
        Err(error) => {
            let _ = disable_raw_mode();
            if !no_mouse {
                let _ = execute!(io::stdout(), DisableMouseCapture);
            }
            let _ = execute!(io::stdout(), LeaveAlternateScreen);
            return Err(error.into());
        }
    };

    let mut app = App::new(ctx.clone(), options);
    let result = event_loop(&mut terminal, &mut app);

    disable_raw_mode()?;
    if !no_mouse {
        let _ = execute!(terminal.backend_mut(), DisableMouseCapture);
    }
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    result
}

fn event_loop(terminal: &mut Terminal<CrosstermBackend<io::Stdout>>, app: &mut App) -> Result<()> {
    while !app.quit {
        app.poll_scan();
        terminal.draw(|frame| app.draw(frame))?;

        let follow_output = matches!(app.mode, Mode::Run(_));
        let timeout = if follow_output || app.scanning || app.preview_rx.is_some() {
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
