//! mchose: configure MCHOSE mice on Linux.
//!
//! There is no vendor Linux app and libratbag does not know these mice. The
//! protocol was recovered from the M HUB web driver; PROTOCOL.md documents it.

use mchose::device::{self, Family, Mouse};
use mchose::g3;
use mchose::hidraw::HidRaw;
use mchose::preset::{self, Preset};
use mchose::proto::{self, Config, DPI_STAGES, RATES};
use mchose::v3;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
mchose - configure MCHOSE mice on Linux

  mchose info                    device, firmware, battery, link
  mchose show [--raw]            DPI stages, report rate, debounce, sleep
  mchose devices                 hidraw nodes that speak this protocol

  mchose dpi <value>             set the active DPI stage
  mchose dpi <value> --stage N   set stage N (0-5)
  mchose dpi <x> <y> --stage N   independent axes on supported mice
  mchose stage-count <1-6>       set number of enabled stages
  mchose button <0-5> <type> <value>  remap a button (decimal values)
  mchose status-json             machine-readable device state
  mchose monitor <pause|resume|status>  share access with M HUB
  mchose dpi --list a,b,c,d,e,f  set all six stages at once
  mchose stage <0-5>             switch the active stage
  mchose rate <hz>               125 500 1000 2000 4000 8000 (G3 family: 125 250 500 1000)
  mchose debounce <ms>
  mchose sleep <minutes>         0 disables
  mchose profile <0-2>
  mchose profile rename <0-2> -- <name>  L7 Ultra+
  mchose inspect-mhub-profile <file>    preview a local L7 Ultra+ JSON export
  mchose restore-mhub-backup <file>     recover an L7 Ultra+ slot before import

  mchose lod <mm>                lift-off distance, model dependent
  mchose motion-sync <on|off>
  mchose ripple <on|off>
  mchose angle-snap <on|off>
  mchose performance-mode <performance|gaming|extreme>  L7 Ultra family
  mchose sensor-rotation <degrees>  -30..30 on L7 Ultra+
  mchose game-mode <1|2|3>

  mchose backup [file]           save the config block
  mchose restore <file>          write a saved config block back
  mchose preset                  list the presets, mark the one in effect
  mchose preset cs               competitive Counter-Strike
  mchose preset desk             a day at the desk
  mchose preset save <name>      keep the current settings under a name

  mchose log [lines]             the last frames sent and received
  mchose raw <11|12> <hex...>    send one frame, print the reply

Options: --device /dev/hidrawN   skip autodetection

On older L7 firmware, the last lift-off value is kept in ~/.local/state/mchose/.
Newer models expose it in the configuration.
";

fn main() -> ExitCode {
    // File inspection stays independent of the session service and the mouse.
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|arg| arg == "inspect-mhub-profile") {
        let (Some(path), None) = (args.next(), args.next()) else {
            eprintln!("usage: mchose inspect-mhub-profile <file>");
            return ExitCode::FAILURE;
        };
        return match mchose::mhub::inspect_file(std::path::Path::new(&path)) {
            Ok(preview) => {
                println!("{preview}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("mchose: {error}");
                ExitCode::FAILURE
            }
        };
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--serve") {
        return match mchose::service::serve() { Ok(()) => ExitCode::SUCCESS, Err(e) => { eprintln!("{e}"); ExitCode::FAILURE } };
    }
    let direct = args.first().map(String::as_str) == Some("--direct");
    if !direct {
        match mchose::service::forward(&args) {
            Ok(Some(result)) => { print!("{}", result.stdout); eprint!("{}", result.stderr); return ExitCode::from(result.code); },
            Ok(None) => {},
            Err(e) => { eprintln!("mchose: {e}"); return ExitCode::FAILURE; }
        }
    }
    let _lock = match mchose::service::hid_lock() { Ok(lock) => lock, Err(e) => { eprintln!("mchose: {e}"); return ExitCode::FAILURE; } };
    match run(if direct { &args[1..] } else { &args }) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("mchose: {e}");
            ExitCode::FAILURE
        }
    }
}

type R = Result<(), String>;

