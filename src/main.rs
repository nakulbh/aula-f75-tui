//! macOS and Linux configurator for the AULA F75 keyboard, reconstructed from
//! the vendor's Windows driver. See docs/PROTOCOL.md.

mod app;
mod device;
mod layout;
mod live;
mod protocol;
mod ui;

use std::time::Duration;

use anyhow::Result;
use ratatui::crossterm::event::{self, Event, KeyEventKind};

const USAGE: &str = "\
aula-f75-tui: AULA F75 lighting configurator

USAGE:
    aula-f75-tui            open the TUI (needs the keyboard)
    aula-f75-tui --demo     open the TUI against a simulated keyboard
    aula-f75-tui --info     print device details and the raw lighting block, then exit
    aula-f75-tui --devices  list the keyboard's HID interfaces (for bug reports)
    aula-f75-tui --tune [--sleep SECONDS|0] [--debounce 0-4]
                            change the sleep timer (0 = never) or key debounce
    aula-f75-tui --custom [KEY=RRGGBB,..]
                            save per-key colours (all keys blue, listed key labels overridden)
                            and select the keyboard's Custom effect
    aula-f75-tui --frame LED=RRGGBB[,LED=RRGGBB..] [SECONDS]
                            stream a live frame lighting only the listed LEDs (default 20 s)
    aula-f75-tui --set EFFECT [--brightness 0-9] [--speed 0-4] [--color RRGGBB]
                            save an effect to the keyboard without opening the TUI
    aula-f75-tui --poke OFF=VAL[,OFF=VAL..]
                            protocol experiment: patch raw lighting-block bytes (hex),
                            only the effect byte 0A and the effect table 38..7D
";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None => run_tui(false),
        Some("--demo") => run_tui(true),
        Some("--info") => info(),
        Some("--devices") => devices(),
        Some("--tune") => tune(&args[1..]),
        Some("--custom") => custom(args.get(1).map(String::as_str).unwrap_or("")),
        Some("--frame") => frame(&args[1..]),
        Some("--set") => set(&args[1..]),
        Some("--poke") => poke(args.get(1).map(String::as_str).unwrap_or("")),
        Some("-h" | "--help") => {
            print!("{USAGE}");
            Ok(())
        }
        Some(other) => {
            eprint!("unknown argument {other:?}\n\n{USAGE}");
            std::process::exit(2);
        }
    }
}

/// Diagnostic for bug reports: every HID interface the OS shows for the keyboard and dongle.
fn devices() -> Result<()> {
    let list = device::list_interfaces()?;
    if list.is_empty() {
        println!("no AULA F75 (258A:010C) or dongle (3554:FA09) found");
    }
    for i in &list {
        println!("{:04X}:{:04X} interface {:2} usage page {:04X} usage {:02X}  {}", i.vid, i.pid, i.interface, i.usage_page, i.usage, i.path);
    }
    Ok(())
}

fn info() -> Result<()> {
    let (mut kb, info) = device::open()?;
    println!("{} ({}) {:04X}:{:04X} bcdDevice {:04X}", info.product, info.connection(), info.vid, info.pid, info.fw_bcd);
    let p = kb.password()?;
    println!("password {:02X?} -> {}", p, device::model_name(&p));
    let b = kb.led_block()?;
    println!("lighting block (cmd 0x84):");
    for (i, row) in b.bytes().chunks(16).enumerate() {
        println!("  {:02X}: {}", i * 16, row.iter().map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(" "));
    }
    if std::env::args().any(|a| a == "--colors") {
        let raw = kb.color_table_raw()?;
        println!("colour table (cmd 0x8A), entry = 21 bytes = 7 RGB:");
        for (n, entry) in raw.chunks(21).take(25).enumerate() {
            println!("  {n:2}: {}", entry.chunks(3).map(|c| c.iter().map(|x| format!("{x:02X}")).collect::<String>()).collect::<Vec<_>>().join(" "));
        }
    }
    let fx = layout::EFFECTS.iter().find(|e| e.code == b.effect_code());
    println!("active effect: {}", fx.map_or("unknown", |e| e.name));
    Ok(())
}

