//! The MCHOSE feature-report protocol. See PROTOCOL.md for where every
//! constant comes from.

use crate::hidraw::HidRaw;
use std::io;
use std::sync::Mutex;
use std::thread::sleep;
use std::time::{Duration, Instant};

/// The mouse stops answering if it is talked at too fast: a preset used to fire
/// fifteen exchanges inside a second and wedge the config channel. Keep a floor
/// between them, process-wide, so no caller has to remember to.
const MIN_GAP: Duration = Duration::from_millis(25);

fn pace() {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(t) = *last {
        let since = t.elapsed();
        if since < MIN_GAP {
            sleep(MIN_GAP - since);
        }
    }
    *last = Some(Instant::now());
}

pub const REPORT_SHORT: u8 = 0x11; // 20 payload bytes
pub const REPORT_LONG: u8 = 0x12; // 64 payload bytes
pub const L7_ULTRA_PLUS_PID: u16 = 0x4016;

pub fn payload_len(report: u8) -> usize {
    match report {
        REPORT_SHORT => 20,
        REPORT_LONG => 64,
        _ => 64,
    }
}

/// Send one command. `body[0]` is the command byte; the rest is the schema.
/// The whole payload goes out inverted, padding included.
pub fn send(dev: &HidRaw, report: u8, body: &[u8]) -> io::Result<()> {
    let len = payload_len(report);
    if body.is_empty() || body.len() > len || !matches!(report, REPORT_SHORT | REPORT_LONG) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid feature report"));
    }
    let mut buf = vec![0xFFu8; len + 1];
    buf[0] = report;
    for (i, b) in body.iter().enumerate() {
        buf[1 + i] = b ^ 0xFF;
    }
    pace();
    let result = dev.set_feature(&buf);
    match &result {
        Ok(()) => logln!("-> {report:02x} {}", hex(body)),
        Err(e) => logln!("-> {report:02x} {} FAILED {e}", hex(body)),
    }
    result
}

/// Send a command and read the reply back. Retries while the echoed command
/// byte does not match, the way the vendor driver does.
pub fn request(dev: &HidRaw, report: u8, body: &[u8]) -> io::Result<Vec<u8>> {
    request_with_attempts(dev, report, body, 6)
}

fn request_with_attempts(
    dev: &HidRaw,
    report: u8,
    body: &[u8],
    attempts: u64,
) -> io::Result<Vec<u8>> {
    let len = payload_len(report);
    let command = *body.first().ok_or(io::ErrorKind::InvalidInput)?;
    let mut last = Vec::new();
    for attempt in 0..attempts {
        send(dev, report, body)?;
        sleep(Duration::from_millis(20));
        let mut buf = vec![0u8; len + 1];
        buf[0] = report;
        pace();
        let n = dev.get_feature(&mut buf)?;
        buf.truncate(n);
        // An all-zero reply passes no useful field but can still carry a
        // correct echo: the mouse does that when its report channel has gone
        // quiet. No real reply in this protocol is entirely zero, so treat it
        // as a miss and ask again.
        if buf.len() == len + 1 && buf[0] == report && (buf[1] ^ 0xFF) == command && buf[2..].iter().any(|b| *b != 0) {
            let payload: Vec<u8> = buf[2..].iter().map(|b| b ^ 0xFF).collect();
            logln!("<- {report:02x} {command:02x} {}", hex(&payload));
            return Ok(payload);
        }
        logln!(
            "<- {report:02x} {command:02x} no match on try {}, raw {}",
            attempt + 1,
            hex(&buf)
        );
        last = buf;
        if attempt + 1 < attempts {
            sleep(Duration::from_millis(30 * (attempt + 1)));
        }
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        format!(
            "no reply to command 0x{command:02x} on report 0x{report:02x} (last: {})",
            hex(&last)
        ),
    ))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

fn u16le(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}
fn put_u16le(b: &mut [u8], at: usize, v: u16) {
    b[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

// ---------------------------------------------------------------- identity

#[derive(Debug)]
pub struct Identity {
    pub vid: u16,
    pub pid: u16,
    pub firmware: u32,
    pub connect_mode: u8,
    pub connected: bool,
    pub battery: u8,
    pub charging: u8,
}

/// Read `0x11 0x06`.
///
/// The first request after the mouse has been idle comes back with the fields
/// zeroed even though the frame is otherwise well formed. A zero vendor ID is
/// the tell, so ask again rather than report a mouse that is nowhere.
pub fn identity(dev: &HidRaw) -> io::Result<Identity> {
    for _ in 0..8 {
        if let Some(identity) = decode_identity(&request(dev, REPORT_SHORT, &[0x06])?)? {
            return Ok(identity);
        }
        sleep(Duration::from_millis(120));
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "the mouse keeps answering an empty identity. Is the dongle seated?",
    ))
}

fn decode_identity(data: &[u8]) -> io::Result<Option<Identity>> {
    if data.len() < 11 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "short identity reply"));
    }
    let vid = u16le(data, 0);
    if data[9] > 100 || !crate::device::VENDORS.contains(&vid) {
        return Ok(None);
    }
    let pid = u16le(data, 2);
    let (connect_mode, connected) = decode_link(pid, data[8]);
    Ok(Some(Identity {
        vid, pid, firmware: u32::from_le_bytes([data[4], data[5], data[6], data[7]]),
        connect_mode, connected, battery: data[9], charging: data[10],
    }))
}

