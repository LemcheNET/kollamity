import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.AbstractCard {
    id: card

    required property var modelData
    readonly property var host: modelData

    signal edit
    signal stop(string model)

    function memory(loaded: var): string {
        return [loaded.vram && qsTr("%1 VRAM").arg(loaded.vram), loaded.ram && qsTr("%1 RAM").arg(loaded.ram)].filter(part => part).join(" + ");
    }

    // Ollama writes "keep it" as a date centuries away.
    function until(expires: string): string {
        const date = new Date(expires);
        if (isNaN(date) || date.getFullYear() > new Date().getFullYear() + 10)
            return qsTr("Stays loaded");
        return qsTr("Loaded until %1").arg(date.toLocaleTimeString(Qt.locale(), Locale.ShortFormat));
    }

    Layout.fillWidth: true
    Layout.fillHeight: true

    contentItem: ColumnLayout {
        spacing: Kirigami.Units.smallSpacing

        RowLayout {
            Rectangle {
                implicitWidth: Kirigami.Units.gridUnit / 2
                implicitHeight: implicitWidth
                radius: width / 2
                color: card.host.online ? Kirigami.Theme.positiveTextColor : card.host.error ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.disabledTextColor
            }
            Kirigami.Heading {
                Layout.fillWidth: true
                level: 3
                textFormat: Text.PlainText
                elide: Text.ElideRight
                text: card.host.name
            }
            Controls.ToolButton {
                icon.name: "document-edit"
                display: Controls.AbstractButton.IconOnly
                text: qsTr("Edit host")
                onClicked: card.edit()
                Controls.ToolTip.visible: hovered
                Controls.ToolTip.text: text
            }
        }

        PlainLabel {
            Layout.fillWidth: true
            opacity: 0.8
            text: {
                if (card.host.online)
                    return qsTr("Ollama %1 · %2 models · %3").arg(card.host.version).arg(card.host.count).arg(card.host.size) + (card.host.readOnly ? " · " + qsTr("read-only") : "");
                return card.host.error ? qsTr("Not available") : qsTr("Asking…");
            }
        }
        PlainLabel {
            Layout.fillWidth: true
            visible: card.host.newer.length > 0 || card.host.current
            opacity: card.host.newer ? 1 : 0.8
            color: card.host.newer ? Kirigami.Theme.neutralTextColor : Kirigami.Theme.textColor
            text: (card.host.newer ? qsTr("Ollama %1 is available").arg(card.host.newer) : qsTr("Ollama is up to date")) + (card.host.checked ? " · " + qsTr("checked %1").arg(card.host.checked) : "")
        }
        PlainLabel {
            Layout.fillWidth: true
            visible: card.host.error.length > 0
            wrapMode: Text.Wrap
            color: Kirigami.Theme.negativeTextColor
            text: card.host.error
        }
        PlainLabel {
            Layout.fillWidth: true
            visible: card.host.insecure
            wrapMode: Text.Wrap
            color: Kirigami.Theme.neutralTextColor
            text: qsTr("The connection is not encrypted.")
        }
        PlainLabel {
            Layout.fillWidth: true
            visible: card.host.note.length > 0
            wrapMode: Text.Wrap
            font.italic: true
            text: card.host.note
        }

        Kirigami.Separator {
            Layout.fillWidth: true
            visible: card.host.online
        }
        PlainLabel {
            visible: card.host.online && card.host.loaded.length === 0
            opacity: 0.7
            text: qsTr("Nothing is running")
        }
        Repeater {
            model: card.host.loaded
            RowLayout {
                id: loaded
                required property var modelData
                ColumnLayout {
                    spacing: 0
                    PlainLabel {
                        Layout.fillWidth: true
                        text: loaded.modelData.name
                        HoverHandler {
                            id: hover
                        }
                        Controls.ToolTip.visible: hover.hovered
                        Controls.ToolTip.text: card.until(loaded.modelData.expires) + "\n" + qsTr("Context: %1").arg(loaded.modelData.context)
                    }
                    PlainLabel {
                        Layout.fillWidth: true
                        font: Kirigami.Theme.smallFont
                        opacity: 0.7
                        text: card.memory(loaded.modelData)
                    }
                }
                Controls.ToolButton {
                    icon.name: "media-playback-stop"
                    display: Controls.AbstractButton.IconOnly
                    text: qsTr("Stop")
                    Accessible.name: qsTr("Stop %1").arg(loaded.modelData.name)
                    onClicked: card.stop(loaded.modelData.name)
                    Controls.ToolTip.visible: hovered
                    Controls.ToolTip.text: text
                }
            }
        }
        Item {
            Layout.fillHeight: true
        }
    }
}