fn run(args: &[String]) -> R {
    let mut args: Vec<String> = args.to_vec();
    let literal_args = args.iter().position(|arg| arg == "--").map(|index| {
        let mut tail = args.split_off(index);
        tail.remove(0);
        tail
    });
    let explicit = take_option(&mut args, "--device");
    let raw_flag = take_flag(&mut args, "--raw");
    let stage_opt = take_option(&mut args, "--stage");
    let list_opt = take_option(&mut args, "--list");
    args.extend(literal_args.into_iter().flatten());

    let command = args.first().map(String::as_str).unwrap_or("info");
    if matches!(command, "-h" | "--help" | "help") {
        print!("{USAGE}");
        return Ok(());
    }
    if command == "devices" {
        return devices();
    }
    if command == "log" {
        let text = fs::read_to_string(mchose::log::path()).unwrap_or_default();
        let lines: Vec<&str> = text.lines().collect();
        let n = args.get(1).and_then(|v| v.parse().ok()).unwrap_or(60usize);
        for line in lines.iter().rev().take(n).rev() {
            println!("{line}");
        }
        return Ok(());
    }

    if command == "monitor" {
        let action = args.get(1).map(String::as_str).unwrap_or("status");
        println!("{}", mchose::service::monitor_command(action).map_err(io)?);
        return Ok(());
    }
    if mchose::service::monitor_paused() {
        if command == "status-json" {
            println!("{}", mchose::service::paused_status());
            return Ok(());
        }
        return Err("Monitoring paused for M HUB. Close the web driver and run mchose monitor resume.".into());
    }
    if command == "status-json" {
        println!("{}", mchose::status::snapshot(explicit.as_deref()));
        return Ok(());
    }
    let mouse = open_device(explicit.as_deref())?;
    match mouse.family {
        Family::G3 => return run_g3(&mouse, command, &args, raw_flag, stage_opt, list_opt),
        Family::V3 => return run_v3(&mouse, command, &args, raw_flag, stage_opt, list_opt),
        Family::L7 => {}
    }
    let dev = &mouse.dev;
    let identity = proto::identity(dev).map_err(io)?;
    let model = proto::model(identity.pid);

    match command {
        "info" => info(dev),
        "show" => show(dev, raw_flag, model, identity.connect_mode == 0),
        "dpi" => {
            if let Some(list) = list_opt {
                dpi_list(dev, &list, model)
            } else {
                let value: u16 = num(args.get(1), "dpi <value>")?;
                let stage = match stage_opt {
                    Some(s) => Some(s.parse::<u8>().map_err(|_| "--stage takes 0-5")?),
                    None => None,
                };
                dpi(dev, value, args.get(2).map(|v| v.parse::<u16>().map_err(|_| "invalid Y DPI")).transpose()?, stage, model, identity.connect_mode == 0)
            }
        }
        "stage" => stage(dev, num(args.get(1), "stage <0-5>")?, model),
        "rate" => rate(dev, num(args.get(1), "rate <hz>")?, identity.connect_mode),
        "debounce" => debounce(dev, num(args.get(1), "debounce <ms>")?),
        "sleep" => sleep_minutes(dev, num(args.get(1), "sleep <minutes>")?),
        "apply-mhub-profile" => {
            let [_, slot, link, file, preview] = args.as_slice() else {
                return Err("Open and confirm the M HUB profile preview before applying it.".into());
            };
            let slot: u8 = slot.parse().map_err(|_| "Invalid onboard slot.")?;
            let preview = serde_json::from_str(preview).map_err(|_| "Invalid M HUB profile preview.")?;
            let backup = mchose::mhub_import::apply(
                dev, &identity, slot, link, std::path::Path::new(file), &preview, &state_dir(),
            )?;
            println!("Applied to onboard slot {}. Backup saved at {}", slot + 1, backup.display());
            Ok(())
        }
        "restore-mhub-backup" => {
            let [_, file] = args.as_slice() else {
                return Err("usage: mchose restore-mhub-backup <file>".into());
            };
            let (slot, backup) = mchose::mhub_import::restore(
                dev, &identity, std::path::Path::new(file), &state_dir(),
            )?;
            println!("Restored onboard slot {}. Pre-restore backup saved at {}", slot + 1, backup.display());
            Ok(())
        }
        "profile" if args.get(1).is_some_and(|arg| arg == "rename") => {
            if identity.pid != proto::L7_ULTRA_PLUS_PID {
                return Err("Renaming onboard profiles is unavailable on this model".into());
            }
            if args.len() != 4 {
                return Err("usage: mchose profile rename <0-2> -- <name>".into());
            }
            let slot: u8 = num(args.get(2), "profile rename <0-2> -- <name>")?;
            if slot > 2 {
                return Err("profile takes 0, 1 or 2".into());
            }
            let name = &args[3];
            proto::rename_ultra_plus_profile(dev, slot, name).map_err(io)?;
            println!("Onboard profile {} renamed to {name:?}", slot + 1);
            Ok(())
        }
        "profile" => {
            let p: u8 = num(args.get(1), "profile <0-2>")?;
            if p > 2 { return Err("profile takes 0, 1 or 2".into()); }
            backup_once(dev)?;
            proto::set_profile(dev, p).map_err(io)?;
            proto::confirm_where(dev, "profile change", |config| config.profile() == p).map_err(io)?;
            println!("profile {p}");
            Ok(())
        }
        "lod" => {
            let mm = args.get(1).ok_or("lod <mm>")?;
            let index = model.lod_index(mm).ok_or_else(|| format!("lod takes {}", model.lod.join(", ")))?;
            flags(dev, model, |lod, _, _, _| *lod = index)?;
            println!("lift-off distance {mm} mm");
            Ok(())
        }
        "stage-count" => {
            let n: u8 = num(args.get(1), "stage-count <1-6>")?;
            if !(1..=6).contains(&n) { return Err("stage count must be 1-6".into()); }
            edit_dpi(dev, model, Config::read(dev).map_err(io)?, |c| { c.set_enabled_stages(n); if c.wireless_dpi_stage() >= n || c.wired_dpi_stage() >= n { c.set_dpi_stage(n - 1); } })?;
            Ok(())
        }
        "button" => {
            let index: usize = num(args.get(1), "button <index> <type> <value>")?;
            let kind: u8 = num(args.get(2), "button <index> <type> <value>")?;
            let value: u32 = num(args.get(3), "button <index> <type> <value>")?;
            backup_once(dev)?;
            proto::set_button(dev, index, kind, value).map_err(io)
        }
        "motion-sync" => {
            let on = onoff(args.get(1))? == 1;
            flags(dev, model, |_, _, _, sync| *sync = on)?;
            println!("motion sync {}", onoff_str(on));
            Ok(())
        }
        "ripple" => {
            let on = onoff(args.get(1))? == 1;
            flags(dev, model, |_, r, _, _| *r = on)?;
            println!("ripple control {}", onoff_str(on));
            Ok(())
        }
        "angle-snap" => {
            let on = onoff(args.get(1))? == 1;
            flags(dev, model, |_, _, a, _| *a = on)?;
            println!("angle snapping {}", onoff_str(on));
            Ok(())
        }
        "performance-mode" => {
            let input = args.get(1).ok_or("performance-mode <performance|gaming|extreme>")?;
            let mode = match input.to_ascii_lowercase().as_str() {
                "1" | "performance" => 1,
                "2" | "gaming" => 2,
                "3" | "extreme" => 3,
                _ => return Err("performance-mode takes performance, gaming or extreme".into()),
            };
            performance_mode(dev, model, mode)
        }
        "sensor-rotation" => {
            let angle: i8 = num(args.get(1), "sensor-rotation <-30..30>")?;
            if identity.pid != proto::L7_ULTRA_PLUS_PID {
                return Err("Sensor rotation is unavailable on this model".into());
            }
            if !(-30..=30).contains(&angle) {
                return Err("Sensor rotation must be between -30 and 30 degrees".into());
            }
            let c = Config::read(dev).map_err(io)?;
            save_original(&c)?;
            proto::set_ultra_plus_rotation(dev, identity.pid, &c, angle).map_err(io)?;
            println!("sensor rotation {angle}°");
            Ok(())
        }
        "game-mode" => {
            let mode: u8 = num(args.get(1), "game-mode <1|2|3>")?;
            if !(1..=3).contains(&mode) {
                return Err("game-mode takes 1, 2 or 3".into());
            }
            if model.axes {
                return performance_mode(dev, model, mode);
            }
            backup_once(dev)?;
            proto::set_game_mode(dev, mode).map_err(io)?;
            std::thread::sleep(std::time::Duration::from_millis(60));
            let (_, _, _, got) = proto::basics(dev).map_err(io)?;
            if got != mode {
                return Err(format!("the mouse did not take game mode {mode} (it reports {got})"));
            }
            println!("game mode {mode}");
            Ok(())
        }
        "backup" => backup(dev, args.get(1).map(PathBuf::from)),
        "restore" => restore(dev, args.get(1).ok_or("usage: mchose restore <file>")?, model),
        "preset" => match args.get(1).map(String::as_str) {
            None => list_presets(dev),
            Some("save") => {
                let name = args.get(2).ok_or("usage: mchose preset save <name>")?;
                let now = preset::current(dev).map_err(io)?;
                preset::save(name, &now).map_err(io)?;
                println!("saved preset {name:?} to {}", preset::path().display());
                Ok(())
            }
            Some(name) => {
                let p = preset::get(name)
                    .ok_or_else(|| format!("no preset {name:?}. Try: mchose preset"))?;
                backup_once(dev)?;
                preset::apply(dev, &p).map_err(io)?;
                println!("{name}");
                describe(&p, "  ");
                Ok(())
            }
        },
        "raw" => raw(dev, &args[1..]),
        other => Err(format!("unknown command {other:?}, try --help")),
    }
}

// ------------------------------------------------------------------ device

fn devices() -> R {
    let found = mchose::device::candidates().map_err(io)?;
    if found.is_empty() {
        println!("no MCHOSE configuration interface found");
        return Ok(());
    }
    for n in found {
        let family = device::family_of(&n).label();
        println!(
            "{}  {:04x}:{:04x}  {}  [{family}]",
            n.dev.display(),
            n.vid,
            n.pid,
            n.name
        );
    }
    Ok(())
}

