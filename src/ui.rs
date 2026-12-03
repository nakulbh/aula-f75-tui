//! Minimal screen: no boxes, one accent colour, a dim label above each section.
//!
//! ```text
//!  AULA F75  USB · FW 11.06                              saved  live
//!
//!  EFFECTS            SETTINGS
//!  ● Fixed on         Brightness  ■■■■■■■■■ 9/9
//!  › Respire          Colour      ▇▇ #FF0000 red
//!
//!  KEYBOARD
//!  <keys>
//!
//!  ↑↓ choose · Tab panel · s save · m live · q quit
//!  status
//! ```

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, Widget, Wrap};

use crate::app::{App, FIELDS, Field, Focus, HexTarget, LIVE_FIELDS, LiveField, Mode, key_row};
use crate::layout::*;
use crate::live::LiveEffect;
use crate::protocol::{COLORFUL, PALETTE, Rgb};

const ACCENT: Color = Color::Rgb(10, 147, 255);
const DIM: Color = Color::DarkGray;
const EMPTY: Color = Color::Rgb(60, 60, 60);
/// Left padding for every section.
const PAD: u16 = 1;

pub fn draw(f: &mut Frame, app: &App) {
    // The footer carries save results and errors, so it is never squeezed out: on a short
    // terminal the keyboard drawing goes first.
    let keys_h = if f.area().height >= 26 { 13 } else { 0 };
    let [header, _, main, keys, footer] =
        Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Min(6), Constraint::Length(keys_h), Constraint::Length(2)]).areas(f.area());
    draw_header(f, app, header);
    if app.mode == Mode::Live || app.block.is_some() {
        let [effects, _, settings] = Layout::horizontal([Constraint::Length(26), Constraint::Length(2), Constraint::Min(30)]).areas(main);
        if app.mode == Mode::Live {
            draw_live_effects(f, app, effects);
            draw_live_settings(f, app, settings);
        } else {
            draw_effects(f, app, effects);
            draw_settings(f, app, settings);
        }
    } else {
        draw_disconnected(f, app, main);
    }
    if keys.height > 0 {
        draw_keyboard(f, app, keys);
    }
    draw_footer(f, app, footer);
}

/// Draw a dim (accent when focused) section label and return the area beneath it.
fn section(f: &mut Frame, area: Rect, title: &str, focused: bool) -> Rect {
    let style = if focused { Style::new().fg(ACCENT).bold() } else { Style::new().fg(DIM) };
    f.render_widget(Paragraph::new(Span::styled(title.to_uppercase(), style)), Rect { x: area.x + PAD, width: area.width.saturating_sub(PAD), height: 1, ..area });
    Rect { y: area.y + 1, height: area.height.saturating_sub(1), ..area }
}

fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    let name = app.dev.as_ref().map_or("AULA F75", |d| d.model.as_str());
    let mut left = vec![Span::raw(" "), Span::styled(name, Style::new().bold())];
    match (&app.dev, &app.radio) {
        (Some(d), _) => {
            let fw = format!("FW {:X}.{:02X}", d.info.fw_bcd >> 8, d.info.fw_bcd & 0xFF);
            left.push(Span::styled(format!("  {} · {fw}", d.info.connection()), Style::new().fg(DIM)));
        }
        (None, Some((_, info))) => left.push(Span::styled(format!("  {} · live only", info.connection()), Style::new().fg(DIM))),
        (None, None) => left.push(Span::styled("  not connected", Style::new().fg(Color::Red))),
    }
    if app.demo {
        left.push(Span::styled("  demo", Style::new().fg(Color::Yellow)));
    }
    if app.dirty() {
        left.push(Span::styled("  ● unsaved", Style::new().fg(Color::Yellow)));
    }
    let tab = |label: &'static str, on: bool| if on { Span::styled(label, Style::new().fg(ACCENT).bold()) } else { Span::styled(label, Style::new().fg(DIM)) };
    let right = Line::from(vec![tab("saved", app.mode == Mode::Saved), Span::raw("  "), tab("live", app.mode == Mode::Live), Span::raw(" ")]);
    f.render_widget(Paragraph::new(Line::from(left)), area);
    f.render_widget(Paragraph::new(right).alignment(Alignment::Right), area);
}

