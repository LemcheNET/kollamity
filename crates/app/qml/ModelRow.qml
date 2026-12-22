import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

// One model in the table. The widths come from the headings above it.
Rectangle {
    id: row

    required property var modelData
    required property int index
    required property var columns
    required property var capabilities
    // How much the model can be asked to think, in short.
    property string levels
    readonly property var entry: modelData
    readonly property var running: entry.hosts.filter(host => host.running)
    readonly property var idle: entry.hosts.filter(host => !host.running)
    readonly property bool busy: entry.hosts.some(host => host.busy)
    readonly property bool writable: entry.writer.length > 0
    readonly property alias runButton: runButton
    readonly property alias stopButton: stopButton
    readonly property alias updateButton: updateButton

    signal run(string address)
    signal stop(string address)
    signal details
    signal update
    signal copy
    signal build
    signal remove

    implicitHeight: content.implicitHeight + Kirigami.Units.smallSpacing * 2
    color: hover.hovered ? Qt.alpha(Kirigami.Theme.hoverColor, 0.2) : index % 2 ? Kirigami.Theme.alternateBackgroundColor : Kirigami.Theme.backgroundColor

    HoverHandler {
        id: hover
    }

    // Telemetry Cyan, from the branding kit, marks what is running.
    Rectangle {
        width: Kirigami.Units.smallSpacing
        height: parent.height
        color: "#22C3E6"
        visible: row.running.length > 0
    }

    component Cell: PlainLabel {
        required property string column
        visible: (row.columns[column] ?? 0) > 0
        Layout.preferredWidth: row.columns[column] ?? 0
    }

    // Acts at once if there is one host, and asks which if there are more.
    component HostButton: Controls.ToolButton {
        id: button
        property var places: []
        signal chosen(string address)
        enabled: places.length > 0 && !row.busy
        display: Controls.AbstractButton.IconOnly
        Accessible.name: qsTr("%1 %2").arg(text).arg(row.entry.name)
        Controls.ToolTip.visible: hovered
        Controls.ToolTip.text: text
        onClicked: places.length === 1 ? chosen(places[0].address) : choice.popup(button, 0, button.height)

        Controls.Menu {
            id: choice
            Repeater {
                model: button.places
                Controls.MenuItem {
                    required property var modelData
                    text: modelData.name
                    onTriggered: button.chosen(modelData.address)
                }
            }
        }
    }

    RowLayout {
        id: content
        anchors {
            fill: parent
            leftMargin: Kirigami.Units.largeSpacing
            rightMargin: Kirigami.Units.largeSpacing
        }
        spacing: Kirigami.Units.largeSpacing

        PlainLabel {
            Layout.fillWidth: true
            elide: Text.ElideMiddle
            text: row.entry.title
            HoverHandler {
                id: nameHover
            }
            Controls.ToolTip.visible: nameHover.hovered && truncated
            Controls.ToolTip.text: text
        }
        // The tag, then the start of the digest: models with the same one are the same.
        RowLayout {
            Layout.preferredWidth: row.columns.version
            Layout.maximumWidth: row.columns.version
            PlainLabel {
                Layout.fillWidth: true
                text: row.entry.version
            }
            PlainLabel {
                font: Kirigami.Theme.smallFont
                opacity: 0.6
                text: row.entry.digest.slice(0, 8)
            }
        }
        Cell {
            column: "parameters"
            text: row.entry.parameters
        }
        Cell {
            column: "quantisation"
            text: row.entry.quantisation
        }
        Repeater {
            model: row.capabilities
            Cell {
                id: ability
                required property string modelData
                readonly property bool able: row.entry.capabilities.includes(modelData)
                readonly property var thinking: modelData === "thinking" && able ? row.entry.thinking : null
                readonly property string inWords: {
                    if (!thinking)
                        return "";
                    if (thinking.levels.length === 0)
                        return qsTr("The host does not say how much this model can be asked to think.");
                    return qsTr("Can be asked to think: %1. Default: %2.").arg(thinking.levels.join(", ")).arg(thinking.default || qsTr("not known")) + (thinking.from_template ? " " + qsTr("Read from the model's template: Ollama does not say.") : "");
                }
                column: "can_" + modelData
                Accessible.name: able ? modelData : ""
                Accessible.description: inWords
                font.italic: thinking?.from_template ?? false
                // The host may not know what a model can do.
                text: able ? (modelData === "thinking" ? row.levels : "✓") : row.entry.capabilities.length === 0 ? "?" : ""
                HoverHandler {
                    id: abilityHover
                }
                Controls.ToolTip.visible: abilityHover.hovered && inWords.length > 0
                Controls.ToolTip.text: inWords
            }
        }
        Cell {
            column: "size"
            horizontalAlignment: Text.AlignRight
            text: row.entry.size
        }
        Cell {
            column: "modified"
            text: row.entry.modified.slice(0, 10)
        }
        Cell {
            column: "running"
            color: row.running.length > 0 ? Kirigami.Theme.positiveTextColor : Kirigami.Theme.textColor
            opacity: row.running.length > 0 ? 1 : 0.5
            text: row.running.length > 0 ? row.running.map(host => host.name).join(", ") : "–"
        }
        Item {
            Layout.preferredWidth: row.columns.update
            implicitHeight: updateButton.implicitHeight
            Controls.Button {
                id: updateButton
                anchors.verticalCenter: parent.verticalCenter
                visible: row.entry.update === "new" && row.writable
                text: qsTr("Update")
                icon.name: "update-none"
                onClicked: row.update()
            }
            PlainLabel {
                anchors.verticalCenter: parent.verticalCenter
                width: parent.width
                visible: !updateButton.visible
                opacity: 0.7
                text: ({
                        "new": qsTr("New version"),
                        "current": qsTr("Up to date"),
                        "local": qsTr("Local only"),
                        "failed": qsTr("Not known")
                    })[row.entry.update] ?? "–"
            }
        }
        RowLayout {
            Layout.preferredWidth: row.columns.actions
            Layout.maximumWidth: row.columns.actions
            spacing: 0
            HostButton {
                id: runButton
                visible: !row.busy
                text: qsTr("Run")
                icon.name: "media-playback-start"
                places: row.idle
                onChosen: address => row.run(address)
            }
            Controls.BusyIndicator {
                visible: row.busy
                implicitHeight: more.implicitHeight
                implicitWidth: more.implicitWidth
            }
            HostButton {
                id: stopButton
                text: qsTr("Stop")
                icon.name: "media-playback-stop"
                places: row.running
                onChosen: address => row.stop(address)
            }
            Controls.ToolButton {
                id: more
                icon.name: "overflow-menu"
                display: Controls.AbstractButton.IconOnly
                text: qsTr("More")
                Accessible.name: qsTr("More for %1").arg(row.entry.name)
                onClicked: menu.popup(more, 0, more.height)

                Controls.Menu {
                    id: menu
                    Controls.MenuItem {
                        text: qsTr("Details")
                        icon.name: "documentinfo"
                        onTriggered: row.details()
                    }
                    Controls.MenuItem {
                        text: qsTr("Pull again")
                        icon.name: "view-refresh"
                        enabled: row.writable
                        onTriggered: row.update()
                    }
                    Controls.MenuItem {
                        text: qsTr("Copy…")
                        icon.name: "edit-copy"
                        enabled: row.writable
                        onTriggered: row.copy()
                    }
                    Controls.MenuItem {
                        text: qsTr("Build from this…")
                        icon.name: "run-build"
                        enabled: row.writable
                        onTriggered: row.build()
                    }
                    Controls.MenuSeparator {}
                    Controls.MenuItem {
                        text: qsTr("Remove…")
                        icon.name: "edit-delete"
                        enabled: row.writable
                        onTriggered: row.remove()
                    }
                }
            }
        }
    }
}