fn open_device(explicit: Option<&str>) -> Result<Mouse, String> {
    if let Some(path) = explicit {
        return mchose::device::open_path(std::path::Path::new(path)).map_err(|e| open_hint(path, e));
    }
    mchose::device::open().map_err(io)
}

fn open_hint(path: &str, e: std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::PermissionDenied {
        format!(
            "cannot open {path}: permission denied.\n\
             Install the udev rule once, then replug:\n  \
             sudo cp 70-mchose.rules /etc/udev/rules.d/ && sudo udevadm control --reload && sudo udevadm trigger"
        )
    } else {
        format!("cannot open {path}: {e}")
    }
}

// ----------------------------------------------------------------- reading

fn info(dev: &HidRaw) -> R {
    let id = proto::identity(dev).map_err(io)?;
    let version = proto::version_string(dev).unwrap_or_default();
    println!("device      {:04x}:{:04x}  {}", id.vid, id.pid, proto::model(id.pid).name);
    if version.is_empty() {
        println!("firmware    {:#010x}", id.firmware);
    } else {
        println!("firmware    {version}");
    }
    if let Some(version) = proto::receiver_version_string(dev, &id) {
        println!("receiver firmware {version}");
    }
    println!(
        "link        {} ({})",
        link_name(id.connect_mode),
        if id.connected { "online" } else { "offline" }
    );
    println!(
        "battery     {} %{}",
        id.battery,
        if id.charging != 0 { ", charging" } else { "" }
    );
    Ok(())
}

fn link_name(mode: u8) -> &'static str {
    match mode {
        0 => "wired",
        1 => "2.4 GHz",
        2 => "bluetooth",
        _ => "unknown",
    }
}

fn show(dev: &HidRaw, raw_flag: bool, model: proto::Model, wired: bool) -> R {
    let c = Config::read(dev).map_err(io)?;
    let active = if wired { c.wired_dpi_stage() } else { c.wireless_dpi_stage() } as usize;
    if model.axes {
        let profile_name = proto::profile_name(dev, c.profile()).ok();
        println!("profile     {}{}", c.profile(), profile_name.map(|name| format!(" ({name})")).unwrap_or_default());
    } else {
        println!("profile     {}", c.profile());
    }
    println!("stages      {} enabled", c.enabled_stages());
    for s in 0..DPI_STAGES {
        let mark = if s == active { "*" } else { " " };
        let y = c.dpi_y(s);
        let axis = if y != 0 && y != c.dpi(s) { format!("  (Y {y})") } else { String::new() };
        println!("  {mark} {s}       {} dpi{axis}", c.dpi(s));
    }
    println!("rate        {} (wired), {} (wireless)", rate_name(c.wired_rate_index()), rate_name(c.wireless_rate_index()));
    println!("debounce    {} ms", c.debounce_ms());
    println!(
        "sleep       {}",
        if c.sleep_minutes() == 0 { "off".to_string() } else { format!("{} min", c.sleep_minutes()) }
    );
    let (ripple, angle_snap, motion_sync) = c.perf_flags();
    println!("ripple      {}", onoff_str(ripple));
    println!("angle snap  {}", onoff_str(angle_snap));
    println!("motion sync {}", onoff_str(motion_sync));
    println!("sensor      {:#04x}", c.sensor());
    if model.axes {
        println!("performance mode {}", proto::PERFORMANCE_MODES[c.performance_mode() as usize - 1]);
    } else if let Ok((_, _, _, game)) = proto::basics(dev) {
        println!("game mode   {game}");
    }
    println!("rotate      {}", c.rotate());
    println!(
        "lod         {} mm",
        model.lod_label(model.current_lod(&c)).unwrap_or("unknown")
    );
    if raw_flag {
        println!("\nraw config  {}", proto::hex(&c.body));
    }
    Ok(())
}

fn rate_name(index: u8) -> String {
    RATES
        .get(index as usize)
        .map(|hz| format!("{hz} Hz"))
        .unwrap_or_else(|| format!("index {index}"))
}

// ----------------------------------------------------------------- writing

/// Read, change, write back, then read again and confirm it landed.
fn edit<F: Fn(&mut Config)>(dev: &HidRaw, change: F) -> Result<Config, String> {
    let mut c = Config::read(dev).map_err(io)?;
    save_original(&c)?;
    let before = c.body;
    change(&mut c);
    if before == c.body {
        return Ok(c);
    }
    c.write(dev).map_err(io)?;
    proto::confirm(dev, &c).map_err(io)
}

fn edit_dpi<F: Fn(&mut Config)>(dev: &HidRaw, model: proto::Model, mut c: Config, change: F) -> Result<Config, String> {
    save_original(&c)?;
    let before = c.body;
    change(&mut c);
    if before == c.body {
        return Ok(c);
    }
    c.write_dpi(dev, model).map_err(io)
}

fn dpi(dev: &HidRaw, value: u16, y: Option<u16>, stage: Option<u8>, model: proto::Model, wired: bool) -> R {
    check_dpi(value, model.dpi_max)?;
    if let Some(y) = y { if !model.axes { return Err("independent axes are unsupported on this model".into()); } check_dpi(y, model.dpi_max)?; }
    let current = Config::read(dev).map_err(io)?;
    let target = stage.unwrap_or(if wired { current.wired_dpi_stage() } else { current.wireless_dpi_stage() }) as usize;
    if target >= DPI_STAGES {
        return Err(format!("stage must be 0-{}", DPI_STAGES - 1));
    }
    edit_dpi(dev, model, current, |c| { c.set_dpi(target, value); if let Some(y) = y { c.set_dpi_y(target, y); } })?;
    println!("stage {target} set to {value} dpi");
    Ok(())
}

fn dpi_list(dev: &HidRaw, list: &str, model: proto::Model) -> R {
    let values: Vec<u16> = list
        .split(',')
        .map(|v| v.trim().parse::<u16>().map_err(|_| format!("{v:?} is not a DPI value")))
        .collect::<Result<_, _>>()?;
    if values.len() != DPI_STAGES {
        return Err(format!("--list takes exactly {DPI_STAGES} comma-separated values"));
    }
    for v in &values {
        check_dpi(*v, model.dpi_max)?;
    }
    edit_dpi(dev, model, Config::read(dev).map_err(io)?, |c| {
        for (s, v) in values.iter().enumerate() {
            c.set_dpi(s, *v);
        }
        c.set_enabled_stages(DPI_STAGES as u8);
    })?;
    println!("stages set to {}", values.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(", "));
    Ok(())
}

fn check_dpi(value: u16, max: u16) -> R {
    if value < 50 || value > max {
        return Err(format!("{value} dpi is outside the sensor range (50 to {max})"));
    }
    if value % 50 != 0 {
        return Err(format!("{value} dpi is not a multiple of 50"));
    }
    Ok(())
}

fn stage(dev: &HidRaw, n: u8, model: proto::Model) -> R {
    if n as usize >= DPI_STAGES {
        return Err(format!("stage must be 0-{}", DPI_STAGES - 1));
    }
    let current = Config::read(dev).map_err(io)?;
    if n >= current.enabled_stages() { return Err("DPI stage is disabled".into()); }
    let c = edit_dpi(dev, model, current, |c| c.set_dpi_stage(n))?;
    println!("active stage {n} ({} dpi)", c.dpi(n as usize));
    Ok(())
}

