# aula-f75-tui

A terminal (ratatui) replacement for the Windows-only **AULA F75** driver
(`AULA F75 Setup v2.0 20240509.exe`) for **macOS and Linux**. It talks to the keyboard over the
same vendor HID feature reports, which were reverse engineered from `OemDrv.exe`.
See [docs/PROTOCOL.md](docs/PROTOCOL.md).

## Install

Download the archive for your system from the
[releases page](https://github.com/nakulbh/aula-f75-tui/releases), unpack it and run `aula-f75-tui`,
or build it yourself (see below). Then do the one-time permission step for your OS.

| Your system | Archive |
|---|---|
| macOS, Apple Silicon | `aula-f75-tui-<version>-aarch64-apple-darwin.tar.gz` |
| macOS, Intel | `aula-f75-tui-<version>-x86_64-apple-darwin.tar.gz` |
| Linux, x86_64 | `aula-f75-tui-<version>-x86_64-unknown-linux-gnu.tar.gz` |
| Linux, ARM64 | `aula-f75-tui-<version>-aarch64-unknown-linux-gnu.tar.gz` |

Each archive has a `.sha256` file next to it and contains the binary, this README and `contrib/`
(the Linux udev rule). Use v0.1.1 or later on Linux: the udev rule in v0.1.0 was named so that it
never took effect.

| OS | One-time setup |
|---|---|
| macOS | Allow your terminal under *System Settings › Privacy & Security › Input Monitoring*, then restart the terminal. |
| Linux | `sudo install -m 644 contrib/71-aula-f75.rules /etc/udev/rules.d/ && sudo udevadm control --reload-rules && sudo udevadm trigger --subsystem-match=hidraw`, then unplug and replug the keyboard. If you installed the old `99-aula-f75.rules`, remove it first: `sudo rm /etc/udev/rules.d/99-aula-f75.rules`. |

Building from source needs a Rust toolchain; on Linux also `libudev-dev` and `pkg-config`
(Debian/Ubuntu: `sudo apt install libudev-dev pkg-config`; Fedora: `sudo dnf install systemd-devel`).
At run time Linux needs `libudev.so.1`, which every systemd distribution has.

**Linux: checking the permission step.** After installing the rule and replugging, the keyboard's
`/dev/hidraw*` nodes should list your user in their ACL:

```sh
./aula-f75-tui --devices          # shows which /dev/hidraw nodes belong to the keyboard
getfacl /dev/hidraw8              # use a path from the line above; look for user:<you>:rw-
```

The rule file must be named `71-…`: systemd applies the `uaccess` ACL in `73-seat-late.rules`, so a
rule that sets the tag later (such as a `99-` name) has no effect. If you are not at the machine's
console (for example over SSH), `uaccess` does not apply; run the app from the desktop session.

## Run

```sh
cargo run --release            # TUI, talks to the keyboard
cargo run --release -- --demo  # TUI against a simulated keyboard
cargo run --release -- --info  # read-only dump of model, firmware and lighting block
cargo run --release -- --devices  # list the keyboard's HID interfaces (attach this to bug reports)
```

Scriptable helpers (they write to the keyboard; `--help` lists them all):

```sh
aula-f75-tui --set Reaction --brightness 9 --speed 2 --color 00FF00   # save a keyboard effect
aula-f75-tui --custom "W=00FF00,A=00FF00"                             # save per-key colours
aula-f75-tui --tune --sleep 300 --debounce 2                          # sleep timer, debounce
aula-f75-tui --frame "85=FF0000,86=00FF00" 30                         # stream LEDs for 30 s
```

Quit the vendor-style "AULA F75 Mac Driver" app first if you use it: it paints over the keyboard.

**Permissions.** The F75 exposes its settings collection on the same USB interface as its
keyboard. macOS therefore only lets a process open it with **Input Monitoring**, and the app asks
for it on the first run. Linux reaches it through `/dev/hidraw*`, which is root-only by default; the
udev rule in `contrib/` grants it to whoever is logged in at the console (`uaccess`). Without the rule
you would need `sudo`, which is not recommended.

Connect by USB cable or the 2.4 GHz dongle. The vendor driver expects Windows
mode (FN+W).

**Linux status.** Built and tested in CI on x86_64 and aarch64, and used on a real F75 under Ubuntu
24.04 (systemd 255): the app finds the keyboard, reads the model, firmware and lighting block, and
the TUI works. Other distributions, Wayland/X11 differences and the 2.4 GHz dongle are untested. On
Linux the OS can't say which HID interface is the settings channel, so the app tries each interface
until one answers the model-id read. If it fails, run `--devices` and open an issue with the output.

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
