//! Inspection of local M HUB L7 Ultra+ exports.

use crate::proto::{self, DPI_STAGES, L7_ULTRA_PLUS_PID};
use serde::Deserialize;
use serde_json::{json, Value};
use std::fs::OpenOptions;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

const MAX_FILE_BYTES: u64 = 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Export {
    #[serde(rename = "MCHOSE L7 Ultra+")]
    profile: Profile,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Profile {
    name: String,
    all_info: Settings,
    #[serde(default)]
    marco_info: Option<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    dpi0: u16,
    dpi1: u16,
    dpi2: u16,
    dpi3: u16,
    dpi4: u16,
    dpi5: u16,
    dpi_val0: Option<u16>,
    dpi_val1: Option<u16>,
    dpi_val2: Option<u16>,
    dpi_val3: Option<u16>,
    dpi_val4: Option<u16>,
    dpi_val5: Option<u16>,
    dpi_sum: usize,
    usb_dpi_index: usize,
    g_dpi_index: usize,
    usb_rate_index: u8,
    g_rate_index: u8,
    sensor: u8,
    key_debounce: u8,
    sleep: u8,
    rotate_val: Option<u8>,
    five_btn: Option<Value>,
    button_type1: Option<u8>,
    button_type2: Option<u8>,
    button_type3: Option<u8>,
    button_type4: Option<u8>,
    button_type5: Option<u8>,
    button_type6: Option<u8>,
}

pub(crate) struct ProfileSettings {
    pub dpi: [u16; DPI_STAGES],
    pub dpi_y: [Option<u16>; DPI_STAGES],
    pub stage_count: usize,
    pub wired_dpi_stage: usize,
    pub wireless_dpi_stage: usize,
    pub(crate) usb_rate_index: u8,
    pub(crate) wireless_rate_index: u8,
    pub(crate) sensor: u8,
    pub(crate) rotation: Option<i8>,
    pub debounce: u8,
    pub sleep: u8,
}

struct Preview {
    name: String,
    includes_buttons: bool,
    includes_macros: bool,
    settings: ProfileSettings,
}

pub fn inspect_file(path: &Path) -> Result<Value, String> {
    Ok(load_file(path)?.json())
}

pub(crate) fn checked_settings(path: &Path, preview: &Value) -> Result<ProfileSettings, String> {
    let file = load_file(path)?;
    if file.json() != *preview {
        return Err(
            "The profile file has changed. Open the preview again before applying it.".into(),
        );
    }
    Ok(file.settings)
}

fn load_file(path: &Path) -> Result<Preview, String> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .map_err(|error| format!("Could not open the profile file: {error}"))?;
    let metadata = file.metadata().map_err(|error| error.to_string())?;
    if !metadata.is_file() {
        return Err("Select a regular JSON file.".into());
    }
    if metadata.len() > MAX_FILE_BYTES {
        return Err("The profile file exceeds 1 MiB.".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Could not read the profile file: {error}"))?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("The profile file exceeds 1 MiB.".into());
    }
    parse(&bytes)
}

#[cfg(test)]
fn inspect(bytes: &[u8]) -> Result<Value, String> {
    Ok(parse(bytes)?.json())
}

fn parse(bytes: &[u8]) -> Result<Preview, String> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let Export { profile } = serde_json::from_slice(bytes)
        .map_err(|error| format!("Expected an M HUB JSON export for MCHOSE L7 Ultra+: {error}"))?;
    let name = profile.name.trim();
    if name.is_empty() || name.chars().count() > 128 || profile.name.chars().any(char::is_control) {
        return Err("The export has an invalid profile name.".into());
    }

    let settings = profile.all_info;
    let button_types = [
        settings.button_type1,
        settings.button_type2,
        settings.button_type3,
        settings.button_type4,
        settings.button_type5,
        settings.button_type6,
    ];
    let includes_buttons =
        button_types.iter().any(Option::is_some) || has_entries(settings.five_btn.as_ref());
    let includes_macros =
        button_types.contains(&Some(4)) || has_entries(profile.marco_info.as_ref());
    let settings = ProfileSettings {
        dpi: [
            settings.dpi0,
            settings.dpi1,
            settings.dpi2,
            settings.dpi3,
            settings.dpi4,
            settings.dpi5,
        ],
        dpi_y: [
            settings.dpi_val0,
            settings.dpi_val1,
            settings.dpi_val2,
            settings.dpi_val3,
            settings.dpi_val4,
            settings.dpi_val5,
        ],
        stage_count: settings.dpi_sum,
        wired_dpi_stage: settings.usb_dpi_index,
        wireless_dpi_stage: settings.g_dpi_index,
        usb_rate_index: settings.usb_rate_index,
        wireless_rate_index: settings.g_rate_index,
        sensor: settings.sensor,
        rotation: settings.rotate_val.map(|raw| raw as i8),
        debounce: settings.key_debounce,
        sleep: settings.sleep,
    };
    settings.validate()?;
    Ok(Preview {
        name: name.to_owned(),
        includes_buttons,
        includes_macros,
        settings,
    })
}

