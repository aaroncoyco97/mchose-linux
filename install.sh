#!/usr/bin/env bash
# Build and install the CLI, configurator, session service and Plasma widget.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
data_home="${XDG_DATA_HOME:-$HOME/.local/share}"
config_home="${XDG_CONFIG_HOME:-$HOME/.config}"
bin_dir="$HOME/.local/bin"

cargo build --release --locked --manifest-path "$here/Cargo.toml"
build_dir="$here/target/gui"
mkdir -p "$build_dir"
(cd "$build_dir" && qmake6 "$here/gui/mchose-gui.pro" && make -j"$(nproc)")

install -Dm755 "$here/target/release/mchose" "$bin_dir/mchose"
install -Dm755 "$build_dir/mchose-gui" "$bin_dir/mchose-gui"
install -Dm644 "$here/mchose.desktop" "$data_home/applications/mchose.desktop"
install -Dm644 "$here/plasma/metadata.json" "$data_home/plasma/plasmoids/org.mchose.battery/metadata.json"
install -Dm644 "$here/plasma/contents/ui/main.qml" "$data_home/plasma/plasmoids/org.mchose.battery/contents/ui/main.qml"
mkdir -p "$config_home/systemd/user" "$data_home/dbus-1/services"
sed "s|/usr/bin/mchose|$bin_dir/mchose|" "$here/packaging/mchose.service" > "$config_home/systemd/user/mchose.service"
sed "s|/usr/bin/mchose|$bin_dir/mchose|" "$here/packaging/org.mchose.Mouse.service" > "$data_home/dbus-1/services/org.mchose.Mouse.service"

if ! cmp -s "$here/70-mchose.rules" /etc/udev/rules.d/70-mchose.rules; then
    sudo install -Dm644 "$here/70-mchose.rules" /etc/udev/rules.d/70-mchose.rules
    sudo udevadm control --reload
    sudo udevadm trigger --subsystem-match=hidraw
fi
systemctl --user daemon-reload
systemctl --user enable mchose.service
systemctl --user restart mchose.service
echo "Installed MCHOSE Mouse. Add the MCHOSE Mouse Battery widget in Plasma."
"$bin_dir/mchose" devices
