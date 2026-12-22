import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Dialogs as Dialogs
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.Dialog {
    id: dialog

    required property var manager
    property alias hosts: choice.hosts
    // What an imported Modelfile holds beyond the fields: licences, messages, renderer and parser.
    property var rest: ({})
    readonly property alias nameField: nameField
    readonly property alias fromField: fromField
    readonly property alias systemField: systemField
    readonly property alias parametersField: parametersField
    readonly property alias buildAction: buildAction

    function show(from: string): void {
        nameField.text = "";
        fill({ from: from });
        choice.reset();
        open();
        nameField.forceActiveFocus();
    }

    function fill(recipe: var): void {
        rest = recipe;
        fromField.text = recipe.from ?? "";
        systemField.text = recipe.system ?? "";
        templateField.text = recipe.template ?? "";
        quantiseField.text = recipe.quantise ?? "";
        parametersField.text = (recipe.parameters ?? []).map(pair => pair.join(" ")).join("\n");
        problem.text = "";
    }

    function recipe(): var {
        const lines = parametersField.text.split("\n").map(line => line.trim()).filter(line => line);
        return Object.assign({}, rest, {
            from: fromField.text.trim(),
            system: systemField.text,
            template: templateField.text,
            quantise: quantiseField.text.trim(),
            parameters: lines.map(line => {
                const space = line.search(/\s/);
                return space < 0 ? [line, ""] : [line.slice(0, space), line.slice(space).trim()];
            })
        });
    }

    title: qsTr("Build a model")
    preferredWidth: Kirigami.Units.gridUnit * 36
    padding: Kirigami.Units.largeSpacing
    standardButtons: Kirigami.Dialog.Cancel
    customFooterActions: [
        Kirigami.Action {
            text: qsTr("Import Modelfile…")
            icon.name: "document-import"
            onTriggered: importDialog.open()
        },
        Kirigami.Action {
            text: qsTr("Export…")
            icon.name: "document-export"
            enabled: fromField.text.trim().length > 0
            onTriggered: exportDialog.open()
        },
        Kirigami.Action {
            id: buildAction
            text: qsTr("Build")
            icon.name: "run-build"
            enabled: nameField.text.trim().length > 0 && fromField.text.trim().length > 0 && choice.chosen.length > 0
            onTriggered: {
                const recipe = dialog.recipe();
                const empty = recipe.parameters.find(pair => pair[1] === "");
                problem.text = empty ? qsTr("The parameter %1 needs a value.").arg(empty[0]) : dialog.manager.build(JSON.stringify(choice.chosen), nameField.text, JSON.stringify(recipe));
                if (!problem.text)
                    dialog.close();
            }
        }
    ]

    Dialogs.FileDialog {
        id: importDialog
        title: qsTr("Import a Modelfile")
        onAccepted: {
            const answer = JSON.parse(dialog.manager.readModelfile(selectedFile));
            if (answer.error)
                problem.text = answer.error;
            else
                dialog.fill(answer.recipe);
        }
    }
    Dialogs.FileDialog {
        id: exportDialog
        title: qsTr("Export as a Modelfile")
        fileMode: Dialogs.FileDialog.SaveFile
        onAccepted: problem.text = dialog.manager.writeModelfile(JSON.stringify(dialog.recipe()), selectedFile)
    }
    Dialogs.FileDialog {
        id: ggufDialog
        title: qsTr("Choose a GGUF file")
        nameFilters: [qsTr("GGUF models (*.gguf)"), qsTr("All files (*)")]
        onAccepted: fromField.text = dialog.manager.pathOf(selectedFile)
    }

    ColumnLayout {
        Kirigami.FormLayout {
            Layout.fillWidth: true
            Controls.TextField {
                id: nameField
                Layout.fillWidth: true
                Kirigami.FormData.label: qsTr("New name:")
            }
            RowLayout {
                Layout.fillWidth: true
                Kirigami.FormData.label: qsTr("From:")
                Controls.TextField {
                    id: fromField
                    Layout.fillWidth: true
                    placeholderText: qsTr("A model on the host, or a GGUF file here")
                }
                Controls.Button {
                    icon.name: "document-open"
                    display: Controls.AbstractButton.IconOnly
                    text: qsTr("Choose a GGUF file")
                    onClicked: ggufDialog.open()
                }
            }
            Controls.TextArea {
                id: systemField
                Layout.fillWidth: true
                implicitHeight: Kirigami.Units.gridUnit * 5
                Kirigami.FormData.label: qsTr("System prompt:")
                textFormat: TextEdit.PlainText
                wrapMode: TextEdit.Wrap
            }
            Controls.TextArea {
                id: parametersField
                Layout.fillWidth: true
                implicitHeight: Kirigami.Units.gridUnit * 5
                Kirigami.FormData.label: qsTr("Parameters:")
                textFormat: TextEdit.PlainText
                placeholderText: "num_ctx 32768\ntemperature 0.6"
            }
            Controls.TextArea {
                id: templateField
                Layout.fillWidth: true
                implicitHeight: Kirigami.Units.gridUnit * 3
                Kirigami.FormData.label: qsTr("Template:")
                textFormat: TextEdit.PlainText
                placeholderText: qsTr("Empty keeps the base model's")
            }
            Controls.TextField {
                id: quantiseField
                Kirigami.FormData.label: qsTr("Quantise to:")
                placeholderText: qsTr("Empty keeps it")
            }
            HostChoice {
                id: choice
                Kirigami.FormData.label: qsTr("Build on:")
            }
        }
        PlainLabel {
            id: problem
            Layout.fillWidth: true
            visible: text.length > 0
            wrapMode: Text.Wrap
            color: Kirigami.Theme.negativeTextColor
        }
    }
}
