# Build from the local mchose-linux source checkout.
pkgbase=mchose-linux
pkgname=(mchose-linux-core mchose-linux-qt mchose-linux-gnome mchose-linux)
pkgver=0.1.0
pkgrel=17
pkgdesc='MCHOSE mouse configurator, CLI, session service and Plasma battery widget'
arch=('x86_64' 'aarch64')
license=('MIT')
url='https://github.com/aaroncoyco97/mchose-linux'
makedepends=('rust' 'gcc' 'make' 'qt6-base' 'qt6-declarative')
source=()

prepare() {
    cd "$startdir"
    cargo fetch --locked
}

build() {
    cd "$startdir"
    cargo build --release --locked --offline --target-dir "$srcdir/target"
    mkdir -p "$srcdir/gui"
    cd "$srcdir/gui"
    qmake6 "$startdir/gui/mchose-gui.pro"
    make
}

check() {
    cd "$startdir"
    cargo test --locked --offline --target-dir "$srcdir/target"
}

package_mchose-linux-core() {
    pkgdesc='MCHOSE mouse CLI, user-session service and udev rules'
    depends=('glibc' 'systemd-libs' 'libnotify')
    cd "$startdir"
    install -Dm755 "$srcdir/target/release/mchose" "$pkgdir/usr/bin/mchose"
    install -Dm644 70-mchose.rules "$pkgdir/usr/lib/udev/rules.d/70-mchose.rules"
    install -Dm644 packaging/mchose.service "$pkgdir/usr/lib/systemd/user/mchose.service"
    install -Dm644 packaging/org.mchose.Mouse.service "$pkgdir/usr/share/dbus-1/services/org.mchose.Mouse.service"
    install -Dm644 LICENSE "$pkgdir/usr/share/licenses/$pkgname/LICENSE"
}

package_mchose-linux-qt() {
    pkgdesc='MCHOSE Qt configurator and Plasma battery widget'
    depends=("mchose-linux-core=$pkgver-$pkgrel" 'qt6-base' 'qt6-declarative'
             'kirigami' 'qqc2-desktop-style')
    optdepends=('plasma-workspace: Plasma 6 battery widget'
                'qt6-wayland: native Wayland support')
    cd "$startdir"
    install -Dm755 "$srcdir/gui/mchose-gui" "$pkgdir/usr/bin/mchose-gui"
    install -Dm644 mchose.desktop "$pkgdir/usr/share/applications/mchose.desktop"
    install -Dm644 plasma/metadata.json "$pkgdir/usr/share/plasma/plasmoids/org.mchose.battery/metadata.json"
    install -Dm644 plasma/contents/ui/main.qml "$pkgdir/usr/share/plasma/plasmoids/org.mchose.battery/contents/ui/main.qml"
    install -Dm644 LICENSE "$pkgdir/usr/share/licenses/$pkgname/LICENSE"
}

package_mchose-linux-gnome() {
    pkgdesc='MCHOSE GTK configurator for GNOME'
    depends=("mchose-linux-core=$pkgver-$pkgrel" 'python-gobject' 'gtk4' 'libadwaita>=1.4')
    cd "$startdir"
    install -Dm755 gnome/mchose-gnome "$pkgdir/usr/bin/mchose-gnome"
    install -Dm644 gnome/org.mchose.Configurator.desktop "$pkgdir/usr/share/applications/org.mchose.Configurator.desktop"
    install -Dm644 LICENSE "$pkgdir/usr/share/licenses/$pkgname/LICENSE"
}

package_mchose-linux() {
    pkgdesc='MCHOSE mouse configurator for Plasma (compatibility package)'
    depends=("mchose-linux-qt=$pkgver-$pkgrel")
    install -Dm644 "$startdir/LICENSE" "$pkgdir/usr/share/licenses/$pkgname/LICENSE"
}
