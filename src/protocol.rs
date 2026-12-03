//! Wire format of the AULA F75 vendor HID interface (`CDevG5KB` in the Windows
//! driver). Pure data: no I/O here. See `docs/PROTOCOL.md` for the evidence.

pub const VID_WIRED: u16 = 0x258A;
pub const PID_WIRED: u16 = 0x010C;
pub const VID_DONGLE: u16 = 0x3554;
pub const PID_DONGLE: u16 = 0xFA09;
pub const USAGE_PAGE: u16 = 0xFF00;
pub const USAGE: u16 = 0x0001;

pub const REPORT_ID: u8 = 0x06;
pub const REPORT_LEN: usize = 520;
pub const HEADER_LEN: usize = 8;
pub const PAGE_LEN: usize = REPORT_LEN - HEADER_LEN; // 512
pub const READ_FLAG: u8 = 0x80;

/// Trailer the firmware places at the end of validated blocks.
pub const MAGIC: [u8; 2] = [0x5A, 0xA5];

pub mod cmd {
    pub const PASSWORD: u8 = 0x02;
    pub const LED: u8 = 0x04;
    pub const PER_KEY_RGB: u8 = 0x06;
    pub const COLOR_TABLE: u8 = 0x0A;
}

pub const PASSWORD_SUB: u8 = 1;
pub const PASSWORD_LEN: usize = 6;

/// Static description of one lighting effect (`KB.ini LedOptN`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectSpec {
    /// The `N` in `LedOptN`: the vendor UI's list position (identity only).
    pub slot: u8,
    pub name: &'static str,
    /// Firmware effect code (first field of `LedOptN`): written to LED block byte `0x0A`
    /// and the key of the per-effect tables. 21 = self-define (per-key), 0 = off.
    pub code: u8,
    pub has_speed: bool,
    pub has_brightness: bool,
    pub has_colorful: bool,
    pub has_color: bool,
    /// Hidden by `LedMask` in the vendor UI.
    pub hidden: bool,
}

impl EffectSpec {
    /// Key of this effect's entry in the LED block's per-effect table and the colour
    /// table: the effect code itself (confirmed on hardware). "Off" has no entry.
    pub fn table_key(&self) -> Option<u8> {
        (self.code != 0).then_some(self.code)
    }
}

/// Number of pages needed for `len` payload bytes.
pub fn page_count(len: usize) -> usize {
    len.div_ceil(PAGE_LEN)
}

/// Build one 520-byte feature report. `chunk` is this page's payload (≤ 512 bytes);
/// pass an empty slice for a read request.
pub fn build_report(command: u8, sub: u8, total_pages: usize, page: usize, chunk_len: usize, chunk: &[u8]) -> [u8; REPORT_LEN] {
    assert!(chunk_len <= PAGE_LEN && chunk.len() <= PAGE_LEN);
    assert!(total_pages <= u8::MAX as usize && page < total_pages.max(1));
    let mut r = [0u8; REPORT_LEN];
    r[0] = REPORT_ID;
    r[1] = command;
    r[2] = sub;
    r[3] = 0;
    r[4] = total_pages as u8;
    r[5] = page as u8;
    r[6..8].copy_from_slice(&(chunk_len as u16).to_le_bytes());
    r[HEADER_LEN..HEADER_LEN + chunk.len()].copy_from_slice(chunk);
    r
}

/// Split `data` into the sequence of write reports `AccessData` sends.
pub fn write_reports(command: u8, sub: u8, data: &[u8]) -> Vec<[u8; REPORT_LEN]> {
    let total = page_count(data.len());
    data.chunks(PAGE_LEN)
        .enumerate()
        .map(|(i, c)| build_report(command, sub, total, i, c.len(), c))
        .collect()
}

