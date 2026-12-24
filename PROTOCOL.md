# MCHOSE HID configuration protocol

Recovered from the M HUB web driver bundle (`mchose.com.cn`, chunk
`purify.es-Dc-oxOSy.js`, deobfuscated in `protocol/`). Covers the MCHOSE mice
that enumerate under vendor `0x5253` (RealTek-assigned) and the newer `0x3837`,
which the driver treats identically: L7 / L7 Pro / L7 Ultra, M7, A7, K7.

Verified device here: **MCHOSE L7 Pro**, USB `5253:1020` on the dongle,
wireless device ID `00b0` (176, which is what the driver's own model table
lists for this mouse), firmware 5.12.2.1, 26000 DPI sensor, LOD 1 or 2 mm.
Everything below was exercised against that mouse on 2026-08-28: the frame,
the inversion, and every offset in the config block. The six DPI stages came
back as 400 / 800 / 1600 / 3200 / 6400 / 26000, the factory preset, which is
what pins the layout.

## Interface

Three USB interfaces. Configuration lives on the third one, the vendor
collection: usage pages `0xFF01` (65281) and `0xFF0B` (65291). On this machine
that is `/dev/hidraw14`; never hardcode the number, match the report descriptor.

Two report IDs carry the whole protocol:

| Report | Payload | Use |
|---|---|---|
| `0x11` | 20 bytes | short commands (rate, LOD, sleep, DPI, profile, RGB) |
| `0x12` | 64 bytes | long commands (full config, per-axis DPI, macros) |

Both are **feature reports**: `HIDIOCSFEATURE` to write, `HIDIOCGFEATURE` to
read back. Output reports are not used by this protocol.

## Frame

Request payload, before inversion:

```
byte 0    command
byte 1..  arguments, per schema below
rest      zero
```

Then **every payload byte is inverted (`^ 0xFF`)**, padding included, so an
all-zero tail goes on the wire as `FF FF FF ...`.

Response, from `HIDIOCGFEATURE` on the same report ID:

```
byte 0    report ID          (not inverted)
byte 1    command ^ 0xFF     (echo, use it to match the reply)
byte 2..  payload ^ 0xFF
```

There is no checksum. The driver retries a read up to 6 times when the echoed
command does not match, and up to 5 times on a busy device.

## Read commands

| Report | Cmd | Fields |
|---|---|---|
| `0x11` | `0x03` | `bond:u8`, `vid:u16`, `pid:u16`, `connect:u8`, `game:u8` |
| `0x11` | `0x04` | `versionLength:u8`, `version:char[versionLength]` |
| `0x11` | `0x06` | `vid:u16`, `pid:u16`, `fwVersion:u32`, `connectMode:bit3`, `connectStatus:bit1`, `_:bit4`, `batteryLevel:u8`, `chargeStatus:u8` |
| `0x11` | `0x1b` | RGB: `enable`, `id`, `useIndependent`, `brightness`, `lightSetting`, `closeTime`, `speed`, `openRandomColor`, `red`, `green`, `blue`, `red2`, `green2`, `blue2`, `changeDirect` |
| `0x12` | `0x67` | full config, see below |
| `0x12` | `0x65` / `0x77` / `0x63` | macro body / macro data / macro name |

All multi-byte integers are little-endian.

### `0x12 0x67`, the full config

```
profileIndex   u8
gDpiIndex      bit4     active DPI stage on the 2.4 GHz link
gRateIndex     bit4     report rate index on the 2.4 GHz link
usbDpiIndex    bit4     active DPI stage when wired
usbRateIndex   bit4     report rate index when wired
reserved       u8
dpi0..dpi5     u16 x6   the six DPI stages, raw DPI (e.g. 1600), not encoded
dpiSum         u8       how many stages are enabled
sensor         u8
keyDebounce    u8       ms
sleep          u8       minutes
button1..6     bit4 index + bit4 type + u24 value, per button
reserved1..5   u8 x5
rotateVal      u8
val            u8
dpiVal0..5     u16 x6   Y-axis DPI when the stages are not square
```

Nibble order on the wire is `usbRateIndex, usbDpiIndex, gRateIndex, gDpiIndex`
(the write schema is authoritative; the read parser lists them the other way
round because it reads the low nibble first).

## Write commands