/// Check a sleeping receiver without the normal nested retries.
pub(crate) fn receiver_config_ready(dev: &HidRaw) -> io::Result<bool> {
    let identity = decode_identity(&request_with_attempts(dev, REPORT_SHORT, &[0x06], 1)?)?;
    if !identity.is_some_and(|identity| identity.connected) {
        return Ok(false);
    }
    let reply = request_with_attempts(dev, REPORT_LONG, &[0x67], 1)?;
    Ok(Config::from_reply(&reply)?.is_some())
}

/// Read `0x11 0x04`, the firmware version string.
pub fn version_string(dev: &HidRaw) -> io::Result<String> {
    let d = request(dev, REPORT_SHORT, &[0x04])?;
    if d.is_empty() {
        return Ok(String::new());
    }
    let n = (d[0] as usize).min(d.len() - 1);
    Ok(String::from_utf8_lossy(&d[1..1 + n]).trim_end_matches('\0').to_string())
}

/// Query the separate version string on the L7 Ultra+ receiver.
pub fn receiver_version_string(dev: &HidRaw, id: &Identity) -> Option<String> {
    if id.pid != L7_ULTRA_PLUS_PID || id.connect_mode != 1 || !id.connected {
        return None;
    }
    let reply = request(dev, REPORT_SHORT, &[0x04, 0xaa]).ok()?;
    decode_receiver_version(&reply).map(str::to_owned)
}

fn decode_receiver_version(reply: &[u8]) -> Option<&str> {
    let (&length, payload) = reply.split_first()?;
    let version = std::str::from_utf8(payload.get(..usize::from(length))?)
        .ok()?
        .trim_end_matches('\0');
    (!version.is_empty() && version.bytes().all(|byte| byte.is_ascii_graphic())).then_some(version)
}

// ------------------------------------------------------------------ config

/// The 63-byte body shared by read `0x12 0x67` and write `0x12 0x57`.
/// Kept as raw bytes so a read-modify-write never drops a field this tool
/// does not model.
#[derive(Clone)]
pub struct Config {
    pub body: [u8; 63],
}

pub const DPI_STAGES: usize = 6;

/// Bytes of the config block the mouse writes itself, so a read-back never
/// matches what was sent and comparing them raises a false alarm.
///   3  flips between 0x00 and 0x02 whenever the active DPI stage changes
///  17  bit 0 of `sensor` is always set, and refuses to be cleared
const DEVICE_OWNED: [usize; 1] = [3];
const SENSOR_OWNED_BITS: u8 = 0x01;

