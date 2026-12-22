import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.Dialog {
    id: dialog

    required property var manager
    property string from
    property string address
    readonly property alias toField: toField
    readonly property alias copyAction: copyAction

    function show(model: var): void {
        from = model.name;
        address = model.writer;
        toField.text = "";
        problem.text = "";
        open();
        toField.forceActiveFocus();
    }

    title: qsTr("Copy a model")
    preferredWidth: Kirigami.Units.gridUnit * 24
    padding: Kirigami.Units.largeSpacing
    standardButtons: Kirigami.Dialog.Cancel
    customFooterActions: Kirigami.Action {
        id: copyAction
        text: qsTr("Copy")
        icon.name: "edit-copy"
        enabled: toField.text.trim().length > 0
        onTriggered: {
            problem.text = dialog.manager.copy(dialog.address, dialog.from, toField.text);
            if (!problem.text)
                dialog.close();
        }
    }

    ColumnLayout {
        PlainLabel {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: qsTr("Copy %1 to this name:").arg(dialog.from)
        }
        Controls.TextField {
            id: toField
            Layout.fillWidth: true
            Accessible.name: qsTr("New name")
            onAccepted: copyAction.trigger()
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