| Report | Cmd | Schema |
|---|---|---|
| `0x11` | `0x02` | `game:u8`, the game mode. Reads back at `0x11 0x03` byte 6. |
| `0x11` | `0x0A` | `sleepStatus:u8`, `sleep:u8` |
| `0x11` | `0x0B` | `data:u16` |
| `0x11` | `0x2B` | RGB, same 15 fields as read `0x1b` |
| `0x11` | `0x40` | `usbDpiIndex:u8`, `gDpiIndex:u8`, `reserved:u8`, `dpi0..5:u16`, `sum:u8` |
| `0x11` | `0x41` | `usbRate:u8`, `freeRate:u8` |
| `0x11` | `0x42` | `lod:u8`, `ripple:u8`, `line:u8`, `motionSync:u8`, `_:u8`, `_:u8`, `gameMode:u8`, `rotateOpen:u8`, `rotateVal:u8` |
| `0x11` | `0x43` | `time:u8` |
| `0x11` | `0x58` | `profileIndex:u8` |
| `0x12` | `0x40` | `0x11 0x40` plus `diff:u8` and `dpiVal0..5:u16` (per-axis DPI) |
| `0x12` | `0x52` | `buttonIndex:u8`, `_:u8`, `buttonType:u8`, `buttonValue:u24` |
| `0x12` | `0x55` | macro chunk: `buttonIndex`, `moreData`, `offset:u16`, `length` |
| `0x12` | `0x57` | the whole config, same layout as read `0x12 0x67` |
| `0x12` | `0x2D` | RGB gradient |

DPI is written as the **raw value** in a `u16`, little-endian. There is no
`dpi/50 - 1` encoding here; that belongs to the other MCHOSE protocol family
(templated frames with a sum checksum, used by the devices with a screen).

## Report rate index

`usbRate` / `freeRate` index into the model's own list. For an 8K model:

```
0 -> 125 Hz   1 -> 500 Hz   2 -> 1000 Hz
3 -> 2000 Hz  4 -> 4000 Hz  5 -> 8000 Hz
```

A 1K-only link stops at index 2. The L7 Pro is 8K on the dongle and wired, 1K
on Bluetooth.

## LOD

`lod` in `0x11 0x42` is an index into the model's list. L7 Pro: `0 -> 1 mm`,
`1 -> 2 mm`. The 42000 DPI models start at 0.7 mm instead.

## Model table

From the same bundle, per model: the DPI ceiling, the LOD list, and the rate
list per link. L7 Pro: `pids ["176", "4129", "4128"]`, `dpiMax 26000`,
`lod [1mm, 2mm]`, rate `[8K, 1K, 8K]`.

## What the hardware taught us

Six things the bundle does not say, found by driving the real mouse.

**Game mode on the original L7 Pro has its own command.** `0x11 0x02 <mode>` moves the `game`
byte in `0x11 0x03`. The Ultra family stores the responsiveness mode in
the configuration sensor byte instead (see the extended mode notes below).
`0x11 0x42` changes that setting.

**`0x11 0x42` is not write-only after all.** Its ripple, angle-snap and motion
sync arguments land in the config block's `sensor` byte (body offset 17) as
bits 2, 3 and 4. Bit 0 belongs to the mouse and is always set. So the flags can
be read back, even though there is no read command for them.

**They do not clear the same way they set.** Sending `0x11 0x42` with zeroes
leaves the bits standing, and the mouse rejects a config-block write that
clears `sensor` outright: it answers with the byte it had. Turning one of them
off needs more than the obvious inverse, which is why this tool still keeps the
last written set in its own state file.

**Wired is body[1], wireless is body[2].** The vendor's read parser and write
schema disagree; setting the rate over the dongle moved only body[2], which
settles it.

**Two bytes of the config block belong to the mouse.** Offset 3, the one the
vendor schema calls `reserved`, flips between `0x00` and `0x02` on its own
whenever the active DPI stage changes, and bit 0 of `sensor` (offset 17) is
always set. Comparing a read-back byte for byte against what was written
therefore reports a failure on writes that landed perfectly.

**A config write needs time to commit.** Reading the block straight back after
`0x12 0x57` returns the old contents often enough to look like a failed write.
Poll for a few hundred milliseconds instead.

**The mouse can be talked at too fast.** Applying a preset first took fifteen
exchanges inside a second and choked the config channel every time. A 25 ms
floor between transactions, process-wide, makes it reliable; without it no
amount of retrying helps.

**The long-report channel can wedge.** `0x12 0x67` starts answering 63 zero
bytes while `0x11 0x03` and `0x11 0x06` keep working normally, so it reads like
a wiped mouse when nothing was lost. Re-selecting the profile with
`0x11 0x58` brings it straight back.