/// Read-request reports for `len` bytes; one per page.
pub fn read_requests(command: u8, sub: u8, len: usize) -> Vec<[u8; REPORT_LEN]> {
    let total = page_count(len);
    (0..total)
        .map(|i| build_report(command | READ_FLAG, sub, total, i, (len - i * PAGE_LEN).min(PAGE_LEN), &[]))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub const WHITE: Rgb = Rgb(255, 255, 255);
    pub fn hex(self) -> String {
        format!("{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }
    pub fn parse_hex(s: &str) -> Option<Rgb> {
        let s = s.trim().trim_start_matches('#');
        if s.len() != 6 || !s.is_ascii() {
            return None;
        }
        let v = u32::from_str_radix(s, 16).ok()?;
        Some(Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
    }
}

/// Default palette (the driver's built-in 7 colours, `0x411D34`).
pub const PALETTE: [(&str, Rgb); 7] = [
    ("Red", Rgb(255, 0, 0)),
    ("Green", Rgb(0, 255, 0)),
    ("Blue", Rgb(0, 0, 255)),
    ("Yellow", Rgb(255, 255, 0)),
    ("Magenta", Rgb(255, 0, 255)),
    ("Cyan", Rgb(0, 255, 255)),
    ("White", Rgb(255, 255, 255)),
];

/// Colour nibble value meaning "colourful / random" (`RandomVal`, default 7).
pub const COLORFUL: u8 = 7;
/// Default `StartGp` written to LED block byte `0x0B`.
pub const START_GP: u8 = 0x20;

pub const LED_BLOCK_LEN: usize = 128;

#[derive(Debug, PartialEq, Eq)]
pub enum BlockError {
    Length(usize),
    Magic([u8; 2]),
}

impl std::fmt::Display for BlockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BlockError::Length(n) => write!(f, "expected {LED_BLOCK_LEN} bytes, got {n}"),
            BlockError::Magic(m) => write!(f, "missing 5A A5 trailer (got {:02X} {:02X})", m[0], m[1]),
        }
    }
}

/// Per-effect values stored in the LED block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotSettings {
    pub brightness: u8,
    pub speed: u8,
    /// Palette index 0..6, or `COLORFUL`.
    pub color: u8,
}

/// The 128-byte lighting block. Only constructed from a device read that carried
/// the trailer, so writing it back never fabricates unknown fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedBlock([u8; LED_BLOCK_LEN]);

impl LedBlock {
    const DEBOUNCE: usize = 0x03;
    const CUSTOM_FLAG: usize = 0x09;
    const EFFECT: usize = 0x0A;
    const GROUP: usize = 0x0B;
    const SLEEP: usize = 0x18;
    const SLOT_BASE: usize = 0x38;

    pub fn parse(bytes: &[u8]) -> Result<Self, BlockError> {
        let arr: [u8; LED_BLOCK_LEN] = bytes.get(..LED_BLOCK_LEN).and_then(|b| b.try_into().ok()).ok_or(BlockError::Length(bytes.len()))?;
        let tail = [arr[0x7E], arr[0x7F]];
        if tail != MAGIC {
            return Err(BlockError::Magic(tail));
        }
        Ok(Self(arr))
    }

    pub fn bytes(&self) -> &[u8; LED_BLOCK_LEN] {
        &self.0
    }

    /// Offset of the `(brightness, speed<<4|colour)` pair for effect `code`.
    fn slot_off(code: u8) -> Option<usize> {
        let off = Self::SLOT_BASE + 2 * code as usize;
        (code >= 1 && off + 1 < 0x7E).then_some(off)
    }

    pub fn effect_code(&self) -> u8 {
        self.0[Self::EFFECT]
    }

    /// Settings stored for effect `code`.
    pub fn slot(&self, code: u8) -> Option<SlotSettings> {
        let o = Self::slot_off(code)?;
        Some(SlotSettings { brightness: self.0[o], speed: self.0[o + 1] >> 4, color: self.0[o + 1] & 0x0F })
    }

    /// Store settings for effect `code`; false if it has no entry.
    pub fn set_slot(&mut self, code: u8, s: SlotSettings) -> bool {
        let Some(o) = Self::slot_off(code) else { return false };
        self.0[o] = s.brightness;
        self.0[o + 1] = (s.speed << 4) | (s.color & 0x0F);
        true
    }

    /// Select `effect` the way `0x48D680` does.
    pub fn select_effect(&mut self, effect: &EffectSpec, custom_slot: u8) {
        self.0[Self::CUSTOM_FLAG] = u8::from(effect.slot == custom_slot);
        self.0[Self::EFFECT] = effect.code;
        self.0[Self::GROUP] = START_GP;
        self.0[Self::SLOT_BASE] = 0xFF;
        self.0[Self::SLOT_BASE + 1] = 0xFF;
    }