impl Config {
    /// Read the live config with `0x12 0x67`.
    ///
    /// A sleeping mouse can return empty config frames while the receiver
    /// still answers short reports. Retry before treating it as unavailable.
    pub fn read(dev: &HidRaw) -> io::Result<Self> {
        for attempt in 0..8 {
            if let Some(config) = Self::read_once(dev)? {
                return Ok(config);
            }

            if attempt < 7 {
                sleep(Duration::from_millis((150 * (attempt + 1) as u64).min(600)));
            }
        }
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "The mouse has not returned a live configuration. Move the mouse to wake it and retry.",
        ))
    }

    /// Take one config sample so slot transitions can pace their own reads.
    pub(crate) fn read_once(dev: &HidRaw) -> io::Result<Option<Self>> {
        Self::from_reply(&request(dev, REPORT_LONG, &[0x67])?)
    }

    fn from_reply(reply: &[u8]) -> io::Result<Option<Self>> {
        if reply.len() < 63 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "short config reply"));
        }
        if !(50..=42000).contains(&u16le(reply, 4)) {
            return Ok(None);
        }
        let mut body = [0; 63];
        body.copy_from_slice(&reply[..63]);
        Ok(Some(Self { body }))
    }

    /// The four performance flags `0x11 0x42` sets also land in this byte, so
    /// they can be cross-checked even though the command itself is write-only.
    /// Bit 0 belongs to the mouse and does not clear.
    pub fn perf_flags(&self) -> (bool, bool, bool) {
        let s = self.body[17];
        (s & 0x04 != 0, s & 0x08 != 0, s & 0x10 != 0) // ripple, angle snap, motion sync
    }

    /// Write it back with `0x12 0x57`.
    pub fn write(&self, dev: &HidRaw) -> io::Result<()> {
        let mut frame = Vec::with_capacity(64);
        frame.push(0x57);
        frame.extend_from_slice(&self.body);
        send(dev, REPORT_LONG, &frame)
    }

    /// Did the mouse take what we wrote? Everything must match except the
    /// bytes it keeps for itself.
    pub fn matches(&self, other: &Config) -> bool {
        for (i, (a, b)) in self.body.iter().zip(other.body.iter()).enumerate() {
            if DEVICE_OWNED.contains(&i) {
                continue;
            }
            if i == 17 {
                if a & !SENSOR_OWNED_BITS != b & !SENSOR_OWNED_BITS {
                    return false;
                }
                continue;
            }
            if a != b {
                return false;
            }
        }
        true
    }

    /// Where two blocks differ, for the log.
    pub fn diff(&self, other: &Config) -> String {
        self.body
            .iter()
            .zip(other.body.iter())
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, (a, b))| format!("[{i}] {a:02x}->{b:02x}"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub fn profile(&self) -> u8 {
        self.body[0]
    }

    // Byte 1 packs the wired pair, byte 2 the wireless pair. The vendor's own
    // read parser and write schema disagree on which is which; both directions
    // here use one layout, so a round-trip is stable either way.
    pub fn wired_rate_index(&self) -> u8 {
        self.body[1] >> 4
    }
    #[allow(dead_code)]
    pub fn wired_dpi_stage(&self) -> u8 {
        self.body[1] & 0x0F
    }
    pub fn wireless_rate_index(&self) -> u8 {
        self.body[2] >> 4
    }
    pub fn wireless_dpi_stage(&self) -> u8 {
        self.body[2] & 0x0F
    }
    /// Kept for `restore` and for anyone editing the block by hand; the rate
    /// itself is set with `0x11 0x41`, which owns it.
    #[allow(dead_code)]
    pub fn set_rate_index(&mut self, v: u8) {
        self.body[1] = (v << 4) | (self.body[1] & 0x0F);
        self.body[2] = (v << 4) | (self.body[2] & 0x0F);
    }
    pub fn set_dpi_stage(&mut self, v: u8) {
        self.set_dpi_stages(v, v);
    }

    pub fn set_dpi_stages(&mut self, wired: u8, wireless: u8) {
        self.body[1] = (self.body[1] & 0xF0) | (wired & 0x0F);
        self.body[2] = (self.body[2] & 0xF0) | (wireless & 0x0F);
    }

    pub fn dpi(&self, stage: usize) -> u16 {
        u16le(&self.body, 4 + stage * 2)
    }
    pub fn set_dpi(&mut self, stage: usize, value: u16) {
        put_u16le(&mut self.body, 4 + stage * 2, value);
        self.set_dpi_y(stage, value);
    }
    pub fn set_dpi_y(&mut self, stage: usize, value: u16) {
        put_u16le(&mut self.body, 51 + stage * 2, value);
    }
    pub fn dpi_y(&self, stage: usize) -> u16 {
        u16le(&self.body, 51 + stage * 2)
    }

    /// Extended L7 Ultra DPI write (0x40), with independent stage indices
    /// and X/Y arrays. The ordinary 0x57 config write cannot set both axes.
    pub fn write_dpi(&self, dev: &HidRaw, model: Model) -> io::Result<Config> {
        if !model.axes {
            self.write(dev)?;
            return confirm(dev, self);
        }
        let payload = self.dpi_payload()?;
        send(dev, REPORT_LONG, &payload)?;
        confirm_where(dev, "DPI settings", |got| self.dpi_matches(got))
    }

    pub(crate) fn dpi_matches(&self, other: &Config) -> bool {
        self.profile() == other.profile()
            && self.wired_dpi_stage() == other.wired_dpi_stage()
            && self.wireless_dpi_stage() == other.wireless_dpi_stage()
            && self.enabled_stages() == other.enabled_stages()
            && self.body[4..16] == other.body[4..16]
            && self.body[51..63] == other.body[51..63]
    }

    fn dpi_payload(&self) -> io::Result<[u8; 30]> {
        let count = self.enabled_stages();
        if !(1..=DPI_STAGES as u8).contains(&count)
            || self.wired_dpi_stage() >= count || self.wireless_dpi_stage() >= count {
            return Err(io::Error::other("Active DPI stage must be enabled"));
        }
        let mut payload = [0xff; 30];
        payload[0] = 0x40;
        payload[1] = self.wired_dpi_stage();
        payload[2] = self.wireless_dpi_stage();
        payload[3] = self.body[3];
        payload[4..16].copy_from_slice(&self.body[4..16]);
        payload[16] = count;
        payload[18..30].copy_from_slice(&self.body[51..63]);
        Ok(payload)
    }

    pub fn enabled_stages(&self) -> u8 {
        self.body[16]
    }
    pub fn set_enabled_stages(&mut self, n: u8) {
        self.body[16] = n;
    }
    pub fn sensor(&self) -> u8 {
        self.body[17]
    }
    /// Bit 0 is the mouse's own and refuses to be cleared, so keep it.
    pub fn set_sensor(&mut self, v: u8) {
        self.body[17] = v | (self.body[17] & 0x01);
    }
    pub fn debounce_ms(&self) -> u8 {
        self.body[18]
    }
    pub fn set_debounce_ms(&mut self, ms: u8) {
        self.body[18] = ms;
    }
    pub fn sleep_minutes(&self) -> u8 {
        self.body[19]
    }
    pub fn set_sleep_minutes(&mut self, m: u8) {
        self.body[19] = m;
    }
    /// On Ultra-family firmware, the top two sensor bits encode the
    /// three responsiveness modes. Zero is the factory Performance mode.
    pub fn performance_mode(&self) -> u8 {
        (self.sensor() >> 6).max(1)
    }

    pub fn rotate(&self) -> u8 {
        self.body[49]
    }

    /// The L7 Ultra+ panel uses a signed degree value from -30 to +30.
    pub fn ultra_plus_rotation_degrees(&self) -> Option<i8> {
        let angle = self.rotate() as i8;
        (-30..=30).contains(&angle).then_some(angle)
    }
}

// ------------------------------------------------------------- performance

/// `0x11 0x42`. None of these read back, so the caller keeps the last written
/// set in its own state file.
#[derive(Clone, Copy, Debug)]
pub struct Performance {
    pub lod: u8,
    pub ripple: u8,
    pub angle_snap: u8,
    pub motion_sync: u8,
    pub rotate_open: u8,
    pub rotate_val: u8,
}

impl Default for Performance {
    fn default() -> Self {
        Self { lod: 0, ripple: 0, angle_snap: 0, motion_sync: 0, rotate_open: 0, rotate_val: 0 }
    }
}

