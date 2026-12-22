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
    readonly property alias graph: graph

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
    preferredWidth: Kirigami.Units.gridUnit * 56
    maximumWidth: preferredWidth
    // Kirigami slides a dialog in from a little lower. One almost as high as the window would leave it
    // on the way, and Qt then reports a binding loop.
    preferredHeight: Math.min(Kirigami.Units.gridUnit * 42, absoluteMaximumHeight - Kirigami.Units.gridUnit * 5)
    maximumHeight: preferredHeight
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
            // Always visible: a dialog that opens with nothing in it keeps its contents at no height.
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: dialog.map.summary ?? (dialog.map.error ? qsTr("There is no map.") : qsTr("Asking the host about its models…"))
        }
        PlainLabel {
            Layout.fillWidth: true
            visible: graph.rows.length > 0
            wrapMode: Text.Wrap
            opacity: 0.8
            text: qsTr("A solid line leads to a model built from the one before it. A dashed line: the same weights, but Ollama did not record the origin.")
        }
        MapGraph {
            id: graph
            Layout.fillWidth: true
            Layout.topMargin: Kirigami.Units.largeSpacing
            Layout.rightMargin: Kirigami.Units.smallSpacing
            rows: dialog.map.rows ?? []
        }
    }
}
