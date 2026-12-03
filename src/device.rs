//! HID transport and the paged read/write sequence of `CDevG5KB::AccessData`.

use std::thread::sleep;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};

use crate::layout::{MATRIX_LEN, PASSWORD_F75};
use crate::protocol::*;

/// Raw feature-report access. `buf[0]` is always the report id.
pub trait Transport {
    fn set_feature(&mut self, buf: &[u8]) -> Result<()>;
    fn get_feature(&mut self, buf: &mut [u8]) -> Result<usize>;
}

#[derive(Debug, Clone)]
pub struct DeviceInfo {
    pub product: String,
    pub vid: u16,
    pub pid: u16,
    pub fw_bcd: u16,
}

impl DeviceInfo {
    pub fn connection(&self) -> &'static str {
        if (self.vid, self.pid) == (VID_DONGLE, PID_DONGLE) { "2.4 GHz dongle" } else { "USB" }
    }
}

/// Somewhere a live lighting frame can be sent: the cable or the 2.4 GHz dongle.
pub trait FrameSink {
    fn send_frame(&mut self, colors: &[Rgb; PLANE_LEN]) -> Result<()>;
}

pub struct Keyboard<T: Transport> {
    t: T,
    /// Delay before each report and between request/reply (driver: 20 ms).
    pace: Duration,
}

const RETRIES: usize = 3;
const RETRY_DELAY: Duration = Duration::from_millis(70);

impl<T: Transport> Keyboard<T> {
    pub fn new(t: T, pace: Duration) -> Self {
        Self { t, pace }
    }

    #[cfg(test)]
    pub fn transport(&self) -> &T {
        &self.t
    }

    pub fn into_transport(self) -> T {
        self.t
    }

    fn send(&mut self, report: &[u8]) -> Result<()> {
        let mut last = None;
        for attempt in 0..RETRIES {
            match self.t.set_feature(report) {
                Ok(()) => return Ok(()),
                Err(e) => last = Some(e),
            }
            if attempt + 1 < RETRIES {
                sleep(RETRY_DELAY);
            }
        }
        Err(last.unwrap()).context("SetFeature failed")
    }

    pub fn write(&mut self, command: u8, sub: u8, data: &[u8]) -> Result<()> {
        for r in write_reports(command, sub, data) {
            sleep(self.pace);
            self.send(&r)?;
        }
        Ok(())
    }

    pub fn read(&mut self, command: u8, sub: u8, len: usize) -> Result<Vec<u8>> {
        let mut out = Vec::with_capacity(len);
        for req in read_requests(command, sub, len) {
            sleep(self.pace);
            self.send(&req)?;
            sleep(self.pace);
            let mut buf = [0u8; REPORT_LEN];
            buf[0] = REPORT_ID;
            let n = self.t.get_feature(&mut buf).context("GetFeature failed")?;
            if n < HEADER_LEN {
                bail!("short feature reply ({n} bytes)");
            }
            let chunk = (len - out.len()).min(PAGE_LEN);
            out.extend_from_slice(&buf[HEADER_LEN..HEADER_LEN + chunk]);
        }
        Ok(out)
    }

    pub fn password(&mut self) -> Result<[u8; PASSWORD_LEN]> {
        let v = self.read(cmd::PASSWORD, PASSWORD_SUB, PASSWORD_LEN)?;
        Ok(v[..PASSWORD_LEN].try_into().unwrap())
    }

    /// Read the LED block, retrying like the driver until the trailer is present.
    pub fn led_block(&mut self) -> Result<LedBlock> {
        let mut last = None;
        for _ in 0..5 {
            let raw = self.read(cmd::LED, 0, LED_BLOCK_LEN)?;
            match LedBlock::parse(&raw) {
                Ok(b) => return Ok(b),
                Err(e) => last = Some(e),
            }
            sleep(Duration::from_millis(100));
        }
        Err(anyhow!("LED block invalid: {}", last.unwrap()))
    }

    pub fn write_led_block(&mut self, b: &LedBlock) -> Result<()> {
        self.write(cmd::LED, 0, b.bytes())
    }

    pub fn color_table_raw(&mut self) -> Result<Vec<u8>> {
        self.read(cmd::COLOR_TABLE, 0, COLOR_TABLE_LEN)
    }