pub fn set_performance(dev: &HidRaw, p: Performance) -> io::Result<()> {
    send(
        dev,
        REPORT_SHORT,
        &[0x42, p.lod, p.ripple, p.angle_snap, p.motion_sync, 0, 0, 0, p.rotate_open, p.rotate_val],
    )
}

/// `0x11 0x41`, both links in one frame.
pub fn set_report_rate(dev: &HidRaw, wired_index: u8, wireless_index: u8) -> io::Result<()> {
    send(dev, REPORT_SHORT, &[0x41, wired_index, wireless_index])
}

/// `0x11 0x02`. Game mode has its own command; the `gameMode` field inside
/// `0x11 0x42` is something else and does not move what `0x11 0x03` reports.
pub fn set_game_mode(dev: &HidRaw, mode: u8) -> io::Result<()> {
    send(dev, REPORT_SHORT, &[0x02, mode])
}

/// Read `0x11 0x03`: bond, vid, pid, link, game mode.
pub fn basics(dev: &HidRaw) -> io::Result<(u16, u16, u8, u8)> {
    let d = request(dev, REPORT_SHORT, &[0x03])?;
    if d.len() < 7 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "short basics reply"));
    }
    Ok((u16le(&d, 1), u16le(&d, 3), d[5], d[6]))
}

/// Read the name of an onboard profile without switching to it.
pub fn profile_name(dev: &HidRaw, index: u8) -> io::Result<String> {
    Ok(read_profile_name(dev, index)?.display(index))
}

#[derive(Debug, PartialEq, Eq)]
pub struct ProfileName {
    pub label: String,
    suffix: String,
}

impl ProfileName {
    pub fn display(&self, index: u8) -> String {
        let label = self.label.trim();
        if let Some(suffix) = label.strip_prefix("默认板载") {
            if suffix.is_empty() {
                return format!("Default onboard {}", index + 1);
            }
            if suffix.bytes().all(|byte| byte.is_ascii_digit()) {
                return format!("Default onboard {suffix}");
            }
        }
        label.to_owned()
    }
}

pub fn read_profile_name(dev: &HidRaw, index: u8) -> io::Result<ProfileName> {
    if index > 2 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let reply = request(dev, REPORT_LONG, &[0x68, index])?;
    decode_profile_name(&reply, index)
}

fn decode_profile_name(reply: &[u8], index: u8) -> io::Result<ProfileName> {
    if reply.first() != Some(&index) || reply.len() < 2 {
        return Err(io::Error::other("Profile name reply did not match the requested slot"));
    }
    let name = reply[1..].split(|byte| *byte == 0).next().unwrap_or_default();
    let name = std::str::from_utf8(name)
        .map_err(|_| io::Error::other("Invalid UTF-8 profile name"))?;
    let (label, suffix) = split_profile_name(name);
    if label.trim().is_empty() || name.chars().any(char::is_control) {
        return Err(io::Error::other("Profile name unavailable"));
    }
    Ok(ProfileName {
        label: label.to_owned(),
        suffix: suffix.to_owned(),
    })
}

/// M HUB appends two numeric fields to a name. Keep that suffix byte-for-byte.
fn split_profile_name(name: &str) -> (&str, &str) {
    let mut fields = name.trim_end().rsplitn(3, '$');
    let numeric = |field: &str| !field.is_empty() && field.bytes().all(|byte| byte.is_ascii_digit());
    match (fields.next(), fields.next(), fields.next()) {
        (Some(id), Some(source), Some(label))
            if numeric(id) && numeric(source) => name.split_at(label.len()),
        _ => (name, ""),
    }
}

fn profile_rename_payload(index: u8, name: &str, suffix: &str) -> io::Result<Vec<u8>> {
    if index > 2 || name.trim().is_empty() || name.encode_utf16().count() > 15
        || name.chars().any(char::is_control)
    {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Use a profile name of 1–15 characters without control characters"));
    }
    if !split_profile_name(name).1.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "The profile name cannot end in two dollar-separated numbers"));
    }
    if name.len() + suffix.len() + 3 > payload_len(REPORT_LONG) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "The profile name is too long to store with its existing metadata"));
    }
    let mut payload = vec![0x59, index];
    payload.extend_from_slice(name.as_bytes());
    payload.extend_from_slice(suffix.as_bytes());
    payload.push(0);
    Ok(payload)
}

/// Rename one L7 Ultra+ slot without switching profiles. Retry only reads.
pub fn rename_ultra_plus_profile(dev: &HidRaw, index: u8, name: &str) -> io::Result<()> {
    let current = read_profile_name(dev, index)?;
    let payload = profile_rename_payload(index, name, &current.suffix)?;
    if current.label == name {
        return Ok(());
    }
    let active = Config::read(dev)?.profile();
    send(dev, REPORT_LONG, &payload)?;
    for attempt in 1..=5 {
        sleep(Duration::from_millis(120 * attempt));
        if read_profile_name(dev, index).is_ok_and(|updated| {
            updated.label == name && updated.suffix == current.suffix
        }) {
            confirm_where(dev, "active profile preservation", |config| config.profile() == active)?;
            return Ok(());
        }
    }
    Err(io::Error::other("Write sent, but the new profile name and its metadata could not be confirmed. Refresh before retrying."))
}

/// `0x11 0x58`.
pub fn set_profile(dev: &HidRaw, profile: u8) -> io::Result<()> {
    send(dev, REPORT_SHORT, &[0x58, profile])
}