fn rate(dev: &HidRaw, hz: u32, link: u8) -> R {
    if link == 2 && hz > 1000 { return Err("Bluetooth is limited to 1000 Hz".into()); }
    let index = RATES
        .iter()
        .position(|r| *r == hz)
        .ok_or_else(|| format!("rate must be one of {}", RATES.map(|r| r.to_string()).join(", ")))?
        as u8;
    backup_once(dev)?;
    proto::write_rate(dev, index, link == 0).map_err(io)?;
    println!("report rate {hz} Hz");
    Ok(())
}

fn debounce(dev: &HidRaw, ms: u8) -> R {
    if ms > 30 {
        return Err("debounce is 0 to 30 ms".into());
    }
    edit(dev, |c| c.set_debounce_ms(ms))?;
    println!("debounce {ms} ms");
    Ok(())
}

fn sleep_minutes(dev: &HidRaw, minutes: u8) -> R {
    edit(dev, |c| c.set_sleep_minutes(minutes))?;
    if minutes == 0 {
        println!("sleep disabled");
    } else {
        println!("sleep after {minutes} min");
    }
    Ok(())
}

// ------------------------------------------------------------------ backup

fn state_dir() -> PathBuf {
    let base = std::env::var("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".local/state")
        });
    base.join("mchose")
}

fn backup(dev: &HidRaw, to: Option<PathBuf>) -> R {
    let c = Config::read(dev).map_err(io)?;
    let path = to.unwrap_or_else(|| state_dir().join("config.bin"));
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(io)?;
    }
    fs::write(&path, c.body).map_err(io)?;
    println!("saved {}", path.display());
    Ok(())
}

/// Keep one copy of the config as it was before this tool ever wrote to it.
fn backup_once(dev: &HidRaw) -> R {
    let path = state_dir().join("config.original.bin");
    if path.exists() {
        return Ok(());
    }
    save_original(&Config::read(dev).map_err(io)?)
}

fn save_original(c: &Config) -> R {
    let path = state_dir().join("config.original.bin");
    if path.exists() {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(io)?;
    }
    fs::write(&path, c.body).map_err(io)?;
    eprintln!("note: saved the config as it was to {}", path.display());
    Ok(())
}

fn restore(dev: &HidRaw, from: &str, model: proto::Model) -> R {
    let body = fs::read(from).map_err(io)?;
    if body.len() != 63 {
        return Err(format!("{from} is {} bytes, expected 63", body.len()));
    }
    backup_once(dev)?;
    let mut c = Config::read(dev).map_err(io)?;
    c.body.copy_from_slice(&body);
    c.write(dev).map_err(io)?;
    if model.axes {
        c.write_dpi(dev, model).map_err(io)?;
    }
    proto::confirm(dev, &c).map_err(io)?;
    println!("restored from {from}");
    Ok(())
}

// ------------------------------------------------------------------- flags

/// The four sensor flags travel together in one command, so read the live set,
/// change the one asked for, and send them all.
fn flags<F: Fn(&mut u8, &mut bool, &mut bool, &mut bool)>(dev: &HidRaw, model: proto::Model, change: F) -> R {
    backup_once(dev)?;
    let c = Config::read(dev).map_err(io)?;
    let (mut ripple, mut angle_snap, mut motion_sync) = c.perf_flags();
    let mut lod = model.current_lod(&c);
    change(&mut lod, &mut ripple, &mut angle_snap, &mut motion_sync);
    proto::set_model_performance(dev, model, &c, lod, (ripple, angle_snap, motion_sync), None).map_err(io)
}

fn performance_mode(dev: &HidRaw, model: proto::Model, mode: u8) -> R {
    if !model.axes {
        return Err("Performance mode selection is unavailable on this model".into());
    }
    let c = Config::read(dev).map_err(io)?;
    save_original(&c)?;
    proto::set_model_performance(dev, model, &c, model.current_lod(&c), c.perf_flags(), Some(mode)).map_err(io)?;
    println!("performance mode {}", proto::PERFORMANCE_MODES[mode as usize - 1]);
    Ok(())
}

// ----------------------------------------------------------------- presets

fn list_presets(dev: &HidRaw) -> R {
    let now = preset::current(dev).ok();
    for (name, p) in preset::all() {
        let live = now.as_ref().is_some_and(|current| p.matches_l7(current));
        println!("{} {name}", if live { "*" } else { " " });
        describe(&p, "    ");
        println!();
    }
    if now.is_none() {
        return Ok(());
    }
    if !preset::all().values().any(|p| now.as_ref().is_some_and(|current| p.matches_l7(current))) {
        println!("  the mouse is on none of these. `mchose preset save <name>` keeps it.");
    }
    Ok(())
}

fn describe(p: &Preset, pad: &str) {
    let dpi = if p.y_dpi() != p.dpi {
        format!("{} X / {} Y", p.dpi, p.y_dpi())
    } else {
        p.dpi.to_string()
    };
    println!("{pad}{dpi} dpi on stage {}, {} Hz", p.stage, p.rate_hz);
    println!(
        "{pad}lift-off {} mm, motion sync {}, ripple {}, angle snap {}",
        match p.lod { 0 => "1", 2 => "0.7", _ => "2" },
        onoff_str(p.motion_sync),
        onoff_str(p.ripple),
        onoff_str(p.angle_snap)
    );
    println!(
        "{pad}debounce {} ms, sleep {}, game mode {}",
        p.debounce_ms,
        if p.sleep_min == 0 { "off".into() } else { format!("{} min", p.sleep_min) },
        if p.game_mode == 0 { "unavailable".into() } else { p.game_mode.to_string() }
    );
}

// --------------------------------------------------------------------- raw

fn raw(dev: &HidRaw, args: &[String]) -> R {
    let report = args
        .first()
        .and_then(|v| u8::from_str_radix(v.trim_start_matches("0x"), 16).ok())
        .ok_or("raw <11|12> <hex bytes...>")?;
    let body: Vec<u8> = args[1..]
        .iter()
        .map(|v| u8::from_str_radix(v.trim_start_matches("0x"), 16).map_err(|_| format!("{v:?} is not a hex byte")))
        .collect::<Result<_, _>>()?;
    if body.is_empty() {
        return Err("give at least the command byte".into());
    }
    match proto::request(dev, report, &body) {
        Ok(reply) => println!("{}", proto::hex(&reply)),
        Err(e) => {
            proto::send(dev, report, &body).map_err(io)?;
            println!("sent, no matching reply ({e})");
        }
    }
    Ok(())
}

// --------------------------------------------------------------- g3 family
//
// Same commands, second wire protocol. The G3 family keeps its whole config
// in one frame (cmd 0x0E/0x0F), so every write is read-change-write-confirm.
// What the G3 V2 does not have (profiles, game mode, motion sync, ripple)
// gets a clear error instead of silently writing L7 frames into the void.