    pub fn write_color_table(&mut self, t: &ColorTable) -> Result<()> {
        self.write(cmd::COLOR_TABLE, 0, t.bytes())
    }

    pub fn per_key(&mut self) -> Result<[Rgb; PLANE_LEN]> {
        let raw = self.read(cmd::PER_KEY_RGB, 0, MATRIX_LEN * 3)?;
        decode_per_key(&raw).ok_or_else(|| anyhow!("short per-key reply"))
    }

    pub fn write_per_key(&mut self, colors: &[Rgb; PLANE_LEN]) -> Result<()> {
        self.write(cmd::PER_KEY_RGB, 0, &encode_per_key(colors, MATRIX_LEN))
    }
}

impl<T: Transport> FrameSink for Keyboard<T> {
    /// One report, no pacing and no retry: a late frame is better than a queue of stale ones.
    fn send_frame(&mut self, colors: &[Rgb; PLANE_LEN]) -> Result<()> {
        self.t.set_feature(&direct_frame(colors)).context("sending live frame")
    }
}

pub fn model_name(password: &[u8; PASSWORD_LEN]) -> &'static str {
    match password {
        p if *p == PASSWORD_F75 => "AULA F75",
        [3, 0, 0, 0, 1, 0x91] => "AULA F75 KR",
        [3, 0, 0, 0, 0, 0xE1] => "AULA F75 Wired",
        _ => "unknown model",
    }
}

// ---------------------------------------------------------------- real hardware

pub struct HidTransport(hidapi::HidDevice);

impl Transport for HidTransport {
    fn set_feature(&mut self, buf: &[u8]) -> Result<()> {
        self.0.send_feature_report(buf).map_err(Into::into)
    }
    fn get_feature(&mut self, buf: &mut [u8]) -> Result<usize> {
        self.0.get_feature_report(buf).map_err(Into::into)
    }
}

fn hid_api() -> Result<hidapi::HidApi> {
    let api = hidapi::HidApi::new().context("initialising hidapi")?;
    #[cfg(target_os = "macos")]
    api.set_open_exclusive(false);
    Ok(api)
}

/// One HID interface of a keyboard or dongle, as the OS enumerates it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidIface {
    pub vid: u16,
    pub pid: u16,
    pub interface: i32,
    pub usage_page: u16,
    pub usage: u16,
    pub path: String,
}

/// List every HID interface of the F75 and its dongle (for `--devices`).
pub fn list_interfaces() -> Result<Vec<HidIface>> {
    let api = hid_api()?;
    Ok(api
        .device_list()
        .filter(|d| [(VID_WIRED, PID_WIRED), (VID_DONGLE, PID_DONGLE)].contains(&(d.vendor_id(), d.product_id())))
        .map(|d| HidIface {
            vid: d.vendor_id(),
            pid: d.product_id(),
            interface: d.interface_number(),
            usage_page: d.usage_page(),
            usage: d.usage(),
            path: d.path().to_string_lossy().into_owned(),
        })
        .collect())
}

/// Order the interfaces worth trying for the vendor settings collection: an exact usage match
/// first, then (because Linux's hidraw reports only the first collection of an interface, which
/// is the plain keyboard) every other interface, lowest number first. A wrong one just refuses
/// the model-id read and is skipped.
pub fn vendor_candidates(ifaces: &[HidIface]) -> Vec<usize> {
    let exact = |i: &HidIface| i.usage_page == USAGE_PAGE && i.usage == USAGE;
    let mut order: Vec<usize> = (0..ifaces.len()).collect();
    order.sort_by_key(|&n| (!exact(&ifaces[n]), ifaces[n].interface));
    order
}