# The G3 family

G3 V2, G3 V2 Pro, G3 A, A7e and siblings enumerate under the same vendor
`0x3837` and carry the same `0xFF01` vendor collection, but M HUB does not
drive them with the feature-report protocol above: it loads a separate app
(`mchose.com.cn/gmouse`) and speaks 64-byte frames on the interrupt pipes.
Recovered from that bundle and verified byte by byte against a wired
**MCHOSE G3 V2** (`3837:418c`, firmware 2.3.5) and its dongle (`3837:4245`,
firmware 2.7.3) on 2026-10-31.

## Interface

The vendor collection declares **no feature reports** — one 64-byte input and
one 64-byte output report, no report IDs. That is also the family test: walk
the report descriptor, and a vendor collection with no Feature main item is
G3-family, with one is L7-family. Every `HIDIOCGFEATURE` on this interface
stalls with EPIPE; writes go to the interrupt OUT pipe instead. The kernel
takes a leading `0x00` report-ID byte on write and strips it; reads come back
unprefixed.

## Frame

```
host   -> 55 <cmd> <args...>        zero padded to 64 bytes
device <- AA <cmd> <payload...>
```

No checksum, no inversion. The mouse also pushes frames on its own —
`AA FA ..` when the DPI button changes the stage, `AA 30 ..` battery,
`AA ED ..` link — so replies are matched on the command echo and anything
else in between is skipped. Replies arrive within milliseconds; 500 ms and
three tries is generous.

## Commands

| Cmd | Use | Request args |
|---|---|---|
| `0x03` | firmware version | — |
| `0x08` / `0x09` | button remap read / write | `A5 0B 20 01 01 01 00 00` |
| `0x0E` / `0x0F` | config read / write | read: `A5 0B 30 01 01 01 00 00` |
| `0x0D` / `0x10` / `0x0C` | macro write chunk / end / read | — |
| `0x30` | battery: payload `[8]` = percent, `[9]` = charging | `A5 0B 2E 01 01 01 00 00` |
| `0xED` | link: payload `[8]` = 1 when the mouse is online | — |

The version reply is a small string table (`YJX.co.mouse`, build dates). The
wired firmware parks the three version digits at bytes 23–25 (`2.3.5`); the
dongle firmware moves them (observed at 20–22), so scan for the first
three-digit ASCII run when 23–25 are not digits.

## Config block (cmd `0x0E` reply, cmd `0x0F` write)

Same offsets both ways. The driver's own write array carries one extra
leading report-ID byte, so its indices all read one higher — the wire layout
below is what the device actually stores, verified by writing and reading
back every field.

| Bytes | Field |
|---|---|
| `[10]` | report rate index + 1: 1–4 = 125 / 250 / 500 / 1000 Hz |
| `[11]` | DPI stages enabled, 1–6 |
| `[12]` | active DPI stage + 1 |
| `[13..25]` | six DPI stages, u16 little-endian |
| `[48]` | scroll direction: 0 normal, 1 reversed |
| `[49]` | lift-off distance, mm as stored: 1 or 2 |
| `[50]` | sensor flags; bit 0 = line correction (angle snapping). G3 V2 Pro adds bit 4 ripple, bit 5 motion sync |
| `[51]` | debounce, ms |
| `[52]` | sleep timeout, minutes, 0 = never |
| `[53]` | high-speed mode: 0 or 1 |
| `[55]` | sensor rotation, signed byte |

Write header is `55 0F AE 0A 30 01 01 01 00 00` (the read's is
`55 0E A5 0B 30 01 01 01 00 00`); the fields follow from `[10]` on a zeroed
frame. The device clamps the active stage to the enabled count on write.

## What the hardware taught us (G3)

**Invalid fields come back as `0xFF`.** The wired G3 V2 reports `lod = 0xFF`
and `highspeed = 0xFF` out of the box. Clamp on parse (the vendor UI's own
defaults: lod 1, highspeed 0) or the next read-modify-write stores garbage.

**A dongle that cannot reach the mouse serves an all-`0xFF` config.** With
the mouse on the cable, its dongle answers cmd `0x0E` with the header intact
and every data byte `0xFF`. The driver detects exactly that (first DPI word
`0x0000` or `0xFFFF`) and substitutes its factory defaults rather than
showing nothing. When both nodes are present, talk to the wired one.

