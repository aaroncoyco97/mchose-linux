<div align="center">

# mchose-linux

**Configure MCHOSE gaming mice on Linux.** DPI, polling rate, lift-off distance,
debounce, sleep, profiles and supported button assignments from a CLI or Qt 6
window. A Plasma 6 widget shows battery and connection at a glance.

This fork extends [alexfrih/mchose-linux](https://github.com/alexfrih/mchose-linux)
with the Qt configurator, session D-Bus service, Plasma widget, and additional
L7 Ultra+ support.

*Unofficial. Not made by, affiliated with, or endorsed by MCHOSE. This is an
independent Linux port of settings the vendor only ships for Windows and a web
page.*

</div>

## Why this exists

MCHOSE ships a Windows-only driver and a WebHID page called **M HUB**. There is
no Linux application, and `libratbag` / **Piper** has no device file for these
mice, so on Linux you cannot change the DPI, the polling rate or the lift-off
distance at all. The settings live in the mouse, and the mouse speaks a
protocol nobody had written down.

So it got written down. `PROTOCOL.md` documents the whole thing, recovered from
the M HUB bundle and then verified byte by byte against a real mouse.

## Supported mice

Anything MCHOSE that exposes the vendor HID collection, matched on the vendor ID
plus the collection rather than a hard-coded model list. That covers, at least:

**L7** · **L7 Pro** · **L7 Ultra** · **L7 Pro+** · **L7 Ultra+** ·
**M7** · **M7 Pro** · **M7 Ultra** · **A7** · **A7 Pro** · **A7 Ultra** ·
**A7 V2** · **K7 Ultra** · **AX5** · **A5**

The original project was developed and verified on the **MCHOSE L7 Pro**
(`5253:1020`, firmware 5.12.2.1).

This fork has additionally been tested on a real **L7 Ultra+** (mouse firmware
5.34.5.0, wired PID `3837:4016`, receiver `5253:1020`) on CachyOS with
Plasma 6. The tests verified configuration reading, charging status, independent
X/Y DPI and polling rate changes over USB and 2.4 GHz, onboard profile switching
and profile names, local preset save/apply, the three performance modes, LOD
changes, reconnection and persistence, alternating access with M HUB, and
operation of the Plasma widget.

Other L7 models use the same family protocol. Support depends on the model
and firmware; the extended Ultra+ paths have been tested on that model.

**The G3 family** (G3 V2 `3837:418c` / `3837:4245` dongle, G3 V2 Pro, G3 A,
A7e) speaks a second protocol: 64-byte frames on the interrupt pipes instead
of feature reports. G3-family support covers info, show, dpi, stage, rate
(125/250/500/1000), debounce, sleep, lod, angle-snap (the vendor UI's "line
correction"), backup/restore, presets and raw; profiles, game mode, motion sync
and ripple are refused with a clear error in the CLI and hidden in the GUI.

G3-family support was developed and verified on a **MCHOSE G3 V2** (wired
firmware 2.3.5, dongle 2.7.3). When the mouse and its dongle are both plugged
in, the wired node is the one to trust: the dongle keeps a private config cache
and writes to it do not reach the mouse, so the tool refuses them and points at
the wired node.

**The V3 family** (**A7 V3**, **A7 V3 Pro**, **A7 V3 Pro+**, **A7 V3 Ultra+**,
**K7 V2 Pro+**, **K7 V2 Ultra+**, **A5 V3 Pro**, **A5 V3 Ultra+**, **K5 Pro**,
**K5 Ultra**, **R7 Ultra**, **V7**, **G3 V3**; shared dongles `3837:1014`,
`3837:1016`, `3837:1018`) speaks a third protocol: 64-byte interrupt frames on
report ID `0x4D` with an XOR checksum. Support was recovered from M HUB and
unit-tested (not yet verified on physical V3 hardware). `mchose devices` labels
each node `[L7]`, `[G3]`, or `[V3]`, and both the CLI and GUI handle all three.

## Install

### Arch Linux / CachyOS

Clone the fork and build the Arch package:

```sh
git clone https://github.com/aaroncoyco97/mchose-linux.git
cd mchose-linux
mkdir -p target/package-build target/packages
BUILDDIR="$PWD/target/package-build" PKGDEST="$PWD/target/packages" makepkg -si
systemctl --user enable --now mchose.service
```

Keep the build directories under `target/` so makepkg's temporary source
directory is separate from the Rust source tree. The package installs both
binaries, the desktop launcher, udev rules, session D-Bus activation and the
Plasma 6 widget. Reconnect the mouse or receiver after
the first installation for the udev rule to take effect.

### Build and install locally

Install Rust, a C++ compiler, make, Qt 6 Base, Qt 6 Declarative, systemd
development files and libnotify (for battery notifications). For Plasma,
install Plasma 6 with its workspace D-Bus QML module.

```sh
./install.sh
```

The script builds the Rust CLI and Qt Quick application. It installs the user
service and D-Bus activation under the current user's XDG directories, installs
the widget, and uses sudo to install and reload the udev rule once. The service
runs as the desktop user.

To build without installing:

```sh
cargo build --release --locked
mkdir -p target/gui
cd target/gui
qmake6 ../../gui/mchose-gui.pro
make
```

Run the unit tests with `cargo test --locked`. The GitHub Actions workflow also
builds and tests the Arch package in a clean container and uploads the resulting
package as a workflow artifact.

### Plasma battery widget

On the desktop or panel, enter edit mode, select Add Widgets and find **MCHOSE
Mouse Battery**. The compact view shows the remaining charge and charging icon.
Open it to view the connection, active DPI, polling rate and a shortcut to the
configurator.

The service updates every 60 seconds by default, detects device node changes and
refreshes after resume. While the receiver remains attached and the mouse does
not respond, the widget identifies the battery percentage as the last reading. It sends low-battery notifications at 20% and 10%. The
monitoring interval and notifications are adjustable in the configurator.

## Use

```sh
mchose info                    # model, firmware, battery, link
mchose show                    # DPI stages, report rate, debounce, sleep
mchose dpi 1600                # set the active stage
mchose dpi 1600 2400 --stage 2  # independent X and Y on supported models
mchose dpi --list 400,800,1600,3200,6400,26000
mchose stage-count 4           # number of enabled DPI stages
mchose stage 2                 # switch the active stage
mchose rate 8000               # 125 500 1000 2000 4000 8000
mchose lod 1                   # lift-off distance in mm (0.7 on supported models)
mchose status-json             # machine-readable status
mchose monitor pause           # release hardware access while using M HUB
mchose monitor resume          # refresh settings after closing M HUB
mchose performance-mode extreme  # Ultra family: performance, gaming, extreme
mchose motion-sync on
mchose debounce 3
mchose sleep 0                 # 0 disables sleep
mchose backup                  # save the config block
mchose restore <file>
mchose log                     # every frame sent and received
```

Configuration writes are checked against read-back data where the protocol
supports verification. Older L7 firmware does not expose a verified LOD value;
that setting retains the historical local state file. The first configuration
write saves an original config backup under `~/.local/state/mchose/`.

`mchose-gui`, or **MCHOSE Mouse** in your application launcher, is the same thing in one
window. The application presents model-specific capabilities for DPI, polling, LOD,
performance, button actions, presets, backups and diagnostics. Changes use the
same commands as the CLI and refresh the displayed state after applying.

## Presets

```sh
mchose preset                  # list them, mark the one in effect
mchose preset cs
mchose preset desk
mchose preset save mine        # keep your current settings under a name
```

**`cs`** is what competitive Counter-Strike players run, on the mouse side: 800
DPI, 1000 Hz, and everything that smooths or delays turned off. Motion sync
costs about a millisecond by pinning sensor reads to the polling clock, ripple
control is smoothing, and angle snapping invents straight lines you did not
draw. Lift-off at 1 mm so the crosshair holds still while you re-centre, a 3 ms
debounce, and sleep after five minutes of inactivity. Playing does not count
as inactivity; leaving a mouse on overnight should not keep it awake.

**`desk`** takes the opposite trade: 1600 DPI, 500 Hz, smoothing on, lift-off at
2 mm, a 10 ms debounce so a tired switch never double-fires in a file manager,
and a real sleep timer, because this one runs all day on a battery.

Presets ride your existing DPI ladder rather than rewriting all six stages, so
the button on the mouse keeps working. Saved presets live in
`~/.config/mchose/presets.conf`, plain text, and a name there shadows a built-in.
On supported models a saved preset retains independent X/Y sensitivity. The
configurator and Plasma widget identify active presets by comparing the current
mouse settings, and show the current onboard profile separately. Supported
Ultra-family mice expose the name stored in each onboard slot, so a profile
imported from M HUB can be identified by its name.

## Session service

The Qt application, Plasma widget and CLI use the session service
`org.mchose.Mouse` at `/org/mchose/Mouse`. The service keeps a cached JSON
state and serializes operations, with a process lock shared by direct CLI
invocations. The existing CLI falls back to direct access when the service is
unavailable; `mchose --direct <command>` explicitly selects direct access.

```sh
systemctl --user status mchose.service
journalctl --user -u mchose.service
busctl --user call org.mchose.Mouse /org/mchose/Mouse org.mchose.Mouse GetStatus
```

### Using the official M HUB driver

The Linux service and the official web driver both communicate with the mouse.
Pause monitoring before connecting M HUB to the device:

```sh
mchose monitor pause
# Use the official web driver, then close or disconnect that session.
mchose monitor resume
```

The widget displays the last confirmed battery reading while paused. Direct
CLI writes and background HID requests are suspended until monitoring resumes.
Pause state persists across a service restart.

Onboard profiles travel with the mouse between Linux and Windows. M HUB
custom/cloud profiles and the Linux preset file are stored separately. An
onboard profile imported through M HUB is recognized by its stored name when
the firmware exposes it.

Preferences live in `~/.config/mchose/preferences.json`. The service probes
available HID nodes, prefers a wired device if present, and retries when no
mouse responds.

## How it works

The mouse's third USB interface carries two vendor HID collections, `0xFF01` and
`0xFF0B`. Every setting is a **feature report** on report ID `0x11` (20 bytes) or
`0x12` (64 bytes), with the whole payload inverted `^ 0xFF`, padding included.
There is no checksum.

The G3 family declares no feature reports at all, only a 64-byte input and
output report, and exchanges `55 <cmd> <args>` / `AA <cmd> <payload>` frames on
the interrupt pipes. The V3 family uses 64-byte interrupt frames on report ID
`0x4D` with 16-bit command IDs and an XOR checksum. The tool picks the family
from the report descriptor and vendor/product IDs.

`PROTOCOL.md` has all three protocols: the frame formats, the command tables,
the config blocks field by field, and the things the vendor's own code does not
say and the hardware does.

`protocol/` holds the two scripts that recover it: `fetch.sh` downloads the M HUB
bundle, `extract.sh` deobfuscates it. **MCHOSE's bundle is not redistributed
here** — the scripts fetch it from the vendor at run time. `tools/deobf2.mjs`
resolves obfuscator.io string arrays scope-aware through Babel, evaluating each
array/decoder/rotation group in a VM and rewriting the AST; `webcrack` alone does
not get through this one.

## FAQ

**Does MCHOSE work on Linux?** The mouse works as a mouse out of the box. Its
*settings* do not: there is no vendor Linux app, and libratbag/Piper does not
recognise it. This project is the missing piece.

**Is there an M HUB alternative for Linux?** This is it, for the mice above.
The official M HUB web driver does work in a Chromium browser once the udev rule
here is installed, but it cannot script anything and needs a browser open.

**How do I change MCHOSE DPI on Linux?** `mchose dpi 1600`.

**How do I set the polling rate to 8000 Hz on Linux?** `mchose rate 8000`.

**Does it need root?** Installing the udev rule and system package needs
administrator privileges. The session service, CLI, widget and configurator run
as your user.

**Will it work with Wayland / KDE / GNOME?** Yes. It talks to the mouse over
hidraw and never touches the display server. The Qt 6 window works with Wayland and X11. The battery widget integrates with
Plasma 6.

**What does a backup contain?** The settings commands operate on configuration
reports. The first write saves a configuration backup. Export individual
onboard profiles before experimenting with their settings. The raw command
is intended for protocol diagnostics; a backup applies to the relevant model
and profile and does not include M HUB cloud profiles or macro bodies.

## Validation and limitations

The Rust test suite contains 27 tests for protocol parsing, DPI writes,
presets, performance mode, profile names, device selection and battery handling.
The hardware results above were obtained with the L7 Ultra+. The physical
suspend/resume cycle, battery alerts at genuinely low charge levels and
additional remapping/processing settings still need coverage. Older L7 and G3
models retain the original backend support; V3 hardware has not been tested
by this fork.

When the Ultra+ sleeps or its report channel returns empty responses, the
service retries and the widget labels the cached battery as the last reading.
Configuration writes wait for a matching read-back. Editing and recording
advanced macros are currently outside the supported feature set.

## Contributing

For device support reports, provide the model, firmware version and connection
type, together with the output of `mchose devices`, `mchose info` and
`mchose show`. If protocol diagnostics are needed, review the output of
`mchose log` before sharing it, because profile names and configuration data
may appear there.

## Related

- [libratbag](https://github.com/libratbag/libratbag) and
  [Piper](https://github.com/libratbag/piper) — the general Linux gaming-mouse
  stack, which does not cover MCHOSE
- [Solaar](https://github.com/pwr-Solaar/Solaar) — the same idea for Logitech

## Licence

MIT. See `LICENSE`. The original backend is from [alexfrih/mchose-linux](https://github.com/alexfrih/mchose-linux).
Additional protocol facts were consulted in the [OpenMouse mouse-protocol](https://github.com/OpenMouse-Project/mouse-protocol)
documentation and independently implemented in Rust.

MCHOSE, M HUB and the model names are trademarks of their respective owner and
are used here only to say which hardware this software talks to.
