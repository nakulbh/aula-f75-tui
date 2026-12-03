//! TUI state and key handling. All device writes happen in `save()`.

use std::time::{Duration, Instant};

use anyhow::Result;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::device::{self, DeviceInfo, FrameSink, Keyboard, Transport};
use crate::layout::*;
use crate::live::{self, LiveEffect, LiveState};
use crate::protocol::*;

impl Transport for Box<dyn Transport> {
    fn set_feature(&mut self, buf: &[u8]) -> Result<()> {
        (**self).set_feature(buf)
    }
    fn get_feature(&mut self, buf: &mut [u8]) -> Result<usize> {
        (**self).get_feature(buf)
    }
}

pub type Kb = Keyboard<Box<dyn Transport>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Effects,
    Settings,
    Keys,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Brightness,
    Speed,
    Color,
    Colorful,
    Sleep,
    Debounce,
}

pub const FIELDS: [Field; 6] = [Field::Brightness, Field::Speed, Field::Color, Field::Colorful, Field::Sleep, Field::Debounce];

/// Whether the keyboard runs its own stored effect (edited and saved with `s`) or this
/// app renders the lighting and streams it (stops when the app does).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Saved,
    Live,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveField {
    Brightness,
    Speed,
    Color,
}

pub const LIVE_FIELDS: [LiveField; 3] = [LiveField::Brightness, LiveField::Speed, LiveField::Color];

/// How often an unchanged live picture is re-sent: the keyboard falls back to its own
/// effect about a second after the last frame.
const KEEPALIVE: Duration = Duration::from_millis(400);
/// Faster than about 20 frames a second starves the keyboard's key scanning.
pub const FRAME_INTERVAL: Duration = Duration::from_millis(50);

pub struct Live {
    pub state: LiveState,
    pub cursor: usize,
    pub field: usize,
    /// LED index being tested with the identify tool (lights that LED alone, white).
    pub identify: Option<usize>,
    /// The last frame rendered, shown in the on-screen keyboard.
    pub frame: [Rgb; PLANE_LEN],
    started: Instant,
    last_sent: Option<Instant>,
    sent_frame: Option<[Rgb; PLANE_LEN]>,
    pub frames_sent: u64,
}

impl Live {
    fn new() -> Self {
        Self {
            state: LiveState::default(),
            cursor: 1,
            field: 0,
            identify: None,
            frame: [Rgb::default(); PLANE_LEN],
            started: Instant::now(),
            last_sent: None,
            sent_frame: None,
            frames_sent: 0,
        }
    }
}

/// Where a typed hex colour goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HexTarget {
    EffectColor,
    Brush,
}

pub struct Device {
    pub kb: Kb,
    pub info: DeviceInfo,
    pub model: String,
}

pub struct App {
    pub demo: bool,
    pub dev: Option<Device>,
    /// The 2.4 GHz dongle, used for live lighting only when the cable isn't connected.
    pub radio: Option<(Box<dyn FrameSink>, DeviceInfo)>,
    pub mode: Mode,
    pub live: Live,
    pub block: Option<LedBlock>,
    pub colors: ColorTable,
    pub per_key: [Rgb; PLANE_LEN],
    pub dirty_led: bool,
    pub dirty_colors: bool,
    pub dirty_keys: bool,

    pub focus: Focus,
    pub effect_cursor: usize,
    pub field: usize,
    pub key_cursor: usize,
    pub brush: Rgb,
    pub show_hidden: bool,
    pub hex_input: Option<(HexTarget, String)>,
    pub status: String,
    pub quit_armed: bool,
    pub quit: bool,
}

fn idx_of(table: &[u8], v: u8) -> usize {
    table.iter().position(|&x| x == v).unwrap_or_else(|| table.iter().rposition(|&x| x <= v).unwrap_or(0))
}

impl App {
    pub fn new(demo: bool) -> Self {
        let mut app = Self {
            demo,
            dev: None,
            radio: None,
            mode: Mode::Saved,
            live: Live::new(),
            block: None,
            colors: ColorTable::from_device_or_default(None, EFFECTS.iter().filter_map(EffectSpec::table_key)),
            per_key: [Rgb::WHITE; PLANE_LEN],
            dirty_led: false,
            dirty_colors: false,
            dirty_keys: false,
            focus: Focus::Effects,
            effect_cursor: 0,
            field: 0,
            key_cursor: 0,
            brush: Rgb::WHITE,
            show_hidden: false,
            hex_input: None,
            status: String::new(),
            quit_armed: false,
            quit: false,
        };
        app.connect();
        app
    }

