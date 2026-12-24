//! Shared machine-readable state for the CLI, desktop and panel widget.

use crate::{device, g3, preset, proto, v3};
use device::{Family, Mouse};
use serde_json::{json, Value};
use std::{collections::BTreeMap, io, path::Path};

pub fn snapshot(explicit: Option<&str>) -> Value {
    let mouse = match explicit {
        Some(path) => device::open_path(Path::new(path)),
        None => device::open(),
    };
    let presets = preset::all();
    let mut state = match mouse.and_then(|mouse| {
        let mut state = read(&mouse, &presets)?;
        let active = state["active_stage"].as_u64().unwrap_or(0) as usize;
        state["active_dpi"] = state["dpi"].get(active).cloned().unwrap_or(Value::Null);
        state["active_dpi_y"] = state["dpi_y"].get(active).cloned().unwrap_or(Value::Null);
        state["connected"] = json!(true);
        state["family"] = json!(mouse.family.label());
        state["device"] = json!(mouse.dev.path);
        state["config_available"] = json!(state["dpi"].is_array());
        Ok(state)
    }) {
        Ok(state) => state,
        Err(error) => json!({"connected": false, "error": error.to_string()}),
    };
    state["presets"] = json!(presets.keys().collect::<Vec<_>>());
    state
}