**The dongle keeps a private config cache and does not proxy writes.**
Writing cmd `0x0F` to the dongle changes what the dongle later returns on
`0x0E`, but the mouse's own config — read through the wired interface before
and after, and after a simulated unplug — does not change. Verified by
unbinding the wired USB device: the dongle then serves its cache, accepts
writes, and the mouse still comes back on the cable with its original
settings. So: never write through the dongle while the mouse is cabled.

**Battery and link replies arrive both as answers and as pushes.** Waiting
for cmd `0x30` returns the first `AA 30` frame whether it was solicited or
not; the payload layout is the same.

**The dongle runs its own firmware with its own version string layout** (see
above), answers everything the mouse would, and reports the mouse's battery
and link state, but not its live config.

# The V3 family (M-frame, report ID `0x4D`)

Newer MCHOSE mice under vendor `0x3837` (A7 V3, A7 V3 Pro, A7 V3 Pro+,
A7 V3 Ultra+, K7 V2 Pro+, K7 V2 Ultra+, A5 V3 Pro, A5 V3 Ultra+, K5 Pro,
K5 Ultra, R7 Ultra, V7, G3 V3) share the `0xFF01` vendor collection and
wireless dongles (`3837:1014`, `3837:1016`, `3837:1018`) but do not accept L7
feature reports `0x11`/`0x12`. M HUB drives them with 64-byte interrupt OUT/IN
frames on report ID `0x4D` (`77`), recovered from `app-chunk.js`.

Status: recovered from M HUB and covered by unit tests, not yet verified on
physical V3 hardware.

## Frame

```
byte 0        0x4D (report ID)
byte 1        0x01 (protocol version)
byte 2        flags (0x01 = XOR checksum present)
byte 3        payload length N
bytes 4..6    command ID, u16 little-endian
byte 6        bizCode (0x00)
byte 7        sequence (0x00)
bytes 8..8+N  payload
byte 8+N      XOR of bytes [2..8+N] when flags == 1
```

On Linux `hidraw`, input reports begin with report ID `0x4D` followed by the
same header. Replies match on the 16-bit command ID; unsolicited push frames
(`0x0600` for DPI stage, battery, or charging updates) are skipped. When a read
returns `0xFF` as its first payload byte, M HUB retries up to 5 times after
30 ms.

## Commands

| Cmd | Direction | Payload |
|---|---|---|
| `0x0900` | read | info: `vid:u16`, `pid:u16`, `maxConfigNum:u8`, `macroSaveType:u8`, `shareMacroDataSize:u16`, `macroUnitSize:u16`, `connectStatus:u8`, `chargeStatus:u8`, `batteryLevel:u8`, `gameMode:u8` |
| `0x0901` | read | firmware version, request `[0]` (mouse) or `[1]` (dongle); reply is 2 bytes formatted as hex with leading zeroes stripped |
| `0x0906` | write | switch profile: `[profileIndex]` (0 to 2) |
| `0x0002` / `0x0102` | read / write | common config (9 bytes read, 19 bytes write with 10 trailing zero bytes) |
| `0x0003` / `0x0103` | read / write | DPI table: read `[profile, dir]` (dir 0 = X, 1 = Y); write swaps bytes 2..5 from `[dpiSum, dpiIndex, dpiHasY]` to `[dpiHasY, dpiSum, dpiIndex]` |
| `0x0104` | write | single DPI stage: `[profile, stage, dir, dpi:u16le]` |
| `0x0009` / `0x0109` | read / write | 5-step LOD index (0 to 4 = 0.7 / 0.9 / 1.2 / 1.4 / 1.7 mm) on 50K Ultra models (`A7 V3 Ultra+`, `K7 V2 Ultra+`, `A5 V3 Ultra+(3955)`, `K5 Ultra`, `R7 Ultra`) |

## Common config (`0x0002` / `0x0102`)

| Byte | Field |
|---|---|
| `[0]` | `profileIndex` (0 to 2) |
| `[1]` | high nibble = wired rate wire index, low nibble = active DPI stage |
| `[2]` | high nibble = wireless rate wire index, low nibble = active DPI stage |
| `[3]` | `sleep` timeout, minutes |
| `[4]` | `sleepMode` bit 0: `1` disables sleep, `0` enables it |
| `[5]` | `sensor`: bits `[1:0]` game mode (`0..2` = mode 1..3), bit 2 ripple, bit 3 angle snap, bit 4 motion sync, bits `[6:5]` LOD (non-50K models: `0/1/2` for 3-step or `1/2` for 2-step), bit 7 glass mode |
| `[6]` | `rotateVal` (signed byte, angle / 4) |
| `[7]` | `leftKeyDebounce`, ms |
| `[8]` | `rightKeyDebounce`, ms |