/// Ripple control, angle snapping and motion sync, applied through the
/// vendor's own command and then reconciled with the config block.
///
/// `0x11 0x42` turns them on but will not turn them off: sending zeroes leaves
/// the bits standing. The block write does clear them (all but bit 0, which
/// belongs to the mouse), so use both and let the block have the last word.
pub fn set_flags(
    dev: &HidRaw,
    lod: u8,
    ripple: bool,
    angle_snap: bool,
    motion_sync: bool,
) -> io::Result<()> {
    set_flags_from(dev, &Config::read(dev)?, lod, ripple, angle_snap, motion_sync)
}

/// Same, when the caller has just read the block and need not read it twice.
pub fn set_flags_from(
    dev: &HidRaw,
    before: &Config,
    lod: u8,
    ripple: bool,
    angle_snap: bool,
    motion_sync: bool,
) -> io::Result<()> {
    send(
        dev,
        REPORT_SHORT,
        &[0x42, lod, ripple as u8, angle_snap as u8, motion_sync as u8, 0, 0, 0, 0, before.rotate()],
    )?;
    sleep(Duration::from_millis(120));

    let wanted = (before.sensor() & !0x1C)
        | (ripple as u8) << 2
        | (angle_snap as u8) << 3
        | (motion_sync as u8) << 4;
    let mut after = Config::read(dev)?;
    if after.sensor() == wanted {
        store_lod(lod);
        return Ok(());
    }
    after.set_sensor(wanted);
    after.write(dev)?;
    for _ in 0..5 {
        sleep(Duration::from_millis(120));
        if Config::read(dev)?.sensor() == wanted {
            store_lod(lod);
            return Ok(());
        }
    }
    logln!("flags: sensor would not settle on {wanted:02x}");
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "the mouse would not take those flags",
    ))
}

/// Report rates an 8 kHz model accepts, by index.
pub const RATES: [u32; 6] = [125, 500, 1000, 2000, 4000, 8000];

pub fn rate_index(hz: u32) -> Option<u8> {
    RATES.iter().position(|r| *r == hz).map(|i| i as u8)
}

pub fn rate_hz(index: u8) -> Option<u32> {
    RATES.get(index as usize).copied()
}

/// Lift-off has no read command, so the last value written is kept on disk.
pub fn lod_path() -> std::path::PathBuf {
    let base = std::env::var("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".local/state")
        });
    base.join("mchose/lod")
}

pub fn stored_lod() -> u8 {
    std::fs::read_to_string(lod_path())
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0)
}

pub fn store_lod(v: u8) {
    let path = lod_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, v.to_string());
}

/// Read back a setting after a write. An empty or delayed response is
/// retried without resending the write, which may already have succeeded.
pub fn confirm_where(
    dev: &HidRaw,
    setting: &str,
    matches: impl Fn(&Config) -> bool,
) -> io::Result<Config> {
    let deadline = Instant::now() + Duration::from_secs(12);
    let mut detail = String::from("read-back differs");
    for attempt in 0..5 {
        sleep(Duration::from_millis(120 * (attempt + 1)));
        match Config::read(dev) {
            Ok(after) if matches(&after) => return Ok(after),
            Ok(_) => detail = "read-back differs".into(),
            Err(error) => {
                detail = error.to_string();
                if !matches!(error.kind(), io::ErrorKind::InvalidData | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock) {
                    break;
                }
            }
        }
        if Instant::now() >= deadline {
            break;
        }
    }
    Err(io::Error::other(format!(
        "Write sent, but {setting} could not be confirmed ({detail}). Read the current settings before retrying."
    )))
}

/// Read the config block back until it matches what was written, allowing for
/// the bytes the mouse keeps for itself.
pub fn confirm(dev: &HidRaw, wrote: &Config) -> io::Result<Config> {
    confirm_where(dev, "configuration", |after| {
        if !after.matches(wrote) {
            logln!("write not confirmed, diff {}", wrote.diff(after));
            return false;
        }
        true
    })
}

/// Change the polling rate and verify the active link's reported value.
pub fn write_rate(dev: &HidRaw, index: u8, wired: bool) -> io::Result<Config> {
    set_report_rate(dev, index, index)?;
    confirm_where(dev, "polling rate", |config| {
        (if wired { config.wired_rate_index() } else { config.wireless_rate_index() }) == index
    })
}

/// Both connection bit layouts occur in feature-report firmware.
fn decode_link(pid: u16, flags: u8) -> (u8, bool) {
    if !model(pid).axes && flags & 0xf0 != 0 {
        ((flags >> 5) & 7, flags & 0x10 != 0)
    } else {
        (flags & 7, flags & 8 != 0)
    }
}

#[derive(Clone, Copy)]
pub struct Model {
    pub name: &'static str,
    pub dpi_max: u16,
    pub lod: &'static [&'static str],
    pub lod_base: u8,
    pub axes: bool,
    pub readable_lod: bool,
}

