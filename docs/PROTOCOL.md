# AULA F75 HID protocol (reverse engineered)

Source: `AULA F75 Setup v2.0 20240509.exe` (Inno Setup 5.3.3). The installer
unpacks `OemDrv.exe` (MFC, x86, SHA-256 `7c41a8af…2783`) plus per-model config
in `Dev/kb/{1,F75KR,wired}/KB.ini`. Everything below comes from static analysis
of `OemDrv.exe` (rizin + capstone) and those ini files, then checked on a real wired
F75 with a knob (bcdDevice `0x1106`). Sections marked **verified** were observed on that
keyboard; everything else is still static analysis. The open-source
[aula-f75-mac-driver](https://github.com/Itzadetunji/aula-f75-mac-driver) independently
documents the same 520-byte reports and 128-byte settings page, and the live-frame and
dongle formats below.

## Device selection

| Field | Value | Evidence |
|---|---|---|
| Wired | VID `0x258A` PID `0x010C` | `KB.ini [OPT] VID/PID` |
| 2.4 GHz dongle | VID `0x3554` PID `0xFA09` | `KB.ini VID_Wireless/PID_Wireless` |
| Device class | `CDevG5KB`, chosen because `Fw=24` | factory `0x40B826`: `Fw==24\|\|26 → CDevG5KB`, `25 → G5MS`, `22 → 916KB` |
| HID collection | usage page `0xFF00`, usage `0x01`, feature report 520 B | `CDevG5KB::FindHIDDevice` `0x48B02A..0x48B080` |
| Report ID | `0x06` (`0x09` if `Fw != 24`) | `0x48B449`: `setne; dec; and 0xFD; add 9` |

The vendor UI says *"Please press FN+W to switch the keyboard to Windows mode
and use the driver"* (`tc_tap_tips`). In Mac mode the vendor collection may be
missing.

## Transfer framing (`CDevG5KB::AccessData`, `0x48B350`)

Every transfer is a 520-byte **feature report**:

```
off  size  meaning
0    1     report id (0x06)
1    1     command  (write: cmd, read: cmd | 0x80)
2    1     sub-command / index
3    1     0x00
4    1     total pages  = ceil(len / 512)
5    1     page index   (0-based)
6    2     chunk length, little endian (<= 512)
8    512   payload
```

* **Write**: for each page, sleep 20 ms, then `HidD_SetFeature` with the page.
  Retry up to 3× with 70 ms between attempts.
* **Read**: for each page, sleep 20 ms, `SetFeature` the header (payload zero),
  sleep 20 ms, then `HidD_GetFeature` 520 bytes. The reply payload is at offset 8.

## Commands (vtable of `CDevG5KB` at `0x60FF9C`)

Slot names come from the matching `CDev3632` slots, which log their names.

| cmd | read | slot | method | size |
|---|---|---|---|---|
| `0x02` sub 1 | `0x82` | — | GetPassword (model id) | 6 |
| `0x03` sub layer | `0x83` | 20/21 | Set/GetMatrix (key map) | `MatrixLen*4` = 512 |
| `0x04` | `0x84` | 24/25 | Set/GetLED (lighting block) | 128 |
| `0x05` | `0x85` | 22/23 | Set/GetMacro | var |
| `0x06` sub group | `0x86` | 26/27 | Set/Get per-key RGB | `MatrixLen*3` = 384 |
| `0x08` | `0x88` | 14/34 | Set/GetRealData | var |
| `0x0A` | `0x8A` | 28/29 | Set/Get effect colour table | 512 |
| `0x0B` | — | 19 | SetScreenParam | var |
| `0x0E` | — | 15 | (unnamed) | var |
| `0x11` | — | 32 | ResetDevice | 1 (parameter byte untraced, **not implemented**) |

The firmware version is the USB `bcdDevice` (`HidD_GetAttributes`, `0x48B2FF`).

### Model identification (`0x82`, sub 1, 6 bytes)

`FindHIDDevice` compares the reply with `KB.ini Psd` (`0x48B0F7..0x48B114`):

| Model | Psd |
|---|---|
| AULA F75 | `03 00 00 00 00 CD` |
| AULA F75 KR | `03 00 00 00 01 91` |
| AULA F75 Wired | `03 00 00 00 00 E1` |

## Lighting block (`0x04` / `0x84`, 128 bytes)

`ApplySetting` (`0x48DA30`) reads the block, requires the trailer `5A A5` at
`0x7E..0x7F` (retrying up to 5 times), patches it with `0x48D680`, and writes it back.
Unpatched bytes keep the firmware's values.

| off | meaning | evidence |
|---|---|---|
| `0x03` | debounce, 0..`ShowDebounce>>24` (=4) | `0x48D741` |
| `0x09` | 1 if the current effect is the per-key custom effect (**verified**, with `0x0A = 21`) | `0x48D6A8` |
| `0x0A` | firmware effect code = **first** field of `LedOptN` (1..18; 21 self-define; 0 off). **Verified.** | `0x48D6B5` |
| `0x0B` | `StartGp` (default `0x20`) + custom group | `0x48D6C5` |
| `0x16` | written from an unnamed profile field; left untouched | `0x48D766` |
| `0x18` | sleep: `SleepHW[i]`, or 0 = never | `0x48D79B` |
| `0x38,0x39` | `FF FF` | `0x48D6C8` |
| `0x38+2c` | brightness for effect code `c` (`LightHW`, 0..9). **Verified**: keyed by the effect code, not the list position | `0x48D724` |
| `0x39+2c` | `SpeedHW<<4 \| colour`; colour = palette index 0..6, or 7 = colourful (`RandomVal`) | `0x48D717..0x48D71E` |
| `0x7E,0x7F` | `5A A5` | `0x48DF19` |

### Observed on hardware (wired, bcdDevice `0x1106`, 2026-12-03)

`--info` returned the expected model ID `03 00 00 00 00 CD` and this block:

```
00: 00 03 03 01 00 00 04 04 07 00 11 20 01 00 00 00
10: 00 00 01 00 04 01 00 FF 0A 00 00 02 01 00 01 01
20: 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
30: 00 00 00 00 00 00 00 00 FF FF 01 17 01 17 01 17   slots 1..18: 01 17
50: ...                         01 07 01 07 ...      slots 19..34: 01 07
70: ... 5A A5
```

Consistent with the static analysis, except that effect `0x11` (17) turned out to be
"Blossoming", not "Reaction" (see the code table below). `0x0B` = `0x20`,
`0x38..0x39` = `FF FF`, sleep `0x0A` = 300 s (`KB.ini SleepTime=300`), and the trailer is present.
Bytes `0x01..0x08`, `0x12..0x17`, `0x1B..0x1F` are still unnamed.

### Verified on hardware

* **Effect code.** Byte `0x0A` holds the first field of `LedOptN`, and both the per-effect
  table (`0x38 + 2*code`) and the colour table (entry `21*code`) use the same code. Evidence:
  swapping brightness bytes of codes 2 and 3 flipped bright/dim; code 17 ran by itself
  (Blossoming, not the key-reactive Reaction); code 12 lit only pressed keys, in a custom green
  written to colour entry 12. An earlier analysis that keyed everything by the *second* field was wrong.
* **Colour table.** Entry `21*code`, palette slot 0, RGB order: Fixed on (code 1) showed the
  custom blue; Reaction (code 12) showed the custom green.
* **Sleep and debounce** (`0x18`, `0x03`): the keyboard keeps what is written (read back
  identical). The *effect* of debounce can't be observed by eye.
* **Stored per-key colours** (`0x06`): after writing `0x09=1`, `0x0A=21` and the three planes,
  the keys showed the saved pattern (all blue, WASD green).
* **Live frames** (below): a full-keyboard colour streamed from the app.

### Effect codes (`KB.ini LedOptN`, first field)

| code | effect | | code | effect |
|---|---|---|---|---|
| 1 | Fixed on | | 11 | Neon stream |
| 2 | Respire (breathing) | | 12 | Reaction (key-reactive) |
| 3 | Rainbow | | 13 | Sine wave |
| 4 | Flash away | | 14 | Retinue scanning (hidden) |
| 5 | Raindrops | | 15 | Rotating windmill |
| 6 | Rainbow wheel (hidden) | | 16 | Colorful waterfall |
| 7 | Ripples shining | | 17 | Blossoming |
| 8 | Stars twinkle | | 18 | Rotating storm (hidden) |
| 9 | Shadow disappear (hidden) | | 21 | Self-define (per-key) |
| 10 | Retro snake | | 0 | Off |

Codes 2, 3, 12 and 17 are verified by observation; the others come from the ini.

## Live lighting (cable): command `0x08`

A full frame is one feature report: header `06 08 00 00 01 00 7A 01` (one page, `0x017A` =
126 × 3 bytes), then **R,G,B interleaved per LED** (unlike the planar layout of `0x06`). The
keyboard shows the frame until about a second after the last one, then returns to its stored
effect, so the app re-sends at least every 400 ms. The reference project caps animation near
20 frames/s because faster rates starve key scanning. **Verified** on the wired keyboard.

### LED map

LED index = `6 * column + row`, row 0 at the top. This model uses the vendor `KB.ini` map
with 15 columns (**verified** by lighting LEDs 84..89 in different colours): Delete 85,
PgUp 86, PgDn 87, End 88, Right arrow 89. The knob sits at LED 84 (column 14, row 0); it
showed no light. The reference project's 16-column map (right column at LEDs 91..94) is for
the F75 variant without a knob.

## 2.4 GHz dongle (3554:FA09), live lighting only. Untested

From the reference project, not seen on this keyboard (no dongle was available): 20-byte
**output** reports `13 88 total seq len data[14] checksum` where `len = 0x10 + data bytes` and
the checksum is the byte sum of the first 19 bytes. Data is a stream of colour groups
`R G B count led…`; LEDs not listed go dark. Colours are quantised (four levels, coarser until
the frame fits six reports) and reports are 11 ms apart. **Settings are never written over the
dongle**: the reference project reports that radio writes bricked another F75, and this app
opens the dongle for live frames only.

## Effect colour table (`0x0A` / `0x8A`, 512 bytes)

Entry `n` (for `LedOpt n`) sits at `21*n`. It holds 7 RGB triplets, in byte order
`RGBIndex=0,1,2` (R,G,B). Entry 0 is unused. With `CRC=1` the table is padded to
512 bytes with `5A A5` at `0x1FE` (`0x48E218..0x48E274`). The UI stores the user's
colour in palette slot 0.

## Per-key RGB (`0x06` / `0x86`, sub = group 0)

Three planes of 126 bytes (R at 0, G at 126, B at 252, from `GameRGBIndex=0,1,2`),
indexed by each key's LED index (the last field of `KB.ini [KEY] Kn`). The payload is
`MatrixLen*3` = 384 bytes, so the last 6 bytes are padding (`0x48E2CA..0x48E462`).
It applies only while `LedOpt 19` (`GaoshouIndex=18`, firmware code 0) is active.

## Effects (`KB.ini LedOptN = code, other, speed, light, dir, random, color`)

Field 1 is the effect code (see above). Field 2 is not used by the firmware's tables; it was
mistaken for the code in an earlier version of these notes. Bits in `LedMask=0x22120` hide
`LedOpt` 6, 9, 14 and 18 from the vendor UI; the TUI hides them too unless you press `h`. See
`src/layout.rs` (generated) for the full table.

## Not implemented (not reversed far enough to be safe)

* Knob: the press is a remappable key (`K81`, "Wheel", LED 84) and rotation is probably fixed
  to volume in firmware. No separate setting for it exists in the driver files.
* Firmware update: the vendor tool downloads firmware and flashes it. No image or flashing
  protocol was found in the installer, and a bad flash can brick the keyboard.
* Music/audio lighting and typed-text macros from the reference project.
* Key remapping (`0x03`): entries go through a VK→HID conversion in `0x48D5D0`.
* Macros (`0x05`), real-time/music data (`0x08`), screen (`0x0B`), `0x0E`.
* Factory reset (`0x11`): its 1-byte argument comes from the caller and wasn't traced.