    pub fn debounce(&self) -> u8 {
        self.0[Self::DEBOUNCE]
    }
    pub fn set_debounce(&mut self, v: u8) {
        self.0[Self::DEBOUNCE] = v;
    }
    /// Raw sleep value: `SleepHW` entry, or 0 for never.
    pub fn sleep_hw(&self) -> u8 {
        self.0[Self::SLEEP]
    }
    pub fn set_sleep_hw(&mut self, v: u8) {
        self.0[Self::SLEEP] = v;
    }

    /// Patch one raw byte for protocol experiments (`--poke`). Only the effect byte
    /// and the per-effect table may change, as in the reference project's whitelist.
    pub fn poke(&mut self, off: usize, v: u8) -> Result<(), String> {
        if off == Self::EFFECT || (Self::SLOT_BASE..0x7E).contains(&off) {
            self.0[off] = v;
            Ok(())
        } else {
            Err(format!("refusing to write byte {off:#04X} of the lighting block"))
        }
    }
}

pub const COLOR_TABLE_LEN: usize = 512;
const COLOR_ENTRY: usize = 21;

/// The effect colour table: 7 RGB colours per effect slot, padded to 512 bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorTable([u8; COLOR_TABLE_LEN]);

impl ColorTable {
    /// Use the device copy if it carries the trailer; otherwise start from the
    /// driver defaults for `entries`, which is what the vendor driver always sends.
    pub fn from_device_or_default(bytes: Option<&[u8]>, entries: impl Iterator<Item = u8>) -> Self {
        if let Some(b) = bytes
            && b.len() >= COLOR_TABLE_LEN
            && b[COLOR_TABLE_LEN - 2..COLOR_TABLE_LEN] == MAGIC
        {
            let mut t = [0u8; COLOR_TABLE_LEN];
            t.copy_from_slice(&b[..COLOR_TABLE_LEN]);
            return Self(t);
        }
        let mut t = Self([0u8; COLOR_TABLE_LEN]);
        for entry in entries {
            for (i, (_, c)) in PALETTE.iter().enumerate() {
                t.set(entry, i, *c);
            }
        }
        t.0[COLOR_TABLE_LEN - 2..].copy_from_slice(&MAGIC);
        t
    }

    fn off(entry: u8, idx: usize) -> Option<usize> {
        let o = COLOR_ENTRY * entry as usize + 3 * idx;
        (idx < 7 && o + 3 <= COLOR_TABLE_LEN - 2).then_some(o)
    }

    pub fn get(&self, entry: u8, idx: usize) -> Option<Rgb> {
        let o = Self::off(entry, idx)?;
        Some(Rgb(self.0[o], self.0[o + 1], self.0[o + 2]))
    }

    /// Store a colour; false if the table has no such entry.
    pub fn set(&mut self, entry: u8, idx: usize, c: Rgb) -> bool {
        let Some(o) = Self::off(entry, idx) else { return false };
        self.0[o..o + 3].copy_from_slice(&[c.0, c.1, c.2]);
        true
    }

    pub fn bytes(&self) -> &[u8; COLOR_TABLE_LEN] {
        &self.0
    }
}

pub const PLANE_LEN: usize = 126;

/// Encode per-key colours (indexed by LED index) into the `0x06` payload.
pub fn encode_per_key(colors: &[Rgb; PLANE_LEN], matrix_len: usize) -> Vec<u8> {
    let mut out = vec![0u8; (matrix_len * 3).max(PLANE_LEN * 3)];
    for (i, c) in colors.iter().enumerate() {
        out[i] = c.0;
        out[PLANE_LEN + i] = c.1;
        out[2 * PLANE_LEN + i] = c.2;
    }
    out
}

pub fn decode_per_key(bytes: &[u8]) -> Option<[Rgb; PLANE_LEN]> {
    if bytes.len() < PLANE_LEN * 3 {
        return None;
    }
    Some(std::array::from_fn(|i| Rgb(bytes[i], bytes[PLANE_LEN + i], bytes[2 * PLANE_LEN + i])))
}

