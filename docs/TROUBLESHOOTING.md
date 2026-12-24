# Troubleshooting

## No mouse found

Reconnect the mouse or receiver after installation so udev can apply the access rule. Then inspect detected devices:

```sh
mchose devices
```

If the device appears but the configuration is unavailable, move the mouse to wake it and refresh:

```sh
mchose status-json
```

The HID node name, such as `/dev/hidraw8`, can change after reconnecting. The service detects nodes dynamically; do not rely on a remembered node number.

When a single L7 receiver is present and the live configuration is unavailable,
the service checks for a response every two seconds. Once the receiver returns
a live configuration, the desktop app and Plasma widget receive the updated
state. The battery refresh interval in Settings is used during normal operation.

## Permission denied

Check that the package's `70-mchose.rules` is installed, then reload udev and reconnect the mouse:

```sh
sudo udevadm control --reload
sudo udevadm trigger --subsystem-match=hidraw
```

The application and user service should run without `sudo`. Running the full GUI or service as root can create user-session and configuration ownership problems.

## Configuration is unavailable or stale

Check the service and recent logs:

```sh
systemctl --user status mchose.service
journalctl --user -u mchose.service -n 100 --no-pager
mchose status-json
```

Wake the mouse and try again. If the device recently changed connection or reconnected, refresh the app or run `mchose monitor resume`.

## M HUB cannot access the mouse

Pause the Linux service before connecting M HUB, and resume after closing the web driver:

```sh
mchose monitor pause
# use M HUB, then close or disconnect its device session
mchose monitor resume
```

Only one driver should communicate with the mouse at a time. While paused, the widget may show the last confirmed battery reading.

## A setting is missing

Controls are model- and firmware-specific. Check the device family and reported capabilities:

```sh
mchose info
mchose show
```

If the model should support the setting, include the model, firmware, connection type, `mchose devices`, `mchose info`, and `mchose show` in a bug report.

## Collect diagnostics

```sh
mchose devices
mchose info
mchose show
mchose log 60
```

Review protocol logs before sharing them. They may contain configuration bytes or onboard profile names. Remove details you do not want to publish.
