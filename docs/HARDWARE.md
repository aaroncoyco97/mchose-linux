# Hardware support and validation

MCHOSE uses more than one HID protocol. A model name alone does not guarantee that every option is available: controls vary by family, firmware, and USB, receiver, or Bluetooth connection. The application hides or rejects settings that the detected device does not support.

## Family status

| Family | Representative models | Support status |
| --- | --- | --- |
| L7 | L7 Pro, L7 Ultra, L7 Ultra+ and related models | Existing support from the upstream project; this fork's extended features were validated on L7 Ultra+ hardware |
| G3 | G3 V2, G3 V2 Pro, G3 A, A7e and related models | Protocol and core controls validated on a physical G3 V2 and receiver; capabilities differ from L7 |
| V3 | A7 V3, K7 V2, A5 V3, G3 V3 and related models | Protocol implemented from M HUB and unit-tested; not yet tested with physical V3 hardware |

The model lists are examples, not a guarantee for every hardware revision. Check `mchose devices` and `mchose info` with the exact device.

## Physical validation in this fork

### MCHOSE L7 Ultra+

Tested on CachyOS with Plasma 6, firmware 5.34.5.0, using both USB and 2.4 GHz receiver. The checks included:

- Device identification, battery, charging, and connection changes
- Independent X/Y DPI writes, polling-rate writes, stage selection, and read-back
- Performance, Gaming, and Extreme modes
- LOD changes and preservation of unrelated settings
- Onboard profile switching and reading the stored name `best settings`
- Saving and applying Linux presets
- Pause/resume around the official M HUB web driver
- Plasma widget state and desktop notification delivery

### MCHOSE G3 V2

The G3 transport and core configuration were validated on a wired G3 V2 and its receiver. When both nodes are connected, the wired mouse is the authoritative device for configuration writes; the receiver can expose a private cached configuration.

## Not yet physically verified

- V3-family hardware
- A complete physical system suspend/resume cycle
- Low-battery notification thresholds at an actual battery charge below 20% and 10%
- Every supported button assignment and processing control across all models and firmware

The 20% and 10% notification thresholds, charging exclusions, and duplicate suppression have unit tests. That is separate from testing the notifications against a battery that physically reaches those levels.

## Current scope

This project configures the mouse's supported settings and reports its status. Macro recording/editing is outside the current feature set. M HUB custom/cloud profiles are managed by M HUB; the Linux app can switch supported onboard profiles and save independent Linux presets. The original project's feature and device support is credited in the root README and license.

For transport and command details, see [PROTOCOL.md](../PROTOCOL.md).
