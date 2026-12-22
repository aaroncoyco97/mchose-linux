# Usage

The desktop configurator, CLI, Plasma widget, and session service share one device state. Use the GUI for regular adjustments and the CLI for scripts, quick changes, and diagnostics.

## Desktop configurator

Launch **MCHOSE Mouse** from the application menu or run `mchose-gui`. Its pages cover:

- **General:** connection, battery, active DPI and polling rate
- **DPI:** enabled stages and X/Y sensitivity when supported
- **Performance:** polling rate, performance mode, LOD, motion processing, debounce and sleep
- **Buttons:** supported assignments for the model
- **Profiles:** onboard profile selection, saved Linux presets, and configuration import/export
- **Settings:** battery refresh interval, low-battery notifications, and diagnostics

Controls appear only when the connected model reports support for them. A sleeping mouse may need a movement before its live configuration can be read.

## CLI basics

```sh
mchose devices
mchose info
mchose show
mchose status-json
mchose dpi 1600
mchose dpi 1000 1200 --stage 1
mchose dpi --list 400,800,1600,3200,6400,26000
mchose stage-count 4
mchose stage 2
mchose rate 1000
mchose lod 0.7
mchose debounce 2
mchose sleep 1
```

Available polling rates, DPI range, stage count, LOD options and other settings depend on the model and connection. Use `mchose show` and `mchose info` to inspect the device before changing settings.

### Performance and processing options

On supported Ultra-family models:

```sh
mchose performance-mode performance
mchose performance-mode gaming
mchose performance-mode extreme
```

Other controls are available only when reported by the model:

```sh
mchose motion-sync on
mchose ripple on
mchose angle-snap off
mchose game-mode 1
```

## Onboard profiles and Linux presets

Onboard profiles are stored in the mouse. Select one with `mchose profile 0`, `1`, or `2`. Some Ultra-family firmware also reports the name stored in each slot. Onboard profiles travel with the mouse when it is connected to Windows.

Linux presets are separate named settings stored on the Linux system:

```sh
mchose preset
mchose preset cs
mchose preset desk
mchose preset save my-settings
mchose preset my-settings
```

User presets live in `~/.config/mchose/presets.conf`. They do not replace M HUB cloud profiles and are not transferred to Windows. Applying a preset changes supported settings in the currently selected onboard profile.

## Back up settings

Export or restore a configuration block with:

```sh
mchose backup mouse-config.bin
mchose restore mouse-config.bin
```

The first configuration write also saves an original configuration backup under `~/.local/state/mchose/`. Backups are model and profile data; they do not include M HUB cloud profiles or macro bodies. Keep a copy before experimenting with settings. The GUI has matching import and export controls.

## Use M HUB alongside Linux

The official M HUB web driver and the Linux service both access the mouse. Pause Linux monitoring before opening or connecting M HUB:

```sh
mchose monitor pause
```

Close or disconnect M HUB, then resume monitoring:

```sh
mchose monitor resume
mchose status-json
```

The widget shows the last confirmed battery level while monitoring is paused. Onboard settings changed by M HUB remain on the device. Refresh after resuming to read them. Avoid using both drivers at the same time.

## Battery widget

The Plasma 6 widget shows battery percentage, charging state and connection. Its expanded view includes available status details such as active DPI, polling rate, performance mode, onboard profile and active Linux preset. The refresh interval and 20%/10% low-battery notifications are configurable from the desktop app.

## Service and diagnostics

```sh
systemctl --user status mchose.service
journalctl --user -u mchose.service
mchose log 60
```

The service serializes access to the HID device for the GUI, CLI, and widget. The CLI can fall back to direct device access if the service is unavailable; `mchose --direct <command>` explicitly requests direct access. Do not run direct commands while M HUB is connected.