    pub fn connect(&mut self) {
        let opened: Result<(Kb, DeviceInfo)> = if self.demo {
            let (kb, info) = device::demo();
            Ok((Keyboard::new(Box::new(kb.into_transport()) as Box<dyn Transport>, std::time::Duration::ZERO), info))
        } else {
            device::open().map(|(kb, info)| {
                (Keyboard::new(Box::new(kb.into_transport()) as Box<dyn Transport>, std::time::Duration::from_millis(20)), info)
            })
        };
        match opened {
            Ok((mut kb, info)) => {
                let model = match kb.password() {
                    Ok(p) => device::model_name(&p).to_string(),
                    Err(e) => format!("model unknown ({e:#})"),
                };
                self.dev = Some(Device { kb, info, model });
                self.reload();
            }
            Err(wired_err) => {
                self.dev = None;
                self.block = None;
                match if self.demo { Err(anyhow::anyhow!("demo")) } else { device::open_radio() } {
                    Ok((link, info)) => {
                        self.radio = Some((Box::new(link), info));
                        self.mode = Mode::Live;
                        self.status = "2.4 GHz dongle: live lighting only. Connect the USB cable to read or save keyboard settings.".into();
                    }
                    Err(radio_err) => {
                        self.radio = None;
                        self.mode = Mode::Saved;
                        self.status = format!("{wired_err:#}. Dongle: {radio_err:#}. Press r to retry, or run with --demo.");
                    }
                }
            }
        }
    }

    /// Whether anything can display a live frame.
    pub fn can_go_live(&self) -> bool {
        self.dev.is_some() || self.radio.is_some()
    }


    /// Re-read everything from the keyboard, discarding local edits.
    pub fn reload(&mut self) {
        let Some(dev) = self.dev.as_mut() else { return self.connect() };
        match dev.kb.led_block() {
            Ok(b) => self.block = Some(b),
            Err(e) => {
                self.block = None;
                self.status = format!("Couldn't read lighting: {e:#}");
                return;
            }
        }
        let raw = dev.kb.color_table_raw().ok();
        self.colors = ColorTable::from_device_or_default(raw.as_deref(), EFFECTS.iter().filter_map(EffectSpec::table_key));
        if let Ok(pk) = dev.kb.per_key() {
            self.per_key = pk;
        }
        self.dirty_led = false;
        self.dirty_colors = false;
        self.dirty_keys = false;
        if let Some(i) = self.visible_effects().iter().position(|e| Some(e.slot) == self.active_effect().map(|a| a.slot)) {
            self.effect_cursor = i;
        }
        self.status = "Read settings from keyboard.".into();
    }

    pub fn dirty(&self) -> bool {
        self.dirty_led || self.dirty_colors || self.dirty_keys
    }