// ---------------------------------------------------------------- live lighting
//
// Host-driven lighting. The wired keyboard takes a full frame as command 0x08 (the
// driver's "RealData"), with colours interleaved R,G,B per LED. It falls back to its
// stored effect about a second after the last frame. Layout and timing follow the
// open-source "AULA F75 Mac Driver" (Itzadetunji/aula-f75-mac-driver), which found them
// by reading the keyboard; the command number matches the driver's `SetRealData`.

pub const DIRECT_CMD: u8 = 0x08;

/// A 520-byte feature report that paints every LED once.
pub fn direct_frame(colors: &[Rgb; PLANE_LEN]) -> [u8; REPORT_LEN] {
    let mut b = [0u8; REPORT_LEN];
    b[0] = REPORT_ID;
    b[1] = DIRECT_CMD;
    b[4] = 1; // one page
    let len = (PLANE_LEN * 3) as u16;
    b[6..8].copy_from_slice(&len.to_le_bytes());
    for (i, c) in colors.iter().enumerate() {
        b[HEADER_LEN + i * 3..HEADER_LEN + i * 3 + 3].copy_from_slice(&[c.0, c.1, c.2]);
    }
    b
}

// 2.4 GHz dongle: 20-byte output reports `13 88 total seq len data[14] checksum`. The data
// is a stream of colour groups `R G B count led..`; LEDs not listed go dark. Only live
// lighting goes over the radio: settings writes over it are reported to have bricked an F75.

pub const DONGLE_REPORT_ID: u8 = 0x13;
pub const DONGLE_REPORT_LEN: usize = 20;
const DONGLE_CMD: u8 = 0x88;
const DONGLE_DATA_OFFSET: usize = 5;
const DONGLE_DATA_PER_REPORT: usize = 14;
const DONGLE_MAX_REPORTS: usize = 6;

