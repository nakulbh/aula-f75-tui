# aula_mac_app

A terminal (ratatui) replacement for the Windows-only **AULA F75** driver
(`AULA F75 Setup v2.0 20240509.exe`). It talks to the keyboard over the same
vendor HID feature reports, which were reverse engineered from `OemDrv.exe`.
See [docs/PROTOCOL.md](docs/PROTOCOL.md).

## Run

```sh
cargo run --release            # TUI, talks to the keyboard
cargo run --release -- --demo  # TUI against a simulated keyboard
cargo run --release -- --info  # read-only dump of model, firmware and lighting block
```

Scriptable helpers (they write to the keyboard; `--help` lists them all):

```sh
aula_mac_app --set Reaction --brightness 9 --speed 2 --color 00FF00   # save a keyboard effect
aula_mac_app --custom "W=00FF00,A=00FF00"                             # save per-key colours
aula_mac_app --tune --sleep 300 --debounce 2                          # sleep timer, debounce
aula_mac_app --frame "85=FF0000,86=00FF00" 30                         # stream LEDs for 30 s
```

Quit the vendor-style "AULA F75 Mac Driver" app first if you use it: it paints over the keyboard.

**macOS permission.** The F75 exposes its settings collection on the same USB
interface as its keyboard, so macOS only lets a process open it with **Input
Monitoring**. On the first run the app asks macOS for it. Then enable your terminal app under
*System Settings › Privacy & Security › Input Monitoring* and restart the terminal.

Connect by USB cable or the 2.4 GHz dongle. The vendor driver expects Windows
mode (FN+W).

## What it does

* Detects the model (F75 / F75 KR / F75 Wired) and firmware version.
* **Saved mode:** sets the keyboard's own lighting effect, brightness, speed, colour
  (presets or hex) and colourful mode; sleep timeout; debounce; per-key RGB in the custom
  effect. Nothing is sent until you press `s`. Changes read the keyboard's current block,
  patch it, write it back, and verify by reading it again.
* **Live mode** (`m`): this app renders the lighting and streams it to the keyboard: Static,
  Breathing, Spectrum, Wave and per-key painting. Nothing is saved; the keyboard returns to
  its stored effect about a second after you leave live mode or quit.
* **Identify** (`i`, in live mode): lights one LED at a time so you can check which key each
  LED index drives.
* **2.4 GHz dongle:** live lighting only, and never settings (writes over the radio have
  reportedly bricked a keyboard). Untested without a dongle.

Not implemented: key remapping (including the knob press), macros, music lighting,
firmware update and factory reset. See the protocol notes for why.

## Keys

`Tab` switch panel · `↑↓` move · `←→` adjust · `Enter` select · `e` hex colour ·
`s` save · `r` reload · `h` show hidden effects · `m` saved/live mode · `i` identify LED · `q` quit.
In the per-key keyboard panel: `Space` paint, `f` fill, `x` clear, `c` pick, `p` palette.

## Regenerating the layout

`src/layout.rs` is generated from the driver's `KB.ini`:

```sh
innoextract -d /tmp/aula "AULA F75 Setup v2.0 20240509.exe"
python3 tools/genlayout.py /tmp/aula/app/Dev/kb/1/KB.ini /tmp/aula/app/Text/en/text.xml > src/layout.rs
```
