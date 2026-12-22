pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs

ApplicationWindow {
    id: window
    width: 900
    height: 640
    minimumWidth: 720
    minimumHeight: 480
    visible: true
    title: "MCHOSE Mouse"

    required property var controller
    readonly property var device: controller.state
    readonly property bool connected: device.connected === true
    readonly property bool paused: device.paused === true
    readonly property bool lastBattery: !connected && exists(device.last_battery)
    readonly property var batteryLevel: connected ? device.battery : (lastBattery ? device.last_battery : null)
    readonly property bool editable: connected && device.config_available !== false && !window.controller.busy
    readonly property string activeDpiText: {
        if (!device.active_dpi) return "—"
        if (device.active_dpi_y && device.active_dpi_y !== device.active_dpi)
            return device.active_dpi + " × " + device.active_dpi_y
        return String(device.active_dpi)
    }
    readonly property string activePresetText: {
        if (!connected || !exists(device.active_presets)) return "—"
        return device.active_presets.length ? device.active_presets.join(", ") : "Custom settings"
    }
    readonly property color muted: Qt.alpha(palette.windowText, 0.68)
    property int page: 0
    readonly property var pages: ["General", "DPI", "Performance", "Buttons", "Profiles", "Settings"]
    readonly property var icons: ["input-mouse", "preferences-desktop-mouse", "speedometer",
                                  "input-keyboard", "document-multiple", "settings-configure"]
    readonly property var actions: [
        {label: "Factory default", type: 0, value: 0},
        {label: "Left click", type: 1, value: 0x010000},
        {label: "Right click", type: 1, value: 0x020000},
        {label: "Middle click", type: 1, value: 0x040000},
        {label: "Back", type: 1, value: 0x080000},
        {label: "Forward", type: 1, value: 0x100000},
        {label: "Cycle DPI", type: 5, value: 0x010000},
        {label: "Increase DPI", type: 5, value: 0x020000},
        {label: "Decrease DPI", type: 5, value: 0x030000},
        {label: "Play / pause", type: 3, value: 0xcd0000},
        {label: "Mute", type: 3, value: 0xe20000},
        {label: "Volume up", type: 3, value: 0xe90000},
        {label: "Volume down", type: 3, value: 0xea0000},
        {label: "Copy", type: 2, value: 0x010600},
        {label: "Paste", type: 2, value: 0x011900},
        {label: "Cycle profiles", type: 10, value: 0x040000},
        {label: "Disabled", type: 9, value: 0xffffff}
    ]

    function profileLabel(index) {
        if (device.profile_names && device.profile_names[index])
            return device.profile_names[index]
        return "Profile " + (index + 1)
    }

    function apply(command, value) { window.controller.run([command, String(value)]) }
    function exists(value) { return value !== undefined && value !== null }
    function actionIndex(button) {
        if (!button) return -1
        return actions.findIndex(a => a.type === button.type && a.value === button.value)
    }

    component SectionTitle: Label {
        font.pixelSize: 20
        font.weight: Font.DemiBold
        Layout.fillWidth: true
    }

    component Metric: Frame {
        id: metric
        required property string label
        required property string value
        Layout.fillWidth: true
        Layout.preferredWidth: 150
        padding: 18
        ColumnLayout {
            anchors.fill: parent
            spacing: 8
            Label { text: metric.label; color: window.muted }
            Label { text: metric.value; font.pixelSize: 25; font.weight: Font.DemiBold; Layout.fillWidth: true; elide: Text.ElideRight }
        }
    }

    component SettingChoice: RowLayout {
        id: choice
        required property string label
        required property string command
        required property var values
        required property var current
        property string unit: ""
        property var labels: values.map(v => String(v) + unit)
        Layout.fillWidth: true
        Label { text: choice.label; Layout.fillWidth: true }
        ComboBox {
            id: combo
            Layout.preferredWidth: 178
            model: choice.labels
            currentIndex: choice.values.indexOf(choice.current)
            onActivated: (index) => window.apply(choice.command, choice.values[index])
        }
    }

    component SettingToggle: RowLayout {
        id: toggle
        required property string label
        required property string command
        required property bool current
        Layout.fillWidth: true
        Label { text: toggle.label; Layout.fillWidth: true }
        Switch {
            checked: toggle.current
            onToggled: window.apply(toggle.command, checked ? "on" : "off")
        }
    }

    component SettingNumber: RowLayout {
        id: number
        required property string label
        required property string command
        required property int current
        property int maximum: 255
        property int minimum: 0
        Layout.fillWidth: true
        Label { text: number.label; Layout.fillWidth: true }
        SpinBox {
            id: spin
            from: number.minimum
            to: number.maximum
            value: number.current
            editable: true
        }
        Button {
            text: "Apply"
            enabled: spin.value !== number.current
            onClicked: window.apply(number.command, spin.value)
        }
        Connections {
            target: window.controller
            function onStateChanged() { spin.value = number.current }
        }
    }

    header: ToolBar {
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 18
            anchors.rightMargin: 18
            ToolButton { icon.name: "input-mouse"; enabled: false }
            Label { text: "MCHOSE"; font.pixelSize: 19; font.weight: Font.DemiBold }
            Item { Layout.fillWidth: true }
            Label {
                text: window.paused ? "Paused for M HUB" : (window.connected ? (window.device.connection || "Connected") : "Disconnected")
                color: window.muted
            }
            BusyIndicator { running: window.controller.busy; visible: running; Layout.preferredWidth: 25; Layout.preferredHeight: 25 }
            ToolButton {
                text: window.paused ? "Resume" : "Pause for M HUB"
                icon.name: window.paused ? "media-playback-start" : "media-playback-pause"
                enabled: !window.controller.busy
                onClicked: window.controller.run(["monitor", window.paused ? "resume" : "pause"])
            }
            ToolButton { icon.name: "view-refresh"; text: "Refresh"; enabled: !window.controller.busy && !window.paused; onClicked: window.controller.refresh() }
        }
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0
        Pane {
            Layout.fillHeight: true
            Layout.preferredWidth: 190
            padding: 12
            ColumnLayout {
                anchors.fill: parent
                spacing: 5
                Repeater {
                    model: window.pages
                    delegate: Button {
                        required property string modelData
                        required property int index
                        Layout.fillWidth: true
                        text: modelData
                        icon.name: window.icons[index]
                        checkable: true
                        checked: window.page === index
                        flat: !checked
                        onClicked: window.page = index
                    }
                }
                Item { Layout.fillHeight: true }
                Label { text: window.connected ? (window.device.name || "MCHOSE") : "No mouse connected"; Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.muted }
            }
        }
        Rectangle { Layout.fillHeight: true; Layout.preferredWidth: 1; color: Qt.alpha(window.palette.mid, 0.6) }

        ScrollView {
            id: scroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentWidth: availableWidth
            clip: true

            ColumnLayout {
                width: scroll.availableWidth
                spacing: 16
                Pane {
                    Layout.fillWidth: true
                    padding: 24
                    ColumnLayout {
                        width: parent.width
                        spacing: 18

                        Label {
                            text: window.pages[window.page]
                            font.pixelSize: 29
                            font.weight: Font.DemiBold
                            Layout.fillWidth: true
                        }

                        Frame {
                            Layout.fillWidth: true
                            visible: !window.connected || window.device.config_available === false
                            RowLayout {
                                anchors.fill: parent
                                Label {
                                    Layout.fillWidth: true
                                    wrapMode: Text.WordWrap
                                    text: window.device.config_error || window.device.error || "Connect the mouse or its USB receiver to get started."
                                }
                                Button { text: "Retry"; enabled: !window.controller.busy; onClicked: window.controller.refresh() }
                            }
                        }

                        ColumnLayout {
                            visible: window.page === 0
                            Layout.fillWidth: true
                            spacing: 16
                            Frame {
                                Layout.fillWidth: true
                                padding: 22
                                ColumnLayout {
                                    anchors.fill: parent
                                    spacing: 12
                                    Label { text: window.device.name || window.device.last_name || "MCHOSE mouse"; font.pixelSize: 22; font.weight: Font.Medium }
                                    RowLayout {
                                        Label { text: window.exists(window.batteryLevel) ? (window.batteryLevel + "%") : "—"; font.pixelSize: 42; font.weight: Font.DemiBold }
                                        Item { Layout.fillWidth: true }
                                        Label { text: window.lastBattery ? "Last reading" : (window.device.charging ? "Charging" : "Battery"); color: window.muted }
                                    }
                                    ProgressBar {
                                        id: batteryBar
                                        Layout.fillWidth: true
                                        from: 0
                                        to: 100
                                        value: window.batteryLevel || 0
                                        contentItem: Item {
                                            implicitWidth: 200
                                            implicitHeight: 8
                                            Rectangle {
                                                width: batteryBar.visualPosition * parent.width
                                                height: parent.height
                                                radius: height / 2
                                                color: window.palette.highlight
                                                opacity: window.lastBattery ? 0.55 : 1
                                            }
                                        }
                                    }
                                    Label { text: window.connected ? "Firmware " + (window.device.firmware || "Unknown") : "Waiting for device"; color: window.muted }
                                }
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 12
                                Metric { label: "Connection"; value: window.device.connection || "—" }
                                Metric { label: "Polling rate"; value: window.device.polling ? window.device.polling + " Hz" : "—" }
                                Metric { label: "Active DPI"; value: window.activeDpiText }
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 12
                                Metric {
                                    visible: window.exists(window.device.profile)
                                    label: "Onboard profile"
                                    value: window.exists(window.device.profile) ? window.profileLabel(window.device.profile) : "—"
                                }
                                Metric { label: "Active preset"; value: window.activePresetText }
                            }
                        }

                        ColumnLayout {
                            visible: window.page === 1
                            enabled: window.editable
                            Layout.fillWidth: true
                            spacing: 14
                            SettingNumber { label: "Enabled stages"; command: "stage-count"; current: window.device.stage_count || 1; minimum: 1; maximum: 6 }
                            SectionTitle { text: "Sensitivity stages" }
                            RowLayout {
                                Layout.fillWidth: true
                                Label { text: "Stage"; Layout.preferredWidth: 95; color: window.muted }
                                Label { text: window.device.axes ? "X DPI" : "DPI"; Layout.fillWidth: true; color: window.muted }
                                Label { text: "Y DPI"; Layout.fillWidth: true; visible: window.device.axes === true; color: window.muted }
                                Item { Layout.preferredWidth: 150 }
                            }
                            Repeater {
                                model: 6
                                delegate: RowLayout {
                                    id: row
                                    required property int index
                                    Layout.fillWidth: true
                                    enabled: index < (window.device.stage_count || 0)
                                    property int xDpi: window.device.dpi ? window.device.dpi[index] : 50
                                    property int yDpi: window.device.dpi_y ? window.device.dpi_y[index] : xDpi
                                    RadioButton {
                                        Layout.preferredWidth: 95
                                        text: String(row.index + 1)
                                        checked: window.device.active_stage === row.index && window.connected
                                        onClicked: window.apply("stage", row.index)
                                    }
                                    SpinBox {
                                        id: dpiX
                                        Layout.fillWidth: true
                                        from: window.device.dpi_min || 50
                                        to: window.device.dpi_max || 42000
                                        stepSize: window.device.dpi_step || 50
                                        value: row.xDpi
                                        editable: true
                                    }
                                    SpinBox {
                                        id: dpiY
                                        Layout.fillWidth: true
                                        visible: window.device.axes === true
                                        from: dpiX.from
                                        to: dpiX.to
                                        stepSize: dpiX.stepSize
                                        value: row.yDpi
                                        editable: true
                                    }
                                    Button {
                                        Layout.preferredWidth: 100
                                        text: "Apply"
                                        enabled: dpiX.value !== row.xDpi || (dpiY.visible && dpiY.value !== row.yDpi)
                                        onClicked: {
                                            const args = ["dpi", String(dpiX.value)]
                                            if (dpiY.visible) args.push(String(dpiY.value))
                                            args.push("--stage", String(row.index))
                                            window.controller.run(args)
                                        }
                                    }
                                    Connections {
                                        target: window.controller
                                        function onStateChanged() { dpiX.value = row.xDpi; dpiY.value = row.yDpi }
                                    }
                                }
                            }
                        }

                        ColumnLayout {
                            visible: window.page === 2
                            enabled: window.editable
                            Layout.fillWidth: true
                            spacing: 15
                            SectionTitle { text: "Sensor" }
                            SettingChoice {
                                label: "Mode selection"
                                command: "performance-mode"
                                values: [1, 2, 3]
                                labels: ["Performance Mode", "Gaming Mode", "Extreme Mode"]
                                current: window.device.performance_mode
                                visible: window.exists(window.device.performance_mode)
                            }
                            SettingChoice { label: "Polling rate"; command: "rate"; values: window.device.rates || []; current: window.device.polling; unit: " Hz" }
                            SettingChoice { label: "Lift-off distance"; command: "lod"; values: window.device.lod_options || []; current: window.device.lod; unit: " mm" }
                            SettingToggle { label: "Motion sync"; command: "motion-sync"; current: window.device.motion_sync === true; visible: window.exists(window.device.motion_sync) }
                            SettingToggle { label: "Ripple control"; command: "ripple"; current: window.device.ripple === true; visible: window.exists(window.device.ripple) }
                            SettingToggle { label: "Angle snapping"; command: "angle-snap"; current: window.device.angle_snap === true; visible: window.exists(window.device.angle_snap) }
                            SettingChoice { label: "Game mode"; command: "game-mode"; values: [1, 2, 3]; current: window.device.game_mode; visible: window.exists(window.device.game_mode) }
                            SectionTitle { text: "Timing" }
                            SettingNumber { label: "Debounce (ms)"; command: "debounce"; current: window.device.debounce || 0; maximum: window.device.max_debounce || 30 }
                            SettingNumber { label: "Sleep after (minutes, 0 = off)"; command: "sleep"; current: window.device.sleep || 0; maximum: window.device.max_sleep || 255 }
                        }

                        ColumnLayout {
                            visible: window.page === 3
                            Layout.fillWidth: true
                            spacing: 12
                            Label {
                                visible: !window.device.buttons
                                text: "Button remapping is unavailable for this model."
                                Layout.fillWidth: true
                                wrapMode: Text.WordWrap
                                color: window.muted
                            }
                            Repeater {
                                model: window.device.buttons ? ["Left", "Middle", "Right", "Forward", "Back", "DPI"] : []
                                delegate: RowLayout {
                                    id: buttonRow
                                    required property int index
                                    required property string modelData
                                    Layout.fillWidth: true
                                    enabled: window.editable
                                    Label { text: buttonRow.modelData; Layout.fillWidth: true }
                                    ComboBox {
                                        id: assignment
                                        Layout.preferredWidth: 220
                                        model: window.actions
                                        textRole: "label"
                                        currentIndex: window.actionIndex(window.device.buttons[buttonRow.index])
                                        displayText: currentIndex < 0 ? "Custom assignment" : currentText
                                    }
                                    Button {
                                        text: "Apply"
                                        enabled: assignment.currentIndex >= 0 && assignment.currentIndex !== window.actionIndex(window.device.buttons[buttonRow.index])
                                        onClicked: {
                                            const action = window.actions[assignment.currentIndex]
                                            window.controller.run(["button", String(buttonRow.index), String(action.type), String(action.value)])
                                        }
                                    }
                                }
                            }
                        }

                        ColumnLayout {
                            visible: window.page === 4
                            Layout.fillWidth: true
                            spacing: 15
                            SettingChoice {
                                visible: window.exists(window.device.profile)
                                enabled: window.editable
                                label: "Onboard profile"
                                command: "profile"
                                values: [0, 1, 2]
                                labels: window.device.profile_names
                                    ? values.map(index => window.profileLabel(index))
                                    : ["Profile 1", "Profile 2", "Profile 3"]
                                current: window.device.profile
                            }
                            SectionTitle { text: "Saved presets" }
                            Repeater {
                                model: window.device.presets || []
                                delegate: RowLayout {
                                    id: presetRow
                                    required property string modelData
                                    Layout.fillWidth: true
                                    readonly property bool active: window.exists(window.device.active_presets) &&
                                                                   window.device.active_presets.includes(modelData)
                                    Label {
                                        text: presetRow.modelData
                                        font.weight: presetRow.active ? Font.DemiBold : Font.Normal
                                        Layout.fillWidth: true
                                    }
                                    Label { text: "Active"; visible: presetRow.active; color: window.muted }
                                    Button {
                                        text: "Apply"
                                        enabled: window.editable && !presetRow.active
                                        onClicked: window.controller.run(["preset", presetRow.modelData])
                                    }
                                }
                            }
                            RowLayout {
                                visible: window.device.family !== "G3"
                                enabled: window.editable
                                Layout.fillWidth: true
                                TextField { id: presetName; placeholderText: "Preset name"; Layout.fillWidth: true }
                                Button {
                                    text: "Save current"
                                    enabled: presetName.text.trim().length > 0
                                    onClicked: window.controller.run(["preset", "save", presetName.text.trim()])
                                }
                            }
                            SectionTitle { text: "Configuration backup" }
                            RowLayout {
                                enabled: window.editable
                                Button { text: "Export configuration"; icon.name: "document-save"; onClicked: saveDialog.open() }
                                Button { text: "Import configuration"; icon.name: "document-open"; onClicked: loadDialog.open() }
                            }
                        }

                        ColumnLayout {
                            visible: window.page === 5
                            Layout.fillWidth: true
                            spacing: 15
                            SectionTitle { text: "Battery monitoring" }
                            RowLayout {
                                Layout.fillWidth: true
                                Label { text: "Low battery notifications (20% and 10%)"; Layout.fillWidth: true; wrapMode: Text.WordWrap }
                                Switch { id: notifications; checked: window.controller.preferences.notifications !== false }
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                Label { text: "Refresh interval (seconds)"; Layout.fillWidth: true }
                                SpinBox { id: interval; from: 10; to: 600; stepSize: 10; editable: true; value: window.controller.preferences.interval_seconds || 60 }
                            }
                            Button { text: "Save preferences"; enabled: !window.controller.busy; onClicked: window.controller.setPreferences(notifications.checked, interval.value) }
                            SectionTitle { text: "Diagnostics" }
                            RowLayout {
                                Button { text: "Devices"; enabled: !window.controller.busy; onClicked: window.controller.run(["devices"]) }
                                Button { text: "Configuration"; enabled: window.editable; onClicked: window.controller.run(["show"]) }
                                Button { text: "Protocol log"; enabled: !window.controller.busy; onClicked: window.controller.run(["log", "60"]) }
                            }
                            ScrollView {
                                Layout.fillWidth: true
                                Layout.preferredHeight: 200
                                visible: window.controller.diagnostic.length > 0
                                TextArea { text: window.controller.diagnostic; readOnly: true; font.family: "monospace"; wrapMode: TextEdit.WrapAnywhere; selectByMouse: true }
                            }
                        }
                    }
                }
            }
        }
    }

    footer: ToolBar {
        visible: window.controller.message.length > 0
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 16
            anchors.rightMargin: 16
            Label {
                Layout.fillWidth: true
                text: window.controller.message
                wrapMode: Text.WordWrap
                color: window.controller.failed ? (window.palette.window.hslLightness > 0.5 ? "#a71b1b" : "#ff9999") : window.palette.windowText
            }
        }
    }

    FileDialog {
        id: saveDialog
        title: "Export mouse configuration"
        fileMode: FileDialog.SaveFile
        defaultSuffix: "bin"
        nameFilters: ["Configuration (*.bin)", "All files (*)"]
        onAccepted: window.controller.run(["backup", window.controller.localPath(selectedFile)])
    }
    FileDialog {
        id: loadDialog
        title: "Import mouse configuration"
        fileMode: FileDialog.OpenFile
        nameFilters: ["Configuration (*.bin)", "All files (*)"]
        onAccepted: confirmRestore.open()
    }
    Dialog {
        id: confirmRestore
        anchors.centerIn: parent
        modal: true
        title: "Restore configuration?"
        standardButtons: Dialog.Ok | Dialog.Cancel
        Label { text: "The saved configuration will replace the mouse's current settings."; wrapMode: Text.WordWrap; width: 320 }
        onAccepted: window.controller.run(["restore", window.controller.localPath(loadDialog.selectedFile)])
    }
}
