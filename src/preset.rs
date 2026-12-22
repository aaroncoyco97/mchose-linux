//! Named sets of settings, applied in as few round trips as the mouse allows.

use crate::hidraw::HidRaw;
use crate::proto::{self, Config, DPI_STAGES};
use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preset {
    /// Which of the six DPI stages this preset lives on, and what it holds.
    /// Presets ride the existing ladder rather than rewriting all six, so the
    /// DPI button on the mouse keeps working and nothing else is lost.
    pub stage: u8,
    pub dpi: u16,
    /// Independent Y sensitivity. Historical presets use the X value for both axes.
    pub dpi_y: Option<u16>,
    pub rate_hz: u32,
    /// 0 = 1 mm, 1 = 2 mm, 2 = 0.7 mm
    pub lod: u8,
    pub motion_sync: bool,
    pub ripple: bool,
    pub angle_snap: bool,
    pub debounce_ms: u8,
    pub sleep_min: u8,
    /// Zero means the firmware does not expose a verifiable game mode.
    pub game_mode: u8,
}

/// What competitive Counter-Strike players run, on the mouse side.
///
/// 800 DPI and 1000 Hz is the settled pro standard. Everything that smooths,
/// predicts or delays is off: motion sync costs about a millisecond by pinning
/// sensor reads to the polling clock, ripple control is smoothing, and angle
/// snapping invents straight lines you did not draw. The lowest lift-off keeps
/// the crosshair still while you re-centre the mouse. Sleep after five idle
/// minutes keeps a forgotten mouse from staying awake overnight.
pub const CS: Preset = Preset {
    stage: 1,
    dpi: 800,
    dpi_y: None,
    rate_hz: 1000,
    lod: 0,
    motion_sync: false,
    ripple: false,
    angle_snap: false,
    debounce_ms: 3,
    sleep_min: 5,
    game_mode: 3,
};

/// A day at the desk on a 4K panel.
///
/// The opposite trade: smoothing on, because pointing at a 3 px handle beats
/// three milliseconds of click latency; a slower poll and a real sleep timer,
/// because this preset runs all day on a battery; and a debounce high enough
/// that a tired switch never double-fires in a file manager.
pub const DESK: Preset = Preset {
    stage: 2,
    dpi: 1600,
    dpi_y: None,
    rate_hz: 500,
    lod: 1,
    motion_sync: true,
    ripple: true,
    angle_snap: false,
    debounce_ms: 10,
    sleep_min: 5,
    game_mode: 1,
};

impl Preset {
    pub fn y_dpi(&self) -> u16 {
        self.dpi_y.unwrap_or(self.dpi)
    }

    /// Compare settings supported by the current L7-family device.
    pub fn matches_l7(&self, current: &Self) -> bool {
        let mut wanted = *self;
        if wanted.game_mode == 0 || current.game_mode == 0 {
            wanted.game_mode = current.game_mode;
        }
        wanted == *current
    }
}

