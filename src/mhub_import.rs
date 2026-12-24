//! Apply only mapped settings to an L7 Ultra+ slot, with a recovery file.

use crate::hidraw::HidRaw;
use crate::mhub::{self, ProfileSettings};
use crate::proto::{self, Config, Identity, L7_ULTRA_PLUS_PID};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const BACKUP_FORMAT: &str = "mchose-l7-ultra-plus-slot-v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Link {
    #[serde(rename = "USB")]
    Usb,
    #[serde(rename = "2.4 GHz")]
    Receiver,
}

impl Link {
    fn from_device(identity: &Identity) -> Result<Self, String> {
        if identity.pid != L7_ULTRA_PLUS_PID {
            return Err("M HUB profile application requires an L7 Ultra+.".into());
        }
        match identity.connect_mode {
            0 => Ok(Self::Usb),
            1 if identity.connected => Ok(Self::Receiver),
            _ => Err("Connect the L7 Ultra+ by USB or its 2.4 GHz receiver.".into()),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Usb => "USB",
            Self::Receiver => "2.4 GHz",
        }
    }
}

#[derive(Serialize, Deserialize)]
struct SlotBackup {
    format: String,
    link: Link,
    config: Vec<u8>,
}

pub fn apply(
    dev: &HidRaw,
    identity: &Identity,
    slot: u8,
    link: &str,
    file: &Path,
    preview: &Value,
    state_dir: &Path,
) -> Result<PathBuf, String> {
    let actual_link = Link::from_device(identity)?;
    if actual_link.name() != link {
        return Err("The connection changed. Open the profile preview again.".into());
    }
    let settings = mhub::checked_settings(file, preview)?;
    apply_to_slot(dev, slot, actual_link, &settings, state_dir)
}

pub fn restore(
    dev: &HidRaw,
    identity: &Identity,
    backup_file: &Path,
    state_dir: &Path,
) -> Result<(u8, PathBuf), String> {
    let link = Link::from_device(identity)?;
    let backup = load_backup(backup_file)?;
    if backup.link != link {
        return Err(format!(
            "Connect by {} to restore this slot backup.",
            backup.link.name()
        ));
    }
    let body = backup
        .config
        .try_into()
        .map_err(|_| "Invalid slot backup size.")?;
    let config = Config { body };
    let settings = settings_from_config(&config)?;
    let path = apply_to_slot(dev, config.profile(), link, &settings, state_dir)?;
    Ok((config.profile(), path))
}

fn apply_to_slot(
    dev: &HidRaw,
    slot: u8,
    link: Link,
    settings: &ProfileSettings,
    state_dir: &Path,
) -> Result<PathBuf, String> {
    let current = Config::read(dev).map_err(|e| e.to_string())?;
    in_slot(
        current,
        slot,
        |slot| select_slot(dev, slot),
        || Config::read_once(dev),
        |before| {
            settings_from_config(&before).map_err(|error| {
                format!("The destination settings cannot be backed up for recovery. {error}")
            })?;
            with_backup(state_dir, link, &before, || {
                write_settings(dev, &before, settings, link)
            })
        },
    )
}

fn with_backup(
    state_dir: &Path,
    link: Link,
    before: &Config,
    write: impl FnOnce() -> io::Result<()>,
) -> Result<PathBuf, String> {
    let backup = save_backup(state_dir, link, before)
        .map_err(|error| format!("Could not save the destination backup. {error}"))?;
    write().map_err(|error| {
        format!(
            "Could not finish applying the profile. {error}\nDestination backup saved at {}",
            backup.display()
        )
    })?;
    Ok(backup)
}

/// The configuration report addresses the active slot. After a failure,
/// recover the previous selection only once a live configuration is available.
fn in_slot(
    current: Config,
    slot: u8,
    mut select: impl FnMut(u8) -> io::Result<Config>,
    read_current: impl FnOnce() -> io::Result<Option<Config>>,
    operation: impl FnOnce(Config) -> Result<PathBuf, String>,
) -> Result<PathBuf, String> {
    let original = current.profile();
    if slot > 2 || original > 2 {
        return Err("Invalid onboard slot.".into());
    }
    if original == slot {
        return operation(current);
    }
    let result = select(slot)
        .map_err(|error| format!(
            "Could not confirm destination slot {}. The import stopped before the backup and settings write. {error}",
            slot + 1
        ))
        .and_then(operation);
    if let Err(error) = &result {
        match read_current() {
            Ok(Some(config)) if config.profile() == original => return result,
            Ok(Some(config)) if config.profile() <= 2 => {}
            _ => return Err(format!(
                "{error}\nThe mouse has no readable slot. Move it to reconnect or plug in USB, then check whether slot {} is active.",
                original + 1
            )),
        }
    }
    match select(original) {
        Ok(_) => result,
        Err(error) => {
            let detail = match result {
                Ok(path) => format!(
                    "Profile applied. Destination backup saved at {}",
                    path.display()
                ),
                Err(error) => error,
            };
            Err(format!(
                "{detail}\nCould not return to onboard slot {}. {error}",
                original + 1
            ))
        }
    }
}

