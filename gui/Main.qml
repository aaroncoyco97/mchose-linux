pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import QtQuick.Dialogs
import org.kde.kirigami as Kirigami

Controls.ApplicationWindow {
    id: window
    width: 1040
    height: 720
    minimumWidth: 760
    minimumHeight: 520
    visible: true
    title: qsTr("MCHOSE Mouse")
    background: Rectangle {
        color: Kirigami.Theme.backgroundColor
    }

    required property var controller
    readonly property var device: controller.state
    readonly property bool connected: device.connected === true
    readonly property bool paused: device.paused === true
    readonly property bool ready: connected && !paused && device.config_available === true
    readonly property bool editable: ready && !controller.busy
    readonly property bool lastBattery: !connected && exists(device.last_battery)
    readonly property var batteryLevel: connected ? device.battery : (lastBattery ? device.last_battery : null)
    readonly property string batteryIcon: {
        if (!exists(batteryLevel))
            return "battery-missing";
        const level = Math.round(Math.max(0, Math.min(100, batteryLevel)) / 10) * 10;
        return "battery-" + String(level).padStart(3, "0") + (connected && device.charging ? "-charging" : "");
    }
    readonly property int gap: Math.max(Kirigami.Units.largeSpacing, Math.round(Kirigami.Units.gridUnit * 0.7))
    readonly property int smallGap: Kirigami.Units.smallSpacing
    readonly property int controlHeight: Math.max(36, Kirigami.Units.gridUnit * 2)
    readonly property int fieldWidth: Kirigami.Units.gridUnit * 10
    readonly property int stageWidth: Kirigami.Units.gridUnit * 4
    readonly property int applyWidth: Kirigami.Units.gridUnit * 5
    readonly property string activeDpiText: !ready || !exists(device.active_dpi) ? "—" : (exists(device.active_dpi_y) && device.active_dpi_y !== device.active_dpi ? device.active_dpi + " × " + device.active_dpi_y : String(device.active_dpi))
    readonly property string activePresetText: !ready || !exists(device.active_presets) ? "—" : (device.active_presets.length ? device.active_presets.join(", ") : qsTr("Custom settings"))
    readonly property string statusText: paused ? qsTr("Monitoring paused") : connected ? (device.connection || qsTr("Connected")) : controller.busy ? qsTr("Connecting…") : qsTr("Disconnected")

    property int page: 0
    readonly property var pages: [
        {
            title: qsTr("Overview"),
            icon: "input-mouse",
            description: qsTr("Battery, connection and current mouse configuration.")
        },
        {
            title: qsTr("DPI"),
            icon: "preferences-desktop-mouse",
            description: qsTr("Manage sensitivity stages and independent axes.")
        },
        {
            title: qsTr("Performance"),
            icon: "speedometer",
            description: qsTr("Adjust responsiveness, tracking and power behavior.")
        },
        {
            title: qsTr("Buttons"),
            icon: "input-mouse-click-left",
            description: qsTr("Assign available actions to the mouse buttons.")
        },
        {
            title: qsTr("Profiles"),
            icon: "document-multiple",
            description: qsTr("Switch onboard profiles, manage presets and back up settings.")
        },
        {
            title: qsTr("Settings"),
            icon: "settings-configure",
            description: qsTr("Configure battery monitoring and collect diagnostics.")
        }
    ]
    readonly property var actions: [
        {
            label: qsTr("Factory default"),
            type: 0,
            value: 0
        },
        {
            label: qsTr("Left click"),
            type: 1,
            value: 0x010000
        },
        {
            label: qsTr("Right click"),
            type: 1,
            value: 0x020000
        },
        {
            label: qsTr("Middle click"),
            type: 1,
            value: 0x040000
        },
        {
            label: qsTr("Back"),
            type: 1,
            value: 0x080000
        },
        {
            label: qsTr("Forward"),
            type: 1,
            value: 0x100000
        },
        {
            label: qsTr("Cycle DPI"),
            type: 5,
            value: 0x010000
        },
        {
            label: qsTr("Increase DPI"),
            type: 5,
            value: 0x020000
        },
        {
            label: qsTr("Decrease DPI"),
            type: 5,
            value: 0x030000
        },
        {
            label: qsTr("Play / pause"),
            type: 3,
            value: 0xcd0000
        },
        {
            label: qsTr("Mute"),
            type: 3,
            value: 0xe20000
        },
        {
            label: qsTr("Volume up"),
            type: 3,
            value: 0xe90000
        },
        {
            label: qsTr("Volume down"),
            type: 3,
            value: 0xea0000
        },
        {
            label: qsTr("Copy"),
            type: 2,
            value: 0x010600
        },
        {
            label: qsTr("Paste"),
            type: 2,
            value: 0x011900
        },
        {
            label: qsTr("Cycle profiles"),
            type: 10,
            value: 0x040000
        },
        {
            label: qsTr("Disabled"),
            type: 9,
            value: 0xffffff
        }
    ]

    function exists(value) {
        return value !== undefined && value !== null;
    }
    function apply(command, value) {
        controller.run([command, String(value)]);
    }
    function profileLabel(index) {
        return device.profile_names && device.profile_names[index] ? device.profile_names[index] : qsTr("Profile %1").arg(index + 1);
    }
    function actionIndex(button) {
        return button ? actions.findIndex(a => a.type === button.type && a.value === button.value) : -1;
    }
    function selectPage(index) {
        page = index;
        pageFlickable.contentY = 0;
    }

    component SectionTitle: Kirigami.Heading {
        Layout.fillWidth: true
        level: 2
        font.weight: Font.DemiBold
        wrapMode: Text.WordWrap
    }

    component Hint: Controls.Label {
        Layout.fillWidth: true
        color: Kirigami.Theme.textColor
        opacity: 0.8
        wrapMode: Text.WordWrap
        textFormat: Text.PlainText
    }

    component Metric: Controls.Frame {
        id: metric
        required property string label
        required property string value
        property string detail: ""
        property string symbol: ""
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.preferredWidth: 1
        padding: window.gap
        contentItem: ColumnLayout {
            spacing: window.smallGap
            RowLayout {
                Kirigami.Icon {
                    visible: metric.symbol.length > 0
                    source: metric.symbol
                    Layout.preferredWidth: Kirigami.Units.iconSizes.smallMedium
                    Layout.preferredHeight: Kirigami.Units.iconSizes.smallMedium
                }
                Hint {
                    text: metric.label
                }
            }
            Kirigami.Heading {
                Layout.fillWidth: true
                level: 1
                font.weight: Font.DemiBold
                font.pointSize: Kirigami.Theme.defaultFont.pointSize * 1.55
                text: metric.value
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
            }
            Hint {
                visible: metric.detail.length > 0
                text: metric.detail
            }
            Item {
                Layout.fillHeight: true
            }
        }
    }

    component FieldLabel: ColumnLayout {
        property alias text: nameLabel.text
        property alias description: detailLabel.text
        Layout.fillWidth: true
        spacing: window.smallGap
        Controls.Label {
            id: nameLabel
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            textFormat: Text.PlainText
        }
        Hint {
            id: detailLabel
            visible: text.length > 0
        }
    }

    component SettingChoice: RowLayout {
        id: choice
        required property string label
        required property string command
        required property var values
        required property var current
        property string unit: ""
        property string description: ""
        property var labels: values.map(v => String(v) + unit)
        Layout.fillWidth: true
        spacing: window.gap
        FieldLabel {
            text: choice.label
            description: choice.description
        }
        Controls.ComboBox {
            id: combo
            Layout.preferredWidth: window.fieldWidth
            Layout.minimumHeight: window.controlHeight
            model: choice.labels
            currentIndex: choice.values.indexOf(choice.current)
            Accessible.name: choice.label
            onActivated: index => window.apply(choice.command, choice.values[index])
            Connections {
                target: window.controller
                function onStateChanged() {
                    combo.currentIndex = choice.values.indexOf(choice.current);
                }
            }
        }
    }

    component SettingToggle: RowLayout {
        id: toggle
        required property string label
        required property string command
        required property bool current
        property string description: ""
        Layout.fillWidth: true
        spacing: window.gap
        FieldLabel {
            text: toggle.label
            description: toggle.description
        }
        Controls.Switch {
            id: sw
            Layout.minimumHeight: window.controlHeight
            checked: toggle.current
            Accessible.name: toggle.label
            onToggled: window.apply(toggle.command, checked ? "on" : "off")
            Connections {
                target: window.controller
                function onStateChanged() {
                    sw.checked = toggle.current;
                }
            }
        }
    }

    component SettingNumber: RowLayout {
        id: number
        required property string label
        required property string command
        required property int current
        property string description: ""
        property int maximum: 255
        property int minimum: 0
        Layout.fillWidth: true
        spacing: window.smallGap
        FieldLabel {
            text: number.label
            description: number.description
        }
        Controls.SpinBox {
            id: spin
            Layout.preferredWidth: window.fieldWidth - window.applyWidth - window.smallGap
            Layout.minimumHeight: window.controlHeight
            from: number.minimum
            to: number.maximum
            value: number.current
            editable: true
            Accessible.name: number.label
        }
        Controls.Button {
            text: qsTr("Apply")
            Layout.preferredWidth: window.applyWidth
            Layout.minimumHeight: window.controlHeight
            enabled: spin.value !== number.current
            Accessible.name: qsTr("Apply %1").arg(number.label)
            onClicked: window.apply(number.command, spin.value)
        }
        onCurrentChanged: spin.value = current
    }

    header: Controls.ToolBar {
        leftPadding: window.gap
        rightPadding: window.gap
        topPadding: window.smallGap
        bottomPadding: window.smallGap
        contentItem: RowLayout {
            spacing: window.smallGap
            Kirigami.Icon {
                source: "input-mouse"
                Layout.preferredWidth: Kirigami.Units.iconSizes.medium
                Layout.preferredHeight: Kirigami.Units.iconSizes.medium
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 0
                Controls.Label {
                    Layout.fillWidth: true
                    font.weight: Font.DemiBold
                    text: window.device.name || window.device.last_name || qsTr("MCHOSE Mouse")
                    elide: Text.ElideRight
                    textFormat: Text.PlainText
                }
                Hint {
                    text: window.statusText
                }
            }
            Controls.BusyIndicator {
                running: window.controller.busy
                visible: running
                Layout.preferredWidth: Kirigami.Units.iconSizes.smallMedium
                Layout.preferredHeight: Kirigami.Units.iconSizes.smallMedium
                Accessible.name: qsTr("Communicating with mouse")
            }
            Controls.ToolButton {
                text: window.paused ? qsTr("Resume monitoring") : qsTr("Pause for M HUB")
                icon.name: window.paused ? "media-playback-start" : "media-playback-pause"
                display: Controls.AbstractButton.TextBesideIcon
                Layout.minimumHeight: window.controlHeight
                enabled: !window.controller.busy
                onClicked: window.controller.run(["monitor", window.paused ? "resume" : "pause"])
                Controls.ToolTip.visible: hovered
                Controls.ToolTip.text: window.paused ? qsTr("Refresh mouse settings after using M HUB") : qsTr("Release the mouse for the official M HUB web driver")
            }
            Controls.ToolButton {
                text: qsTr("Refresh")
                icon.name: "view-refresh"
                display: Controls.AbstractButton.TextBesideIcon
                Layout.minimumHeight: window.controlHeight
                enabled: !window.controller.busy && !window.paused
                onClicked: window.controller.refresh()
                Controls.ToolTip.visible: hovered
                Controls.ToolTip.text: qsTr("Read the latest device configuration (Ctrl+R)")
            }
        }
    }

    Shortcut {
        sequence: "Ctrl+R"
        enabled: !window.controller.busy && !window.paused
        onActivated: window.controller.refresh()
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0
        Controls.Pane {
            id: sidebar
            Layout.fillHeight: true
            Layout.preferredWidth: Math.max(176, Kirigami.Units.gridUnit * 10)
            padding: window.smallGap
            Kirigami.Theme.colorSet: Kirigami.Theme.View
            Kirigami.Theme.inherit: false
            background: Rectangle {
                color: Kirigami.Theme.backgroundColor
            }
            contentItem: ColumnLayout {
                spacing: window.smallGap
                Repeater {
                    id: navigation
                    model: window.pages
                    delegate: Controls.ItemDelegate {
                        required property var modelData
                        required property int index
                        Layout.fillWidth: true
                        Layout.minimumHeight: window.controlHeight
                        text: modelData.title
                        icon.name: modelData.icon
                        highlighted: window.page === index
                        Accessible.name: text
                        Accessible.selected: highlighted
                        onClicked: window.selectPage(index)
                        Keys.onUpPressed: if (index > 0) {
                            window.selectPage(index - 1);
                            navigation.itemAt(index - 1).forceActiveFocus();
                        }
                        Keys.onDownPressed: if (index + 1 < window.pages.length) {
                            window.selectPage(index + 1);
                            navigation.itemAt(index + 1).forceActiveFocus();
                        }
                    }
                }
                Item {
                    Layout.fillHeight: true
                }
                Kirigami.Separator {
                    Layout.fillWidth: true
                }
                RowLayout {
                    Layout.fillWidth: true
                    Layout.margins: window.smallGap
                    Kirigami.Icon {
                        source: window.batteryIcon
                        Layout.preferredWidth: Kirigami.Units.iconSizes.smallMedium
                        Layout.preferredHeight: Kirigami.Units.iconSizes.smallMedium
                    }
                    Hint {
                        text: window.exists(window.batteryLevel) ? (window.lastBattery ? qsTr("%1% · Last reading").arg(window.batteryLevel) : qsTr("%1% battery").arg(window.batteryLevel)) : qsTr("No battery reading")
                    }
                }
            }
        }
        Kirigami.Separator {
            Layout.fillHeight: true
        }

        Controls.ScrollView {
            id: pageScroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentWidth: availableWidth
            clip: true
            Controls.ScrollBar.horizontal.policy: Controls.ScrollBar.AlwaysOff

            Flickable {
                id: pageFlickable
                objectName: "pageContentFlickable"
                contentWidth: width
                contentHeight: pageContent.implicitHeight
                boundsBehavior: Flickable.StopAtBounds
                ColumnLayout {
                    id: pageContent
                    width: pageFlickable.width
                    spacing: 0
                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.maximumWidth: Kirigami.Units.gridUnit * 54
                        Layout.alignment: Qt.AlignHCenter
                        Layout.margins: window.gap * 2
                        spacing: window.gap

                        Kirigami.Heading {
                            level: 1
                            text: window.pages[window.page].title
                            Layout.fillWidth: true
                            font.weight: Font.DemiBold
                            font.pointSize: Kirigami.Theme.defaultFont.pointSize * 1.7
                        }
                        Hint {
                            text: window.pages[window.page].description
                        }
                        Kirigami.InlineMessage {
                            Layout.fillWidth: true
                            visible: !window.ready
                            type: window.paused ? Kirigami.MessageType.Information : window.connected ? Kirigami.MessageType.Warning : window.device.error && !window.controller.busy ? Kirigami.MessageType.Warning : Kirigami.MessageType.Information
                            text: window.paused ? qsTr("Monitoring is paused. Close M HUB and resume monitoring to apply changes.") : window.connected ? (window.device.config_error || qsTr("Configuration unavailable. Move the mouse to wake it and refresh.")) : window.controller.busy ? qsTr("Reading device status…") : window.device.error || qsTr("Connect the mouse or its USB receiver to get started.")
                            actions: [
                                Kirigami.Action {
                                    text: window.paused ? qsTr("Resume") : qsTr("Retry")
                                    icon.name: window.paused ? "media-playback-start" : "view-refresh"
                                    enabled: !window.controller.busy
                                    onTriggered: window.paused ? window.controller.run(["monitor", "resume"]) : window.controller.refresh()
                                }
                            ]
                        }

                        // Overview
                        ColumnLayout {
                            visible: window.page === 0
                            Layout.fillWidth: true
                            spacing: window.gap
                            Controls.Frame {
                                Layout.fillWidth: true
                                padding: window.gap
                                contentItem: ColumnLayout {
                                    spacing: window.gap
                                    RowLayout {
                                        Layout.fillWidth: true
                                        Kirigami.Icon {
                                            source: "input-mouse"
                                            Layout.preferredWidth: Kirigami.Units.iconSizes.huge
                                            Layout.preferredHeight: Kirigami.Units.iconSizes.huge
                                        }
                                        ColumnLayout {
                                            Layout.fillWidth: true
                                            spacing: window.smallGap
                                            Kirigami.Heading {
                                                level: 2
                                                font.weight: Font.DemiBold
                                                Layout.fillWidth: true
                                                text: window.device.name || window.device.last_name || qsTr("No mouse connected")
                                                wrapMode: Text.Wrap
                                                textFormat: Text.PlainText
                                            }
                                            Hint {
                                                text: window.connected && window.device.firmware ? qsTr("Mouse firmware %1").arg(window.device.firmware) : window.statusText
                                            }
                                            Hint {
                                                visible: window.connected && !!window.device.receiver_firmware
                                                text: qsTr("Receiver firmware %1").arg(window.device.receiver_firmware || "")
                                            }
                                        }
                                    }
                                    Kirigami.Separator {
                                        Layout.fillWidth: true
                                    }
                                    RowLayout {
                                        Layout.fillWidth: true
                                        Kirigami.Icon {
                                            source: window.batteryIcon
                                            Layout.preferredWidth: Kirigami.Units.iconSizes.medium
                                            Layout.preferredHeight: Kirigami.Units.iconSizes.medium
                                        }
                                        Kirigami.Heading {
                                            level: 1
                                            font.weight: Font.DemiBold
                                            font.pointSize: Kirigami.Theme.defaultFont.pointSize * 2.35
                                            text: window.exists(window.batteryLevel) ? window.batteryLevel + "%" : "—"
                                        }
                                        Hint {
                                            text: window.lastBattery ? qsTr("Last confirmed reading") : window.device.charging ? qsTr("Charging") : qsTr("Battery")
                                        }
                                    }
                                    Controls.ProgressBar {
                                        Layout.fillWidth: true
                                        from: 0
                                        to: 100
                                        value: window.exists(window.batteryLevel) ? window.batteryLevel : 0
                                        visible: window.exists(window.batteryLevel)
                                        opacity: window.lastBattery ? 0.6 : 1
                                        Accessible.name: qsTr("Battery level")
                                    }
                                }
                            }
                            SectionTitle {
                                text: qsTr("Active configuration")
                                visible: window.ready
                            }
                            GridLayout {
                                visible: window.ready
                                Layout.fillWidth: true
                                columns: width >= Kirigami.Units.gridUnit * 37 ? 3 : 2
                                rowSpacing: window.gap
                                columnSpacing: window.gap
                                Metric {
                                    label: qsTr("Connection")
                                    symbol: window.device.connection === "USB" ? "network-wired" : "network-wireless"
                                    value: window.connected ? window.device.connection || "—" : "—"
                                }
                                Metric {
                                    label: qsTr("Sensitivity")
                                    symbol: "preferences-desktop-mouse"
                                    value: window.activeDpiText === "—" ? "—" : window.activeDpiText + " DPI"
                                    detail: window.ready && window.exists(window.device.active_stage) ? qsTr("Stage %1").arg(window.device.active_stage + 1) : ""
                                }
                                Metric {
                                    label: qsTr("Polling rate")
                                    symbol: "speedometer"
                                    value: window.ready && window.exists(window.device.polling) ? window.device.polling + " Hz" : "—"
                                }
                                Metric {
                                    visible: window.ready && window.exists(window.device.performance_mode_name)
                                    label: qsTr("Performance")
                                    value: window.device.performance_mode_name || "—"
                                }
                                Metric {
                                    visible: window.ready && window.exists(window.device.profile)
                                    label: qsTr("Onboard profile")
                                    value: window.exists(window.device.profile) ? window.profileLabel(window.device.profile) : "—"
                                }
                                Metric {
                                    label: qsTr("Linux preset")
                                    value: window.activePresetText
                                }
                            }
                        }

                        // DPI
                        ColumnLayout {
                            visible: window.page === 1 && window.ready
                            enabled: window.editable
                            Layout.fillWidth: true
                            spacing: window.gap
                            SettingNumber {
                                label: qsTr("Enabled stages")
                                command: "stage-count"
                                current: window.device.stage_count || 1
                                minimum: 1
                                maximum: 6
                            }
                            Kirigami.Separator {
                                Layout.fillWidth: true
                            }
                            SectionTitle {
                                text: qsTr("Sensitivity stages")
                            }
                            Hint {
                                text: qsTr("Select an enabled stage to activate it. Apply a row to save its sensitivity.")
                            }
                            Controls.ButtonGroup {
                                id: stageGroup
                                exclusive: true
                            }
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: window.smallGap
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: window.smallGap
                                    Hint {
                                        text: qsTr("Stage")
                                        Layout.fillWidth: false
                                        Layout.preferredWidth: window.stageWidth
                                    }
                                    Hint {
                                        text: window.device.axes ? qsTr("X DPI") : qsTr("DPI")
                                        Layout.preferredWidth: 1
                                        horizontalAlignment: Text.AlignHCenter
                                    }
                                    Hint {
                                        visible: window.device.axes === true
                                        text: qsTr("Y DPI")
                                        Layout.preferredWidth: 1
                                        horizontalAlignment: Text.AlignHCenter
                                    }
                                    Item {
                                        Layout.preferredWidth: window.applyWidth
                                    }
                                }
                                Repeater {
                                    model: 6
                                    delegate: RowLayout {
                                        id: row
                                        required property int index
                                        Layout.fillWidth: true
                                        enabled: index < (window.device.stage_count || 0)
                                        spacing: window.smallGap
                                        property int xDpi: window.device.dpi ? window.device.dpi[index] : 50
                                        property int yDpi: window.device.dpi_y ? window.device.dpi_y[index] : xDpi
                                        Controls.RadioButton {
                                            id: stage
                                            Layout.preferredWidth: window.stageWidth
                                            text: String(row.index + 1)
                                            checked: window.device.active_stage === row.index
                                            Controls.ButtonGroup.group: stageGroup
                                            Accessible.name: qsTr("Activate stage %1").arg(row.index + 1)
                                            onClicked: if (window.device.active_stage !== row.index)
                                                window.apply("stage", row.index)
                                            Connections {
                                                target: window.controller
                                                function onStateChanged() {
                                                    stage.checked = window.device.active_stage === row.index;
                                                }
                                            }
                                        }
                                        Controls.SpinBox {
                                            id: dpiX
                                            Layout.fillWidth: true
                                            Layout.preferredWidth: 1
                                            Layout.minimumHeight: window.controlHeight
                                            from: window.device.dpi_min || 50
                                            to: window.device.dpi_max || 42000
                                            stepSize: window.device.dpi_step || 50
                                            value: row.xDpi
                                            editable: true
                                            Accessible.name: qsTr("Stage %1 X DPI").arg(row.index + 1)
                                        }
                                        Controls.SpinBox {
                                            id: dpiY
                                            Layout.fillWidth: true
                                            Layout.preferredWidth: 1
                                            Layout.minimumHeight: window.controlHeight
                                            visible: window.device.axes === true
                                            from: dpiX.from
                                            to: dpiX.to
                                            stepSize: dpiX.stepSize
                                            value: row.yDpi
                                            editable: true
                                            Accessible.name: qsTr("Stage %1 Y DPI").arg(row.index + 1)
                                        }
                                        Controls.Button {
                                            Layout.preferredWidth: window.applyWidth
                                            Layout.minimumHeight: window.controlHeight
                                            text: qsTr("Apply")
                                            Accessible.name: qsTr("Apply DPI stage %1").arg(row.index + 1)
                                            enabled: dpiX.value !== row.xDpi || (dpiY.visible && dpiY.value !== row.yDpi)
                                            onClicked: {
                                                const args = ["dpi", String(dpiX.value)];
                                                if (dpiY.visible)
                                                    args.push(String(dpiY.value));
                                                args.push("--stage", String(row.index));
                                                window.controller.run(args);
                                            }
                                        }
                                        onXDpiChanged: dpiX.value = xDpi
                                        onYDpiChanged: dpiY.value = yDpi
                                    }
                                }
                            }
                        }

                        // Performance
                        ColumnLayout {
                            visible: window.page === 2 && window.ready
                            enabled: window.editable
                            Layout.fillWidth: true
                            spacing: window.gap
                            SectionTitle {
                                text: qsTr("Responsiveness")
                            }
                            ColumnLayout {
                                Layout.fillWidth: true
                                visible: window.exists(window.device.performance_mode)
                                spacing: window.smallGap
                                FieldLabel {
                                    text: qsTr("Performance mode")
                                }
                                Controls.ButtonGroup {
                                    id: modeGroup
                                    exclusive: true
                                }
                                Flow {
                                    Layout.fillWidth: true
                                    spacing: window.gap
                                    Repeater {
                                        model: [qsTr("Performance"), qsTr("Gaming"), qsTr("Extreme")]
                                        delegate: Controls.RadioButton {
                                            id: mode
                                            required property string modelData
                                            required property int index
                                            height: window.controlHeight
                                            text: modelData
                                            checked: window.device.performance_mode === index + 1
                                            Controls.ButtonGroup.group: modeGroup
                                            Accessible.name: qsTr("%1 mode").arg(text)
                                            onClicked: if (window.device.performance_mode !== index + 1)
                                                window.apply("performance-mode", index + 1)
                                            Connections {
                                                target: window.controller
                                                function onStateChanged() {
                                                    mode.checked = window.device.performance_mode === mode.index + 1;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            SettingChoice {
                                label: qsTr("Polling rate")
                                command: "rate"
                                values: window.device.rates || []
                                current: window.device.polling
                                unit: " Hz"
                                description: qsTr("Reports sent to the computer per second.")
                            }
                            SettingNumber {
                                label: qsTr("Click debounce (ms)")
                                command: "debounce"
                                current: window.device.debounce || 0
                                maximum: window.device.max_debounce || 30
                                description: qsTr("Delay used to filter unintended double clicks.")
                            }
                            SettingChoice {
                                label: qsTr("Game mode")
                                command: "game-mode"
                                values: [1, 2, 3]
                                current: window.device.game_mode
                                visible: window.exists(window.device.game_mode)
                            }
                            Kirigami.Separator {
                                Layout.fillWidth: true
                            }
                            SectionTitle {
                                text: qsTr("Tracking and sensor")
                            }
                            SettingNumber {
                                label: qsTr("Sensor rotation (°)")
                                command: "sensor-rotation"
                                visible: window.exists(window.device.sensor_rotation_deg)
                                current: window.device.sensor_rotation_deg ?? 0
                                minimum: -30
                                maximum: 30
                            }
                            RowLayout {
                                visible: window.exists(window.device.sensor_rotation_raw)
                                    && !window.exists(window.device.sensor_rotation_deg)
                                Layout.fillWidth: true
                                FieldLabel {
                                    text: qsTr("Sensor rotation")
                                }
                                Controls.Label {
                                    text: qsTr("Unavailable")
                                }
                            }
                            SettingChoice {
                                label: qsTr("Lift-off distance")
                                command: "lod"
                                values: window.device.lod_options || []
                                current: window.device.lod
                                unit: " mm"
                                description: window.device.lod_verified === false ? qsTr("Last requested value; firmware does not report it.") : qsTr("Height at which the sensor stops tracking.")
                            }
                            SettingToggle {
                                label: qsTr("Motion sync")
                                command: "motion-sync"
                                current: window.device.motion_sync === true
                                visible: window.exists(window.device.motion_sync)
                            }
                            SettingToggle {
                                label: qsTr("Ripple control")
                                command: "ripple"
                                current: window.device.ripple === true
                                visible: window.exists(window.device.ripple)
                            }
                            SettingToggle {
                                label: qsTr("Angle snapping")
                                command: "angle-snap"
                                current: window.device.angle_snap === true
                                visible: window.exists(window.device.angle_snap)
                            }
                            Kirigami.Separator {
                                Layout.fillWidth: true
                            }
                            SectionTitle {
                                text: qsTr("Power")
                            }
                            SettingNumber {
                                label: qsTr("Sleep after (minutes)")
                                command: "sleep"
                                current: window.device.sleep || 0
                                maximum: window.device.max_sleep || 255
                                description: qsTr("Set to 0 to disable automatic sleep.")
                            }
                        }

                        // Buttons
                        ColumnLayout {
                            visible: window.page === 3 && window.ready
                            Layout.fillWidth: true
                            spacing: window.gap
                            Kirigami.InlineMessage {
                                Layout.fillWidth: true
                                visible: !window.device.buttons
                                text: qsTr("Button remapping is unavailable for this model.")
                            }
                            Repeater {
                                model: window.device.buttons ? [qsTr("Left"), qsTr("Middle"), qsTr("Right"), qsTr("Forward"), qsTr("Back"), qsTr("DPI")] : []
                                delegate: RowLayout {
                                    id: buttonRow
                                    required property int index
                                    required property string modelData
                                    Layout.fillWidth: true
                                    enabled: window.editable
                                    FieldLabel {
                                        text: buttonRow.modelData
                                    }
                                    Controls.ComboBox {
                                        id: assignment
                                        Layout.preferredWidth: window.fieldWidth
                                        Layout.minimumHeight: window.controlHeight
                                        model: window.actions
                                        textRole: "label"
                                        currentIndex: window.actionIndex(window.device.buttons[buttonRow.index])
                                        displayText: currentIndex < 0 ? qsTr("Custom assignment") : currentText
                                        Accessible.name: qsTr("%1 button assignment").arg(buttonRow.modelData)
                                    }
                                    Controls.Button {
                                        text: qsTr("Apply")
                                        Layout.minimumHeight: window.controlHeight
                                        enabled: assignment.currentIndex >= 0 && assignment.currentIndex !== window.actionIndex(window.device.buttons[buttonRow.index])
                                        Accessible.name: qsTr("Apply %1 button assignment").arg(buttonRow.modelData)
                                        onClicked: {
                                            const action = window.actions[assignment.currentIndex];
                                            window.controller.run(["button", String(buttonRow.index), String(action.type), String(action.value)]);
                                        }
                                    }
                                }
                            }
                        }

                        // Profiles
                        ColumnLayout {
                            visible: window.page === 4 && window.ready
                            enabled: window.editable
                            Layout.fillWidth: true
                            spacing: window.gap
                            SectionTitle {
                                visible: window.exists(window.device.profile)
                                text: qsTr("Onboard profiles")
                            }
                            SettingChoice {
                                visible: window.exists(window.device.profile)
                                label: qsTr("Active profile")
                                command: "profile"
                                values: [0, 1, 2]
                                labels: values.map(index => window.profileLabel(index))
                                current: window.device.profile
                                description: qsTr("Stored on the mouse and available across operating systems.")
                            }
                            Controls.Button {
                                visible: window.exists(window.device.profile_edit_names)
                                    && window.device.profile_edit_names.some(name => window.exists(name))
                                text: qsTr("Rename onboard profile…")
                                icon.name: "edit-rename"
                                Layout.alignment: Qt.AlignRight
                                Layout.minimumHeight: window.controlHeight
                                onClicked: {
                                    const slot = window.device.profile;
                                    renameSlot.currentIndex = window.exists(window.device.profile_edit_names[slot])
                                        ? slot : window.device.profile_edit_names.findIndex(name => window.exists(name));
                                    renameProfile.loadName();
                                    renameProfile.open();
                                }
                            }
                            Kirigami.Separator {
                                visible: window.exists(window.device.profile)
                                Layout.fillWidth: true
                            }
                            SectionTitle {
                                text: qsTr("Linux presets")
                            }
                            Hint {
                                text: qsTr("Apply a saved configuration to the current onboard settings.")
                            }
                            Repeater {
                                model: window.device.presets || []
                                delegate: RowLayout {
                                    id: presetRow
                                    required property string modelData
                                    Layout.fillWidth: true
                                    readonly property bool active: window.exists(window.device.active_presets) && window.device.active_presets.includes(modelData)
                                    Kirigami.Icon {
                                        source: presetRow.active ? "dialog-ok-apply" : "document-properties"
                                        Layout.preferredWidth: Kirigami.Units.iconSizes.smallMedium
                                        Layout.preferredHeight: Kirigami.Units.iconSizes.smallMedium
                                    }
                                    Controls.Label {
                                        text: presetRow.modelData
                                        font.weight: presetRow.active ? Font.DemiBold : Font.Normal
                                        Layout.fillWidth: true
                                        wrapMode: Text.Wrap
                                        textFormat: Text.PlainText
                                    }
                                    Controls.Label {
                                        text: qsTr("Active")
                                        visible: presetRow.active
                                    }
                                    Controls.Button {
                                        text: qsTr("Apply")
                                        Layout.minimumHeight: window.controlHeight
                                        enabled: !presetRow.active
                                        Accessible.name: qsTr("Apply preset %1").arg(presetRow.modelData)
                                        onClicked: window.controller.run(["preset", presetRow.modelData])
                                    }
                                }
                            }
                            RowLayout {
                                visible: window.device.family !== "G3"
                                Layout.fillWidth: true
                                Controls.TextField {
                                    id: presetName
                                    placeholderText: qsTr("Preset name")
                                    Accessible.name: placeholderText
                                    Layout.fillWidth: true
                                    Layout.minimumHeight: window.controlHeight
                                }
                                Controls.Button {
                                    text: qsTr("Save current")
                                    icon.name: "document-save"
                                    Layout.minimumHeight: window.controlHeight
                                    enabled: presetName.text.trim().length > 0
                                    onClicked: window.controller.run(["preset", "save", presetName.text.trim()])
                                }
                            }
                            Kirigami.Separator {
                                Layout.fillWidth: true
                            }
                            SectionTitle {
                                text: qsTr("Configuration backup")
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                Controls.Button {
                                    text: qsTr("Export…")
                                    icon.name: "document-save"
                                    onClicked: saveDialog.open()
                                }
                                Controls.Button {
                                    text: qsTr("Import…")
                                    icon.name: "document-open"
                                    onClicked: loadDialog.open()
                                }
                                Item {
                                    Layout.fillWidth: true
                                }
                            }
                            Hint {
                                text: qsTr("Save or restore a device configuration file for this mouse.")
                            }
                        }

                        ColumnLayout {
                            visible: window.page === 4
                            Layout.fillWidth: true
                            spacing: window.gap
                            SectionTitle { text: qsTr("M HUB profiles") }
                            Controls.Button {
                                text: qsTr("Inspect M HUB profile…")
                                icon.name: "document-open"
                                enabled: window.controller.mhubPreview?.loading !== true
                                Layout.minimumHeight: window.controlHeight
                                onClicked: mhubFileDialog.open()
                            }
                        }

                        // Settings
                        ColumnLayout {
                            visible: window.page === 5
                            Layout.fillWidth: true
                            spacing: window.gap
                            SectionTitle {
                                text: qsTr("Battery monitoring")
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                FieldLabel {
                                    text: qsTr("Low battery notifications")
                                    description: qsTr("Notify at 20% and 10% battery.")
                                }
                                Controls.Switch {
                                    id: notifications
                                    checked: window.controller.preferences.notifications !== false
                                    Accessible.name: qsTr("Low battery notifications")
                                }
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                FieldLabel {
                                    text: qsTr("Refresh interval (seconds)")
                                }
                                Controls.SpinBox {
                                    id: interval
                                    from: 10
                                    to: 600
                                    stepSize: 10
                                    editable: true
                                    value: window.controller.preferences.interval_seconds || 60
                                    Accessible.name: qsTr("Refresh interval in seconds")
                                }
                            }
                            Controls.Button {
                                text: qsTr("Save preferences")
                                icon.name: "document-save"
                                Layout.minimumHeight: window.controlHeight
                                enabled: !window.controller.busy
                                onClicked: window.controller.setPreferences(notifications.checked, interval.value)
                            }
                            Kirigami.Separator {
                                Layout.fillWidth: true
                            }
                            SectionTitle {
                                text: qsTr("Diagnostics")
                            }
                            Flow {
                                Layout.fillWidth: true
                                spacing: window.smallGap
                                Controls.Button {
                                    text: qsTr("Devices")
                                    icon.name: "input-mouse"
                                    enabled: !window.controller.busy
                                    onClicked: window.controller.run(["devices"])
                                }
                                Controls.Button {
                                    text: qsTr("Configuration")
                                    icon.name: "document-properties"
                                    enabled: window.editable
                                    onClicked: window.controller.run(["show"])
                                }
                                Controls.Button {
                                    text: qsTr("Protocol log")
                                    icon.name: "view-list-text"
                                    enabled: !window.controller.busy
                                    onClicked: window.controller.run(["log", "60"])
                                }
                            }
                            Controls.ScrollView {
                                Layout.fillWidth: true
                                Layout.preferredHeight: Kirigami.Units.gridUnit * 12
                                visible: window.controller.diagnostic.length > 0
                                Controls.TextArea {
                                    text: window.controller.diagnostic
                                    readOnly: true
                                    font.family: "monospace"
                                    wrapMode: TextEdit.WrapAnywhere
                                    selectByMouse: true
                                    textFormat: TextEdit.PlainText
                                    Accessible.name: qsTr("Diagnostic output")
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    footer: Kirigami.InlineMessage {
        visible: window.controller.message.length > 0
        type: window.controller.failed ? Kirigami.MessageType.Error
            : window.controller.busy ? Kirigami.MessageType.Information : Kirigami.MessageType.Positive
        text: window.controller.message
        showCloseButton: !window.controller.busy
        Connections {
            target: window.controller
            function onMessageChanged() {
                window.footer.visible = window.controller.message.length > 0;
            }
        }
    }

    FileDialog {
        id: mhubFileDialog
        title: qsTr("Inspect M HUB profile")
        fileMode: FileDialog.OpenFile
        nameFilters: [qsTr("M HUB profile (*.json)")]
        onAccepted: {
            window.controller.inspectMhubProfile(selectedFile);
            mhubPreviewDialog.open();
        }
    }
    MhubPreview {
        id: mhubPreviewDialog
        anchors.centerIn: parent
        width: Math.min(window.width - window.gap * 2, Kirigami.Units.gridUnit * 42)
        height: Math.min(window.height - window.gap * 2, Kirigami.Units.gridUnit * 34)
        preview: window.controller.mhubPreview || ({})
        device: window.device
        activeProfile: window.exists(window.device.profile) ? window.profileLabel(window.device.profile) : ""
        writable: window.editable && ["USB", "2.4 GHz"].includes(window.device.connection)
        slotLabels: [0, 1, 2].map(index => qsTr("%1 · %2").arg(index + 1).arg(window.profileLabel(index)))
        onApplyRequested: slot => {
            confirmMhubApply.slot = slot;
            confirmMhubApply.link = window.device.connection;
            confirmMhubApply.open();
        }
    }
    Controls.Dialog {
        id: confirmMhubApply
        property int slot: -1
        property string link: ""
        readonly property bool canApply: mhubPreviewDialog.comparable && mhubPreviewDialog.writable
            && slot >= 0 && window.device.connection === link
        anchors.centerIn: parent
        width: Math.min(window.width - window.gap * 2, Kirigami.Units.gridUnit * 29)
        modal: true
        title: qsTr("Apply M HUB profile?")
        contentItem: ColumnLayout {
            spacing: window.smallGap
            Controls.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                text: qsTr("Apply %1 to onboard slot %2 (%3). The app will save a backup of that slot before writing.")
                    .arg(mhubPreviewDialog.preview.name || "").arg(confirmMhubApply.slot + 1)
                    .arg(window.profileLabel(confirmMhubApply.slot))
            }
            Controls.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: qsTr("This updates DPI, the polling rate for %1, and sensor and timing settings. The slot name and button assignments are kept.")
                    .arg(confirmMhubApply.link)
            }
        }
        footer: Controls.DialogButtonBox {
            standardButtons: Controls.DialogButtonBox.Cancel
            Controls.Button {
                text: qsTr("Back up and apply")
                enabled: confirmMhubApply.canApply
                Controls.DialogButtonBox.buttonRole: Controls.DialogButtonBox.AcceptRole
            }
        }
        onAccepted: {
            if (canApply) {
                window.controller.applyMhubProfile(slot, link);
                mhubPreviewDialog.close();
            }
        }
    }
    FileDialog {
        id: saveDialog
        title: qsTr("Export mouse configuration")
        fileMode: FileDialog.SaveFile
        defaultSuffix: "bin"
        nameFilters: [qsTr("Configuration (*.bin)"), qsTr("All files (*)")]
        onAccepted: if (window.editable)
            window.controller.run(["backup", window.controller.localPath(selectedFile)])
    }
    FileDialog {
        id: loadDialog
        title: qsTr("Import mouse configuration")
        fileMode: FileDialog.OpenFile
        nameFilters: [qsTr("Configuration (*.bin)"), qsTr("All files (*)")]
        onAccepted: if (window.editable)
            confirmRestore.open()
    }
    Controls.Dialog {
        id: renameProfile
        anchors.centerIn: parent
        width: Math.min(window.width - window.gap * 2, Kirigami.Units.gridUnit * 24)
        modal: true
        title: qsTr("Rename onboard profile")

        readonly property var currentName: window.device.profile_edit_names?.[renameSlot.currentIndex]
        readonly property string newName: renameName.text.trim()
        readonly property bool canSave: window.editable && window.exists(currentName)
            && newName.length > 0 && newName.length <= 15 && newName !== currentName

        function loadName() {
            renameName.text = currentName ?? "";
        }

        contentItem: ColumnLayout {
            spacing: window.smallGap
            Controls.Label { text: qsTr("Onboard slot") }
            Controls.ComboBox {
                id: renameSlot
                Accessible.name: qsTr("Onboard slot")
                model: [0, 1, 2].map(index => qsTr("%1 · %2").arg(index + 1).arg(window.profileLabel(index)))
                Layout.fillWidth: true
                onActivated: {
                    renameProfile.loadName();
                    renameName.forceActiveFocus();
                    renameName.selectAll();
                }
            }
            Controls.Label { text: qsTr("New name") }
            Controls.TextField {
                id: renameName
                Accessible.name: qsTr("New name")
                Layout.fillWidth: true
                enabled: window.editable && window.exists(renameProfile.currentName)
                onAccepted: if (renameProfile.canSave) renameProfile.accept()
            }
            Hint {
                text: window.exists(renameProfile.currentName)
                    ? qsTr("Up to 15 characters.")
                    : qsTr("The mouse did not return a name for this slot.")
                Layout.fillWidth: true
            }
        }
        footer: Controls.DialogButtonBox {
            standardButtons: Controls.DialogButtonBox.Cancel
            Controls.Button {
                text: qsTr("Rename")
                enabled: renameProfile.canSave
                Controls.DialogButtonBox.buttonRole: Controls.DialogButtonBox.AcceptRole
            }
        }
        onOpened: {
            renameName.forceActiveFocus();
            renameName.selectAll();
        }
        onAccepted: if (canSave)
            window.controller.run(["profile", "rename", String(renameSlot.currentIndex), "--", newName])
    }
    Controls.Dialog {
        id: confirmRestore
        anchors.centerIn: parent
        width: Math.min(window.width - window.gap * 2, Kirigami.Units.gridUnit * 24)
        modal: true
        title: qsTr("Restore configuration?")
        standardButtons: Controls.Dialog.Ok | Controls.Dialog.Cancel
        contentItem: Controls.Label {
            text: qsTr("The saved configuration will replace the mouse's current settings.")
            wrapMode: Text.WordWrap
        }
        onAccepted: if (window.editable)
            window.controller.run(["restore", window.controller.localPath(loadDialog.selectedFile)])
    }
}