fn run_g3(
    m: &Mouse,
    command: &str,
    args: &[String],
    raw_flag: bool,
    stage_opt: Option<String>,
    list_opt: Option<String>,
) -> R {
    match command {
        "info" => g3_info(m),
        "show" => g3_show(m, raw_flag),
        "dpi" => {
            if let Some(list) = list_opt {
                g3_dpi_list(m, &list)
            } else {
                let value: u16 = num(args.get(1), "dpi <value>")?;
                let stage = match stage_opt {
                    Some(s) => Some(s.parse::<u8>().map_err(|_| "--stage takes 0-5")?),
                    None => None,
                };
                if args.get(2).is_some() { return Err("independent axes are unsupported on this model".into()); }
                g3_dpi(m, value, stage)
            }
        }
        "stage-count" => { let n: u8 = num(args.get(1), "stage-count <1-6>")?; if !(1..=6).contains(&n) { return Err("stage count must be 1-6".into()); } g3_edit(m, |d| { d.dpi_count = n; d.dpi_index = d.dpi_index.min(n-1); })?; Ok(()) },
        "stage" => g3_stage(m, num(args.get(1), "stage <0-5>")?),
        "rate" => g3_rate(m, num(args.get(1), "rate <hz>")?),
        "debounce" => g3_debounce(m, num(args.get(1), "debounce <ms>")?),
        "sleep" => g3_sleep(m, num(args.get(1), "sleep <minutes>")?),
        "lod" => {
            let mm: u8 = num(args.get(1), "lod <mm>")?;
            if !(1..=2).contains(&mm) {
                return Err("lod takes 1 or 2 (mm)".into());
            }
            g3_edit(m, |c| c.lod = mm)?;
            println!("lift-off distance {mm} mm");
            Ok(())
        }
        "angle-snap" => {
            let on = onoff(args.get(1))? == 1;
            // Bit 0 of the sensor flags is what the vendor UI calls line
            // correction; same idea as the L7 family's angle snapping.
            g3_edit(m, |c| c.sensor = if on { c.sensor | 1 } else { c.sensor & !1 })?;
            println!("angle snapping {}", onoff_str(on));
            Ok(())
        }
        "backup" => g3_backup(m, args.get(1).map(PathBuf::from)),
        "restore" => g3_restore(m, args.get(1).ok_or("usage: mchose restore <file>")?),
        "preset" => match args.get(1).map(String::as_str) {
            None => g3_list_presets(m),
            Some("save") => Err("preset save is only implemented for the L7 family".into()),
            Some(name) => g3_preset_apply(m, name),
        },
        "raw" => g3_raw(m, &args[1..]),
        "profile" | "game-mode" | "motion-sync" | "ripple" => Err(format!(
            "{command} is an L7-family command; this model does not have it"
        )),
        other => Err(format!("unknown command {other:?}, try --help")),
    }
}

/// Read, change, write back, then read again and confirm it landed.
fn g3_edit<F: Fn(&mut g3::Config)>(m: &Mouse, change: F) -> Result<g3::Config, String> {
    if let Some(path) = g3::backup_once(&m.dev).map_err(io)? {
        eprintln!("note: saved the config as it was to {}", path.display());
    }
    g3::edit(m, change).map_err(io)
}

fn g3_info(m: &Mouse) -> R {
    let version = g3::version(&m.dev).unwrap_or_else(|_| "unknown".into());
    println!("device      {:04x}:{:04x}  {}", m.vid, m.pid, m.name);
    println!("firmware    {version}");
    // The G3 V2's wired interface is pid 0x418c; anything else is a dongle.
    if m.pid == 0x418c {
        println!("link        wired");
    } else {
        let online = g3::online(&m.dev).map_err(io)?;
        println!(
            "link        2.4 GHz ({})",
            if online != 0 { "online" } else { "offline" }
        );
    }
    let (pct, charging) = g3::battery(&m.dev).map_err(io)?;
    println!("battery     {} %{}", pct, if charging { ", charging" } else { "" });
    Ok(())
}

fn g3_show(m: &Mouse, raw_flag: bool) -> R {
    let c = g3::Config::read(&m.dev).map_err(io)?;
    if c.stub {
        println!("note        this node serves no live config; these are the factory defaults");
    }
    println!("stages      {} enabled", c.dpi_count);
    for s in 0..g3::DPI_STAGES {
        let mark = if s == c.dpi_index as usize { "*" } else { " " };
        println!("  {mark} {s}       {} dpi", c.dpi[s]);
    }
    println!(
        "rate        {}",
        g3::RATES
            .get(c.rate as usize)
            .map(|hz| format!("{hz} Hz"))
            .unwrap_or_else(|| format!("index {}", c.rate))
    );
    println!("debounce    {} ms", c.debounce_ms);
    println!(
        "sleep       {}",
        if c.sleep_min == 0 { "off".to_string() } else { format!("{} min", c.sleep_min) }
    );
    println!("scroll      {}", if c.scroll_reverse { "reversed" } else { "normal" });
    println!("angle snap  {}", onoff_str(c.sensor & 1 != 0));
    println!("highspeed   {}", onoff_str(c.highspeed));
    println!("rotate      {}°", c.angle);
    println!("lod         {} mm", c.lod);
    if raw_flag {
        let raw = g3::read_raw(&m.dev).map_err(io)?;
        println!("\nraw config  {}", proto::hex(&raw));
    }
    Ok(())
}

fn g3_check_dpi(value: u16) -> R {
    if !(g3::DPI_MIN..=g3::DPI_MAX).contains(&value) {
        return Err(format!(
            "{value} dpi is outside the sensor range ({} to {})",
            g3::DPI_MIN,
            g3::DPI_MAX
        ));
    }
    Ok(())
}

fn g3_dpi(m: &Mouse, value: u16, stage: Option<u8>) -> R {
    g3_check_dpi(value)?;
    let current = g3::Config::read(&m.dev).map_err(io)?;
    let target = stage.unwrap_or(current.dpi_index) as usize;
    if target >= g3::DPI_STAGES {
        return Err(format!("stage must be 0-{}", g3::DPI_STAGES - 1));
    }
    g3_edit(m, |c| c.dpi[target] = value)?;
    println!("stage {target} set to {value} dpi");
    Ok(())
}

fn g3_dpi_list(m: &Mouse, list: &str) -> R {
    let values: Vec<u16> = list
        .split(',')
        .map(|v| v.trim().parse::<u16>().map_err(|_| format!("{v:?} is not a DPI value")))
        .collect::<Result<_, _>>()?;
    if values.len() != g3::DPI_STAGES {
        return Err(format!("--list takes exactly {} comma-separated values", g3::DPI_STAGES));
    }
    for v in &values {
        g3_check_dpi(*v)?;
    }
    g3_edit(m, |c| {
        c.dpi.copy_from_slice(&values);
        c.dpi_count = g3::DPI_STAGES as u8;
    })?;
    println!("stages set to {}", values.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(", "));
    Ok(())
}

fn g3_stage(m: &Mouse, n: u8) -> R {
    let current = g3::Config::read(&m.dev).map_err(io)?;
    if n >= current.dpi_count {
        return Err(format!("only stages 0-{} are enabled", current.dpi_count - 1));
    }
    let c = g3_edit(m, |c| c.dpi_index = n)?;
    println!("active stage {n} ({} dpi)", c.dpi[n as usize]);
    Ok(())
}