pub fn model(pid: u16) -> Model {
    let (name, dpi_max, lod_base, axes, readable_lod) = match pid {
        L7_ULTRA_PLUS_PID => ("MCHOSE L7 Ultra+", 42000, 0, true, true),
        0x00b1 => ("MCHOSE L7 Ultra", 42000, 0, true, true),
        0x4015 => ("MCHOSE L7 Pro+", 26000, 1, false, true),
        0x00b0 => ("MCHOSE L7 Pro", 26000, 0, false, false),
        0x0011 | 0x1011 => ("MCHOSE A7 Ultra", 42000, 0, false, true),
        0x4019 => ("MCHOSE A7 V2 Ultra", 42000, 0, false, true),
        0x4021 => ("MCHOSE A7 V2 Ultra+", 42000, 0, false, true),
        0x4018 => ("MCHOSE A7 V2 Pro", 26000, 1, false, true),
        0x4023 => ("MCHOSE A7 V2 Pro+", 26000, 0, false, true),
        _ => ("MCHOSE mouse", 26000, 0, false, false),
    };
    Model { name, dpi_max, lod: if dpi_max == 42000 { &["0.7", "1", "2"] } else { &["1", "2"] }, lod_base, axes, readable_lod }
}

impl Model {
    pub fn lod_index(self, mm: &str) -> Option<u8> {
        let mm = mm.trim_end_matches(".0");
        self.lod.iter().position(|v| *v == mm).map(|i| i as u8 + self.lod_base)
    }
    pub fn current_lod(self, config: &Config) -> u8 {
        if self.readable_lod { config.sensor() & 3 } else { stored_lod() }
    }
    pub fn lod_label(self, index: u8) -> Option<&'static str> {
        self.lod.get(index.checked_sub(self.lod_base)? as usize).copied()
    }
}

pub const PERFORMANCE_MODES: [&str; 3] = ["Performance", "Gaming", "Extreme"];

/// The Ultra family stores performance mode in the config rather than the
/// receiver identity. Older models retain the separate game-mode command.
pub fn current_mode(dev: &HidRaw, model: Model, config: &Config) -> Option<u8> {
    if model.axes {
        Some(config.performance_mode())
    } else {
        basics(dev).ok().map(|b| b.3).filter(|mode| (1..=3).contains(mode))
    }
}

/// Build the performance report. For each toggle, zero preserves the existing
/// setting, one turns it on and two turns it off. LOD is always explicit.
/// Rotation has a separate write flag so an explicit zero can reset the angle.
fn performance_payload(
    before: &Config,
    lod: u8,
    flags: (bool, bool, bool),
    mode: Option<u8>,
    rotation: Option<i8>,
) -> [u8; 10] {
    let previous = before.perf_flags();
    let toggle = |old: bool, new: bool| {
        if old == new { 0 } else if new { 1 } else { 2 }
    };
    [
        0x42,
        lod,
        toggle(previous.0, flags.0),
        toggle(previous.1, flags.1),
        toggle(previous.2, flags.2),
        0,
        0,
        mode.unwrap_or(0),
        u8::from(rotation.is_some()),
        rotation.unwrap_or_default() as u8,
    ]
}

/// Update LOD, processing toggles and (on Ultra-family models) mode without
/// disturbing sensor rotation or the other performance settings.
pub fn set_model_performance(
    dev: &HidRaw,
    model: Model,
    before: &Config,
    lod: u8,
    flags: (bool, bool, bool),
    mode: Option<u8>,
) -> io::Result<()> {
    if model.lod_label(lod).is_none() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid lift-off index"));
    }
    if mode.is_some_and(|mode| !model.axes || !(1..=3).contains(&mode)) {
        return Err(io::Error::other("Invalid or unsupported performance mode"));
    }
    if !model.readable_lod {
        return set_flags_from(dev, before, lod, flags.0, flags.1, flags.2);
    }

    apply_readable_performance(model, before, lod, flags, mode, |config, mode| {
        write_model_performance(dev, model, config, lod, flags, mode)
    })
}

fn apply_readable_performance(
    model: Model,
    before: &Config,
    lod: u8,
    flags: (bool, bool, bool),
    mode: Option<u8>,
    mut write: impl FnMut(&Config, Option<u8>) -> io::Result<Config>,
) -> io::Result<()> {
    let changed_mode = mode.filter(|mode| *mode != before.performance_mode());
    let changed_sensor = model.current_lod(before) != lod || before.perf_flags() != flags;
    // M HUB sends mode and sensor edits independently. A combined report can
    // leave the LOD unchanged, even when the mode byte repeats the current mode.
    if changed_sensor {
        let current = write(before, None)?;
        if changed_mode.is_some() {
            write(&current, changed_mode)?;
        }
    } else if changed_mode.is_some() {
        write(before, changed_mode)?;
    }
    Ok(())
}

fn write_model_performance(
    dev: &HidRaw,
    model: Model,
    before: &Config,
    lod: u8,
    flags: (bool, bool, bool),
    mode: Option<u8>,
) -> io::Result<Config> {
    let wanted_mode = model.axes.then(|| mode.unwrap_or(before.performance_mode()));
    let payload = performance_payload(before, lod, flags, mode, None);
    send(dev, REPORT_SHORT, &payload)?;
    confirm_where(dev, "sensor performance settings", |got| {
        got.profile() == before.profile()
            && model.current_lod(got) == lod
            && got.perf_flags() == flags
            && wanted_mode.is_none_or(|mode| got.performance_mode() == mode)
            && got.rotate() == before.rotate()
    })
}