fn set(args: &[String]) -> Result<()> {
    use protocol::{COLORFUL, Rgb};
    let name = args.first().ok_or_else(|| anyhow::anyhow!("--set needs an effect name"))?.to_lowercase();
    let fx = layout::EFFECTS
        .iter()
        .find(|e| e.name.to_lowercase() == name)
        .or_else(|| layout::EFFECTS.iter().find(|e| e.name.to_lowercase().contains(&name)))
        .ok_or_else(|| anyhow::anyhow!("no effect called {name:?}"))?;
    let (mut brightness, mut speed, mut color) = (None, None, None);
    let mut it = args[1..].iter();
    while let Some(flag) = it.next() {
        let v = it.next().ok_or_else(|| anyhow::anyhow!("{flag} needs a value"))?;
        match flag.as_str() {
            "--brightness" => brightness = Some(v.parse::<u8>()?.min(9)),
            "--speed" => speed = Some(v.parse::<u8>()?.min(4)),
            "--color" => color = Some(Rgb::parse_hex(v).ok_or_else(|| anyhow::anyhow!("bad colour {v:?}"))?),
            other => anyhow::bail!("unknown option {other}"),
        }
    }
    let (mut kb, _) = device::open()?;
    let mut block = kb.led_block()?;
    block.select_effect(fx, layout::CUSTOM_EFFECT_SLOT);
    let key = fx.table_key();
    if let Some(key) = key {
        let mut s = block.slot(key).unwrap();
        s.brightness = brightness.unwrap_or(s.brightness);
        s.speed = speed.unwrap_or(s.speed);
        if color.is_some() {
            s.color = 0;
        } else if s.color == 0 && fx.has_colorful {
            s.color = COLORFUL;
        }
        block.set_slot(key, s);
    }
    kb.write_led_block(&block)?;
    if let (Some(c), Some(key)) = (color, key) {
        let raw = kb.color_table_raw().ok();
        let mut table = protocol::ColorTable::from_device_or_default(raw.as_deref(), layout::EFFECTS.iter().filter_map(protocol::EffectSpec::table_key));
        anyhow::ensure!(table.set(key, 0, c), "{} has no colour table entry", fx.name);
        std::thread::sleep(Duration::from_millis(130));
        kb.write_color_table(&table)?;
    }
    println!("{}", if kb.led_block()? == block { "saved and verified" } else { "SAVED BUT READ-BACK DIFFERS" });
    Ok(())
}

fn tune(args: &[String]) -> Result<()> {
    let (mut kb, _) = device::open()?;
    let mut block = kb.led_block()?;
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let v = it.next().ok_or_else(|| anyhow::anyhow!("{flag} needs a value"))?;
        match flag.as_str() {
            "--sleep" => {
                let secs: u16 = v.parse()?;
                let hw = if secs == 0 {
                    0
                } else {
                    let i = layout::SLEEP_UI_SECS.iter().position(|&s| s == secs).ok_or_else(|| anyhow::anyhow!("sleep must be 0 or one of {:?}", layout::SLEEP_UI_SECS))?;
                    layout::SLEEP_HW[i]
                };
                block.set_sleep_hw(hw);
            }
            "--debounce" => {
                let d: u8 = v.parse()?;
                anyhow::ensure!(d <= layout::DEBOUNCE_MAX, "debounce is 0..={}", layout::DEBOUNCE_MAX);
                block.set_debounce(d);
            }
            other => anyhow::bail!("unknown option {other}"),
        }
    }
    kb.write_led_block(&block)?;
    let back = kb.led_block()?;
    println!("{} (sleep byte {:#04X}, debounce {})", if back == block { "saved and verified" } else { "SAVED BUT READ-BACK DIFFERS" }, back.sleep_hw(), back.debounce());
    Ok(())
}