/// Find and open the F75 vendor collection over the USB cable (usage page 0xFF00, usage 1).
/// Settings are only ever read or written through this link.
pub fn open() -> Result<(Keyboard<HidTransport>, DeviceInfo)> {
    let api = hid_api()?;
    let devices: Vec<_> = api.device_list().filter(|d| (d.vendor_id(), d.product_id()) == (VID_WIRED, PID_WIRED)).collect();
    if devices.is_empty() {
        bail!("no AULA F75 found on USB (looked for 258A:010C)");
    }
    let ifaces: Vec<HidIface> = devices
        .iter()
        .map(|d| HidIface {
            vid: d.vendor_id(),
            pid: d.product_id(),
            interface: d.interface_number(),
            usage_page: d.usage_page(),
            usage: d.usage(),
            path: d.path().to_string_lossy().into_owned(),
        })
        .collect();
    let mut open_error = None;
    for n in vendor_candidates(&ifaces) {
        let d = devices[n];
        let dev = match d.open_device(&api) {
            Ok(dev) => dev,
            Err(e) => {
                open_error.get_or_insert(e);
                continue;
            }
        };
        let mut kb = Keyboard::new(HidTransport(dev), Duration::from_millis(20));
        // Confirm this interface really is the settings channel: it must answer the model-id read.
        if kb.password().is_ok() {
            let info = DeviceInfo {
                product: d.product_string().unwrap_or("AULA F75").to_string(),
                vid: d.vendor_id(),
                pid: d.product_id(),
                fw_bcd: d.release_number(),
            };
            return Ok((kb, info));
        }
    }
    Err(no_access(open_error.map(|e| e.to_string())))
}

/// Why no interface could be used, with the fix for this platform.
fn no_access(open_error: Option<String>) -> anyhow::Error {
    #[cfg(target_os = "macos")]
    if let Some(msg) = macos::explain_open_failure() {
        return anyhow!(msg);
    }
    #[cfg(target_os = "linux")]
    if let Some(e) = &open_error {
        return anyhow!(
            "can't open the keyboard's /dev/hidraw device ({e}). Install the udev rule from contrib/99-aula-f75.rules \
             (see the README), replug the keyboard, and try again"
        );
    }
    match open_error {
        Some(e) => anyhow!("opening the vendor HID interface failed: {e}"),
        None => anyhow!("the keyboard is connected but none of its HID interfaces answered; press FN+W to switch it to Windows mode"),
    }
}

/// Live lighting through the 2.4 GHz dongle: 20-byte output reports, nothing else.
pub struct RadioLink {
    dev: hidapi::HidDevice,
    last: Vec<[u8; DONGLE_REPORT_LEN]>,
    last_sent: Option<Instant>,
}

/// The radio link is slow and the keyboard drops back to its own effect quickly, so an
/// unchanged frame is still repeated at this interval.
const RADIO_REFRESH: Duration = Duration::from_millis(250);
/// The vendor driver leaves about 11 ms between the reports of one frame.
const RADIO_GAP: Duration = Duration::from_millis(11);

impl FrameSink for RadioLink {
    fn send_frame(&mut self, colors: &[Rgb; PLANE_LEN]) -> Result<()> {
        let reports = dongle_reports(colors);
        if reports == self.last && self.last_sent.is_some_and(|t| t.elapsed() < RADIO_REFRESH) {
            return Ok(());
        }
        for (n, r) in reports.iter().enumerate() {
            if n > 0 {
                sleep(RADIO_GAP);
            }
            self.dev.write(r).context("writing to the dongle")?;
        }
        self.last = reports;
        self.last_sent = Some(Instant::now());
        Ok(())
    }
}

/// Open the dongle's vendor interface. The dongle exposes several interfaces and hidapi can't
/// report which accepts 20-byte output reports, so each vendor-page interface is tried with a
/// dark frame until one accepts it. Untested on hardware.
pub fn open_radio() -> Result<(RadioLink, DeviceInfo)> {
    let api = hid_api()?;
    let mut candidates: Vec<_> = api.device_list().filter(|d| (d.vendor_id(), d.product_id()) == (VID_DONGLE, PID_DONGLE)).collect();
    if candidates.is_empty() {
        bail!("no 2.4 GHz dongle found (looked for 3554:FA09)");
    }
    // Vendor-page interfaces first; hidraw (Linux) can't tell the interfaces apart, so try all.
    candidates.sort_by_key(|d| (d.usage_page() < USAGE_PAGE, d.interface_number()));
    let dark = dongle_reports(&[Rgb::default(); PLANE_LEN]);
    let mut open_error = None;
    for d in &candidates {
        let dev = match d.open_device(&api) {
            Ok(dev) => dev,
            Err(e) => {
                open_error.get_or_insert(e.to_string());
                continue;
            }
        };
        if dark.iter().all(|r| dev.write(r).is_ok()) {
            let info = DeviceInfo {
                product: d.product_string().unwrap_or("AULA F75 dongle").to_string(),
                vid: d.vendor_id(),
                pid: d.product_id(),
                fw_bcd: d.release_number(),
            };
            return Ok((RadioLink { dev, last: dark, last_sent: Some(Instant::now()) }, info));
        }
    }
    Err(no_access(open_error).context("the dongle's vendor interface didn't accept a lighting report"))
}