fn g3_rate(m: &Mouse, hz: u32) -> R {
    let index = g3::RATES
        .iter()
        .position(|r| *r == hz)
        .ok_or_else(|| format!("rate must be one of {}", g3::RATES.map(|r| r.to_string()).join(", ")))?
        as u8;
    g3_edit(m, |c| c.rate = index)?;
    println!("report rate {hz} Hz");
    Ok(())
}

fn g3_debounce(m: &Mouse, ms: u8) -> R {
    if ms > 30 {
        return Err("debounce is 0 to 30 ms".into());
    }
    g3_edit(m, |c| c.debounce_ms = ms)?;
    println!("debounce {ms} ms");
    Ok(())
}

fn g3_sleep(m: &Mouse, minutes: u8) -> R {
    if minutes > 100 {
        return Err("sleep is 0 to 100 minutes, 0 disables".into());
    }
    g3_edit(m, |c| c.sleep_min = minutes)?;
    if minutes == 0 {
        println!("sleep disabled");
    } else {
        println!("sleep after {minutes} min");
    }
    Ok(())
}

fn g3_backup(m: &Mouse, to: Option<PathBuf>) -> R {
    let raw = g3::read_raw(&m.dev).map_err(io)?;
    let path = to.unwrap_or_else(|| state_dir().join("config-g3.bin"));
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(io)?;
    }
    fs::write(&path, raw).map_err(io)?;
    println!("saved {}", path.display());
    Ok(())
}

fn g3_restore(m: &Mouse, from: &str) -> R {
    let raw = fs::read(from).map_err(io)?;
    if raw.len() != g3::FRAME {
        return Err(format!("{from} is {} bytes, expected {}", raw.len(), g3::FRAME));
    }
    let c = g3::Config::parse(&raw).map_err(io)?;
    if c.stub { return Err("Backup contains no live configuration".into()); }
    g3_edit(m, |config| *config = c.clone())?;
    println!("restored from {from}");
    Ok(())
}

/// The L7-only preset fields (game mode, motion sync, ripple) are skipped.
fn g3_preset_apply(m: &Mouse, name: &str) -> R {
    let p = preset::get(name).ok_or_else(|| format!("no preset {name:?}. Try: mchose preset"))?;
    g3_check_dpi(p.dpi)?;
    g3_edit(m, |c| c.apply_preset(&p))?;
    println!("{name}");
    describe(&p, "  ");
    println!("  (game mode, motion sync and ripple are L7-only; left untouched)");
    Ok(())
}

fn g3_list_presets(m: &Mouse) -> R {
    let now = g3::Config::read(&m.dev).map_err(io)?;
    for (name, p) in preset::all() {
        let live = now.matches_preset(&p);
        println!("{} {name}", if live { "*" } else { " " });
        describe(&p, "    ");
        println!();
    }
    Ok(())
}

fn g3_raw(m: &Mouse, args: &[String]) -> R {
    let bytes: Vec<u8> = args
        .iter()
        .map(|v| u8::from_str_radix(v.trim_start_matches("0x"), 16).map_err(|_| format!("{v:?} is not a hex byte")))
        .collect::<Result<_, _>>()?;
    let (cmd, rest) = bytes.split_first().ok_or("raw <cmd> <hex bytes...>")?;
    if rest.len() > g3::FRAME - 2 {
        return Err(format!("payload too long ({} bytes, max {})", rest.len(), g3::FRAME - 2));
    }
    match g3::request(&m.dev, *cmd, rest) {
        Ok(reply) => println!("{}", proto::hex(&reply)),
        Err(e) => return Err(format!("no matching reply ({e})")),
    }
    Ok(())
}

// --------------------------------------------------------------- v3 family
//
// Third wire protocol: 64-byte interrupt reports on report ID 0x4D with
// 16-bit command IDs and an XOR checksum (A7 V3, A7 V3 Ultra+, K7 V2 Ultra+,
// A5 V3, K5, R7 Ultra, V7, G3 V3).

fn run_v3(
    m: &Mouse,
    command: &str,
    args: &[String],
    raw_flag: bool,
    stage_opt: Option<String>,
    list_opt: Option<String>,
) -> R {
    match command {
        "info" => v3_info(m),
        "show" => v3_show(m, raw_flag),
        "dpi" => {
            if let Some(list) = list_opt {
                v3_dpi_list(m, &list)
            } else {
                let value: u16 = num(args.get(1), "dpi <value>")?;
                let stage = match stage_opt {
                    Some(s) => Some(s.parse::<u8>().map_err(|_| "--stage takes 0-5")?),
                    None => None,
                };
                v3_dpi(m, value, args.get(2).map(|v| v.parse::<u16>().map_err(|_| "invalid Y DPI")).transpose()?, stage)
            }
        }
        "stage-count" => { let n: u8 = num(args.get(1), "stage-count <1-6>")?; if !(1..=6).contains(&n) { return Err("stage count must be 1-6".into()); } v3_edit_dpi(m, |d| { d.dpi_count = n; d.dpi_index = d.dpi_index.min(n-1); })?; Ok(()) },
        "stage" => v3_stage(m, num(args.get(1), "stage <0-5>")?),
        "rate" => v3_rate(m, num(args.get(1), "rate <hz>")?),
        "debounce" => v3_debounce(m, num(args.get(1), "debounce <ms>")?),
        "sleep" => v3_sleep(m, num(args.get(1), "sleep <minutes>")?),
        "profile" => {
            let p: u8 = num(args.get(1), "profile <0-2>")?;
            if p > 2 {
                return Err("profile takes 0, 1 or 2".into());
            }
            v3_backup_once(m)?;
            v3::ensure_writable(m).map_err(io)?;
            v3::set_profile(&m.dev, p).map_err(io)?;
            std::thread::sleep(std::time::Duration::from_millis(120));
            if v3::CommonConfig::read(&m.dev).map_err(io)?.profile_index != p { return Err("profile change not confirmed".into()); }
            println!("profile {p}");
            Ok(())
        }
        "lod" => {
            let spec = v3::model_spec(m.pid, &m.name);
            let raw = args.get(1).ok_or("usage: mchose lod <mm>")?;
            let index = spec.parse_lod(raw)?;
            v3_backup_once(m)?;
            v3::set_lod(m, index).map_err(io)?;
            println!("lift-off distance {}", spec.lod_label(index));
            Ok(())
        }
        "motion-sync" => {
            let on = onoff(args.get(1))? == 1;
            v3_edit_common(m, |c| {
                let (r, a) = (c.ripple(), c.angle_snap());
                c.set_perf_flags(r, a, on);
            })?;
            println!("motion sync {}", onoff_str(on));
            Ok(())
        }
        "ripple" => {
            let on = onoff(args.get(1))? == 1;
            v3_edit_common(m, |c| {
                let (a, ms) = (c.angle_snap(), c.motion_sync());
                c.set_perf_flags(on, a, ms);
            })?;
            println!("ripple control {}", onoff_str(on));
            Ok(())
        }
        "angle-snap" => {
            let on = onoff(args.get(1))? == 1;
            v3_edit_common(m, |c| {
                let (r, ms) = (c.ripple(), c.motion_sync());
                c.set_perf_flags(r, on, ms);
            })?;
            println!("angle snapping {}", onoff_str(on));
            Ok(())
        }
        "game-mode" => {
            let mode: u8 = num(args.get(1), "game-mode <1|2|3>")?;
            if !(1..=3).contains(&mode) {
                return Err("game-mode takes 1, 2 or 3".into());
            }
            v3_edit_common(m, |c| c.set_game_mode(mode))?;
            println!("game mode {mode}");
            Ok(())
        }
        "backup" => v3_backup(m, args.get(1).map(PathBuf::from)),
        "restore" => v3_restore(m, args.get(1).ok_or("usage: mchose restore <file>")?),
        "preset" => match args.get(1).map(String::as_str) {
            None => v3_list_presets(m),
            Some("save") => {
                let name = args.get(2).ok_or("usage: mchose preset save <name>")?;
                let now = v3_current_preset(m)?;
                preset::save(name, &now).map_err(io)?;
                println!("saved preset {name:?} to {}", preset::path().display());
                Ok(())
            }
            Some(name) => v3_preset_apply(m, name),
        },
        "raw" => v3_raw(m, &args[1..]),
        other => Err(format!("unknown command {other:?}, try --help")),
    }
}