fn select_slot(dev: &HidRaw, slot: u8) -> io::Result<Config> {
    proto::set_profile(dev, slot)?;
    // The receiver has taken five seconds to return a live profile after a switch.
    for delay_ms in [350, 650, 1050, 1550, 2000, 2400] {
        sleep(Duration::from_millis(delay_ms));
        match Config::read_once(dev) {
            Ok(Some(config)) if config.profile() == slot => return Ok(config),
            Ok(_) => {}
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::InvalidData | io::ErrorKind::TimedOut
                ) => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::other("The mouse did not report the selected slot. If this happens over 2.4 GHz, try the import over USB."))
}

fn settings_from_config(config: &Config) -> Result<ProfileSettings, String> {
    let rotation = config
        .ultra_plus_rotation_degrees()
        .ok_or("Invalid sensor rotation.")?;
    let settings = ProfileSettings {
        dpi: std::array::from_fn(|stage| config.dpi(stage)),
        dpi_y: std::array::from_fn(|stage| Some(config.dpi_y(stage))),
        stage_count: config.enabled_stages().into(),
        wired_dpi_stage: config.wired_dpi_stage().into(),
        wireless_dpi_stage: config.wireless_dpi_stage().into(),
        usb_rate_index: config.wired_rate_index(),
        wireless_rate_index: config.wireless_rate_index(),
        sensor: config.sensor(),
        rotation: Some(rotation),
        debounce: config.debounce_ms(),
        sleep: config.sleep_minutes(),
    };
    settings.validate()?;
    Ok(settings)
}

fn edit_dpi(before: &Config, settings: &ProfileSettings) -> Config {
    let mut dpi = Config { body: before.body };
    for (stage, x) in settings.dpi.iter().copied().enumerate() {
        dpi.set_dpi(stage, x);
        dpi.set_dpi_y(
            stage,
            settings.dpi_y[stage].unwrap_or_else(|| before.dpi_y(stage)),
        );
    }
    dpi.set_enabled_stages(settings.stage_count as u8);
    dpi.set_dpi_stages(
        settings.wired_dpi_stage as u8,
        settings.wireless_dpi_stage as u8,
    );
    dpi
}

fn desired_rates(before: &Config, settings: &ProfileSettings, link: Link) -> (u8, u8) {
    match link {
        Link::Usb => (settings.usb_rate_index, before.wireless_rate_index()),
        Link::Receiver => (before.wired_rate_index(), settings.wireless_rate_index),
    }
}

fn write_settings(
    dev: &HidRaw,
    before: &Config,
    settings: &ProfileSettings,
    link: Link,
) -> io::Result<()> {
    let model = proto::model(L7_ULTRA_PLUS_PID);
    let slot = before.profile();
    let dpi = edit_dpi(before, settings);
    let mut current = if dpi.dpi_matches(before) {
        Config { body: before.body }
    } else {
        dpi.write_dpi(dev, model)?
    };

    if current.debounce_ms() != settings.debounce || current.sleep_minutes() != settings.sleep {
        current.set_debounce_ms(settings.debounce);
        current.set_sleep_minutes(settings.sleep);
        current.write(dev)?;
        current = proto::confirm(dev, &current)?;
    }

    let rates = desired_rates(before, settings, link);
    let rates_match = |c: &Config| (c.wired_rate_index(), c.wireless_rate_index()) == rates;
    if !rates_match(&current) {
        proto::set_report_rate(dev, rates.0, rates.1)?;
        current = proto::confirm_where(dev, "polling for the current link", |config| {
            config.profile() == slot && rates_match(config)
        })?;
    }

    proto::set_model_performance(
        dev,
        model,
        &current,
        settings.lod(),
        settings.flags(),
        Some(settings.mode()),
    )?;
    if let Some(angle) = settings
        .rotation
        .filter(|angle| current.ultra_plus_rotation_degrees() != Some(*angle))
    {
        current = Config::read(dev)?;
        if current.profile() != slot {
            return Err(io::Error::other(
                "The onboard slot changed during the import.",
            ));
        }
        proto::set_ultra_plus_rotation(dev, L7_ULTRA_PLUS_PID, &current, angle)?;
    }

    proto::confirm_where(dev, "imported profile settings", |got| {
        dpi.dpi_matches(got)
            && rates_match(got)
            && got.debounce_ms() == settings.debounce
            && got.sleep_minutes() == settings.sleep
            && model.current_lod(got) == settings.lod()
            && got.performance_mode() == settings.mode()
            && got.perf_flags() == settings.flags()
            && got.rotate()
                == settings
                    .rotation
                    .map_or_else(|| before.rotate(), |angle| angle as u8)
            && (0..6).all(|button| proto::button(got, button) == proto::button(before, button))
    })?;
    Ok(())
}

