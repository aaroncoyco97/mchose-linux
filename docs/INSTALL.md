# Installation

This guide covers the Arch package and a source installation. The service and configurator run as your desktop user. Installation needs administrator access only for the udev rule.

## Arch Linux and CachyOS

Install the build tools and Qt dependencies if they are not already present:

```sh
sudo pacman -S --needed base-devel rust qt6-base qt6-declarative kirigami qqc2-desktop-style systemd-libs libnotify
```

Clone and install the package:

```sh
git clone https://github.com/aaroncoyco97/mchose-linux.git
cd mchose-linux
mkdir -p target/package-build target/packages
BUILDDIR="$PWD/target/package-build" PKGDEST="$PWD/target/packages" makepkg -si
systemctl --user enable --now mchose.service
```

The package installs the CLI, Qt configurator, desktop entry, udev rule, D-Bus activation service, systemd user service, and Plasma 6 widget. Reconnect the mouse or receiver after installation so udev applies the new permissions.

Launch **MCHOSE Mouse** from the application menu or run:

```sh
mchose-gui
```

To add the battery widget, enter Plasma edit mode, choose **Add Widgets**, and search for **MCHOSE Mouse Battery**.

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

## Uninstall notes

On Arch, remove the package with `sudo pacman -R mchose-linux`. This removes installed program files and the system udev rule. User-created presets and preferences in `~/.config/mchose/`, and state or backups in `~/.local/state/mchose/`, are user data and may remain. Remove them separately only if you no longer need them.