The wire report-rate nibble reserves index `1` for 250 Hz, which M HUB skips
in its 8K list `[125, 500, 1000, 2000, 4000, 8000]`: decode as
`raw > 1 ? raw - 1 : raw` and encode as `idx > 0 ? idx + 1 : idx`.

## L7 Ultra and L7 Ultra+ extended DPI

The Ultra (mouse PID `00b1`) and Ultra+ (mouse PID `4016`) share an extended
layout. The host PID can be the shared `1020` dongle, so identify the mouse via
`0x11 0x06` before selecting the layout. The configuration's X values are six
little-endian words at body bytes 4–15. Y values occupy body bytes 51–62.
The dedicated long report command `0x40` uses the following payload (offsets
include the command byte):

| Offset | Field |
|---|---|
| 0 | Command 0x40 |
| 1–2 | Wired and wireless active stage indices |
| 3 | Preserved config byte 3 |
| 4–15 | Six X DPI words, little-endian |
| 16 | Number of enabled stages |
| 17 | 0xFF |
| 18–29 | Six Y DPI words, little-endian |

Read back with `0x67` and compare both DPI tables, active stages and stage count.
LOD indices 0, 1 and 2 correspond to 0.7, 1 and 2 mm. The lower two bits of the
sensor byte carry the selected LOD on the Ultra family. The original L7 Pro
implementation retains the historical local LOD tracking.