#[cfg(target_os = "macos")]
const PERMISSION_HINT: &str = "macOS: allow your terminal under Privacy & Security › Input Monitoring.";
#[cfg(not(target_os = "macos"))]
const PERMISSION_HINT: &str = "Linux: install contrib/71-aula-f75.rules (udev) so you can open /dev/hidraw, then replug.";

fn draw_disconnected(f: &mut Frame, app: &App, area: Rect) {
    let dim = |t: &'static str| Line::from(Span::styled(t, Style::new().fg(DIM)));
    let text = vec![
        Line::from(Span::styled("Keyboard not available", Style::new().bold())),
        Line::from(""),
        Line::from(app.status.clone()),
        Line::from(""),
        dim("Connect the F75 by USB cable or its 2.4 GHz dongle."),
        dim("Press FN+W on the keyboard to switch to Windows mode."),
        dim(PERMISSION_HINT),
    ];
    f.render_widget(Paragraph::new(text).alignment(Alignment::Center).wrap(Wrap { trim: true }), area);
}

/// A selectable list with a `›` cursor and a `●` before the active entry.
fn choice_list(f: &mut Frame, area: Rect, names: Vec<(String, bool, bool)>, cursor: usize, focused: bool) {
    let items: Vec<ListItem> = names
        .into_iter()
        .map(|(name, active, muted)| {
            let dot = if active { Span::styled("● ", Style::new().fg(ACCENT)) } else { Span::raw("  ") };
            let mut label = Span::raw(name);
            if active {
                label = label.bold();
            }
            if muted {
                label = label.fg(DIM).italic();
            }
            ListItem::new(Line::from(vec![dot, label]))
        })
        .collect();
    let list = List::new(items).highlight_symbol(if focused { "› " } else { "  " }).highlight_style(if focused { Style::new().fg(ACCENT).bold() } else { Style::new() });
    f.render_stateful_widget(list, Rect { x: area.x + PAD, width: area.width.saturating_sub(PAD), ..area }, &mut ListState::default().with_selected(Some(cursor)));
}

fn draw_effects(f: &mut Frame, app: &App, area: Rect) {
    let focused = app.focus == Focus::Effects;
    let inner = section(f, area, if app.show_hidden { "Effects (all)" } else { "Effects" }, focused);
    let active = app.active_effect().map(|e| e.slot);
    let names = app.visible_effects().iter().map(|e| (e.name.to_string(), Some(e.slot) == active, e.hidden)).collect();
    choice_list(f, inner, names, app.effect_cursor, focused);
}

fn draw_live_effects(f: &mut Frame, app: &App, area: Rect) {
    let focused = app.focus == Focus::Effects;
    let inner = section(f, area, "Live effects", focused);
    let names = LiveEffect::ALL.iter().map(|e| (e.name().to_string(), *e == app.live_effect(), false)).collect();
    choice_list(f, inner, names, app.live.cursor, focused);
}

fn bar(level: usize, max: usize) -> Vec<Span<'static>> {
    vec![
        Span::styled("■".repeat(level), Style::new().fg(ACCENT)),
        Span::styled("■".repeat(max - level), Style::new().fg(EMPTY)),
        Span::styled(format!("  {level}/{max}"), Style::new().fg(DIM)),
    ]
}

fn percent_bar(v: u8) -> Vec<Span<'static>> {
    let filled = (v as usize * 20).div_ceil(100);
    vec![
        Span::styled("■".repeat(filled), Style::new().fg(ACCENT)),
        Span::styled("■".repeat(20 - filled), Style::new().fg(EMPTY)),
        Span::styled(format!("  {v}%"), Style::new().fg(DIM)),
    ]
}