fn v3_backup_once(m: &Mouse) -> R {
    if let Some(path) = v3::backup_once(m).map_err(io)? {
        eprintln!("note: saved the config as it was to {}", path.display());
    }
    Ok(())
}

fn v3_edit_common<F: Fn(&mut v3::CommonConfig)>(m: &Mouse, change: F) -> Result<v3::CommonConfig, String> {
    v3_backup_once(m)?;
    v3::edit_common(m, change).map_err(io)
}

fn v3_edit_dpi<F: Fn(&mut v3::DpiConfig)>(m: &Mouse, change: F) -> Result<v3::DpiConfig, String> {
    v3_backup_once(m)?;
    v3::edit_dpi(m, change).map_err(io)
}

fn v3_info(m: &Mouse) -> R {
    let info = v3::info(&m.dev).map_err(io)?;
    let mouse_ver = v3::version(&m.dev, 0).ok();
    let dongle_ver = if v3::is_dongle(m.pid) {
        v3::version(&m.dev, 1).ok()
    } else {
        None
    };
    println!("device      {:04x}:{:04x}  {}", m.vid, m.pid, m.name);
    match (mouse_ver, dongle_ver) {
        (Some(mv), Some(dv)) => println!("firmware    V{mv} (receiver V{dv})"),
        (Some(mv), None) => println!("firmware    V{mv}"),
        (None, Some(dv)) => println!("firmware    receiver V{dv}"),
        (None, None) => println!("firmware    unknown"),
    }
    if v3::is_dongle(m.pid) {
        println!(
            "link        2.4 GHz ({})",
            if info.connect_status != 0 || info.battery > 0 { "online" } else { "offline" }
        );
    } else {
        println!("link        wired");
    }
    println!(
        "battery     {} %{}",
        info.battery,
        if info.charging { ", charging" } else { "" }
    );
    Ok(())
}

fn v3_show(m: &Mouse, raw_flag: bool) -> R {
    let spec = v3::model_spec(m.pid, &m.name);
    let full = v3::FullConfig::read(m).map_err(io)?;
    let c = &full.common;
    let d = &full.dpi;
    let rate_str = |idx: u8| {
        spec.rates
            .get(idx as usize)
            .map(|hz| format!("{hz} Hz"))
            .unwrap_or_else(|| format!("index {idx}"))
    };
    println!("profile     {}", c.profile_index);
    println!("stages      {} enabled", d.dpi_count);
    for s in 0..v3::DPI_STAGES {
        let mark = if s == d.dpi_index as usize { "*" } else { " " };
        let axis = if d.has_y && d.dpi_y[s] != d.dpi[s] {
            format!("  (Y {})", d.dpi_y[s])
        } else {
            String::new()
        };
        println!("  {mark} {s}       {} dpi{axis}", d.dpi[s]);
    }
    println!(
        "rate        {} (wired), {} (wireless)",
        rate_str(c.usb_rate),
        rate_str(c.wireless_rate)
    );
    if c.left_debounce_ms == c.right_debounce_ms {
        println!("debounce    {} ms", c.left_debounce_ms);
    } else {
        println!("debounce    {} ms (left), {} ms (right)", c.left_debounce_ms, c.right_debounce_ms);
    }
    println!(
        "sleep       {}",
        if c.effective_sleep_min() == 0 {
            "off".to_string()
        } else {
            format!("{} min", c.effective_sleep_min())
        }
    );
    println!("ripple      {}", onoff_str(c.ripple()));
    println!("angle snap  {}", onoff_str(c.angle_snap()));
    println!("motion sync {}", onoff_str(c.motion_sync()));
    println!("game mode   {}", c.game_mode());
    println!("lod         {}", spec.lod_label(full.lod_index));
    println!("rotate      {}°", (c.rotate_val as i16) * 4);
    println!("sensor      {:#04x}", c.sensor);
    if raw_flag {
        println!("\nraw config  {}", proto::hex(&full.to_bytes()));
    }
    Ok(())
}

fn v3_check_dpi(m: &Mouse, value: u16) -> R {
    let spec = v3::model_spec(m.pid, &m.name);
    if !(v3::DPI_MIN..=spec.dpi_max).contains(&value) {
        return Err(format!(
            "{value} dpi is outside the sensor range ({} to {})",
            v3::DPI_MIN,
            spec.dpi_max
        ));
    }
    Ok(())
}

fn v3_dpi(m: &Mouse, value: u16, y: Option<u16>, stage: Option<u8>) -> R {
    if let Some(y) = y { v3_check_dpi(m, y)?; }
    v3_check_dpi(m, value)?;
    let common = v3::CommonConfig::read(&m.dev).map_err(io)?;
    let current = v3::DpiConfig::read(&m.dev, common.profile_index).map_err(io)?;
    let target = stage.unwrap_or(current.dpi_index) as usize;
    if target >= v3::DPI_STAGES {
        return Err(format!("stage must be 0-{}", v3::DPI_STAGES - 1));
    }
    v3_edit_dpi(m, |d| {
        d.dpi[target] = value;
        d.dpi_y[target] = y.unwrap_or(value);
        if y.is_some() { d.has_y = true; }
    })?;
    println!("stage {target} set to {value} dpi");
    Ok(())
}

fn v3_dpi_list(m: &Mouse, list: &str) -> R {
    let values: Vec<u16> = list
        .split(',')
        .map(|v| v.trim().parse::<u16>().map_err(|_| format!("{v:?} is not a DPI value")))
        .collect::<Result<_, _>>()?;
    if values.len() != v3::DPI_STAGES {
        return Err(format!("--list takes exactly {} comma-separated values", v3::DPI_STAGES));
    }
    for v in &values {
        v3_check_dpi(m, *v)?;
    }
    v3_edit_dpi(m, |d| {
        d.dpi.copy_from_slice(&values);
        d.dpi_y.copy_from_slice(&values);
        d.dpi_count = v3::DPI_STAGES as u8;
    })?;
    println!("stages set to {}", values.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(", "));
    Ok(())
}

