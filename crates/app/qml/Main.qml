import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import net.lemche.kollamity

Kirigami.ApplicationWindow {
    id: window

    title: "Kollamity"
    width: Kirigami.Units.gridUnit * 48
    height: Kirigami.Units.gridUnit * 30

    readonly property var rows: JSON.parse(view.models)
    // Widths of the columns after the name.
    readonly property var columns: [
        { key: "parameters", title: qsTr("Parameters"), width: Kirigami.Units.gridUnit * 6 },
        { key: "quantisation", title: qsTr("Quantisation"), width: Kirigami.Units.gridUnit * 7 },
        { key: "size", title: qsTr("Size"), width: Kirigami.Units.gridUnit * 5 },
        { key: "modified", title: qsTr("Modified"), width: Kirigami.Units.gridUnit * 6 }
    ]

    HostView {
        id: view
        Component.onCompleted: refresh()
    }

    // Set by --picture, for the tests.
    Timer {
        interval: 500
        running: view.picture.length > 0 && !view.busy
        onTriggered: window.pageStack.currentItem.grabToImage(result => {
            if (!result.saveToFile(view.picture))
                console.error("cannot save the picture");
            Qt.quit();
        })
    }

    component Cell: Controls.Label {
        // What a host sends is text, never markup.
        textFormat: Text.PlainText
        elide: Text.ElideRight
    }

    pageStack.initialPage: Kirigami.ScrollablePage {
        title: view.version.length > 0 ? qsTr("Models · Ollama %1").arg(view.version) : qsTr("Models")

        header: Controls.ToolBar {
            contentItem: ColumnLayout {
                RowLayout {
                    Controls.TextField {
                        id: address
                        Layout.fillWidth: true
                        text: view.host
                        placeholderText: "http://localhost:11434"
                        Accessible.name: qsTr("Host address")
                        onAccepted: connect.clicked()
                    }
                    Controls.Button {
                        id: connect
                        text: qsTr("Refresh")
                        icon.name: "view-refresh"
                        onClicked: {
                            view.host = address.text;
                            view.refresh();
                        }
                    }
                }
                RowLayout {
                    Layout.leftMargin: Kirigami.Units.largeSpacing
                    Layout.rightMargin: Kirigami.Units.largeSpacing
                    visible: window.rows.length > 0
                    Cell {
                        Layout.fillWidth: true
                        font.bold: true
                        text: qsTr("Name")
                    }
                    Repeater {
                        model: window.columns
                        Cell {
                            required property var modelData
                            Layout.preferredWidth: modelData.width
                            font.bold: true
                            text: modelData.title
                        }
                    }
                }
            }
        }

        ListView {
            id: list
            model: window.rows
            delegate: Controls.ItemDelegate {
                id: row
                required property var modelData
                width: ListView.view.width
                contentItem: RowLayout {
                    Cell {
                        Layout.fillWidth: true
                        text: row.modelData.name
                    }
                    Repeater {
                        model: window.columns
                        Cell {
                            required property var modelData
                            Layout.preferredWidth: modelData.width
                            text: row.modelData[modelData.key]
                        }
                    }
                }
            }

            Controls.BusyIndicator {
                anchors.centerIn: parent
                running: view.busy
            }

            Cell {
                anchors.centerIn: parent
                width: parent.width - Kirigami.Units.gridUnit * 4
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                visible: !view.busy && list.count === 0
                text: view.error.length > 0 ? view.error : qsTr("This host has no models.")
            }
        }
    }
}
