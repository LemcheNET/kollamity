import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.Dialog {
    id: dialog

    required property var manager
    property alias hosts: choice.hosts
    // The repository whose quantisations are offered.
    property string repository
    readonly property var results: JSON.parse(manager.results)
    readonly property alias nameField: nameField
    readonly property alias searchField: searchField
    readonly property alias found: list
    readonly property alias pullAction: pullAction

    function show(): void {
        problem.text = "";
        repository = "";
        nameField.text = "";
        choice.reset();
        open();
        nameField.forceActiveFocus();
    }

    function choose(result: var): void {
        repository = result.id;
        nameField.text = result.pull;
        manager.lookUp(result.id);
    }

    title: qsTr("Pull a model")
    preferredWidth: Kirigami.Units.gridUnit * 36
    padding: Kirigami.Units.largeSpacing
    standardButtons: Kirigami.Dialog.Cancel
    customFooterActions: Kirigami.Action {
        id: pullAction
        text: qsTr("Pull")
        icon.name: "download"
        enabled: nameField.text.trim().length > 0 && choice.chosen.length > 0
        onTriggered: {
            problem.text = dialog.manager.pull(JSON.stringify(choice.chosen), nameField.text);
            if (!problem.text)
                dialog.close();
        }
    }

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        PlainLabel {
            text: qsTr("Name of the model")
            font.bold: true
        }
        RowLayout {
            Controls.TextField {
                id: nameField
                Layout.fillWidth: true
                placeholderText: qsTr("qwen3:8b, or paste an ollama.com or Hugging Face address")
                onTextEdited: dialog.repository = ""
                onAccepted: pullAction.trigger()
            }
            Controls.ComboBox {
                readonly property var tags: dialog.results.tags[dialog.repository] ?? []
                visible: tags.length > 0
                model: [qsTr("Default"), ...tags]
                Accessible.name: qsTr("Quantisation")
                onActivated: index => nameField.text = "hf.co/" + dialog.repository + (index > 0 ? ":" + tags[index - 1] : "")
            }
        }
        PlainLabel {
            text: qsTr("Pull to")
            font.bold: true
        }
        HostChoice {
            id: choice
            Layout.fillWidth: true
        }
        PlainLabel {
            id: problem
            Layout.fillWidth: true
            visible: text.length > 0
            wrapMode: Text.Wrap
            color: Kirigami.Theme.negativeTextColor
        }

        Kirigami.Separator {
            Layout.fillWidth: true
        }
        PlainLabel {
            text: qsTr("Search Hugging Face")
            font.bold: true
        }
        RowLayout {
            Controls.TextField {
                id: searchField
                Layout.fillWidth: true
                placeholderText: qsTr("Only models in GGUF format are shown")
                onAccepted: dialog.manager.search(text)
            }
            Controls.Button {
                text: qsTr("Search")
                icon.name: "search"
                enabled: searchField.text.trim().length > 0 && !dialog.results.busy
                onClicked: dialog.manager.search(searchField.text)
            }
        }
        PlainLabel {
            Layout.fillWidth: true
            visible: text.length > 0
            wrapMode: Text.Wrap
            text: dialog.results.error || (dialog.results.found && !dialog.results.busy && dialog.results.found.length === 0 ? qsTr("Nothing found.") : "")
        }
        Controls.BusyIndicator {
            Layout.alignment: Qt.AlignHCenter
            visible: dialog.results.busy
        }
        Controls.ScrollView {
            Layout.fillWidth: true
            Layout.preferredHeight: Kirigami.Units.gridUnit * 14
            visible: list.count > 0
            ListView {
                id: list
                model: dialog.results.found ?? []
                clip: true
                delegate: Controls.ItemDelegate {
                    id: result
                    required property var modelData
                    width: ListView.view.width
                    highlighted: dialog.repository === modelData.id
                    Accessible.name: modelData.id
                    onClicked: dialog.choose(modelData)
                    contentItem: RowLayout {
                        PlainLabel {
                            Layout.fillWidth: true
                            elide: Text.ElideMiddle
                            text: result.modelData.id
                        }
                        PlainLabel {
                            opacity: 0.7
                            text: qsTr("%1 downloads").arg(result.modelData.downloads.toLocaleString(Qt.locale(), "f", 0))
                        }
                    }
                }
            }
        }
    }
}