/// Quantise colours (coarser until the frame fits in six reports) and pack them into
/// dongle reports, as the vendor driver does with its own four-level palette.
pub fn dongle_reports(colors: &[Rgb; PLANE_LEN]) -> Vec<[u8; DONGLE_REPORT_LEN]> {
    use std::collections::BTreeMap;
    let max_bytes = DONGLE_MAX_REPORTS * DONGLE_DATA_PER_REPORT;
    let mut step = 85u32;
    let data = loop {
        let mut groups: BTreeMap<[u8; 3], Vec<u8>> = BTreeMap::new();
        for (led, c) in colors.iter().enumerate() {
            let rgb = [c.0, c.1, c.2];
            if rgb == [0, 0, 0] {
                continue;
            }
            let mut q = rgb.map(|v| ((v as u32 + step / 2) / step * step).min(255) as u8);
            if q == [0, 0, 0] {
                // A dim key must not round to black or it would vanish.
                let top = *rgb.iter().max().unwrap();
                q = rgb.map(|v| if v == top { step.min(255) as u8 } else { 0 });
            }
            groups.entry(q).or_default().push(led as u8);
        }
        // An all-dark frame still needs one entry: every LED left out goes dark.
        if groups.is_empty() {
            groups.insert([0, 0, 0], vec![0]);
        }
        let mut sorted: Vec<_> = groups.into_iter().collect();
        sorted.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(&b.0)));
        let data: Vec<u8> = sorted.iter().flat_map(|(rgb, leds)| rgb.iter().copied().chain([leds.len() as u8]).chain(leds.iter().copied())).collect();
        if data.len() <= max_bytes || step >= 256 {
            break data;
        }
        step *= 2;
    };
    let chunks: Vec<&[u8]> = data[..data.len().min(max_bytes)].chunks(DONGLE_DATA_PER_REPORT).collect();
    chunks
        .iter()
        .enumerate()
        .map(|(seq, chunk)| {
            let mut r = [0u8; DONGLE_REPORT_LEN];
            r[0] = DONGLE_REPORT_ID;
            r[1] = DONGLE_CMD;
            r[2] = chunks.len() as u8;
            r[3] = seq as u8;
            r[4] = 0x10 + chunk.len() as u8;
            r[DONGLE_DATA_OFFSET..DONGLE_DATA_OFFSET + chunk.len()].copy_from_slice(chunk);
            r[19] = r[..19].iter().fold(0u8, |a, b| a.wrapping_add(*b));
            r
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block_with_magic() -> Vec<u8> {
        let mut b = vec![0u8; LED_BLOCK_LEN];
        b[0x7E] = 0x5A;
        b[0x7F] = 0xA5;
        b
    }

    #[test]
    fn header_matches_access_data() {
        let r = build_report(0x04, 0, 1, 0, 128, &[0xAB; 128]);
        assert_eq!(&r[..8], &[0x06, 0x04, 0x00, 0x00, 0x01, 0x00, 0x80, 0x00]);
        assert_eq!(r[8], 0xAB);
        assert_eq!(r.len(), 520);
    }

    #[test]
    fn read_request_sets_flag_and_length() {
        let r = read_requests(cmd::PASSWORD, PASSWORD_SUB, PASSWORD_LEN);
        assert_eq!(r.len(), 1);
        assert_eq!(&r[0][..8], &[0x06, 0x82, 0x01, 0x00, 0x01, 0x00, 0x06, 0x00]);
        assert!(r[0][8..].iter().all(|&b| b == 0));
    }

    #[test]
    fn multi_page_write_splits_at_512() {
        let data: Vec<u8> = (0..700u16).map(|i| i as u8).collect();
        let r = write_reports(0x0A, 0, &data);
        assert_eq!(r.len(), 2);
        assert_eq!(&r[0][4..8], &[2, 0, 0x00, 0x02]);
        assert_eq!(&r[1][4..8], &[2, 1, 188, 0]);
        assert_eq!(r[1][8], data[512]);
    }

    #[test]
    fn led_block_requires_trailer() {
        assert_eq!(LedBlock::parse(&[0u8; 128]), Err(BlockError::Magic([0, 0])));
        assert_eq!(LedBlock::parse(&[0u8; 10]), Err(BlockError::Length(10)));
        assert!(LedBlock::parse(&block_with_magic()).is_ok());
    }

    #[test]
    fn led_block_patch_layout() {
        let mut b = LedBlock::parse(&block_with_magic()).unwrap();
        let fx = EffectSpec { slot: 2, name: "Respire", code: 2, has_speed: true, has_brightness: true, has_colorful: true, has_color: true, hidden: false };
        b.select_effect(&fx, 19);
        assert!(b.set_slot(2, SlotSettings { brightness: 9, speed: 4, color: COLORFUL }));
        b.set_debounce(2);
        b.set_sleep_hw(10);
        let raw = b.bytes();
        assert_eq!((raw[0x09], raw[0x0A], raw[0x0B]), (0, 2, 0x20));
        assert_eq!((raw[0x38], raw[0x39]), (0xFF, 0xFF));
        // keyed by the effect code: 0x38 + 2*2
        assert_eq!((raw[0x3C], raw[0x3D]), (9, 0x47));
        assert_eq!((raw[0x3E], raw[0x3F]), (0, 0));
        assert_eq!((raw[0x03], raw[0x18]), (2, 10));
        assert_eq!((raw[0x7E], raw[0x7F]), (0x5A, 0xA5));
        assert_eq!(b.slot(2), Some(SlotSettings { brightness: 9, speed: 4, color: 7 }));
        assert_eq!(b.slot(0), None, "off has no entry");
        assert!(!b.set_slot(0, SlotSettings { brightness: 1, speed: 1, color: 1 }));
    }

    #[test]
    fn custom_effect_sets_flag() {
        let mut b = LedBlock::parse(&block_with_magic()).unwrap();
        let fx = EffectSpec { slot: 19, name: "Custom", code: 21, has_speed: false, has_brightness: false, has_colorful: false, has_color: false, hidden: false };
        b.select_effect(&fx, 19);
        assert_eq!((b.bytes()[0x09], b.bytes()[0x0A]), (1, 21));
    }

    #[test]
    fn color_table_layout_and_default() {
        let mut t = ColorTable::from_device_or_default(None, [1u8, 2].into_iter());
        assert_eq!(t.get(1, 0), Some(Rgb(255, 0, 0)));
        assert_eq!(t.get(2, 6), Some(Rgb::WHITE));
        assert_eq!(t.get(30, 0), None, "entries past the table are absent");
        assert!(!t.set(30, 0, Rgb::WHITE));
        assert_eq!(&t.bytes()[..21], &[0u8; 21], "entry 0 unused");
        assert_eq!(&t.bytes()[510..], &MAGIC);
        t.set(3, 0, Rgb(1, 2, 3));
        assert_eq!(&t.bytes()[63..66], &[1, 2, 3]);
    }

    #[test]
    fn color_table_prefers_device_copy() {
        let mut dev = vec![0u8; 512];
        dev[21] = 0x11;
        dev[510..].copy_from_slice(&MAGIC);
        let t = ColorTable::from_device_or_default(Some(&dev), [1u8].into_iter());
        assert_eq!(t.get(1, 0), Some(Rgb(0x11, 0, 0)));
    }

    #[test]
    fn per_key_planes_roundtrip() {
        let mut c = [Rgb::default(); PLANE_LEN];
        c[0] = Rgb(1, 2, 3);
        c[89] = Rgb(4, 5, 6);
        let enc = encode_per_key(&c, 128);
        assert_eq!(enc.len(), 384);
        assert_eq!((enc[0], enc[126], enc[252]), (1, 2, 3));
        assert_eq!((enc[89], enc[126 + 89], enc[252 + 89]), (4, 5, 6));
        assert_eq!(decode_per_key(&enc).unwrap(), c);
    }

    #[test]
    fn hex_roundtrip() {
        assert_eq!(Rgb::parse_hex("#0a93FF"), Some(Rgb(0x0A, 0x93, 0xFF)));
        assert_eq!(Rgb(0x0A, 0x93, 0xFF).hex(), "0A93FF");
        assert_eq!(Rgb::parse_hex("12345"), None);
        assert_eq!(Rgb::parse_hex("ééé"), None);
    }

    #[test]
    fn direct_frame_layout() {
        let mut c = [Rgb::default(); PLANE_LEN];
        c[0] = Rgb(1, 2, 3);
        c[125] = Rgb(7, 8, 9);
        let f = direct_frame(&c);
        assert_eq!(&f[..8], &[0x06, 0x08, 0, 0, 1, 0, 0x7A, 0x01]);
        assert_eq!(&f[8..11], &[1, 2, 3], "colours are interleaved per LED");
        assert_eq!(&f[8 + 125 * 3..8 + 125 * 3 + 3], &[7, 8, 9]);
        assert_eq!(f.len(), 520);
    }

    #[test]
    fn dongle_dark_frame_is_one_black_key() {
        let r = dongle_reports(&[Rgb::default(); PLANE_LEN]);
        assert_eq!(r.len(), 1);
        assert_eq!(&r[0][..10], &[0x13, 0x88, 1, 0, 0x10 + 5, 0, 0, 0, 1, 0]);
        assert_eq!(r[0][19], r[0][..19].iter().fold(0u8, |a, b| a.wrapping_add(*b)));
    }

    #[test]
    fn dongle_groups_leds_by_colour() {
        let mut c = [Rgb::default(); PLANE_LEN];
        for led in [3, 4, 5] {
            c[led] = Rgb(255, 0, 0);
        }
        c[9] = Rgb(0, 0, 255);
        let r = dongle_reports(&c);
        assert_eq!(r.len(), 1);
        // red x3 (largest group first), then blue x1
        assert_eq!(&r[0][5..5 + 12], &[255, 0, 0, 3, 3, 4, 5, 0, 0, 255, 1, 9]);
        assert_eq!(r[0][4], 0x10 + 12);
    }

    #[test]
    fn dongle_busy_frame_fits_six_reports() {
        // 126 distinct colours force coarser quantisation until the frame fits.
        let c: [Rgb; PLANE_LEN] = std::array::from_fn(|i| Rgb((i * 2) as u8, (255 - i * 2) as u8, (i * 7 % 256) as u8));
        let r = dongle_reports(&c);
        assert!(!r.is_empty() && r.len() <= 6, "{} reports", r.len());
        assert!(r.iter().all(|x| x[2] as usize == r.len()));
        assert!(r.iter().enumerate().all(|(i, x)| x[3] as usize == i));
    }
}
