pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.plasmoid
import org.kde.plasma.components as PC
import org.kde.plasma.workspace.dbus as DBus
import org.kde.taskmanager as TaskManager

PlasmoidItem {
    id: root
    property var device: ({ connected: false })
    property string error: ""
    property bool pending: false
    readonly property bool online: device.connected === true
    readonly property bool paused: device.paused === true
    readonly property bool vertical: Plasmoid.formFactor === PlasmaCore.Types.Vertical
    readonly property bool lastBattery: !online && device.last_battery != null
    readonly property var batteryLevel: online ? device.battery : (lastBattery ? device.last_battery : null)
    readonly property string batteryText: batteryLevel != null ? (batteryLevel + "%") : "—"

    Plasmoid.icon: "input-mouse"
    Plasmoid.status: PlasmaCore.Types.ActiveStatus
    toolTipMainText: online ? device.name : (device.last_name || i18n("MCHOSE mouse"))
    toolTipSubText: paused ? i18n("Monitoring paused for M HUB · %1", batteryText)
        : (online ? i18n("%1 battery · %2", batteryText, device.connection)
        : (lastBattery ? i18n("Last battery reading: %1", batteryText) : i18n("Disconnected")))

    function call(member, callback) {
        const request = DBus.SessionBus.asyncCall({
            service: "org.mchose.Mouse",
            path: "/org/mchose/Mouse",
            iface: "org.mchose.Mouse",
            member: member
        })
        function complete() {
            if (request.isError) {
                callback(null, request.error.message)
            } else {
                callback(String(request.value), "")
            }
        }
        if (request.isFinished) complete()
        else request.finished.connect(complete)
    }

    function update() {
        if (pending) return
        pending = true
        call("GetStatus", (value, errorText) => {
            pending = false
            error = errorText
            if (errorText) {
                device = { connected: false }
                return
            }
            applyStatus(value)
        })
    }

    function applyStatus(value) {
        try {
            device = JSON.parse(value)
            error = ""
        } catch (e) {
            device = { connected: false }
            error = String(e)
        }
    }

    DBus.SignalWatcher {
        busType: DBus.BusType.Session
        service: "org.mchose.Mouse"
        path: "/org/mchose/Mouse"
        iface: "org.mchose.Mouse"
        function dbusStatusChanged(value) {
            root.applyStatus(String(value))
        }
    }

    DBus.DBusServiceWatcher {
        watchedService: "org.mchose.Mouse"
        busType: DBus.BusType.Session
        onRegisteredChanged: {
            if (!registered) root.device = { connected: false }
            else root.update()
        }
    }

    // Fallback cache read if the widget missed a status signal.
    Timer {
        interval: 5000
        repeat: true
        running: true
        triggeredOnStart: true
        onTriggered: root.update()
    }

    compactRepresentation: MouseArea {
        id: compact
        Layout.minimumWidth: compactLayout.implicitWidth
        Layout.minimumHeight: compactLayout.implicitHeight
        Layout.preferredWidth: root.vertical ? Kirigami.Units.gridUnit * 2 : compactLayout.implicitWidth
        Layout.preferredHeight: root.vertical ? compactLayout.implicitHeight : Kirigami.Units.gridUnit * 2
        Accessible.name: root.toolTipMainText + ", " + root.toolTipSubText
        Accessible.role: Accessible.Button
        onClicked: root.expanded = !root.expanded

        GridLayout {
            id: compactLayout
            anchors.centerIn: parent
            columns: root.vertical ? 1 : 3
            columnSpacing: Kirigami.Units.smallSpacing
            rowSpacing: 0

            Kirigami.Icon {
                source: "input-mouse"
                Layout.preferredWidth: Kirigami.Units.iconSizes.smallMedium
                Layout.preferredHeight: Kirigami.Units.iconSizes.smallMedium
                Layout.alignment: Qt.AlignHCenter
                opacity: root.online ? 1 : 0.55
            }
            PC.Label {
                text: root.batteryText
                opacity: root.online ? 1 : 0.65
                Layout.alignment: Qt.AlignHCenter
                font.weight: Font.Medium
            }
            Kirigami.Icon {
                source: "battery-charging-symbolic"
                visible: root.online && root.device.charging === true
                Layout.preferredWidth: Kirigami.Units.iconSizes.small
                Layout.preferredHeight: Kirigami.Units.iconSizes.small
                Layout.alignment: Qt.AlignHCenter
            }
        }
    }

    fullRepresentation: PC.Pane {
        id: popup
        property bool launchUnavailable: false
        Layout.minimumWidth: Kirigami.Units.gridUnit * 15
        Layout.minimumHeight: content.implicitHeight + Kirigami.Units.largeSpacing * 2
        Layout.preferredWidth: Kirigami.Units.gridUnit * 18
        padding: Kirigami.Units.largeSpacing

        TaskManager.TasksModel {
            id: applicationLauncher
            launcherList: ["applications:mchose.desktop"]
            separateLaunchers: true
            hideActivatedLaunchers: false
        }

        ColumnLayout {
            id: content
            anchors.fill: parent
            spacing: Kirigami.Units.largeSpacing

            RowLayout {
                Layout.fillWidth: true
                Kirigami.Icon {
                    source: "input-mouse"
                    Layout.preferredWidth: Kirigami.Units.iconSizes.medium
                    Layout.preferredHeight: Kirigami.Units.iconSizes.medium
                }
                PC.Label {
                    text: root.online ? root.device.name : (root.device.last_name || i18n("MCHOSE Mouse"))
                    font.weight: Font.DemiBold
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }
            }
            RowLayout {
                Layout.fillWidth: true
                PC.Label {
                    text: root.batteryText
                    font.pixelSize: Kirigami.Units.gridUnit * 2
                    font.weight: Font.DemiBold
                }
                Item { Layout.fillWidth: true }
                PC.Label { text: root.online ? (root.device.charging ? i18n("Charging") : i18n("Battery")) : (root.lastBattery ? i18n("Last reading") : i18n("Disconnected")) }
            }
            PC.ProgressBar { Layout.fillWidth: true; from: 0; to: 100; value: root.batteryLevel || 0 }
            GridLayout {
                visible: root.online
                Layout.fillWidth: true
                columns: 2
                columnSpacing: Kirigami.Units.largeSpacing
                PC.Label { text: i18n("Connection"); Layout.fillWidth: true }
                PC.Label { text: root.device.connection || "—" }
                PC.Label { text: i18n("Polling rate"); Layout.fillWidth: true }
                PC.Label { text: root.device.polling ? root.device.polling + " Hz" : "—" }
                PC.Label { text: i18n("DPI"); Layout.fillWidth: true }
                PC.Label {
                    text: root.device.active_dpi_y && root.device.active_dpi_y !== root.device.active_dpi
                        ? root.device.active_dpi + " × " + root.device.active_dpi_y
                        : String(root.device.active_dpi || "—")
                }
                PC.Label { text: i18n("Performance mode"); Layout.fillWidth: true; visible: root.device.performance_mode_name != null }
                PC.Label { text: root.device.performance_mode_name || "—"; visible: root.device.performance_mode_name != null }
                PC.Label { text: i18n("Onboard profile"); Layout.fillWidth: true; visible: root.device.profile != null }
                PC.Label {
                    text: root.device.profile_name || (root.device.profile != null ? String(root.device.profile + 1) : "—")
                    visible: root.device.profile != null
                    Layout.maximumWidth: Kirigami.Units.gridUnit * 10
                    wrapMode: Text.WordWrap
                }
                PC.Label { text: i18n("Active preset"); Layout.fillWidth: true; visible: root.device.active_presets != null }
                PC.Label {
                    text: root.device.active_presets && root.device.active_presets.length
                        ? root.device.active_presets.join(", ") : i18n("Custom settings")
                    visible: root.device.active_presets != null
                    Layout.maximumWidth: Kirigami.Units.gridUnit * 10
                    wrapMode: Text.WordWrap
                }
            }
            PC.Label {
                visible: !root.online || root.error.length > 0
                text: root.error || root.device.error || i18n("Connect the mouse or its receiver.")
                wrapMode: Text.WordWrap
                Layout.fillWidth: true
            }
            PC.Button {
                text: i18n("Open mouse settings")
                icon.name: "settings-configure"
                Layout.fillWidth: true
                onClicked: {
                    // Launch the menu entry with Plasma's graphical session.
                    for (let row = 0; row < applicationLauncher.rowCount(); ++row) {
                        const index = applicationLauncher.makeModelIndex(row)
                        if (applicationLauncher.data(index, TaskManager.AbstractTasksModel.IsLauncher)) {
                            popup.launchUnavailable = false
                            applicationLauncher.requestActivate(index)
                            root.expanded = false
                            return
                        }
                    }
                    popup.launchUnavailable = true
                }
            }
            PC.Label {
                visible: popup.launchUnavailable
                text: i18n("Plasma could not find the MCHOSE Mouse application.")
                wrapMode: Text.WordWrap
                Layout.fillWidth: true
            }
            Item { Layout.fillHeight: true }
        }
    }
}
