# Installation

This guide covers the Arch package and a source installation. The service and configurator run as your desktop user. Installation needs administrator access only for the udev rule.

## Arch Linux and CachyOS

### Build the packages locally

Run these commands from a checkout of this fork. Skip the build if you already have the matching package files.

```sh
sudo pacman -S --needed base-devel rust qt6-base qt6-declarative python desktop-file-utils
mkdir -p target/package-build target/packages
BUILDDIR="$PWD/target/package-build" PKGDEST="$PWD/target/packages" makepkg -s
```

### GNOME pilot

The GNOME runtime uses GTK 4, libadwaita and PyGObject. For the `0.1.0-17` x86_64 pilot, install the common service and GTK interface in the same transaction.

```sh
sudo pacman -S --needed gtk4 libadwaita python-gobject libnotify
sudo pacman -U target/packages/mchose-linux-core-0.1.0-17-x86_64.pkg.tar.zst \
  target/packages/mchose-linux-gnome-0.1.0-17-x86_64.pkg.tar.zst
systemctl --user enable --now mchose.service
```

Open **MCHOSE Mouse (GNOME)** from the application menu or run `mchose-gnome`.

### Plasma and upgrades from 0.1.0-16

Install all three matching packages together to retain the configurator and widget when upgrading.

```sh
sudo pacman -S --needed qt6-base qt6-declarative kirigami qqc2-desktop-style libnotify
sudo pacman -U target/packages/mchose-linux-core-0.1.0-17-x86_64.pkg.tar.zst \
  target/packages/mchose-linux-qt-0.1.0-17-x86_64.pkg.tar.zst \
  target/packages/mchose-linux-0.1.0-17-x86_64.pkg.tar.zst
systemctl --user enable --now mchose.service
systemctl --user restart mchose.service
```

Open **MCHOSE Mouse** from the application menu or run `mchose-gui`. To add the battery widget, enter Plasma edit mode, choose **Add Widgets**, and search for **MCHOSE Mouse Battery**.

Reconnect the mouse or receiver after a first installation so udev applies the new permissions. You can install both frontends with the same version of `mchose-linux-core`. They share one user-session service and the same data in `~/.config/mchose/` and `~/.local/state/mchose/`.

## Build and install from source

Install these tools and libraries using your distribution's package manager:

- Rust and Cargo
- C++ compiler and `make`
- Qt 6 Base and Qt 6 Declarative, including `qmake6`
- KDE Frameworks 6 Kirigami and QQC2 Desktop Style (for the Qt Quick UI)
- systemd development files
- libnotify
- Plasma 6 workspace, if you want the widget

Then run:

```sh
./install.sh
```

The script builds both applications, installs user-level service and D-Bus files, and installs the Plasma widget. It invokes `sudo` to install and reload `70-mchose.rules` if that rule is not already installed. The service is enabled and restarted for the current user.

To build without installing:

```sh
cargo build --release --locked
mkdir -p target/gui
cd target/gui
qmake6 ../../gui/mchose-gui.pro
make
```

Run unit tests with:

```sh
cargo test --locked
```

## Verify the installation

Reconnect the mouse or receiver, then check device discovery and the service:

```sh
mchose devices
mchose status-json
systemctl --user status mchose.service
```

The status should include a detected device and, when the model and firmware expose it, a live configuration. If the mouse is asleep, move it and refresh the status.

### Validate the GNOME pilot with an L7 Ultra+

1. Start a GNOME Wayland session and open **MCHOSE Mouse (GNOME)** with the mouse connected at 2.4 GHz. Compare the battery, active DPI, polling rate and onboard profile with `mchose status-json`.
2. Record the current settings. In the GTK app change DPI X/Y, active stage, enabled stages and polling rate. Confirm each change with `mchose status-json`. Switch onboard profiles and verify that the app shows the selected slot's settings. Restore the original settings after the test.
3. Let the mouse go idle and move it. Confirm that the state recovers automatically. Connect by USB, check the connection and charging state, and return to 2.4 GHz. Suspend and resume the desktop and check that the controls recover.
4. Repeat a change using only the keyboard. Check the labels with Orca, resize to a narrow window, and switch between light and dark appearance.

The pilot was verified on a physical L7 Ultra+ with GNOME Wayland on CachyOS over USB and 2.4 GHz, including automatic recovery after mouse idle. A simulated L7 Ultra+ also exercised the GTK client over D-Bus.

## Uninstall notes

On Arch, remove the packages you installed. For Plasma, remove `mchose-linux` and `mchose-linux-qt` together. For GNOME, remove `mchose-linux-gnome`. Remove `mchose-linux-core` when you no longer need the CLI or either frontend. Presets and preferences in `~/.config/mchose/`, and state or backups in `~/.local/state/mchose/`, are user data and may remain.