impl Preview {
    fn json(&self) -> Value {
        let settings = &self.settings;
        let model = proto::model(L7_ULTRA_PLUS_PID);
        json!({
            "name": self.name, "model": model.name,
            "includes_buttons": self.includes_buttons, "includes_macros": self.includes_macros,
            "settings": {
                "dpi": settings.dpi, "dpi_y": settings.dpi_y, "stage_count": settings.stage_count,
                "wired_dpi_stage": settings.wired_dpi_stage, "wireless_dpi_stage": settings.wireless_dpi_stage,
                "wired_polling": proto::rate_hz(settings.usb_rate_index),
                "wireless_polling": proto::rate_hz(settings.wireless_rate_index),
                "lod": model.lod_label(settings.lod()),
                "performance_mode_name": proto::PERFORMANCE_MODES[(settings.mode() - 1) as usize],
                "motion_sync": settings.flags().2, "angle_snap": settings.flags().1, "ripple": settings.flags().0,
                "sensor_rotation_deg": settings.rotation, "debounce": settings.debounce, "sleep": settings.sleep
            }
        })
    }
}

impl ProfileSettings {
    pub(crate) fn validate(&self) -> Result<(), String> {
        let model = proto::model(L7_ULTRA_PLUS_PID);
        if !(1..=DPI_STAGES).contains(&self.stage_count)
            || self.wired_dpi_stage >= self.stage_count
            || self.wireless_dpi_stage >= self.stage_count
        {
            return Err("Invalid DPI stage count or selected stage.".into());
        }
        for (index, x) in self.dpi.iter().copied().enumerate() {
            let valid = |value: u16| {
                (50..=model.dpi_max).contains(&value) && value % 50 == 0
                    || index >= self.stage_count && value == 0
            };
            if !valid(x) || self.dpi_y[index].is_some_and(|y| !valid(y)) {
                return Err(format!("Invalid DPI value in stage {}.", index + 1));
            }
        }
        if proto::rate_hz(self.usb_rate_index).is_none()
            || proto::rate_hz(self.wireless_rate_index).is_none()
        {
            return Err("Invalid polling index.".into());
        }
        if model.lod_label(self.lod()).is_none() {
            return Err("Invalid lift-off distance.".into());
        }
        if self
            .rotation
            .is_some_and(|angle| !(-30..=30).contains(&angle))
            || self.debounce > 30
        {
            return Err("Out-of-range sensor rotation or debounce value.".into());
        }
        Ok(())
    }

    pub(crate) fn lod(&self) -> u8 {
        self.sensor & 3
    }

    pub(crate) fn mode(&self) -> u8 {
        (self.sensor >> 6).max(1)
    }