pub fn builtin() -> [(&'static str, Preset); 2] {
    [("cs", CS), ("desk", DESK)]
}

/// Built-ins plus anything saved, saved wins on a name clash.
pub fn all() -> BTreeMap<String, Preset> {
    let mut out: BTreeMap<String, Preset> =
        builtin().into_iter().map(|(n, p)| (n.to_string(), p)).collect();
    out.extend(load_saved());
    out
}

pub fn get(name: &str) -> Option<Preset> {
    all().get(&name.to_lowercase()).copied()
}

/// Apply the whole preset. The block-borne settings go in one write; rate,
/// flags and game mode have their own commands and cannot be folded in.
pub fn apply(dev: &HidRaw, p: &Preset) -> io::Result<()> {
    logln!("preset: applying {p:?}");
    let stage = (p.stage as usize).min(DPI_STAGES - 1);

    // Everything the config block carries goes in a single write, then the
    // three settings that have their own commands. One read, one block write,
    // one confirm: applying a preset used to take fifteen exchanges and choke
    // the mouse.
    let id = proto::identity(dev)?;
    let model = proto::model(id.pid);
    let lod = model.lod_index(match p.lod { 0 => "1", 1 => "2", 2 => "0.7", _ => "" })
        .ok_or(io::ErrorKind::InvalidInput)?;
    let rate = proto::rate_index(p.rate_hz).ok_or(io::ErrorKind::InvalidInput)?;
    let valid_dpi = |value: u16| (50..=model.dpi_max).contains(&value) && value % 50 == 0;
    if !valid_dpi(p.dpi) || !valid_dpi(p.y_dpi()) || (!model.axes && p.y_dpi() != p.dpi)
        || (id.connect_mode == 2 && p.rate_hz > 1000) || p.debounce_ms > 30 || p.game_mode > 3 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut c = Config::read(dev)?;
    let game_mode = proto::current_mode(dev, model, &c);
    let original = c.body;

    if stage >= c.enabled_stages() as usize {
        c.set_enabled_stages(stage as u8 + 1);
    }
    c.set_dpi(stage, p.dpi);
    if model.axes {
        c.set_dpi_y(stage, p.y_dpi());
    }
    c.set_dpi_stage(stage as u8);
    if model.axes && c.body != original {
        c = c.write_dpi(dev, model)?;
    }

    let before_block = if model.axes { c.body } else { original };
    c.set_debounce_ms(p.debounce_ms);
    c.set_sleep_minutes(p.sleep_min);
    if c.body != before_block {
        c.write(dev)?;
        c = proto::confirm(dev, &c)?;
    }

    if c.wired_rate_index() != rate || c.wireless_rate_index() != rate {
        c = proto::write_rate(dev, rate, id.connect_mode == 0)?;
    }
    let flags = (p.ripple, p.angle_snap, p.motion_sync);
    let wanted_mode = (p.game_mode != 0 && game_mode.is_some_and(|current| current != p.game_mode))
        .then_some(p.game_mode);
    if model.current_lod(&c) != lod || c.perf_flags() != flags || (model.axes && wanted_mode.is_some()) {
        proto::set_model_performance(dev, model, &c, lod, flags, if model.axes { wanted_mode } else { None })?;
    }
    if !model.axes {
        if let Some(mode) = wanted_mode {
            proto::set_game_mode(dev, mode)?;
            std::thread::sleep(std::time::Duration::from_millis(120));
            if proto::basics(dev)?.3 != mode {
                return Err(io::Error::other("Preset game mode was not confirmed"));
            }
        }
    }
    Ok(())
}

/// How the mouse is set right now, so it can be saved or matched.
pub fn current(dev: &HidRaw) -> io::Result<Preset> {
    let c = Config::read(dev)?;
    let id = proto::identity(dev)?;
    let model = proto::model(id.pid);
    from_l7_config(&c, model, id.connect_mode == 0, proto::current_mode(dev, model, &c).unwrap_or(0))
        .ok_or_else(|| io::Error::other("Incomplete mouse configuration"))
}

/// Build the current preset from a configuration already read by the service.
pub fn from_l7_config(c: &Config, model: proto::Model, wired: bool, game_mode: u8) -> Option<Preset> {
    let stage = if wired { c.wired_dpi_stage() } else { c.wireless_dpi_stage() };
    if stage as usize >= DPI_STAGES {
        return None;
    }
    let index = stage as usize;
    let dpi = c.dpi(index);
    let y = c.dpi_y(index);
    let rate_index = if wired { c.wired_rate_index() } else { c.wireless_rate_index() };
    let (ripple, angle_snap, motion_sync) = c.perf_flags();
    Some(Preset {
        stage,
        dpi,
        dpi_y: (model.axes && y != dpi).then_some(y),
        rate_hz: proto::rate_hz(rate_index)?,
        lod: match model.lod_label(model.current_lod(c))? {
            "1" => 0,
            "2" => 1,
            "0.7" => 2,
            _ => return None,
        },
        motion_sync,
        ripple,
        angle_snap,
        debounce_ms: c.debounce_ms(),
        sleep_min: c.sleep_minutes(),
        game_mode: if (1..=3).contains(&game_mode) { game_mode } else { 0 },
    })
}

// ------------------------------------------------------------- saved presets

pub fn path() -> PathBuf {
    let base = std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".config")
        });
    base.join("mchose/presets.conf")
}