/// The F75 puts its vendor collection on the same USB interface as a keyboard
/// collection, so macOS gates opening it behind Input Monitoring (TCC).
#[cfg(target_os = "macos")]
mod macos {
    const LISTEN_EVENT: u32 = 1; // kIOHIDRequestTypeListenEvent
    const GRANTED: u32 = 0; // kIOHIDAccessTypeGranted

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOHIDCheckAccess(request: u32) -> u32;
        fn IOHIDRequestAccess(request: u32) -> bool;
    }

    /// If missing Input Monitoring explains the failure, ask macOS for it (this shows
    /// the system prompt once and adds the terminal app to the list) and say how to finish.
    pub fn explain_open_failure() -> Option<String> {
        // SAFETY: plain IOKit calls with a constant argument; no pointers involved.
        if unsafe { IOHIDCheckAccess(LISTEN_EVENT) } == GRANTED {
            return None;
        }
        unsafe { IOHIDRequestAccess(LISTEN_EVENT) };
        Some(
            "macOS blocked access to the keyboard's settings interface. Allow your terminal app under \
             System Settings › Privacy & Security › Input Monitoring, then quit and reopen the terminal"
                .into(),
        )
    }
}

// ---------------------------------------------------------------- simulator

/// In-memory keyboard that answers like the firmware is expected to. Used by
/// `--demo` and the tests; it records every report it receives.
pub struct MockTransport {
    pub led: Vec<u8>,
    pub colors: Vec<u8>,
    pub per_key: Vec<u8>,
    pub sent: Vec<Vec<u8>>,
    pending: Option<[u8; HEADER_LEN]>,
    staged: Vec<u8>,
}

impl Default for MockTransport {
    fn default() -> Self {
        let mut led = vec![0u8; LED_BLOCK_LEN];
        led[0x0A] = 1;
        led[0x38 + 2] = 9;
        led[0x39 + 2] = 0x20;
        led[0x7E..].copy_from_slice(&MAGIC);
        let colors = ColorTable::from_device_or_default(None, crate::layout::EFFECTS.iter().filter_map(EffectSpec::table_key)).bytes().to_vec();
        Self { led, colors, per_key: vec![0x40; MATRIX_LEN * 3], sent: vec![], pending: None, staged: vec![] }
    }
}

impl MockTransport {
    fn store(&mut self, command: u8) -> Option<&mut Vec<u8>> {
        match command & !READ_FLAG {
            cmd::LED => Some(&mut self.led),
            cmd::COLOR_TABLE => Some(&mut self.colors),
            cmd::PER_KEY_RGB => Some(&mut self.per_key),
            _ => None,
        }
    }
}

impl Transport for MockTransport {
    fn set_feature(&mut self, buf: &[u8]) -> Result<()> {
        if buf.len() != REPORT_LEN || buf[0] != REPORT_ID {
            bail!("bad report");
        }
        self.sent.push(buf.to_vec());
        let hdr: [u8; HEADER_LEN] = buf[..HEADER_LEN].try_into().unwrap();
        if hdr[1] & READ_FLAG != 0 {
            self.pending = Some(hdr);
            return Ok(());
        }
        let (total, page, len) = (hdr[4] as usize, hdr[5] as usize, u16::from_le_bytes([hdr[6], hdr[7]]) as usize);
        if page == 0 {
            self.staged.clear();
        }
        self.staged.extend_from_slice(&buf[HEADER_LEN..HEADER_LEN + len]);
        if page + 1 == total {
            let data = std::mem::take(&mut self.staged);
            if let Some(s) = self.store(hdr[1]) {
                s[..data.len()].copy_from_slice(&data);
            }
        }
        Ok(())
    }

    fn get_feature(&mut self, buf: &mut [u8]) -> Result<usize> {
        let hdr = self.pending.take().ok_or_else(|| anyhow!("GetFeature without request"))?;
        buf[..HEADER_LEN].copy_from_slice(&hdr);
        let (page, len) = (hdr[5] as usize, u16::from_le_bytes([hdr[6], hdr[7]]) as usize);
        let src: Vec<u8> = match hdr[1] & !READ_FLAG {
            cmd::PASSWORD => PASSWORD_F75.to_vec(),
            c => self.store(c).cloned().unwrap_or_default(),
        };
        let start = page * PAGE_LEN;
        for i in 0..len {
            buf[HEADER_LEN + i] = src.get(start + i).copied().unwrap_or(0);
        }
        Ok(REPORT_LEN)
    }
}