fn v3_stage(m: &Mouse, n: u8) -> R {
    let common = v3::CommonConfig::read(&m.dev).map_err(io)?;
    let current = v3::DpiConfig::read(&m.dev, common.profile_index).map_err(io)?;
    if n >= current.dpi_count {
        return Err(format!("only stages 0-{} are enabled", current.dpi_count - 1));
    }
    let d = v3_edit_dpi(m, |d| d.dpi_index = n)?;
    v3::edit_common(m, |c| c.dpi_index = n).map_err(io)?;
    println!("active stage {n} ({} dpi)", d.dpi[n as usize]);
    Ok(())
}

fn v3_rate(m: &Mouse, hz: u32) -> R {
    let spec = v3::model_spec(m.pid, &m.name);
    let index = spec
        .rates
        .iter()
        .position(|&r| r == hz)
        .ok_or_else(|| {
            let list = spec.rates.iter().map(|r| r.to_string()).collect::<Vec<_>>().join(", ");
            format!("rate must be one of {list}")
        })? as u8;
    v3_edit_common(m, |c| {
        c.usb_rate = index;
        c.wireless_rate = index;
    })?;
    println!("report rate {hz} Hz");
    Ok(())
}

fn v3_debounce(m: &Mouse, ms: u8) -> R {
    if ms > 30 {
        return Err("debounce is 0 to 30 ms".into());
    }
    v3_edit_common(m, |c| {
        c.left_debounce_ms = ms;
        c.right_debounce_ms = ms;
    })?;
    println!("debounce {ms} ms");
    Ok(())
}

fn v3_sleep(m: &Mouse, minutes: u8) -> R {
    if minutes > 60 {
        return Err("sleep is 0 to 60 minutes, 0 disables".into());
    }
    v3_edit_common(m, |c| c.set_sleep_minutes(minutes))?;
    if minutes == 0 {
        println!("sleep disabled");
    } else {
        println!("sleep after {minutes} min");
    }
    Ok(())
}

fn v3_backup(m: &Mouse, to: Option<PathBuf>) -> R {
    let full = v3::FullConfig::read(m).map_err(io)?;
    let path = to.unwrap_or_else(|| state_dir().join("config-v3.bin"));
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(io)?;
    }
    fs::write(&path, full.to_bytes()).map_err(io)?;
    println!("saved {}", path.display());
    Ok(())
}

fn v3_restore(m: &Mouse, from: &str) -> R {
    let raw = fs::read(from).map_err(io)?;
    v3_backup_once(m)?;
    v3::restore(m, &raw).map_err(io)?;
    println!("restored from {from}");
    Ok(())
}

fn v3_current_preset(m: &Mouse) -> Result<Preset, String> {
    let spec = v3::model_spec(m.pid, &m.name);
    let full = v3::FullConfig::read(m).map_err(io)?;
    let stage = full.dpi.dpi_index.min(v3::DPI_STAGES as u8 - 1);
    let lod = if full.lod_index == 0 && spec.lod != v3::LodKind::TwoStep { 2 }
        else if full.lod_index <= spec.preset_lod_index(0) { 0 } else { 1 };
    Ok(Preset {
        stage,
        dpi: full.dpi.dpi[stage as usize],
        dpi_y: (full.dpi.has_y && full.dpi.dpi_y[stage as usize] != full.dpi.dpi[stage as usize])
            .then_some(full.dpi.dpi_y[stage as usize]),
        rate_hz: spec.rates.get(if v3::is_dongle(m.pid) { full.common.wireless_rate } else { full.common.usb_rate } as usize).copied().unwrap_or(0),
        lod,
        motion_sync: full.common.motion_sync(),
        ripple: full.common.ripple(),
        angle_snap: full.common.angle_snap(),
        debounce_ms: full.common.left_debounce_ms,
        sleep_min: full.common.effective_sleep_min(),
        game_mode: full.common.game_mode(),
    })
}

fn v3_preset_apply(m: &Mouse, name: &str) -> R {
    let p = preset::get(name).ok_or_else(|| format!("no preset {name:?}. Try: mchose preset"))?;
    v3_check_dpi(m, p.dpi)?;
    v3_check_dpi(m, p.y_dpi())?;
    v3_backup_once(m)?;
    v3::apply_preset(m, &p).map_err(io)?;
    println!("{name}");
    describe(&p, "  ");
    Ok(())
}

fn v3_list_presets(m: &Mouse) -> R {
    let spec = v3::model_spec(m.pid, &m.name);
    let now = v3::FullConfig::read(m).map_err(io)?;
    for (name, p) in preset::all() {
        let live = now.matches_preset(&p, spec, v3::is_dongle(m.pid));
        println!("{} {name}", if live { "*" } else { " " });
        describe(&p, "    ");
        println!();
    }
    Ok(())
}

fn v3_raw(m: &Mouse, args: &[String]) -> R {
    let cmd_str = args.first().ok_or("raw <u16-hex-cmd> [hex bytes...]")?;
    let cmd = u16::from_str_radix(cmd_str.trim_start_matches("0x"), 16)
        .map_err(|_| format!("{cmd_str:?} is not a 16-bit hex command"))?;
    let data: Vec<u8> = args[1..]
        .iter()
        .map(|v| u8::from_str_radix(v.trim_start_matches("0x"), 16).map_err(|_| format!("{v:?} is not a hex byte")))
        .collect::<Result<_, _>>()?;
    if data.len() > v3::FRAME - 9 {
        return Err(format!("payload too long ({} bytes, max {})", data.len(), v3::FRAME - 9));
    }
    match v3::request(&m.dev, cmd, &data) {
        Ok(reply) => println!("{}", proto::hex(&reply)),
        Err(e) => return Err(format!("no matching reply ({e})")),
    }
    Ok(())
}

// ------------------------------------------------------------------- utils

fn onoff_str(v: bool) -> &'static str {
    if v {
        "on"
    } else {
        "off"
    }
}

fn io(e: std::io::Error) -> String {
    e.to_string()
}

fn num<T: std::str::FromStr>(arg: Option<&String>, what: &str) -> Result<T, String> {
    arg.ok_or_else(|| format!("usage: mchose {what}"))?
        .parse()
        .map_err(|_| format!("usage: mchose {what}"))
}

fn onoff(arg: Option<&String>) -> Result<u8, String> {
    match arg.map(String::as_str) {
        Some("on" | "1" | "true") => Ok(1),
        Some("off" | "0" | "false") => Ok(0),
        _ => Err("takes on or off".into()),
    }
}

fn take_flag(args: &mut Vec<String>, name: &str) -> bool {
    if let Some(i) = args.iter().position(|a| a == name) {
        args.remove(i);
        true
    } else {
        false
    }
}

fn take_option(args: &mut Vec<String>, name: &str) -> Option<String> {
    let i = args.iter().position(|a| a == name || a.starts_with(&format!("{name}=")))?;
    let arg = args.remove(i);
    if let Some(v) = arg.strip_prefix(&format!("{name}=")) {
        return Some(v.to_string());
    }
    if i < args.len() {
        Some(args.remove(i))
    } else {
        None
    }
}