    pub fn visible_effects(&self) -> Vec<&'static EffectSpec> {
        EFFECTS.iter().filter(|e| self.show_hidden || !e.hidden).collect()
    }

    pub fn active_effect(&self) -> Option<&'static EffectSpec> {
        let code = self.block.as_ref()?.effect_code();
        EFFECTS.iter().find(|e| e.code == code)
    }

    pub fn is_custom(&self) -> bool {
        self.active_effect().is_some_and(|e| e.slot == CUSTOM_EFFECT_SLOT)
    }

    pub fn slot_settings(&self) -> Option<SlotSettings> {
        self.block.as_ref()?.slot(self.active_effect()?.table_key()?)
    }

    pub fn effect_color(&self) -> Option<Rgb> {
        self.colors.get(self.active_effect()?.table_key()?, 0)
    }

    pub fn brightness_level(&self) -> Option<(usize, usize)> {
        Some((idx_of(&LIGHT_HW, self.slot_settings()?.brightness), LIGHT_HW.len() - 1))
    }

    pub fn speed_level(&self) -> Option<(usize, usize)> {
        Some((idx_of(&SPEED_HW, self.slot_settings()?.speed), SPEED_HW.len() - 1))
    }

    /// `None` = never sleep.
    pub fn sleep_secs(&self) -> Option<u16> {
        let v = self.block.as_ref()?.sleep_hw();
        SLEEP_HW.iter().position(|&h| h == v).map(|i| SLEEP_UI_SECS[i])
    }

    pub fn field_enabled(&self, f: Field) -> bool {
        let Some(e) = self.active_effect() else { return matches!(f, Field::Sleep | Field::Debounce) && self.block.is_some() };
        let colorful = self.slot_settings().is_some_and(|s| s.color == COLORFUL);
        match f {
            Field::Brightness => e.has_brightness,
            Field::Speed => e.has_speed,
            Field::Color => e.has_color && !colorful,
            Field::Colorful => e.has_colorful,
            Field::Sleep | Field::Debounce => true,
        }
    }

    // ------------------------------------------------------------ mutations

    fn edit_slot(&mut self, f: impl FnOnce(&mut SlotSettings)) {
        let Some(key) = self.active_effect().and_then(EffectSpec::table_key) else { return };
        let Some(b) = self.block.as_mut() else { return };
        let Some(mut s) = b.slot(key) else { return };
        f(&mut s);
        b.set_slot(key, s);
        self.dirty_led = true;
    }

    fn select_effect(&mut self, e: &'static EffectSpec) {
        let Some(b) = self.block.as_mut() else { return };
        b.select_effect(e, CUSTOM_EFFECT_SLOT);
        self.dirty_led = true;
        if e.slot == CUSTOM_EFFECT_SLOT {
            self.dirty_keys = true;
        }
        self.status = format!("Selected {}; press s to save to the keyboard.", e.name);
    }

    fn set_effect_color(&mut self, c: Rgb) {
        let Some(key) = self.active_effect().and_then(EffectSpec::table_key) else { return };
        if !self.colors.set(key, 0, c) {
            self.status = "This effect has no custom colour slot; choose a palette colour with the keyboard's own presets.".into();
            return;
        }
        self.dirty_colors = true;
        self.edit_slot(|s| s.color = 0);
    }

    fn adjust(&mut self, delta: i32) {
        let field = FIELDS[self.field];
        if !self.field_enabled(field) {
            return;
        }
        let step = |i: usize, max: usize| (i as i32 + delta).clamp(0, max as i32) as usize;
        match field {
            Field::Brightness => {
                if let Some((i, max)) = self.brightness_level() {
                    self.edit_slot(|s| s.brightness = LIGHT_HW[step(i, max)]);
                }
            }
            Field::Speed => {
                if let Some((i, max)) = self.speed_level() {
                    self.edit_slot(|s| s.speed = SPEED_HW[step(i, max)]);
                }
            }
            Field::Color => {
                let cur = self.effect_color().unwrap_or_default();
                let i = PALETTE.iter().position(|(_, c)| *c == cur).map_or(0, |i| (i as i32 + delta).rem_euclid(PALETTE.len() as i32) as usize);
                self.set_effect_color(PALETTE[i].1);
            }
            Field::Colorful => self.edit_slot(|s| s.color = if s.color == COLORFUL { 0 } else { COLORFUL }),
            Field::Sleep => {
                let cur = self.sleep_secs().and_then(|s| SLEEP_UI_SECS.iter().position(|&x| x == s)).map_or(0, |i| i + 1);
                let next = step(cur, SLEEP_HW.len());
                if let Some(b) = self.block.as_mut() {
                    b.set_sleep_hw(if next == 0 { 0 } else { SLEEP_HW[next - 1] });
                    self.dirty_led = true;
                }
            }
            Field::Debounce => {
                if let Some(b) = self.block.as_mut() {
                    let v = step(b.debounce() as usize, DEBOUNCE_MAX as usize) as u8;
                    b.set_debounce(v);
                    self.dirty_led = true;
                }
            }
        }
    }

    fn paint(&mut self, led: u8, c: Rgb) {
        if self.mode == Mode::Live {
            self.live.state.per_key[led as usize] = c;
        } else {
            self.per_key[led as usize] = c;
            self.dirty_keys = true;
        }
    }

    /// The per-key colours currently being edited.
    pub fn editing_colors(&self) -> &[Rgb; PLANE_LEN] {
        if self.mode == Mode::Live { &self.live.state.per_key } else { &self.per_key }
    }

    /// Write pending changes in the driver's order: LED block, then colours or per-key.
    pub fn save(&mut self) {
        if !self.dirty() {
            self.status = "Nothing to save.".into();
            return;
        }
        let custom = self.is_custom();
        let (Some(dev), Some(block)) = (self.dev.as_mut(), self.block.as_ref()) else {
            self.status = "No keyboard connected.".into();
            return;
        };
        let res = (|| -> Result<()> {
            if self.dirty_led {
                dev.kb.write_led_block(block)?;
            }
            if self.dirty_colors && !custom {
                std::thread::sleep(std::time::Duration::from_millis(130));
                dev.kb.write_color_table(&self.colors)?;
            }
            if self.dirty_keys && custom {
                std::thread::sleep(std::time::Duration::from_millis(60));
                dev.kb.write_per_key(&self.per_key)?;
            }
            Ok(())
        })();
        match res {
            Ok(()) => {
                let verify = dev.kb.led_block().map(|b| &b == block);
                self.dirty_led = false;
                self.dirty_colors &= custom;
                self.dirty_keys &= !custom;
                self.status = match verify {
                    Ok(true) => "Saved to keyboard (verified).".into(),
                    Ok(false) => "Saved, but the keyboard reports different lighting values. Press r to reload.".into(),
                    Err(e) => format!("Saved, but couldn't read back: {e:#}"),
                };
            }
            Err(e) => self.status = format!("Save failed: {e:#}"),
        }
    }

    // ------------------------------------------------------------ live lighting

    pub fn live_effect(&self) -> LiveEffect {
        self.live.state.effect
    }

    fn set_live_effect(&mut self, i: usize) {
        self.live.cursor = i;
        self.live.state.effect = LiveEffect::ALL[i];
        self.live.sent_frame = None;
        self.live.identify = None;
        self.status = format!("Live: {}", self.live.state.effect.name());
    }

    fn enter_live(&mut self) {
        if !self.can_go_live() {
            self.status = "No keyboard connected for live lighting.".into();
            return;
        }
        self.mode = Mode::Live;
        self.live.started = Instant::now();
        self.live.sent_frame = None;
        self.status = "Live lighting: this app is painting the keyboard. It reverts to the saved effect when you press m or quit.".into();
    }

    fn leave_live(&mut self) {
        self.mode = Mode::Saved;
        self.live.identify = None;
        if self.focus == Focus::Keys && !self.is_custom() {
            self.focus = Focus::Effects;
        }
        self.status = "Saved mode: the keyboard returns to its own effect within a second.".into();
    }

    /// Render and send one live frame. Called every loop iteration; does nothing in Saved mode.
    pub fn tick(&mut self) {
        if self.mode != Mode::Live {
            return;
        }
        let t = self.live.started.elapsed().as_secs_f32();
        let frame = match self.live.identify {
            Some(led) => {
                let mut f = [Rgb::default(); PLANE_LEN];
                f[led.min(PLANE_LEN - 1)] = Rgb::WHITE;
                f
            }
            None => live::render(&self.live.state, t),
        };
        self.live.frame = frame;
        let changed = self.live.sent_frame.as_ref() != Some(&frame);
        let stale = self.live.last_sent.is_none_or(|s| s.elapsed() >= KEEPALIVE);
        if !changed && !stale {
            return;
        }
        let sink: Option<&mut dyn FrameSink> = match (self.dev.as_mut(), self.radio.as_mut()) {
            (Some(d), _) => Some(&mut d.kb),
            (None, Some((r, _))) => Some(r.as_mut()),
            (None, None) => None,
        };
        let Some(sink) = sink else {
            self.mode = Mode::Saved;
            return;
        };
        match sink.send_frame(&frame) {
            Ok(()) => {
                self.live.sent_frame = Some(frame);
                self.live.last_sent = Some(Instant::now());
                self.live.frames_sent += 1;
            }
            Err(e) => {
                self.mode = Mode::Saved;
                self.status = format!("Live lighting stopped: {e:#}");
            }
        }
    }

    fn live_adjust(&mut self, delta: i32) {
        let st = &mut self.live.state;
        let step = |v: u8| (v as i32 + delta * 5).clamp(0, 100) as u8;
        match LIVE_FIELDS[self.live.field] {
            LiveField::Brightness if st.effect.uses_brightness() => st.brightness = step(st.brightness),
            LiveField::Speed if st.effect.uses_speed() => st.speed = step(st.speed),
            LiveField::Color if st.effect.uses_color() => {
                let i = PALETTE.iter().position(|(_, c)| *c == st.color).map_or(0, |i| (i as i32 + delta).rem_euclid(PALETTE.len() as i32) as usize);
                st.color = PALETTE[i].1;
            }
            _ => {}
        }
    }

    pub fn live_field_enabled(&self, f: LiveField) -> bool {
        let e = self.live.state.effect;
        match f {
            LiveField::Brightness => e.uses_brightness(),
            LiveField::Speed => e.uses_speed(),
            LiveField::Color => e.uses_color(),
        }
    }

    fn on_live_effects_key(&mut self, code: KeyCode) {
        let n = LiveEffect::ALL.len();
        match code {
            KeyCode::Up | KeyCode::Char('k') => self.set_live_effect(self.live.cursor.saturating_sub(1)),
            KeyCode::Down | KeyCode::Char('j') => self.set_live_effect((self.live.cursor + 1).min(n - 1)),
            KeyCode::Enter | KeyCode::Char(' ') => self.set_live_effect(self.live.cursor),
            _ => {}
        }
    }

    fn on_live_settings_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Up | KeyCode::Char('k') => self.live.field = self.live.field.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.live.field = (self.live.field + 1).min(LIVE_FIELDS.len() - 1),
            KeyCode::Left | KeyCode::Char('-') => self.live_adjust(-1),
            KeyCode::Right | KeyCode::Char('+') | KeyCode::Char('=') | KeyCode::Enter | KeyCode::Char(' ') => self.live_adjust(1),
            KeyCode::Char('e') if self.live_field_enabled(LiveField::Color) => self.hex_input = Some((HexTarget::EffectColor, String::new())),
            _ => {}
        }
    }

    /// LED identify tool: step through LED indices to learn which key each one drives.
    fn on_identify_key(&mut self, code: KeyCode) {
        let Some(led) = self.live.identify else { return };
        let next = match code {
            KeyCode::Left => led.saturating_sub(1),
            KeyCode::Right => (led + 1).min(PLANE_LEN - 1),
            KeyCode::Up => led.saturating_sub(live::ROWS),
            KeyCode::Down => (led + live::ROWS).min(PLANE_LEN - 1),
            KeyCode::Esc | KeyCode::Char('i') => {
                self.live.identify = None;
                self.status = "Identify off.".into();
                return;
            }
            _ => return,
        };
        self.live.identify = Some(next);
        self.status = identify_status(next);
    }

    // ------------------------------------------------------------ input

    pub fn on_key(&mut self, k: KeyEvent) {
        if let Some((target, buf)) = self.hex_input.as_mut() {
            match k.code {
                KeyCode::Esc => self.hex_input = None,
                KeyCode::Backspace => {
                    buf.pop();
                }
                KeyCode::Char(c) if c.is_ascii_hexdigit() && buf.len() < 6 => buf.push(c.to_ascii_uppercase()),
                KeyCode::Enter => {
                    let (target, text) = (*target, buf.clone());
                    self.hex_input = None;
                    match (Rgb::parse_hex(&text), target) {
                        (Some(c), HexTarget::EffectColor) if self.mode == Mode::Live => self.live.state.color = c,
                        (Some(c), HexTarget::EffectColor) => self.set_effect_color(c),
                        (Some(c), HexTarget::Brush) => self.brush = c,
                        (None, _) => self.status = format!("'{text}' isn't a 6-digit hex colour."),
                    }
                }
                _ => {}
            }
            return;
        }

        if self.mode == Mode::Live && self.live.identify.is_some() && !matches!(k.code, KeyCode::Tab | KeyCode::BackTab | KeyCode::Char('m') | KeyCode::Char('q')) {
            return self.on_identify_key(k.code);
        }

        let quit_key = matches!(k.code, KeyCode::Char('q') | KeyCode::Esc) || (k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL));
        if quit_key {
            if self.dirty() && !self.quit_armed {
                self.quit_armed = true;
                self.status = "Unsaved changes. Press q again to quit without saving, or s to save.".into();
            } else {
                self.quit = true;
            }
            return;
        }
        self.quit_armed = false;

        match k.code {
            KeyCode::Tab => self.focus = self.next_focus(1),
            KeyCode::BackTab => self.focus = self.next_focus(-1),
            KeyCode::Char('m') => {
                if self.mode == Mode::Live { self.leave_live() } else { self.enter_live() }
            }
            KeyCode::Char('i') if self.mode == Mode::Live => {
                self.live.identify = Some(0);
                self.status = identify_status(0);
            }
            KeyCode::Char('s') if self.mode == Mode::Saved => self.save(),
            KeyCode::Char('s') => self.status = "Live lighting can't be saved. Press m to go to saved mode, make your change there, then press s.".into(),
            KeyCode::Char('r') if self.mode == Mode::Saved => self.reload(),
            KeyCode::Char('h') if self.mode == Mode::Saved => {
                self.show_hidden = !self.show_hidden;
                self.effect_cursor = 0;
            }
            _ => match (self.mode, self.focus) {
                (Mode::Saved, Focus::Effects) => self.on_effects_key(k.code),
                (Mode::Saved, Focus::Settings) => self.on_settings_key(k.code),
                (Mode::Live, Focus::Effects) => self.on_live_effects_key(k.code),
                (Mode::Live, Focus::Settings) => self.on_live_settings_key(k.code),
                (_, Focus::Keys) => self.on_keys_key(k.code),
            },
        }
    }

    fn next_focus(&self, dir: i32) -> Focus {
        let paintable = match self.mode {
            Mode::Saved => self.is_custom(),
            Mode::Live => self.live.state.effect == LiveEffect::Custom,
        };
        let order: &[Focus] = if paintable { &[Focus::Effects, Focus::Settings, Focus::Keys] } else { &[Focus::Effects, Focus::Settings] };
        let i = order.iter().position(|f| *f == self.focus).unwrap_or(0) as i32;
        order[(i + dir).rem_euclid(order.len() as i32) as usize]
    }

    fn on_effects_key(&mut self, code: KeyCode) {
        let n = self.visible_effects().len();
        match code {
            KeyCode::Up | KeyCode::Char('k') => self.effect_cursor = self.effect_cursor.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.effect_cursor = (self.effect_cursor + 1).min(n.saturating_sub(1)),
            KeyCode::Enter | KeyCode::Char(' ') => {
                if let Some(e) = self.visible_effects().get(self.effect_cursor).copied() {
                    self.select_effect(e);
                }
            }
            _ => {}
        }
    }

    fn on_settings_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Up | KeyCode::Char('k') => self.field = self.field.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.field = (self.field + 1).min(FIELDS.len() - 1),
            KeyCode::Left | KeyCode::Char('-') => self.adjust(-1),
            KeyCode::Right | KeyCode::Char('+') | KeyCode::Char('=') | KeyCode::Enter | KeyCode::Char(' ') => self.adjust(1),
            KeyCode::Char('e') if self.field_enabled(Field::Color) => self.hex_input = Some((HexTarget::EffectColor, String::new())),
            _ => {}
        }
    }

    fn on_keys_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Left => self.key_cursor = neighbor(self.key_cursor, -1, 0),
            KeyCode::Right => self.key_cursor = neighbor(self.key_cursor, 1, 0),
            KeyCode::Up | KeyCode::Char('k') => self.key_cursor = neighbor(self.key_cursor, 0, -1),
            KeyCode::Down | KeyCode::Char('j') => self.key_cursor = neighbor(self.key_cursor, 0, 1),
            KeyCode::Enter | KeyCode::Char(' ') => self.paint(KEYS[self.key_cursor].led, self.brush),
            KeyCode::Char('f') => {
                for k in KEYS {
                    self.paint(k.led, self.brush);
                }
            }
            KeyCode::Char('x') => self.paint(KEYS[self.key_cursor].led, Rgb::default()),
            KeyCode::Char('c') => self.brush = self.editing_colors()[KEYS[self.key_cursor].led as usize],
            KeyCode::Char('p') => {
                let i = PALETTE.iter().position(|(_, c)| *c == self.brush).map_or(0, |i| (i + 1) % PALETTE.len());
                self.brush = PALETTE[i].1;
            }
            KeyCode::Char('e') => self.hex_input = Some((HexTarget::Brush, String::new())),
            _ => {}
        }
    }
}

