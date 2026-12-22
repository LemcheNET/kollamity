import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

// Which models use the same weights, and what each adds on disk.
Kirigami.Dialog {
    id: dialog

    required property var manager
    // One for each store: hosts that share one have the same models.
    property var hosts: []
    readonly property var map: JSON.parse(manager.families)
    readonly property alias storeBox: storeBox
    readonly property alias summary: summary
    readonly property alias rows: rows

    function show(all: var): void {
        hosts = all.filter((host, at) => all.findIndex(other => other.store === host.store) === at);
        storeBox.currentIndex = 0;
        ask();
        open();
    }

    function ask(): void {
        if (hosts.length > 0)
            manager.mapModels(hosts[storeBox.currentIndex].address);
    }

    title: qsTr("Model map")
    preferredWidth: Kirigami.Units.gridUnit * 44
    padding: Kirigami.Units.largeSpacing
    standardButtons: Kirigami.Dialog.Close

    ColumnLayout {
        spacing: Kirigami.Units.smallSpacing

        Controls.ComboBox {
            id: storeBox
            visible: dialog.hosts.length > 1
            Accessible.name: qsTr("Host")
            model: dialog.hosts.map(host => host.name)
            onActivated: dialog.ask()
        }
        Controls.BusyIndicator {
            Layout.alignment: Qt.AlignHCenter
            visible: dialog.map.busy ?? false
        }
        PlainLabel {
            Layout.fillWidth: true
            visible: text.length > 0
            wrapMode: Text.Wrap
            color: Kirigami.Theme.negativeTextColor
            text: dialog.map.error ?? ""
        }
        PlainLabel {
            id: summary
            // Always visible: a dialog that opens with nothing in it does not grow later.
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: dialog.map.summary ?? (dialog.map.error ? qsTr("There is no map.") : qsTr("Asking the host about its models…"))
        }
        RowLayout {
            visible: rows.count > 0
            Layout.topMargin: Kirigami.Units.largeSpacing
            spacing: Kirigami.Units.largeSpacing
            PlainLabel {
                Layout.fillWidth: true
                font.bold: true
                text: qsTr("Models with the same weights")
            }
            PlainLabel {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 8
                font.bold: true
                horizontalAlignment: Text.AlignRight
                text: qsTr("Adds on disk")
            }
            PlainLabel {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 6
                font.bold: true
                horizontalAlignment: Text.AlignRight
                text: qsTr("Listed size")
            }
        }
        Repeater {
            id: rows
            model: dialog.map.rows ?? []
            RowLayout {
                id: row
                required property var modelData
                Layout.topMargin: modelData.depth === 0 ? Kirigami.Units.largeSpacing : 0
                spacing: Kirigami.Units.largeSpacing
                PlainLabel {
                    Layout.fillWidth: true
                    Layout.leftMargin: Kirigami.Units.gridUnit * 1.5 * Math.max(0, row.modelData.depth - 1)
                    font.bold: row.modelData.depth === 0
                    text: (row.modelData.depth > 0 ? "└ " : "") + row.modelData.name + (row.modelData.depth > 0 && !row.modelData.recorded ? " " + qsTr("(origin not recorded)") : "")
                }
                PlainLabel {
                    Layout.preferredWidth: Kirigami.Units.gridUnit * 8
                    horizontalAlignment: Text.AlignRight
                    text: row.modelData.adds
                }
                PlainLabel {
                    Layout.preferredWidth: Kirigami.Units.gridUnit * 6
                    horizontalAlignment: Text.AlignRight
                    opacity: 0.7
                    text: row.modelData.size
                }
            }
        }
    }
}