fn swatch(c: Rgb) -> Span<'static> {
    Span::styled("  ", Style::new().bg(Color::Rgb(c.0, c.1, c.2)))
}

fn colour_value(c: Rgb) -> Vec<Span<'static>> {
    let preset = PALETTE.iter().find(|(_, p)| *p == c).map_or("custom", |(n, _)| n);
    vec![swatch(c), Span::raw(format!(" #{}  ", c.hex())), Span::styled(preset, Style::new().fg(DIM))]
}

/// One `› label   value` row. Disabled rows are dim with a dash.
fn setting_row(name: &str, selected: bool, enabled: bool, value: Vec<Span<'static>>) -> Line<'static> {
    let (cursor, label) = if selected {
        ("› ", Style::new().fg(ACCENT).bold())
    } else if enabled {
        ("  ", Style::new())
    } else {
        ("  ", Style::new().fg(DIM))
    };
    let mut spans = vec![Span::raw(" "), Span::styled(cursor, label), Span::styled(format!("{name:<12}"), label)];
    spans.extend(if enabled { value } else { vec![Span::styled("—", Style::new().fg(DIM))] });
    Line::from(spans)
}

fn draw_settings(f: &mut Frame, app: &App, area: Rect) {
    let focused = app.focus == Focus::Settings;
    let inner = section(f, area, "Settings", focused);
    let colorful = app.slot_settings().is_some_and(|s| s.color == COLORFUL);
    let mut lines = vec![setting_row_plain("Effect", app.active_effect().map_or("unknown effect", |e| e.name)), Line::from("")];
    for (i, field) in FIELDS.iter().enumerate() {
        let enabled = app.field_enabled(*field);
        let (name, value) = match field {
            Field::Brightness => ("Brightness", app.brightness_level().map(|(l, m)| bar(l, m))),
            Field::Speed => ("Speed", app.speed_level().map(|(l, m)| bar(l, m))),
            Field::Color => ("Colour", app.effect_color().map(colour_value)),
            Field::Colorful => ("Colourful", Some(vec![Span::raw(if colorful { "on" } else { "off" })])),
            Field::Sleep => (
                "Sleep",
                Some(vec![Span::raw(match app.sleep_secs() {
                    None => "never".to_string(),
                    Some(s) if s % 60 == 0 => format!("{} min", s / 60),
                    Some(s) => format!("{s} s"),
                })]),
            ),
            Field::Debounce => ("Debounce", Some(bar(app.block.as_ref().map_or(0, |b| b.debounce()).min(DEBOUNCE_MAX) as usize, DEBOUNCE_MAX as usize))),
        };
        lines.push(setting_row(name, focused && app.field == i, enabled, value.unwrap_or_default()));
    }
    if app.is_custom() {
        lines.push(Line::from(""));
        lines.push(hint("Tab to the keyboard below to paint keys."));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

fn draw_live_settings(f: &mut Frame, app: &App, area: Rect) {
    let focused = app.focus == Focus::Settings;
    let inner = section(f, area, "Settings", focused);
    let st = &app.live.state;
    let mut lines = vec![setting_row_plain("Effect", st.effect.name()), Line::from("")];
    for (i, field) in LIVE_FIELDS.iter().enumerate() {
        let (name, value) = match field {
            LiveField::Brightness => ("Brightness", percent_bar(st.brightness)),
            LiveField::Speed => ("Speed", percent_bar(st.speed)),
            LiveField::Color => ("Colour", colour_value(st.color)),
        };
        lines.push(setting_row(name, focused && app.live.field == i, app.live_field_enabled(*field), value));
    }
    lines.push(Line::from(""));
    lines.push(hint(match st.effect {
        LiveEffect::Custom => "Tab to the keyboard below to paint keys.",
        _ => "Live lighting is not saved. Press m for the keyboard's own effects.",
    }));
    if let Some(led) = app.live.identify {
        lines.push(Line::from(Span::styled(format!(" LED {led} is lit white. ←→ step, Esc to finish."), Style::new().fg(Color::Yellow))));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

fn setting_row_plain(name: &str, value: &str) -> Line<'static> {
    Line::from(vec![Span::raw("   "), Span::styled(format!("{name:<12}"), Style::new().fg(DIM)), Span::styled(value.to_string(), Style::new().bold())])
}

fn hint(text: &'static str) -> Line<'static> {
    Line::from(Span::styled(format!("   {text}"), Style::new().fg(DIM)))
}

fn hsv(h: f32) -> Rgb {
    let x = 1.0 - ((h / 60.0) % 2.0 - 1.0).abs();
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (1.0, x, 0.0),
        1 => (x, 1.0, 0.0),
        2 => (0.0, 1.0, x),
        3 => (0.0, x, 1.0),
        4 => (x, 0.0, 1.0),
        _ => (1.0, 0.0, x),
    };
    Rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}

struct KeyboardView<'a>(&'a App);

impl KeyboardView<'_> {
    fn key_color(&self, k: &KeyDef) -> Rgb {
        let app = self.0;
        if app.mode == Mode::Live {
            return app.live.frame[(k.led as usize).min(app.live.frame.len() - 1)];
        }
        let Some(e) = app.active_effect() else { return Rgb(40, 40, 40) };
        if app.is_custom() {
            return app.editing_colors()[k.led as usize];
        }
        let colorful = app.slot_settings().is_some_and(|s| s.color == COLORFUL);
        let base = if e.has_color && !colorful { app.effect_color().unwrap_or(Rgb::WHITE) } else { hsv((k.x1 as f32 - 30.0) / 605.0 * 330.0) };
        let scale = match app.brightness_level() {
            Some((l, m)) if e.has_brightness && m > 0 => 0.2 + 0.8 * l as f32 / m as f32,
            _ => 1.0,
        };
        Rgb((base.0 as f32 * scale) as u8, (base.1 as f32 * scale) as u8, (base.2 as f32 * scale) as u8)
    }
}

fn short_label(label: &str) -> &str {
    match label {
        "Left" => "←",
        "Right" => "→",
        "Up" => "↑",
        "Down" => "↓",
        "Backspace" => "Bksp",
        "Delete" => "Del",
        "CapsLock" => "Caps",
        "LShift" | "RShift" => "Shift",
        "LCtrl" | "RCtrl" => "Ctrl",
        "LWin" => "Win",
        "LAlt" => "Alt",
        other => other,
    }
}

impl Widget for KeyboardView<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.width < 20 || area.height < 12 {
            return;
        }
        let (x0, x_span) = (28.0f32, 606.0f32);
        let col = |x: u16| area.x + ((x as f32 - x0).max(0.0) / x_span * area.width as f32) as u16;
        let editing = self.0.focus == Focus::Keys;
        for (i, k) in KEYS.iter().enumerate() {
            let (cx1, cx2) = (col(k.x1), col(k.x2).max(col(k.x1) + 1));
            let y = area.y + key_row(k) as u16 * 2;
            let w = (cx2 - cx1).min(area.right() - cx1);
            let c = self.key_color(k);
            let lum = 0.299 * c.0 as f32 + 0.587 * c.1 as f32 + 0.114 * c.2 as f32;
            let mut style = Style::new().bg(Color::Rgb(c.0, c.1, c.2)).fg(if lum > 140.0 { Color::Black } else { Color::White });
            if editing && i == self.0.key_cursor {
                style = style.add_modifier(Modifier::REVERSED | Modifier::BOLD);
            }
            buf.set_style(Rect::new(cx1, y, w, 1), style);
            let label: String = short_label(k.label).chars().take(w.saturating_sub(1) as usize).collect();
            buf.set_stringn(cx1, y, label, w as usize, style);
        }
    }
}