fn custom(spec: &str) -> Result<()> {
    use protocol::{PLANE_LEN, Rgb};
    let mut colors = [Rgb::default(); PLANE_LEN];
    for k in layout::KEYS {
        colors[k.led as usize] = Rgb(0, 0, 255);
    }
    for item in spec.split(',').filter(|s| !s.is_empty()) {
        let (label, hex) = item.split_once('=').ok_or_else(|| anyhow::anyhow!("expected KEY=RRGGBB, got {item:?}"))?;
        let key = layout::KEYS.iter().find(|k| k.label.eq_ignore_ascii_case(label)).ok_or_else(|| anyhow::anyhow!("no key labelled {label:?}"))?;
        colors[key.led as usize] = Rgb::parse_hex(hex).ok_or_else(|| anyhow::anyhow!("bad colour {hex:?}"))?;
    }
    let fx = layout::EFFECTS.iter().find(|e| e.slot == layout::CUSTOM_EFFECT_SLOT).unwrap();
    let (mut kb, _) = device::open()?;
    let mut block = kb.led_block()?;
    block.select_effect(fx, layout::CUSTOM_EFFECT_SLOT);
    kb.write_led_block(&block)?;
    std::thread::sleep(Duration::from_millis(60));
    kb.write_per_key(&colors)?;
    let ok_block = kb.led_block()? == block;
    let ok_keys = kb.per_key()? == colors;
    println!("block {}, per-key colours {}", if ok_block { "verified" } else { "DIFFER" }, if ok_keys { "verified" } else { "DIFFER" });
    Ok(())
}

fn frame(args: &[String]) -> Result<()> {
    use device::FrameSink;
    use protocol::{PLANE_LEN, Rgb};
    let mut colors = [Rgb::default(); PLANE_LEN];
    for item in args.first().map(String::as_str).unwrap_or("").split(',').filter(|s| !s.is_empty()) {
        let (led, hex) = item.split_once('=').ok_or_else(|| anyhow::anyhow!("expected LED=RRGGBB, got {item:?}"))?;
        let led: usize = led.parse()?;
        anyhow::ensure!(led < PLANE_LEN, "LED index must be below {PLANE_LEN}");
        colors[led] = Rgb::parse_hex(hex).ok_or_else(|| anyhow::anyhow!("bad colour {hex:?}"))?;
    }
    let secs: u64 = args.get(1).map_or(Ok(20), |s| s.parse())?;
    let (mut kb, _) = device::open()?;
    let end = std::time::Instant::now() + Duration::from_secs(secs);
    while std::time::Instant::now() < end {
        kb.send_frame(&colors)?;
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

fn poke(spec: &str) -> Result<()> {
    let (mut kb, _) = device::open()?;
    let mut b = kb.led_block()?;
    for item in spec.split(',').filter(|s| !s.is_empty()) {
        let (off, val) = item.split_once('=').ok_or_else(|| anyhow::anyhow!("expected OFF=VAL, got {item:?}"))?;
        let parse = |t: &str| u8::from_str_radix(t.trim_start_matches("0x"), 16);
        let (off, val) = (parse(off)?, parse(val)?);
        b.poke(off as usize, val).map_err(anyhow::Error::msg)?;
        println!("byte {off:#04X} = {val:#04X}");
    }
    kb.write_led_block(&b)?;
    let back = kb.led_block()?;
    println!("{}", if back == b { "written and verified" } else { "WRITTEN BUT READ-BACK DIFFERS" });
    Ok(())
}

fn run_tui(demo: bool) -> Result<()> {
    let mut terminal = ratatui::init();
    let mut app = app::App::new(demo);
    let result = (|| -> Result<()> {
        while !app.quit {
            app.tick();
            terminal.draw(|f| ui::draw(f, &app))?;
            let wait = if app.mode == app::Mode::Live { app::FRAME_INTERVAL } else { Duration::from_millis(250) };
            if event::poll(wait)?
                && let Event::Key(k) = event::read()?
                && k.kind == KeyEventKind::Press
            {
                app.on_key(k);
            }
        }
        Ok(())
    })();
    ratatui::restore();
    result
}