fn load_saved() -> BTreeMap<String, Preset> {
    let mut out = BTreeMap::new();
    let Ok(text) = std::fs::read_to_string(path()) else {
        return out;
    };
    let mut name: Option<String> = None;
    let mut fields: BTreeMap<String, i64> = BTreeMap::new();
    let mut flush = |name: &mut Option<String>, fields: &mut BTreeMap<String, i64>| {
        if let Some(n) = name.take() {
            let get = |k: &str, d: i64| *fields.get(k).unwrap_or(&d);
            out.insert(
                n,
                Preset {
                    stage: get("stage", 0) as u8,
                    dpi: get("dpi", 800) as u16,
                    dpi_y: fields.get("dpi_y")
                        .and_then(|&value| u16::try_from(value).ok())
                        .filter(|&value| value != get("dpi", 800) as u16),
                    rate_hz: get("rate", 1000) as u32,
                    lod: get("lod", 0) as u8,
                    motion_sync: get("motion_sync", 0) != 0,
                    ripple: get("ripple", 0) != 0,
                    angle_snap: get("angle_snap", 0) != 0,
                    debounce_ms: get("debounce", 8) as u8,
                    sleep_min: get("sleep", 3) as u8,
                    game_mode: get("game_mode", 1) as u8,
                },
            );
        }
        fields.clear();
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(section) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            flush(&mut name, &mut fields);
            name = Some(section.trim().to_lowercase());
        } else if let Some((k, v)) = line.split_once('=') {
            if let Ok(v) = v.trim().parse::<i64>() {
                fields.insert(k.trim().to_string(), v);
            }
        }
    }
    flush(&mut name, &mut fields);
    out
}

pub fn save(name: &str, p: &Preset) -> io::Result<()> {
    let name = name.trim();
    if name.is_empty() || name.contains(['[', ']', '\n', '\r']) || name.eq_ignore_ascii_case("save") {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Invalid preset name"));
    }
    let mut saved = load_saved();
    saved.insert(name.to_lowercase(), *p);
    let mut text = String::from("# mchose presets. Edit freely; a name here shadows a built-in.\n");
    for (n, p) in &saved {
        text.push_str(&format!(
            "\n[{n}]\nstage={}\ndpi={}\nrate={}\nlod={}\nmotion_sync={}\nripple={}\nangle_snap={}\ndebounce={}\nsleep={}\ngame_mode={}\n",
            p.stage, p.dpi, p.rate_hz, p.lod, p.motion_sync as u8, p.ripple as u8,
            p.angle_snap as u8, p.debounce_ms, p.sleep_min, p.game_mode
        ));
        if let Some(y) = p.dpi_y {
            text.push_str(&format!("dpi_y={y}\n"));
        }
    }
    let path = path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, text)?;
    std::fs::rename(temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn active_preset_uses_the_current_link_and_preserves_independent_axes() {
        let mut config = Config { body: [0; 63] };
        config.body[1] = 0x33; // 2000 Hz, stage 3 over USB
        config.body[2] = 0x21; // 1000 Hz, stage 1 over wireless
        config.set_enabled_stages(6);
        config.set_dpi(1, 800);
        config.set_dpi(3, 1600);
        config.set_sensor(1); // 1 mm on Ultra+
        config.set_debounce_ms(3);
        config.set_sleep_minutes(5);
        let model = proto::model(0x4016);

        let wireless = from_l7_config(&config, model, false, 3).unwrap();
        assert_eq!(wireless, CS);
        let wired = from_l7_config(&config, model, true, 3).unwrap();
        assert_eq!((wired.stage, wired.dpi, wired.rate_hz), (3, 1600, 2000));

        config.set_dpi_y(1, 1000);
        let asymmetric = from_l7_config(&config, model, false, 3).unwrap();
        assert_eq!(asymmetric.y_dpi(), 1000);
        assert_ne!(asymmetric, CS);
        config.set_dpi_y(1, 800);
        let without_game_mode = from_l7_config(&config, model, false, 0).unwrap();
        assert!(CS.matches_l7(&without_game_mode));
        assert_eq!(without_game_mode.game_mode, 0);
        config.set_dpi_y(1, 1000);
        let changed = from_l7_config(&config, model, false, 0).unwrap();
        assert!(!CS.matches_l7(&changed));
    }

    #[test]
    fn built_in_presets_never_disable_idle_sleep() {
        for (name, preset) in builtin() {
            assert!(preset.sleep_min > 0, "{name} disables automatic sleep");
        }
    }
}
