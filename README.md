<div align="center">

# MCHOSE Mouse for Linux

**A native Linux configurator, command-line tool, session service, and Plasma battery widget for MCHOSE mice.**

[![Build](https://github.com/aaroncoyco97/mchose-linux/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/aaroncoyco97/mchose-linux/actions/workflows/build.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Platform: Linux](https://img.shields.io/badge/platform-Linux-informational)](#requirements)

[Install](#install) · [Features](#what-you-can-do) · [Supported hardware](#hardware-support) · [Documentation](#documentation) · [Contributing](#contributing)

</div>

> **Unofficial community project.** This software is not made by, affiliated
> with, or endorsed by MCHOSE. MCHOSE and M HUB are trademarks of their owner.

This is a Linux-focused fork of [alexfrih/mchose-linux](https://github.com/alexfrih/mchose-linux). It keeps the original Rust device support and adds a Qt 6 and KDE Kirigami desktop configurator, a user-session D-Bus service, and a Plasma 6 widget. The goal is to make the everyday mouse controls available from Linux while keeping settings stored on the mouse usable across Linux and Windows. On Plasma, the configurator follows your desktop theme, color scheme and icons. The GNOME pilot adds a GTK 4 and libadwaita configurator for daily controls.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/overview-breeze-dark.png">
    <img src="docs/images/overview-breeze.png" alt="MCHOSE Mouse overview showing the L7 Ultra+ battery, connection, DPI, polling rate and active profile in the KDE Breeze theme" width="900">
  </picture>
  <br>
  <sub>Qt 6 and Kirigami configurator rendered with sample device data in Breeze Light and Dark.</sub>
</p>

## What you can do

| Area | Available controls |
| --- | --- |
| Device status | Model, mouse firmware, receiver firmware on L7 Ultra+ over 2.4 GHz, connection type, battery and charging state |
| Sensitivity | DPI stages, independent X/Y DPI where supported, active stage and enabled stage count |
| Performance | Polling rate, lift-off distance, debounce, sleep timer, sensor rotation on L7 Ultra+ and other model-specific sensor options |
| Profiles | Switch onboard profiles, rename slots and import M HUB JSON with a destination backup on L7 Ultra+, save and apply Linux presets |
| Buttons | Apply supported button assignments on compatible models |
| Monitoring | Plasma battery widget, configurable refresh interval and low-battery notifications at 20% and 10% |
| Safety and diagnostics | Configuration backup and restore, device discovery, status JSON and protocol logs |
| M HUB coexistence | Pause background monitoring while using the official web driver, then resume and refresh |

Use the GUI for interactive changes, `mchose` for scripting and diagnostics, or the Plasma widget for a quick status check. They share the same session service and device state.

## Hardware support

Support depends on the device family and firmware. The project identifies the HID protocol from the device instead of assuming every MCHOSE mouse has the same controls.

| Family | Examples | Evidence |
| --- | --- | --- |
| L7 | L7 Pro, L7 Ultra, L7 Ultra+ and related models | Original L7 Pro support; this fork additionally tested on a physical L7 Ultra+ over USB and 2.4 GHz |
| G3 | G3 V2, G3 V2 Pro, G3 A and related models | Physical G3 V2 and receiver testing; some controls differ from L7 and are hidden or rejected when unsupported |
| V3 | A7 V3, K7 V2, A5 V3, G3 V3 and related models | Protocol support recovered and covered by unit tests; physical V3 hardware validation is still needed |

The L7 Ultra+ validation covered DPI (including X/Y), polling rate, battery and charging, three performance modes, lift-off distance, onboard profile switching and profile names, Linux presets, reconnect behavior, and pausing Linux monitoring while using M HUB. Receiver firmware and sensor rotation were verified over 2.4 GHz. On CachyOS with Plasma 6, the widget displayed device state and opened the configurator. The service also delivered a test battery notification. See [hardware support and validation](docs/HARDWARE.md) for details.

## Install

### Arch Linux and CachyOS

Choose the desktop packages for the same version:

| Desktop | Packages | Launcher |
| --- | --- | --- |
| Plasma | `mchose-linux-core`, `mchose-linux-qt`, `mchose-linux` | MCHOSE Mouse |
| GNOME (pilot) | `mchose-linux-core`, `mchose-linux-gnome` | MCHOSE Mouse (GNOME) |

The GTK 4 and libadwaita pilot shows battery, charging, connection and active DPI. It can set DPI X/Y, active and enabled DPI stages, polling rate, and select an onboard profile on L7 models. All desktops use the same mouse service. See [Installation](docs/INSTALL.md) for local packages and upgrades.

### Other Linux distributions

The source installer builds the Rust CLI and Qt 6 application, then installs the user service and Plasma widget. It asks for `sudo` only to install the system udev rule:

```sh
./install.sh
```

See [requirements and manual build steps](docs/INSTALL.md) before running it.

## Quick start

```sh
mchose devices                         # detect supported mouse and HID node
mchose status-json                     # complete machine-readable status
mchose show                            # current settings
mchose dpi 1600                        # set active stage DPI
mchose dpi 1000 1200 --stage 1         # set X/Y DPI on a supported model
mchose rate 2000                       # set polling rate in Hz
mchose performance-mode gaming         # Ultra-family mode, when available
mchose sensor-rotation -5              # adjust the sensor angle on L7 Ultra+
mchose preset                          # list built-in and saved presets
```

The configurator exposes the same model-specific controls in a desktop window. For the complete command reference, see [Usage](docs/USAGE.md).

## Documentation

- [Installation](docs/INSTALL.md) — dependencies, Arch package, source build and service setup
- [Usage](docs/USAGE.md) — GUI, CLI, presets, profiles, backup, M HUB and Windows
- [Hardware support](docs/HARDWARE.md) — family-by-family capabilities and physical validation
- [Troubleshooting](docs/TROUBLESHOOTING.md) — permissions, connection, service, logs and M HUB access
- [HID protocol notes](PROTOCOL.md) — protocol formats and reverse-engineering findings
- [Protocol extraction tools](protocol/README.md) — how vendor bundle analysis works

## Requirements

- Linux with `systemd` user sessions and hidraw support
- Rust toolchain, Qt 6 Base and Qt 6 Declarative to build from source
- KDE Frameworks 6 Kirigami and QQC2 Desktop Style for the configurator
- Plasma 6 for the optional battery widget
- Administrator access during installation to install the udev rule

The app itself runs as the logged-in user. It does not require a root service.

## Contributing

Issues and pull requests are welcome. For a hardware report, include the exact model, firmware, connection type, and output from `mchose devices`, `mchose info`, and `mchose show`. Review `mchose log` output before sharing it because it can include configuration data and onboard profile names.

The GitHub Actions workflow builds the split packages in a clean Arch container and runs the Rust test suite. To run the Rust tests locally:

```sh
cargo test --locked
```

## Credits and license

This fork builds on the work in [alexfrih/mchose-linux](https://github.com/alexfrih/mchose-linux). Protocol research also consulted the [OpenMouse mouse-protocol documentation](https://github.com/OpenMouse-Project/mouse-protocol). The project is licensed under the [MIT License](LICENSE).
