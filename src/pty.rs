use std::io::{Read, Write};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread::JoinHandle;

use anyhow::Result;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use portable_pty::{
    ChildKiller, CommandBuilder, ExitStatus, MasterPty, NativePtySystem, PtySize, PtySystem,
};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Clear, Widget};
use tui_term::widget::PseudoTerminal;
use vt100_ctt::Parser;

use crate::scroll;
use crate::theme::Theme;

const SCROLLBACK_LEN: usize = 2000;
const PAGE_STEP: usize = 12;

type KillerSender = mpsc::Sender<Option<Box<dyn ChildKiller + Send + Sync>>>;
type KillerReceiver = mpsc::Receiver<Option<Box<dyn ChildKiller + Send + Sync>>>;

pub enum PopupEvent {
    Close,
    None,
}

pub struct PtyPopup {
    buffer:         Arc<Mutex<Vec<u8>>>,
    command_thread: Option<JoinHandle<ExitStatus>>,
    killer_rx:      Option<KillerReceiver>,
    pty_master:     Box<dyn MasterPty + Send>,
    writer:         Box<dyn Write + Send>,
    status:         Option<ExitStatus>,
    parser:         Option<Parser>,
    parser_size:    (u16, u16),
    pty_size:       (u16, u16),
    processed_len:  usize,
    last_max_check: usize,
    scroll_offset:  usize,
    actual_max:     usize,
    auto_scroll:    bool,
    title:          String,
    theme:          Theme,
    ascii:          bool,
}

impl PtyPopup {
    pub fn new(
        program: &str,
        args: &[String],
        title: impl Into<String>,
        theme: Theme,
        ascii: bool,
    ) -> Result<Self> {
        let pty_system = NativePtySystem::default();

        let mut cmd = CommandBuilder::new(program);
        cmd.args(args);
        cmd.env("TERM", "xterm-256color");

        let pair = pty_system.openpty(PtySize {
            rows:         24,
            cols:         80,
            pixel_width:  0,
            pixel_height: 0,
        })?;

        let (tx, rx): (KillerSender, KillerReceiver) = mpsc::channel();
        let pair_slave = pair.slave;
        let command_thread = std::thread::spawn(move || -> ExitStatus {
            match pair_slave.spawn_command(cmd) {
                Ok(mut child) => {
                    let killer = child.clone_killer();
                    let _ = tx.send(Some(killer));
                    child.wait().unwrap_or_else(|_| ExitStatus::with_exit_code(1))
                }
                Err(_) => {
                    let _ = tx.send(None);
                    ExitStatus::with_exit_code(1)
                }
            }
        });

        let mut reader = pair.master.try_clone_reader()?;
        let buffer: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
        {
            let buffer = buffer.clone();
            std::thread::spawn(move || {
                let mut chunk = [0u8; 16384];
                while let Ok(size) = reader.read(&mut chunk) {
                    if size == 0 {
                        break;
                    }
                    let mut guard = buffer.lock().unwrap_or_else(PoisonError::into_inner);
                    guard.extend_from_slice(&chunk[..size]);
                }
            });
        }

        let writer = pair.master.take_writer()?;

        Ok(Self {
            buffer,
            command_thread: Some(command_thread),
            killer_rx: Some(rx),
            pty_master: pair.master,
            writer,
            status: None,
            parser: None,
            parser_size: (0, 0),
            pty_size: (0, 0),
            processed_len: 0,
            last_max_check: 0,
            scroll_offset: 0,
            actual_max: 0,
            auto_scroll: true,
            title: title.into(),
            theme,
            ascii,
        })
    }

    pub fn is_finished(&self) -> bool {
        self.command_thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> PopupEvent {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('c') if ctrl => {
                let _ = self.writer.write_all(&[3]);
                PopupEvent::None
            }
            KeyCode::Char('q') | KeyCode::Enter | KeyCode::Esc if self.is_finished() => {
                PopupEvent::Close
            }
            KeyCode::PageUp => {
                self.scroll_up(PAGE_STEP);
                PopupEvent::None
            }
            KeyCode::PageDown => {
                self.scroll_down(PAGE_STEP);
                PopupEvent::None
            }
            KeyCode::Home => {
                self.scroll_offset = self.actual_max;
                self.auto_scroll = false;
                PopupEvent::None
            }
            KeyCode::End => {
                self.scroll_offset = 0;
                self.auto_scroll = true;
                PopupEvent::None
            }
            _ => {
                self.passthrough(key);
                PopupEvent::None
            }
        }
    }

    pub fn scroll_up(&mut self, n: usize) {
        let next = self.scroll_offset.saturating_add(n).min(self.actual_max);
        self.scroll_offset = next;
        self.auto_scroll = next == 0;
    }

    pub fn scroll_down(&mut self, n: usize) {
        self.scroll_offset = self.scroll_offset.saturating_sub(n);
        self.auto_scroll = self.scroll_offset == 0;
    }

    fn passthrough(&mut self, key: KeyEvent) {
        let bytes: Vec<u8> = match key.code {
            KeyCode::Char(ch) => ch.to_string().into_bytes(),
            KeyCode::Enter => vec![b'\r'],
            KeyCode::Backspace => vec![0x7f],
            KeyCode::Left => vec![27, 91, 68],
            KeyCode::Right => vec![27, 91, 67],
            KeyCode::Up => vec![27, 91, 65],
            KeyCode::Down => vec![27, 91, 66],
            KeyCode::Tab => vec![9],
            KeyCode::BackTab => vec![27, 91, 90],
            KeyCode::Delete => vec![27, 91, 51, 126],
            KeyCode::Insert => vec![27, 91, 50, 126],
            KeyCode::Esc => vec![27],
            _ => return,
        };
        let _ = self.writer.write_all(&bytes);
    }