pub fn demo() -> (Keyboard<MockTransport>, DeviceInfo) {
    let info = DeviceInfo { product: "AULA F75 (simulated)".into(), vid: VID_WIRED, pid: PID_WIRED, fw_bcd: 0x0200 };
    (Keyboard::new(MockTransport::default(), Duration::ZERO), info)
}

#[cfg(test)]
mod tests {
    fn iface(interface: i32, usage_page: u16, usage: u16) -> HidIface {
        HidIface { vid: VID_WIRED, pid: PID_WIRED, interface, usage_page, usage, path: format!("/dev/hidraw{interface}") }
    }

    #[test]
    fn vendor_collection_is_tried_first_when_the_os_reports_it() {
        let list = [iface(0, 1, 6), iface(1, 1, 6), iface(1, 0xFF00, 1)];
        assert_eq!(vendor_candidates(&list), vec![2, 0, 1]);
    }

    #[test]
    fn hidraw_style_listing_falls_back_to_every_interface_in_order() {
        // Linux shows one node per interface, reporting only its first collection
        let list = [iface(1, 1, 0x80), iface(0, 1, 6)];
        assert_eq!(vendor_candidates(&list), vec![1, 0]);
    }

    use super::*;

    #[test]
    fn password_identifies_model() {
        let (mut kb, _) = demo();
        let p = kb.password().unwrap();
        assert_eq!(model_name(&p), "AULA F75");
        let req = &kb.transport().sent[0];
        assert_eq!(&req[..8], &[0x06, 0x82, 0x01, 0x00, 0x01, 0x00, 0x06, 0x00]);
    }

    #[test]
    fn led_roundtrip_preserves_unknown_bytes() {
        let (mut kb, _) = demo();
        kb.t.led[0x16] = 0x77;
        let mut b = kb.led_block().unwrap();
        b.set_debounce(3);
        kb.write_led_block(&b).unwrap();
        assert_eq!(kb.t.led[0x03], 3);
        assert_eq!(kb.t.led[0x16], 0x77, "untouched field kept");
        let w = kb.transport().sent.last().unwrap();
        assert_eq!(&w[..8], &[0x06, 0x04, 0x00, 0x00, 0x01, 0x00, 0x80, 0x00]);
    }

    #[test]
    fn invalid_led_block_is_rejected() {
        let (mut kb, _) = demo();
        kb.t.led[0x7E] = 0;
        assert!(kb.led_block().is_err());
        assert!(kb.transport().sent.iter().all(|r| r[1] & READ_FLAG != 0), "nothing written");
    }

    #[test]
    fn per_key_and_colors_roundtrip() {
        let (mut kb, _) = demo();
        let mut c = [Rgb::default(); PLANE_LEN];
        c[5] = Rgb(9, 8, 7);
        kb.write_per_key(&c).unwrap();
        assert_eq!(kb.per_key().unwrap()[5], Rgb(9, 8, 7));
        let mut t = ColorTable::from_device_or_default(Some(&kb.color_table_raw().unwrap()), 1..=3);
        t.set(2, 0, Rgb(1, 1, 1));
        kb.write_color_table(&t).unwrap();
        let back = ColorTable::from_device_or_default(Some(&kb.color_table_raw().unwrap()), 1..=3);
        assert_eq!(back.get(2, 0), Some(Rgb(1, 1, 1)));
    }

    #[test]
    fn live_frame_is_one_unretried_direct_report() {
        let (mut kb, _) = demo();
        let mut c = [Rgb::default(); PLANE_LEN];
        c[3] = Rgb(10, 20, 30);
        kb.send_frame(&c).unwrap();
        let sent = &kb.transport().sent;
        assert_eq!(sent.len(), 1);
        assert_eq!(&sent[0][..8], &[0x06, 0x08, 0, 0, 1, 0, 0x7A, 0x01]);
        assert_eq!(&sent[0][8 + 9..8 + 12], &[10, 20, 30]);
    }
}