    pub(crate) fn flags(&self) -> (bool, bool, bool) {
        (
            self.sensor & 4 != 0,
            self.sensor & 8 != 0,
            self.sensor & 16 != 0,
        )
    }
}

fn has_entries(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Object(fields)) => !fields.is_empty(),
        Some(Value::Array(items)) => !items.is_empty(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str = "MCHOSE L7 Ultra+";

    fn sample_export() -> Value {
        json!({(MODEL): {
            "name": "Montaña",
            "allInfo": {
                "dpi0": 800, "dpi1": 1000, "dpi2": 1600, "dpi3": 3200, "dpi4": 6400, "dpi5": 42000,
                "dpiVal0": 800, "dpiVal1": 1200, "dpiVal2": 1600, "dpiVal3": 3200,
                "dpiVal4": 6400, "dpiVal5": 42000,
                "dpiSum": 2, "usbDpiIndex": 0, "gDpiIndex": 1, "usbRateIndex": 2, "gRateIndex": 3,
                "sensor": 0xd1, "rotateVal": 251, "keyDebounce": 2, "sleep": 1, "buttonType4": 4
            },
            "marcoInfo": {"3": "Example macro"},
            "mouseVersionInfo": {}, "receiverVersionInfo": {}, "receiveInfo": {}
        }})
    }

    #[test]
    fn previews_profile_fields_without_returning_macro_data() {
        let mut bytes = b"\xef\xbb\xbf".to_vec();
        bytes.extend(sample_export().to_string().bytes());
        let result = inspect(&bytes).unwrap();
        let settings = &result["settings"];
        assert_eq!(result["name"], "Montaña");
        assert_eq!(result["includes_buttons"], true);
        assert_eq!(result["includes_macros"], true);
        assert!(!result.to_string().contains("Example macro"));
        assert_eq!(settings["dpi"][1], 1000);
        assert_eq!(settings["dpi_y"][1], 1200);
        assert_eq!(settings["stage_count"], 2);
        assert_eq!(settings["wired_dpi_stage"], 0);
        assert_eq!(settings["wireless_dpi_stage"], 1);
        assert_eq!(settings["wired_polling"], 1000);
        assert_eq!(settings["wireless_polling"], 2000);
        assert_eq!(settings["sensor_rotation_deg"], -5);
        assert_eq!(settings["lod"], "1");
        assert_eq!(settings["performance_mode_name"], "Extreme");
        assert_eq!(settings["motion_sync"], true);
    }

    #[test]
    fn rejects_malformed_json_and_wrong_or_multiple_models() {
        assert!(inspect(b"{").is_err());
        assert!(inspect(br#"{"MCHOSE L7 Ultra": {}}"#).is_err());
        let mut sample = sample_export();
        sample["MCHOSE L7 Ultra"] = sample[MODEL].clone();
        assert!(inspect(sample.to_string().as_bytes()).is_err());
    }

    #[test]
    fn rejects_invalid_values_and_leaves_missing_optional_values_unavailable() {
        for (key, value) in [
            ("dpi0", json!(45000)),
            ("dpiVal1", json!(123)),
            ("gDpiIndex", json!(2)),
            ("dpiSum", json!(0)),
            ("usbRateIndex", json!(6)),
            ("sensor", json!(3)),
            ("rotateVal", json!(224)),
            ("keyDebounce", json!(31)),
        ] {
            let mut sample = sample_export();
            sample[MODEL]["allInfo"][key] = value;
            assert!(inspect(sample.to_string().as_bytes()).is_err(), "{key}");
        }
        let mut sample = sample_export();
        let settings = sample[MODEL]["allInfo"].as_object_mut().unwrap();
        settings.remove("rotateVal");
        settings.remove("dpiVal0");
        let result = inspect(sample.to_string().as_bytes()).unwrap();
        assert!(result["settings"]["sensor_rotation_deg"].is_null());
        assert!(result["settings"]["dpi_y"][0].is_null());
    }
}