    pub fn kill_child(&mut self) {
        if !self.is_finished()
            && let Some(rx) = self.killer_rx.take()
            && let Ok(Some(mut killer)) = rx.recv()
        {
            let _ = killer.kill();
        }
    }

    fn sync_parser(&mut self, width: u16, height: u16) {
        let (cols, rows) = (width.max(1), height.max(1));

        if self.pty_size != (cols, rows) {
            let _ = self.pty_master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
            self.pty_size = (cols, rows);
        }

        let parser = self.parser.get_or_insert_with(|| Parser::new(rows, cols, SCROLLBACK_LEN));

        if self.parser_size != (cols, rows) {
            parser.screen_mut().set_size(rows, cols);
            self.parser_size = (cols, rows);
        }

        let new_bytes: Vec<u8> = {
            let buffer = self.buffer.lock().unwrap_or_else(PoisonError::into_inner);
            if self.processed_len <= buffer.len() {
                buffer[self.processed_len..].to_vec()
            } else {
                self.processed_len = 0;
                buffer[..].to_vec()
            }
        };

        let got_new = !new_bytes.is_empty();
        if got_new {
            parser.process(&new_bytes);
            self.processed_len += new_bytes.len();
        }

        if got_new || self.last_max_check == 0 {
            parser.screen_mut().set_scrollback(usize::MAX);
            self.actual_max = parser.screen().scrollback();
            self.last_max_check = self.processed_len;
        }

        if self.scroll_offset > self.actual_max {
            self.scroll_offset = self.actual_max;
            self.auto_scroll = self.actual_max == 0;
        }

        parser.screen_mut().set_scrollback(self.scroll_offset);
    }

    fn exit_status(&mut self) -> ExitStatus {
        if let Some(handle) = self.command_thread.take() {
            let status = handle.join().unwrap_or_else(|_| ExitStatus::with_exit_code(1));
            self.status = Some(status.clone());
            status
        } else {
            self.status.clone().unwrap_or_else(|| ExitStatus::with_exit_code(1))
        }
    }

    pub fn render(&mut self, area: Rect, buf: &mut ratatui::buffer::Buffer) {
        let theme = self.theme;
        let running = !self.is_finished();

        let border = if self.ascii {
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
            ratatui::symbols::border::ROUNDED
        };
        let sep = if self.ascii { " | " } else { " · " };
        let scroll_hint = if self.ascii {
            " PgUp/PgDn scroll | Ctrl+C interrupt "
        } else {
            " PgUp/PgDn scroll · Ctrl+C interrupt "
        };
        let close_hint = if self.ascii {
            " PgUp/PgDn scroll | Enter close "
        } else {
            " PgUp/PgDn scroll · Enter close "
        };
        let block = if running {
            Block::bordered()
                .border_set(border)
                .border_style(Style::default().fg(theme.primary))
                .title(Line::styled(
                    format!(" {}{sep}running ", self.title),
                    Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
                ))
                .title_bottom(
                    Line::styled(scroll_hint, Style::default().fg(theme.secondary)).right_aligned(),
                )
        } else {
            let success = self.exit_status().success();
            let (label, color) = if success {
                ("Press Enter to close", theme.success)
            } else {
                ("Failed: press Enter to close", theme.error)
            };
            Block::bordered()
                .border_set(border)
                .border_style(Style::default().fg(color))
                .title(Line::styled(
                    format!(" {}{sep}{label} ", self.title),
                    Style::default().fg(color).reversed(),
                ))
                .title_bottom(
                    Line::styled(close_hint, Style::default().fg(theme.secondary)).right_aligned(),
                )
        };

        let inner = block.inner(area);
        let gutter = inner.width > 1;
        let terminal = Rect {
            width: inner.width.saturating_sub(u16::from(gutter)),
            height: inner.height,
            ..inner
        };
        self.sync_parser(terminal.width.max(1), terminal.height);

        Clear.render(area, buf);
        block.render(area, buf);

        if let Some(parser) = self.parser.as_ref() {
            PseudoTerminal::new(parser.screen()).render(terminal, buf);
        }

        if self.actual_max > 0 && gutter && inner.height > 0 {
            let scroll_area = Rect {
                x:      inner.x + inner.width - 1,
                y:      inner.y,
                width:  1,
                height: inner.height,
            };
            let style = scroll::ScrollbarStyle {
                ascii: self.ascii,
                track: Style::default().fg(theme.secondary),
                thumb: Style::default().fg(theme.accent).add_modifier(Modifier::BOLD),
                arrow: Style::default().fg(theme.secondary).add_modifier(Modifier::BOLD),
            };
            let position = self.actual_max.saturating_sub(self.scroll_offset);
            scroll::render_vertical(
                buf,
                scroll_area,
                inner.height as usize + self.actual_max,
                inner.height as usize,
                position,
                style,
            );
        }
    }
}

impl Drop for PtyPopup {
    fn drop(&mut self) {
        self.kill_child();
    }
}