/// What the vendor's key map says LED `led` is, to compare with what actually lights.
pub fn identify_status(led: usize) -> String {
    let vendor = KEYS.iter().find(|k| k.led as usize == led).map_or("no key in the vendor map".to_string(), |k| format!("vendor map: {}", k.label));
    format!("LED {led} (column {}, row {}) is lit. {vendor}. ←→ ±1, ↑↓ ±6, Esc done.", led / live::ROWS, led % live::ROWS)
}

/// Visual row (0..=5) of a key on the vendor canvas.
pub fn key_row(k: &KeyDef) -> usize {
    ((k.y1 as usize).saturating_sub(10)) / 41
}

fn center_x(k: &KeyDef) -> i32 {
    (k.x1 as i32 + k.x2 as i32) / 2
}

/// Spatial navigation: horizontal moves within a row, vertical moves to the
/// nearest key by x in the adjacent row.
pub fn neighbor(cur: usize, dx: i32, dy: i32) -> usize {
    let k = &KEYS[cur];
    let row = key_row(k) as i32;
    if dy != 0 {
        let target = row + dy;
        return KEYS
            .iter()
            .enumerate()
            .filter(|(_, o)| key_row(o) as i32 == target)
            .min_by_key(|(_, o)| (center_x(o) - center_x(k)).abs())
            .map_or(cur, |(i, _)| i);
    }
    let mut same: Vec<usize> = (0..KEYS.len()).filter(|&i| key_row(&KEYS[i]) as i32 == row).collect();
    same.sort_by_key(|&i| KEYS[i].x1);
    let pos = same.iter().position(|&i| i == cur).unwrap_or(0) as i32;
    same[(pos + dx).clamp(0, same.len() as i32 - 1) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::crossterm::event::KeyEvent;

    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent::from(c)
    }

    #[test]
    fn rows_cover_six_lines() {
        let rows: std::collections::BTreeSet<_> = KEYS.iter().map(key_row).collect();
        assert_eq!(rows.into_iter().collect::<Vec<_>>(), vec![0, 1, 2, 3, 4, 5]);
        assert!(KEYS.iter().all(|k| (k.led as usize) < PLANE_LEN));
    }

    #[test]
    fn navigation_moves_between_rows() {
        let esc = KEYS.iter().position(|k| k.label == "Esc").unwrap();
        let grave = KEYS.iter().position(|k| k.label == "`").unwrap();
        assert_eq!(neighbor(esc, 0, 1), grave);
        assert_eq!(neighbor(esc, -1, 0), esc);
        assert_eq!(KEYS[neighbor(esc, 1, 0)].label, "F1");
    }

    #[test]
    fn demo_select_adjust_save_roundtrip() {
        let mut app = App::new(true);
        assert_eq!(app.active_effect().unwrap().name, "Fixed on");
        // pick "Respire" (2nd visible effect) and raise speed + brightness
        app.on_key(key(KeyCode::Down));
        app.on_key(key(KeyCode::Enter));
        assert_eq!(app.active_effect().unwrap().name, "Respire");
        app.focus = Focus::Settings;
        app.field = 1; // speed
        for _ in 0..10 {
            app.on_key(key(KeyCode::Right));
        }
        assert_eq!(app.speed_level(), Some((4, 4)));
        app.field = 2; // colour
        app.on_key(key(KeyCode::Char('e')));
        for c in "00FF80".chars() {
            app.on_key(key(KeyCode::Char(c)));
        }
        app.on_key(key(KeyCode::Enter));
        assert_eq!(app.effect_color(), Some(Rgb(0, 0xFF, 0x80)));
        assert!(app.dirty());
        app.on_key(key(KeyCode::Char('s')));
        assert!(!app.dirty(), "{}", app.status);
        assert!(app.status.contains("verified"), "{}", app.status);
        // reload from the simulated keyboard and confirm persistence
        app.reload();
        assert_eq!(app.active_effect().unwrap().name, "Respire");
        assert_eq!(app.speed_level(), Some((4, 4)));
        assert_eq!(app.effect_color(), Some(Rgb(0, 0xFF, 0x80)));
    }

    #[test]
    fn quit_requires_confirmation_when_dirty() {
        let mut app = App::new(true);
        app.focus = Focus::Settings;
        app.field = 4;
        app.on_key(key(KeyCode::Right));
        app.on_key(key(KeyCode::Char('q')));
        assert!(!app.quit);
        app.on_key(key(KeyCode::Char('q')));
        assert!(app.quit);
    }

    #[test]
    fn custom_mode_paints_keys() {
        let mut app = App::new(true);
        let custom = app.visible_effects().iter().position(|e| e.slot == CUSTOM_EFFECT_SLOT).unwrap();
        app.effect_cursor = custom;
        app.on_key(key(KeyCode::Enter));
        assert!(app.is_custom());
        app.on_key(key(KeyCode::Tab));
        app.on_key(key(KeyCode::Tab));
        assert_eq!(app.focus, Focus::Keys);
        app.brush = Rgb(1, 2, 3);
        app.on_key(key(KeyCode::Char(' ')));
        app.on_key(key(KeyCode::Char('s')));
        app.reload();
        assert_eq!(app.per_key[KEYS[0].led as usize], Rgb(1, 2, 3));
    }

    #[test]
    fn live_mode_streams_frames_and_skips_unchanged_ones() {
        let mut app = App::new(true);
        app.on_key(key(KeyCode::Char('m')));
        assert_eq!(app.mode, Mode::Live);
        app.tick();
        assert_eq!(app.live.frames_sent, 1);
        assert!(app.live.frame.iter().all(|c| *c != Rgb::default()), "static colour fills every LED");
        app.tick();
        assert_eq!(app.live.frames_sent, 1, "an identical frame inside the keepalive window is not resent");
        // an animated effect changes every tick
        app.focus = Focus::Effects;
        app.live.cursor = LiveEffect::ALL.iter().position(|e| *e == LiveEffect::Spectrum).unwrap();
        app.on_key(key(KeyCode::Enter));
        app.tick();
        std::thread::sleep(Duration::from_millis(30));
        app.tick();
        assert!(app.live.frames_sent >= 3);
        app.on_key(key(KeyCode::Char('m')));
        assert_eq!(app.mode, Mode::Saved);
        app.tick();
        assert!(app.live.frames_sent >= 3, "saved mode sends nothing");
    }

    #[test]
    fn live_adjust_and_identify() {
        let mut app = App::new(true);
        app.on_key(key(KeyCode::Char('m')));
        app.on_key(key(KeyCode::Tab)); // settings
        let before = app.live.state.brightness;
        app.on_key(key(KeyCode::Left));
        assert_eq!(app.live.state.brightness, before - 5);
        app.on_key(key(KeyCode::Char('i')));
        app.on_key(key(KeyCode::Right));
        app.on_key(key(KeyCode::Down));
        assert_eq!(app.live.identify, Some(1 + live::ROWS));
        app.tick();
        let lit: Vec<usize> = app.live.frame.iter().enumerate().filter(|(_, c)| **c != Rgb::default()).map(|(i, _)| i).collect();
        assert_eq!(lit, vec![1 + live::ROWS]);
        assert!(app.status.contains("LED 7"), "{}", app.status);
        app.on_key(key(KeyCode::Esc));
        assert_eq!(app.live.identify, None);
        assert!(!app.quit, "Esc leaves identify instead of quitting");
    }

    #[test]
    fn live_paint_is_not_a_saved_change() {
        let mut app = App::new(true);
        app.on_key(key(KeyCode::Char('m')));
        app.set_live_effect(LiveEffect::ALL.iter().position(|e| *e == LiveEffect::Custom).unwrap());
        app.focus = Focus::Keys;
        app.brush = Rgb(9, 9, 9);
        app.on_key(key(KeyCode::Char(' ')));
        assert_eq!(app.live.state.per_key[KEYS[0].led as usize], Rgb(9, 9, 9));
        assert!(!app.dirty(), "live painting never marks the saved state dirty");
    }

    #[test]
    fn save_in_live_mode_explains_itself() {
        let mut app = App::new(true);
        app.on_key(key(KeyCode::Char('m')));
        app.on_key(key(KeyCode::Char('s')));
        assert!(app.status.contains("can't be saved"), "{}", app.status);
        assert_eq!(app.mode, Mode::Live, "s does not change mode");
    }
}