Protocol data consulted from the [OpenMouse MCHOSE driver and model catalog](https://github.com/OpenMouse-Project/mouse-protocol).
The extended paths still require physical verification with this Linux backend.


### Physical Ultra+ read-back (22 December 2026)

The 2.4 GHz receiver (5253:1020) reports mouse ID 3837:4016 and firmware
5.34.5.0 in the device identity. The live configuration reported profile 2
(zero-based), active stage 1, both X and Y 800 DPI, rate index 3 (2000 Hz),
and a 0.7 mm LOD. The receiver's short identity response `0x03` carried a
zero legacy game mode. The current implementation reads the Ultra performance mode from the configuration sensor byte.
The sleeping mouse can return several consecutive empty `0x06` or `0x67`
replies before returning valid data. The battery and configuration reads
have been observed on real hardware. The long report `0x40` was also verified
physically over the 2.4 GHz link, setting stage 1 to 1000 DPI X and 1200 DPI Y.
The first write succeeded while its subsequent read-back returned empty frames.
Reading later confirmed both values. The host now retries confirmation without
resending the write.

The short report `0x41 02 02` was also verified on the Ultra+ receiver:
the active polling rate changed from 2000 Hz to 1000 Hz while the X/Y DPI
values remained unchanged.

A saved preset was physically reapplied after manually changing both the DPI
and polling rate. The mouse restored the asymmetric 1000/1200 DPI and 1000 Hz,
and the service correctly identified the matching preset. The saved file
contained `dpi_y=1200` and `game_mode=0`; the latter field was left alone.

The onboard profile switch was verified physically with `0x11 0x58 01` and
`0x11 0x58 02`. Reading the configuration showed the requested profile,
its own DPI, stage count, LOD and debounce settings, and the restored saved
preset when switching back.


### Ultra-family performance modes

On the L7 Ultra and Ultra+, the upper two bits of configuration byte 17
(sensor) represent the responsiveness mode. A zero value is treated as the
factory Performance mode; values 1, 2 and 3 correspond to Performance, Gaming
and Extreme. The actual Ultra+ report from this session contained `0xC0`,
matching the Extreme selection displayed in M HUB.

The short feature command `0x42` changes the mode at payload offset 7
(counting the command byte as offset zero); send the current LOD index and
preserve all other settings. For Ultra-family processing toggles, 0 preserves
the setting, 1 enables it, and 2 disables it. Confirmation checks the new mode,
LOD, processing flags and retained rotation in `0x67`.

In an L7 Ultra+ restore over 2.4 GHz, the report
`42 00 00 00 00 00 00 01 00 00` left LOD at 2 mm while the current
mode was already Performance. Linux now leaves the mode field at zero
when the mode is unchanged and confirms an LOD or toggle edit before
sending a separate mode change. The same restore was repeated over
2.4 GHz. The report `42 00 00 00 00 00 00 00 00 00` restored LOD 0.7 mm,
and the read-back matched all 63 bytes of the destination backup.

Protocol facts were consulted from [OpenMouse mouse-protocol](https://github.com/OpenMouse-Project/mouse-protocol).
A physical Gaming-mode write on this receiver sent `0x42 00 00 00 00 00 00 02 00 00`. The sensor byte moved from 0xC0 to 0x80, while LOD, processing flags, DPI and polling remained intact. Performance mode (command byte 01) and Extreme mode (03) were also verified physically, with sensor byte 0x00 and 0xC0 respectively. In Performance mode the immediate subsequent status read temporarily returned an empty config, but the write confirmation had already read the correct sensor byte.

Direct USB reading was also observed with host PID 3837:4016. The `0x06`
link flags were 0x00 and the charging byte was 1. The service correctly
selected wired mode even though the wireless-connected bit was clear.

The wired DPI and polling writes were also verified: stage 0 changed to
900 DPI X / 950 DPI Y and the wired rate to 1000 Hz. Returning the same stage
to 800/800 DPI and the wired rate to 2000 Hz restored the pre-test values.
The rate byte changed for the wired link only; the wireless rate remained
2000 Hz during this test.

Onboard profile names can be requested with long report `0x12`, command
`0x68`, followed by the zero-based slot. The reply starts with the same slot
and contains the NUL-terminated UTF-8 name. This is a read-only query; it does
not switch the current profile. The parser checks the echoed slot and handles
empty names. A physical read of slot 2 returned a custom name followed by two numerical metadata fields (for example, `example profile$1$12345678`) as its UTF-8 name. M HUB appends two numerical metadata fields separated by dollar signs. The display decoder removes those fields while preserving the visible custom profile name.

For the L7 Ultra+ the rename command is long report `0x12`, command
`0x59`, the zero-based slot and a NUL-terminated UTF-8 name. When present,
the two metadata fields from the slot's `0x68` reply are appended unchanged
to the new label. Linux sends the write once, then confirms the label and
suffix over `0x68` and checks that the active slot is unchanged. The write
format was identified in M HUB and tested with synthetic frames. Physical
validation of the Linux writer is pending.

M HUB interoperability was verified by pausing Linux monitoring, changing LOD
from 0.7 to 1 mm in M HUB, and resuming monitoring. The sensor byte read 0xC1
on USB. Sending `0x42 00 00 00 00 00 00 00 00 00` from the Linux CLI restored
LOD 0.7 mm and sensor byte 0xC0, retaining Extreme mode and the full profile name.

### L7 Ultra+ diagnostic readings

The receiver firmware is read over 2.4 GHz with short report `0x11`,
command `0x04` and argument `0xAA`. The L7 Ultra+ receiver returned a
length byte of 7 followed by `5.7.6.0`. The plain `0x04` request returned
the mouse firmware `5.34.5.0`. A missing or malformed receiver reply
leaves that version unavailable while the other device readings remain valid.

The rotation reading is byte 49 of the `0x12 / 0x67` configuration body.
M HUB v3.23.3 interprets it as a signed degree value between −30 and +30.
The diagnostic output exposes both that interpretation and the raw byte.
With onboard profile slot 2 selected over 2.4 GHz, the L7 Ultra+ returned
`0x05` at +5°, `0xFB` at −5°, and `0x00` after returning to 0° in M HUB.
The Linux writer uses short report `0x11`, command `0x42`, the current
LOD, `rotateOpen=1`, and the signed angle in `rotateVal`. It confirms the
angle, profile slot, mode, LOD and processing toggles with a configuration
read. With the L7 Ultra+ on 2.4 GHz, writes from the Linux GUI produced
the same three raw values. The status retained onboard profile
`best settings`, LOD 0.7 mm and Extreme mode through the test.
The GUI also set −5° and restored 0° over direct USB before returning to
2.4 GHz.

### Local M HUB profile preview

An L7 Ultra+ export from M HUB wraps one profile under the key
`MCHOSE L7 Ultra+`. The profile contains its `name` and the decoded
configuration in `allInfo`. A physical export of the second slot matched
the previous device read for DPI, polling, lift-off distance, debounce
and sleep. The Linux inspector decodes a subset of `allInfo` using the
same L7 Ultra+ ranges and rate table used by device status. Only the
presence of assignments and macros is reported.
