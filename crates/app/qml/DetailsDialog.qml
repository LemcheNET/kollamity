import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.Dialog {
    id: dialog

    required property var manager
    readonly property var about: JSON.parse(manager.details)

    readonly property string levels: {
        if (!about.thinks)
            return "";
        const levels = about.thinking.levels.map(level => level === about.thinking.default ? qsTr("%1 (default)").arg(level) : level);
        if (levels.length === 0)
            return qsTr("The host does not say");
        return levels.join(", ") + (about.thinking.from_template ? "\n" + qsTr("Read from the model's template: Ollama does not say.") : "");
    }

    function show(model: var): void {
        manager.describe(model.hosts[0].address, model.name);
        open();
    }

    title: qsTr("Details")
    preferredWidth: Kirigami.Units.gridUnit * 36
    padding: Kirigami.Units.largeSpacing
    standardButtons: Kirigami.Dialog.Close

    ColumnLayout {
        Kirigami.Heading {
            Layout.fillWidth: true
            level: 3
            textFormat: Text.PlainText
            wrapMode: Text.WrapAnywhere
            text: dialog.about.name ?? ""
        }
        Controls.BusyIndicator {
            Layout.alignment: Qt.AlignHCenter
            visible: dialog.about.busy ?? false
        }
        PlainLabel {
            Layout.fillWidth: true
            visible: text.length > 0
            wrapMode: Text.Wrap
            color: Kirigami.Theme.negativeTextColor
            text: dialog.about.error ?? ""
        }
        Repeater {
            model: [
                { title: qsTr("Capabilities"), text: dialog.about.capabilities },
                { title: qsTr("Thinking levels"), text: dialog.levels },
                { title: qsTr("Parameters"), text: dialog.about.parameters },
                { title: qsTr("System prompt"), text: dialog.about.system },
                { title: qsTr("Modelfile"), text: dialog.about.modelfile }
            ].filter(part => part.text)
            ColumnLayout {
                id: part
                required property var modelData
                Layout.fillWidth: true
                PlainLabel {
                    font.bold: true
                    text: part.modelData.title
                }
                Controls.ScrollView {
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.min(area.implicitHeight + Kirigami.Units.gridUnit, Kirigami.Units.gridUnit * 12)
                    Controls.TextArea {
                        id: area
                        readOnly: true
                        textFormat: TextEdit.PlainText
                        wrapMode: TextEdit.Wrap
                        font: Kirigami.Theme.fixedWidthFont ?? Kirigami.Theme.defaultFont
                        text: part.modelData.text
                    }
                }
            }
        }
    }
}
