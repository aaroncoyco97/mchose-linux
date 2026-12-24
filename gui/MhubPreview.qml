pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Controls.Dialog {
    id: dialog
    required property var preview
    required property var device
    property string activeProfile: ""
    property bool writable: false
    property var slotLabels: []
    property int destinationSlot: -1
    signal applyRequested(int slot)
    readonly property bool comparable: !!preview.settings && device.connected === true
        && device.config_available === true && device.name === preview.model
    readonly property string unavailable: qsTr("—")
    readonly property var rows: buildRows()

    title: qsTr("M HUB profile preview")
    modal: true
    onClosed: destinationSlot = -1
    footer: Controls.DialogButtonBox {
        standardButtons: Controls.DialogButtonBox.Close
        Controls.Button {
            text: qsTr("Apply to slot…")
            visible: dialog.comparable && dialog.writable
            enabled: dialog.destinationSlot >= 0
            Controls.DialogButtonBox.buttonRole: Controls.DialogButtonBox.ActionRole
            onClicked: dialog.applyRequested(dialog.destinationSlot)
        }
    }

    function valueText(value, unit = "") {
        return value == null ? unavailable : String(value) + unit;
    }

    function dpiText(x, y) {
        return qsTr("%1 X / %2 Y").arg(valueText(x || null)).arg(valueText(y || null));
    }

    function buildRows() {
        const file = preview.settings;
        if (!file)
            return [];
        const mouse = comparable ? device : {};
        const stage = value => valueText(value == null ? null : value + 1);
        const toggle = value => value == null ? unavailable : (value ? qsTr("On") : qsTr("Off"));
        const sleep = value => value === 0 ? qsTr("Never") : valueText(value, qsTr(" min"));
        const result = [
            [qsTr("Enabled DPI stages"), valueText(mouse.stage_count), valueText(file.stage_count)],
            [qsTr("USB DPI stage"), stage(mouse.wired_dpi_stage), stage(file.wired_dpi_stage)],
            [qsTr("Wireless DPI stage"), stage(mouse.wireless_dpi_stage), stage(file.wireless_dpi_stage)]
        ];
        for (let i = 0; i < file.dpi.length; ++i) {
            result.push([
                qsTr("DPI stage %1").arg(i + 1),
                mouse.dpi ? dpiText(mouse.dpi[i], mouse.dpi_y?.[i]) : unavailable,
                dpiText(file.dpi[i], file.dpi_y[i])
            ]);
        }
        return result.concat([
            [qsTr("USB polling rate"), valueText(mouse.wired_polling, " Hz"), valueText(file.wired_polling, " Hz")],
            [qsTr("Wireless polling rate"), valueText(mouse.wireless_polling, " Hz"), valueText(file.wireless_polling, " Hz")],
            [qsTr("Performance mode"), valueText(mouse.performance_mode_name), valueText(file.performance_mode_name)],
            [qsTr("Lift-off distance"), valueText(mouse.lod, " mm"), valueText(file.lod, " mm")],
            [qsTr("Sensor rotation"), valueText(mouse.sensor_rotation_deg, "°"), valueText(file.sensor_rotation_deg, "°")],
            [qsTr("Click debounce"), valueText(mouse.debounce, " ms"), valueText(file.debounce, " ms")],
            [qsTr("Sleep timer"), sleep(mouse.sleep), sleep(file.sleep)],
            [qsTr("Motion sync"), toggle(mouse.motion_sync), toggle(file.motion_sync)],
            [qsTr("Ripple control"), toggle(mouse.ripple), toggle(file.ripple)],
            [qsTr("Angle snapping"), toggle(mouse.angle_snap), toggle(file.angle_snap)]
        ]);
    }

    component ComparisonRow: RowLayout {
        id: row
        required property var cells
        property bool heading: false
        Layout.fillWidth: true
        spacing: Kirigami.Units.largeSpacing
        Repeater {
            model: row.cells
            delegate: Controls.Label {
                required property int index
                required property string modelData
                Layout.fillWidth: true
                Layout.preferredWidth: index === 0 ? 2 : 1
                Layout.alignment: Qt.AlignTop
                text: modelData
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                font.bold: row.heading || (index === 2 && row.cells[1] !== dialog.unavailable
                    && row.cells[2] !== dialog.unavailable && row.cells[1] !== row.cells[2])
            }
        }
    }

    contentItem: ColumnLayout {
        spacing: Kirigami.Units.largeSpacing
        Controls.Label {
            Layout.fillWidth: true
            visible: dialog.preview.loading === true || !!dialog.preview.error
            text: dialog.preview.loading ? qsTr("Reading the profile file…") : (dialog.preview.error || "")
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
        }
        Kirigami.Heading {
            level: 2
            visible: !!dialog.preview.settings
            Layout.fillWidth: true
            text: dialog.preview.name || ""
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
        }
        Controls.Label {
            Layout.fillWidth: true
            visible: !!dialog.preview.settings
            text: {
                if (dialog.comparable)
                    return qsTr("%1 · Comparing with %2").arg(dialog.preview.model).arg(dialog.activeProfile);
                if (dialog.device.connected && dialog.device.name && dialog.device.name !== dialog.preview.model)
                    return qsTr("This file is for %1. The connected mouse is %2.")
                        .arg(dialog.preview.model).arg(dialog.device.name);
                return qsTr("Connect an L7 Ultra+ with a readable configuration to compare.");
            }
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
        }
        Controls.ScrollView {
            id: scroll
            visible: !!dialog.preview.settings
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            contentWidth: availableWidth
            Controls.ScrollBar.horizontal.policy: Controls.ScrollBar.AlwaysOff
            ColumnLayout {
                width: scroll.availableWidth
                spacing: Kirigami.Units.smallSpacing
                ComparisonRow {
                    heading: true
                    cells: [qsTr("Setting"), qsTr("On mouse"), qsTr("In file")]
                }
                Kirigami.Separator { Layout.fillWidth: true }
                Repeater {
                    model: dialog.rows
                    delegate: ComparisonRow {
                        required property var modelData
                        cells: modelData
                    }
                }
            }
        }
        Controls.Label {
            Layout.fillWidth: true
            visible: dialog.preview.includes_buttons === true || dialog.preview.includes_macros === true
            text: dialog.preview.includes_buttons
                ? (dialog.preview.includes_macros ? qsTr("File includes button assignments and macros.")
                    : qsTr("File includes button assignments."))
                : qsTr("File includes macros.")
            wrapMode: Text.Wrap
        }
        RowLayout {
            Layout.fillWidth: true
            visible: dialog.comparable && dialog.writable
            Controls.Label { text: qsTr("Destination slot") }
            Controls.ComboBox {
                id: slotPicker
                Layout.fillWidth: true
                model: dialog.slotLabels
                currentIndex: dialog.destinationSlot
                displayText: dialog.destinationSlot < 0 ? qsTr("Choose a slot") : dialog.slotLabels[dialog.destinationSlot]
                onActivated: index => dialog.destinationSlot = index
                Accessible.name: qsTr("Destination slot")
            }
        }
        Item { Layout.fillHeight: true; visible: !dialog.preview.settings }
    }
}