fn save_backup(state_dir: &Path, link: Link, config: &Config) -> io::Result<PathBuf> {
    let dir = state_dir.join("mhub-backups");
    fs::create_dir_all(&dir)?;
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?;
    let path = dir.join(format!(
        "slot-{}-{}-{}.json",
        config.profile() + 1,
        timestamp.as_nanos(),
        std::process::id()
    ));
    let backup = SlotBackup {
        format: BACKUP_FORMAT.into(),
        link,
        config: config.body.to_vec(),
    };
    let bytes = serde_json::to_vec_pretty(&backup).map_err(io::Error::other)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    fs::File::open(&dir)?.sync_all()?;
    Ok(path)
}

fn load_backup(path: &Path) -> Result<SlotBackup, String> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .map_err(|error| error.to_string())?;
    if !file
        .metadata()
        .map_err(|error| error.to_string())?
        .is_file()
    {
        return Err("Select a regular slot backup file.".into());
    }
    let mut bytes = Vec::new();
    file.take(4097)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() > 4096 {
        return Err("The slot backup is too large.".into());
    }
    let backup: SlotBackup = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    if backup.format != BACKUP_FORMAT
        || backup.config.len() != 63
        || backup.config.first().is_none_or(|slot| *slot > 2)
    {
        return Err("Invalid L7 Ultra+ slot backup.".into());
    }
    Ok(backup)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(slot: u8) -> Config {
        let mut config = Config { body: [0; 63] };
        config.body[0] = slot;
        config.body[1] = 0x20;
        config.body[2] = 0x31;
        config.body[17] = 0xc0;
        config.set_enabled_stages(2);
        for stage in 0..6 {
            config.set_dpi(stage, 800);
            config.set_dpi_y(stage, 1200);
        }
        config
    }

    #[test]
    fn returns_to_the_previous_slot_even_after_a_failed_write() {
        let mut visited = Vec::new();
        let result = in_slot(
            config(2),
            0,
            |slot| {
                visited.push(slot);
                Ok(config(slot))
            },
            || Ok(Some(config(0))),
            |target| {
                assert_eq!(target.profile(), 0);
                Err("write not confirmed".into())
            },
        );
        assert_eq!(visited, [0, 2]);
        assert_eq!(result.unwrap_err(), "write not confirmed");
    }

    #[test]
    fn does_not_start_the_operation_when_target_selection_fails() {
        let mut visited = Vec::new();
        let result = in_slot(
            config(2),
            0,
            |slot| {
                visited.push(slot);
                if slot == 0 {
                    return Err(io::Error::other("target not confirmed"));
                }
                Ok(config(slot))
            },
            || Ok(Some(config(0))),
            |_| panic!("settings operation requires confirmed target"),
        );
        assert_eq!(visited, [0, 2]);
        assert!(result.unwrap_err().contains("target not confirmed"));
    }

    #[test]
    fn skips_the_return_write_if_the_receiver_has_no_live_slot() {
        let mut visited = Vec::new();
        let result = in_slot(
            config(2),
            0,
            |slot| {
                visited.push(slot);
                Err(io::Error::other("target not confirmed"))
            },
            || Ok(None),
            |_| panic!("settings operation requires confirmed target"),
        );
        assert_eq!(visited, [0]);
        let message = result.unwrap_err();
        assert!(message.contains("stopped before the backup and settings write"));
        assert!(message.contains("check whether slot 3 is active"));
    }

    #[test]
    fn saves_the_destination_before_writing_and_keeps_it_after_failure() {
        let dir = std::env::temp_dir().join(format!("mchose-slot-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let before = config(0);
        let mut saved = None;
        let result = with_backup(&dir, Link::Receiver, &before, || {
            let path = fs::read_dir(dir.join("mhub-backups"))
                .unwrap()
                .next()
                .unwrap()
                .unwrap()
                .path();
            let backup = load_backup(&path).unwrap();
            assert_eq!(backup.config, before.body);
            assert_eq!(backup.link, Link::Receiver);
            saved = Some(path);
            Err(io::Error::other("simulated read-back failure"))
        });
        let saved = saved.unwrap();
        assert!(result.unwrap_err().contains(&saved.display().to_string()));
        assert!(load_backup(&saved).is_ok());
        let failure = with_backup(&saved, Link::Usb, &before, || {
            panic!("backup must succeed first")
        });
        assert!(failure
            .unwrap_err()
            .contains("Could not save the destination backup"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn composes_imported_dpi_and_preserves_omitted_axis_and_other_rate() {
        let before = config(0);
        let mut settings = settings_from_config(&before).unwrap();
        settings.dpi[1] = 1000;
        settings.dpi_y[1] = None;
        settings.wired_dpi_stage = 1;
        settings.wireless_dpi_stage = 0;
        settings.usb_rate_index = 4;
        settings.wireless_rate_index = 5;
        let dpi = edit_dpi(&before, &settings);
        assert_eq!(dpi.dpi(1), 1000);
        assert_eq!(dpi.dpi_y(1), 1200);
        assert_eq!(dpi.wired_dpi_stage(), 1);
        assert_eq!(dpi.wireless_dpi_stage(), 0);
        assert_eq!(desired_rates(&before, &settings, Link::Usb), (4, 3));
        assert_eq!(desired_rates(&before, &settings, Link::Receiver), (2, 5));
    }
}