fn read(mouse: &Mouse, presets: &BTreeMap<String, preset::Preset>) -> io::Result<Value> {
    let dev = &mouse.dev;
    let state = match mouse.family {
        Family::L7 => {
            let id = proto::identity(dev)?;
            let model = proto::model(id.pid);
            let wired = id.connect_mode == 0;
            let name = if model.name == "MCHOSE mouse" {
                &mouse.name
            } else {
                model.name
            };
            let firmware =
                proto::version_string(dev).unwrap_or_else(|_| format!("{:#010x}", id.firmware));
            let connection = match id.connect_mode {
                0 => "USB",
                1 => "2.4 GHz",
                2 => "Bluetooth",
                _ => "Unknown",
            };
            if !wired && !id.connected {
                return Err(io::Error::other("Receiver has no active mouse"));
            }
            let receiver_firmware = proto::receiver_version_string(dev, &id);
            let c = match proto::Config::read(dev) {
                Ok(config) => config,
                Err(error) => {
                    return Ok(json!({
                        "name": name, "firmware": firmware, "connection": connection,
                        "receiver_firmware": receiver_firmware,
                        "battery": id.battery, "charging": id.charging != 0,
                        "config_error": error.to_string()
                    }))
                }
            };
            let stage = if wired {
                c.wired_dpi_stage()
            } else {
                c.wireless_dpi_stage()
            };
            let rate = if wired {
                c.wired_rate_index()
            } else {
                c.wireless_rate_index()
            };
            let (ripple, angle, motion) = c.perf_flags();
            let dpi: Vec<_> = (0..proto::DPI_STAGES).map(|i| c.dpi(i)).collect();
            let dpi_y: Vec<_> = (0..proto::DPI_STAGES)
                .map(|i| if model.axes { c.dpi_y(i) } else { c.dpi(i) })
                .collect();
            let buttons: Vec<_> = (0..6)
                .map(|i| {
                    let (kind, value) = proto::button(&c, i);
                    json!({"type": kind, "value": value})
                })
                .collect();
            let game_mode = proto::current_mode(dev, model, &c);
            let performance_mode = model.axes.then(|| c.performance_mode());
            let ultra_plus = id.pid == proto::L7_ULTRA_PLUS_PID;
            let profiles = model.axes.then(|| {
                (0..3)
                    .map(|index| proto::read_profile_name(dev, index).ok())
                    .collect::<Vec<_>>()
            });
            let profile_names = profiles.as_ref().map(|profiles| {
                profiles.iter().enumerate().map(|(index, profile)| {
                    profile.as_ref().map(|profile| profile.display(index as u8))
                }).collect::<Vec<_>>()
            });
            let profile_edit_names = profiles.as_ref().filter(|_| ultra_plus).map(|profiles| {
                profiles.iter().map(|profile| {
                    profile.as_ref().map(|profile| profile.label.as_str())
                }).collect::<Vec<_>>()
            });
            let profile_name = profile_names
                .as_ref()
                .and_then(|names| names.get(c.profile() as usize))
                .and_then(|name| name.as_deref());
            let active_presets = preset::from_l7_config(&c, model, wired, game_mode.unwrap_or(0))
                .map(|current| matching_presets(presets, |p| p.matches_l7(&current)));
            json!({
                "name": name, "firmware": firmware, "connection": connection,
                "receiver_firmware": receiver_firmware,
                "battery": id.battery, "charging": id.charging != 0,
                "dpi": dpi, "dpi_y": dpi_y, "active_stage": stage, "stage_count": c.enabled_stages(),
                "dpi_min": 50, "dpi_max": model.dpi_max, "dpi_step": 50, "axes": model.axes,
                "polling": proto::rate_hz(rate), "rates": if id.connect_mode == 2 { &proto::RATES[..3] } else { &proto::RATES[..] },
                "wired_dpi_stage": ultra_plus.then(|| c.wired_dpi_stage()),
                "wireless_dpi_stage": ultra_plus.then(|| c.wireless_dpi_stage()),
                "wired_polling": ultra_plus.then(|| proto::rate_hz(c.wired_rate_index())).flatten(),
                "wireless_polling": ultra_plus.then(|| proto::rate_hz(c.wireless_rate_index())).flatten(),
                "lod": model.lod_label(model.current_lod(&c)), "lod_options": model.lod, "lod_verified": model.readable_lod,
                "motion_sync": motion, "ripple": ripple, "angle_snap": angle,
                "sensor_rotation_raw": ultra_plus.then(|| c.rotate()),
                "sensor_rotation_deg": ultra_plus.then(|| c.ultra_plus_rotation_degrees()).flatten(),
                "debounce": c.debounce_ms(), "sleep": c.sleep_minutes(),
                "profile": c.profile(), "profile_name": profile_name, "profile_names": profile_names,
                "profile_edit_names": profile_edit_names,
                "game_mode": if model.axes { None } else { game_mode },
                "performance_mode": performance_mode,
                "performance_mode_name": performance_mode.map(|mode| proto::PERFORMANCE_MODES[mode as usize - 1]),
                "active_presets": active_presets,
                "buttons": buttons, "max_debounce": 30, "max_sleep": 255
            })
        }
        Family::G3 => {
            let (battery, charging) = g3::battery(dev)?;
            let c = g3::Config::read(dev)?;
            if c.stub || battery > 100 {
                return Err(io::Error::other("No live G3 configuration received"));
            }
            json!({
                "name": mouse.name, "firmware": g3::version(dev).unwrap_or_default(),
                "connection": if mouse.pid == 0x418c { "USB" } else { "2.4 GHz" },
                "battery": battery, "charging": charging,
                "dpi": c.dpi, "dpi_y": c.dpi, "active_stage": c.dpi_index, "stage_count": c.dpi_count,
                "dpi_min": g3::DPI_MIN, "dpi_max": g3::DPI_MAX, "dpi_step": 100, "axes": false,
                "polling": g3::RATES.get(c.rate as usize), "rates": g3::RATES,
                "lod": c.lod.to_string(), "lod_options": ["1", "2"], "lod_verified": true,
                "angle_snap": c.sensor & 1 != 0, "debounce": c.debounce_ms, "sleep": c.sleep_min,
                "active_presets": matching_presets(presets, |p| c.matches_preset(p)),
                "max_debounce": 30, "max_sleep": 100
            })
        }
        Family::V3 => {
            let id = v3::info(dev)?;
            if id.battery > 100 {
                return Err(io::Error::other("Invalid V3 battery reply"));
            }
            let spec = v3::model_spec(mouse.pid, &mouse.name);
            let full = v3::FullConfig::read(mouse)?;
            let wireless = v3::is_dongle(mouse.pid);
            let active_presets =
                matching_presets(presets, |p| full.matches_preset(p, spec, wireless));
            let c = full.common;
            let d = full.dpi;
            json!({
                "name": mouse.name, "firmware": v3::version(dev, 0).unwrap_or_default(),
                "connection": if wireless { "2.4 GHz" } else { "USB" },
                "battery": id.battery, "charging": id.charging,
                "dpi": d.dpi, "dpi_y": d.dpi_y, "active_stage": d.dpi_index, "stage_count": d.dpi_count,
                "dpi_min": v3::DPI_MIN, "dpi_max": spec.dpi_max, "dpi_step": 50, "axes": true,
                "polling": spec.rates.get(if wireless { c.wireless_rate } else { c.usb_rate } as usize), "rates": spec.rates,
                "lod": spec.lod_label(full.lod_index).trim_end_matches(" mm"),
                "lod_options": spec.lod_labels().iter().map(|s| s.trim_end_matches(" mm")).collect::<Vec<_>>(),
                "lod_verified": true, "motion_sync": c.motion_sync(), "ripple": c.ripple(), "angle_snap": c.angle_snap(),
                "debounce": c.left_debounce_ms, "sleep": c.effective_sleep_min(), "profile": c.profile_index,
                "game_mode": c.game_mode(), "active_presets": active_presets, "max_debounce": 30, "max_sleep": 60
            })
        }
    };
    Ok(state)
}

fn matching_presets(
    presets: &BTreeMap<String, preset::Preset>,
    matches: impl Fn(&preset::Preset) -> bool,
) -> Vec<&str> {
    presets
        .iter()
        .filter(|(_, preset)| matches(preset))
        .map(|(name, _)| name.as_str())
        .collect()
}