fn draw_keyboard(f: &mut Frame, app: &App, area: Rect) {
    let painting = if app.mode == Mode::Live { app.live_effect() == LiveEffect::Custom } else { app.is_custom() };
    let inner = section(f, area, "Keyboard", app.focus == Focus::Keys);
    let note = if painting {
        Some(format!("brush #{}", app.brush.hex()))
    } else if app.mode == Mode::Live {
        Some("live preview".to_string())
    } else {
        Some("preview".to_string())
    };
    if let Some(note) = note {
        let x = area.x + PAD + "KEYBOARD".len() as u16 + 2;
        let mut spans = vec![Span::styled(note, Style::new().fg(DIM))];
        if painting {
            spans.insert(0, swatch(app.brush));
            spans.insert(1, Span::raw(" "));
        }
        f.render_widget(Paragraph::new(Line::from(spans)), Rect::new(x, area.y, area.width.saturating_sub(x - area.x), 1));
    }
    f.render_widget(KeyboardView(app), Rect { x: inner.x + PAD, width: inner.width.saturating_sub(PAD), ..inner });
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let help = if let Some((target, buf)) = &app.hex_input {
        let what = match target {
            HexTarget::EffectColor => "colour",
            HexTarget::Brush => "brush",
        };
        Line::from(vec![Span::styled(format!(" hex {what}: #{buf}_"), Style::new().fg(Color::Yellow)), Span::styled("   Enter apply · Esc cancel", Style::new().fg(DIM))])
    } else {
        let ctx = match app.focus {
            Focus::Effects => "↑↓ choose",
            Focus::Settings => "↑↓ field · ←→ adjust · e hex",
            Focus::Keys => "←↑↓→ move · Space paint · f fill · x clear · c pick · p palette · e hex",
        };
        let tail = if app.mode == Mode::Live { "Tab panel · m saved mode · i identify · q quit" } else { "Tab panel · s save · r reload · h hidden · m live · q quit" };
        Line::from(Span::styled(format!(" {ctx} · {tail}"), Style::new().fg(DIM)))
    };
    f.render_widget(Paragraph::new(vec![help, Line::from(format!(" {}", app.status))]), area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    fn render(app: &App) -> String {
        let mut t = Terminal::new(TestBackend::new(110, 34)).unwrap();
        t.draw(|f| draw(f, app)).unwrap();
        let buf = t.backend().buffer().clone();
        (0..buf.area.height).map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>() + "\n").collect()
    }

    #[test]
    fn renders_demo_screen() {
        let app = App::new(true);
        let s = render(&app);
        for needle in ["AULA F75", "demo", "saved", "live", "EFFECTS", "SETTINGS", "KEYBOARD", "Fixed on", "Brightness", "Sleep", "Esc", "Space"] {
            assert!(s.contains(needle), "missing {needle:?} in\n{s}");
        }
        assert!(!s.contains('╭') && !s.contains('│'), "no boxes:\n{s}");
    }

    #[test]
    fn renders_live_screen() {
        let mut app = App::new(true);
        app.on_key(ratatui::crossterm::event::KeyEvent::from(ratatui::crossterm::event::KeyCode::Char('m')));
        app.tick();
        let s = render(&app);
        for needle in ["LIVE EFFECTS", "Breathing", "Per-key paint", "live preview", "m saved mode"] {
            assert!(s.contains(needle), "missing {needle:?} in\n{s}");
        }
    }

    #[test]
    fn short_terminal_keeps_the_status_line() {
        let mut app = App::new(true);
        app.status = "Saved to keyboard (verified).".into();
        let mut t = Terminal::new(TestBackend::new(100, 20)).unwrap();
        t.draw(|f| draw(f, &app)).unwrap();
        let buf = t.backend().buffer().clone();
        let text: String = (0..buf.area.height).map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>() + "\n").collect();
        assert!(text.contains("Saved to keyboard (verified)."), "{text}");
    }
}