pub fn set_ultra_plus_rotation(
    dev: &HidRaw,
    pid: u16,
    before: &Config,
    angle: i8,
) -> io::Result<()> {
    if pid != L7_ULTRA_PLUS_PID || !(-30..=30).contains(&angle) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid or unsupported sensor rotation"));
    }
    if before.ultra_plus_rotation_degrees() == Some(angle) {
        return Ok(());
    }
    let model = model(pid);
    let lod = model.current_lod(before);
    if model.lod_label(lod).is_none() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid lift-off index"));
    }
    let flags = before.perf_flags();
    let payload = performance_payload(before, lod, flags, None, Some(angle));
    send(dev, REPORT_SHORT, &payload)?;
    confirm_where(dev, "sensor rotation", |got| {
        got.ultra_plus_rotation_degrees() == Some(angle)
            && got.profile() == before.profile()
            && got.performance_mode() == before.performance_mode()
            && got.perf_flags() == flags
            && model.current_lod(got) == lod
    })?;
    Ok(())
}

pub fn button(config: &Config, index: usize) -> (u8, u32) {
    let at = 20 + 4 * index;
    let b = &config.body[at..at + 4];
    (b[0] & 15, u32::from_be_bytes([0, b[1], b[2], b[3]]))
}

pub fn set_button(dev: &HidRaw, index: usize, kind: u8, value: u32) -> io::Result<()> {
    if index >= 6 || !matches!(kind, 0 | 1 | 2 | 3 | 5 | 8 | 9 | 10) || value > 0xffffff {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let bytes = value.to_be_bytes();
    send(dev, REPORT_LONG, &[0x52, index as u8, 0, kind, bytes[1], bytes[2], bytes[3]])?;
    for _ in 0..5 {
        sleep(Duration::from_millis(120));
        if button(&Config::read(dev)?, index) == (kind, value) {
            return Ok(());
        }
    }
    Err(io::Error::other("mouse did not confirm the button assignment"))
}

#[cfg(test)]
mod enhanced_tests {
    use super::*;

    #[test]
    fn receiver_version_reply_rejects_missing_or_invalid_data() {
        assert_eq!(decode_receiver_version(b"\x075.7.6.0\x00\x00"), Some("5.7.6.0"));
        assert_eq!(decode_receiver_version(b"\x075.7"), None);
        assert_eq!(decode_receiver_version(b"\x03\x00\x00\x00"), None);
        assert_eq!(decode_receiver_version(b"\x03\x01.0"), None);
        assert_eq!(decode_receiver_version(&[1, 0xff]), None);
    }

    #[test]
    fn ultra_plus_rotation_interprets_signed_degrees_in_range() {
        let mut config = Config { body: [0; 63] };
        for (raw, degrees) in [(0, 0), (5, 5), (251, -5), (30, 30), (226, -30)] {
            config.body[49] = raw;
            assert_eq!(config.ultra_plus_rotation_degrees(), Some(degrees));
        }
        for raw in [31, 225, 128] {
            config.body[49] = raw;
            assert_eq!(config.ultra_plus_rotation_degrees(), None);
        }
    }

    #[test]
    fn ultra_plus_capabilities() {
        let m = model(0x4016);
        assert_eq!(m.name, "MCHOSE L7 Ultra+");
        assert_eq!(m.lod_index("0.7"), Some(0));
        assert_eq!(m.lod_index("2"), Some(2));
        assert_eq!(model(0x00b0).lod_index("2"), Some(1));
        assert_eq!(model(0x4015).lod_index("1"), Some(1));
        let mut c = Config { body: [0; 63] };
        c.set_dpi(3, 1600);
        c.set_dpi_y(3, 3200);
        assert_eq!((c.dpi(3), c.dpi_y(3)), (1600, 3200));
    }
    #[test]
    fn ultra_dpi_write_preserves_both_tables_and_link_stages() {
        let mut config = Config { body: [0; 63] };
        config.body[1] = 0x51;
        config.body[2] = 0x42;
        config.body[3] = 0x02;
        config.set_enabled_stages(6);
        for stage in 0..DPI_STAGES {
            config.set_dpi(stage, 400 * (stage as u16 + 1));
            config.set_dpi_y(stage, 800 * (stage as u16 + 1));
        }
        let payload = config.dpi_payload().unwrap();
        assert_eq!(&payload[..4], &[0x40, 1, 2, 2]);
        assert_eq!(&payload[4..16], &[0x90, 1, 0x20, 3, 0xb0, 4, 0x40, 6, 0xd0, 7, 0x60, 9]);
        assert_eq!(&payload[16..18], &[6, 0xff]);
        assert_eq!(&payload[18..30], &[0x20, 3, 0x40, 6, 0x60, 9, 0x80, 12, 0xa0, 15, 0xc0, 18]);
        config.set_enabled_stages(2);
        assert!(config.dpi_payload().is_err());
    }

    #[test]
    fn profile_names_preserve_custom_names_and_validate_slot() {
        let mut reply = vec![2];
        reply.extend_from_slice(b"best settings\0");
        assert_eq!(decode_profile_name(&reply, 2).unwrap().display(2), "best settings");
        let mut cloud = vec![2];
        cloud.extend_from_slice(b"best settings$1$12345678\0");
        let cloud = decode_profile_name(&cloud, 2).unwrap();
        assert_eq!(cloud.display(2), "best settings");
        assert_eq!(cloud.suffix, "$1$12345678");
        let mut dollars = vec![2];
        dollars.extend_from_slice(b"custom$price$1$12345678\0");
        assert_eq!(decode_profile_name(&dollars, 2).unwrap().display(2), "custom$price");
        assert!(decode_profile_name(&reply, 1).is_err());
        assert!(decode_profile_name(&[0, 0], 0).is_err());
        let mut factory = vec![1];
        factory.extend_from_slice("默认板载2".as_bytes());
        factory.push(0);
        let factory = decode_profile_name(&factory, 1).unwrap();
        assert_eq!(factory.display(1), "Default onboard 2");
        assert_eq!(factory.label, "默认板载2");
    }

    #[test]
    fn rename_payload_keeps_the_slot_and_exact_metadata_with_utf8() {
        let mut reply = vec![2];
        reply.extend_from_slice(b"old$label$01$000123\0");
        let current = decode_profile_name(&reply, 2).unwrap();
        assert_eq!(current.label, "old$label");
        assert_eq!(current.suffix, "$01$000123");

        let payload = profile_rename_payload(2, "Montaña", &current.suffix).unwrap();
        assert_eq!(payload[0], 0x59);
        assert_eq!(payload[1], 2);
        assert_eq!(&payload[2..], "Montaña$01$000123\0".as_bytes());
        let updated = decode_profile_name(&payload[1..], 2).unwrap();
        assert_eq!(updated.label, "Montaña");
        assert_eq!(updated.suffix, current.suffix);
    }

    #[test]
    fn rename_payload_validates_the_name_and_the_report_capacity() {
        assert!(profile_rename_payload(3, "Valid", "").is_err());
        for name in ["", "  ", "abc\0def", "abc\ndef", "Name$1$123", "1234567890123456"] {
            assert!(profile_rename_payload(0, name, "").is_err(), "{name:?}");
        }
        assert!(profile_rename_payload(0, "😀😀😀😀😀😀😀😀", "").is_err());
        let max_bytes = "名".repeat(15);
        let fits = format!("$1${}", "0".repeat(13));
        assert_eq!(profile_rename_payload(0, &max_bytes, &fits).unwrap().len(), 64);
        assert!(profile_rename_payload(0, &max_bytes, &(fits + "1")).is_err());
    }

    #[test]
    fn ultra_performance_mode_and_toggle_encoding() {
        let mut config = Config { body: [0; 63] };
        for (raw, mode) in [(0x00, 1), (0x40, 1), (0x80, 2), (0xc0, 3)] {
            config.body[17] = raw | 0x02;
            assert_eq!(config.performance_mode(), mode);
            assert_eq!(model(0x4016).current_lod(&config), 2);
        }
        config.body[17] = 0xd1; // Extreme, motion sync enabled, 1 mm LOD
        config.body[49] = 0xf1; // Existing rotation must not be rewritten.
        let mode_only = performance_payload(&config, 1, config.perf_flags(), Some(2), None);
        assert_eq!(mode_only, [0x42, 1, 0, 0, 0, 0, 0, 2, 0, 0]);
        let flags_only = performance_payload(&config, 1, (true, false, false), None, None);
        assert_eq!(flags_only, [0x42, 1, 1, 0, 2, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn ultra_plus_restores_lod_before_changing_mode_and_omits_an_unchanged_mode() {
        let mut before = Config { body: [0; 63] };
        before.body[17] = 0x02; // 2 mm, factory Performance mode.
        let model = model(L7_ULTRA_PLUS_PID);
        for (requested_mode, expected_reports) in [(1, vec![0]), (2, vec![0, 2])] {
            let mut reports = Vec::new();
            apply_readable_performance(
                model, &before, 0, before.perf_flags(), Some(requested_mode),
                |config, mode| {
                    let report = performance_payload(config, 0, before.perf_flags(), mode, None);
                    let mut updated = Config { body: config.body };
                    if let Some(mode) = mode {
                        assert_eq!(model.current_lod(config), 0);
                        updated.body[17] = mode << 6;
                    } else {
                        assert_eq!(model.current_lod(config), 2);
                        updated.body[17] = 0;
                    }
                    assert_eq!(report[1], 0);
                    reports.push(report[7]);
                    Ok(updated)
                },
            ).unwrap();
            assert_eq!(reports, expected_reports);
        }
    }

    #[test]
    fn ultra_plus_rotation_write_encodes_the_signed_byte_and_preserves_performance() {
        let mut config = Config { body: [0; 63] };
        config.body[17] = 0xd1; // Extreme, motion sync enabled, 1 mm LOD
        for (angle, raw) in [(0, 0), (5, 5), (-5, 251)] {
            let payload = performance_payload(&config, 1, config.perf_flags(), None, Some(angle));
            assert_eq!(payload, [0x42, 1, 0, 0, 0, 0, 0, 0, 1, raw]);
        }
    }

    #[test]
    fn connection_layouts() {
        assert_eq!(decode_link(0x4016, 0x39), (1, true));
        assert_eq!(decode_link(0x4015, 0x31), (1, true));
        assert_eq!(decode_link(0x00b0, 0x09), (1, true));
        assert_eq!(decode_link(0x4016, 0x01), (1, false));
    }

    #[test]
    fn receiver_wake_samples_distinguish_empty_identity_and_configuration() {
        let mut reply = [0; 20];
        assert!(decode_identity(&reply).unwrap().is_none());
        reply[..4].copy_from_slice(&[0x37, 0x38, 0x16, 0x40]);
        reply[8] = 0x09;
        reply[9] = 89;
        let identity = decode_identity(&reply).unwrap().unwrap();
        assert_eq!(identity.pid, L7_ULTRA_PLUS_PID);
        assert_eq!(identity.connect_mode, 1);
        assert!(identity.connected);
        let mut config = [0; 63];
        assert!(Config::from_reply(&config).unwrap().is_none());
        config[4..6].copy_from_slice(&800u16.to_le_bytes());
        assert!(Config::from_reply(&config).unwrap().is_some());
    }
}
