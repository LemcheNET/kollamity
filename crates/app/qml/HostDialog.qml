import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.Dialog {
    id: dialog

    required property var manager
    property var hosts: []
    readonly property var others: hosts.filter(host => host.address !== old)
    // The address of the host that is edited; empty for a new one.
    property string old
    readonly property alias nameField: nameField
    readonly property alias addressField: addressField
    readonly property alias shareBox: shareBox
    readonly property alias saveAction: saveAction

    function show(host: var): void {
        old = host ? host.address : "";
        nameField.text = host ? host.name : "";
        addressField.text = host ? host.address : "http://";
        readOnlyBox.checked = host ? host.readOnly : false;
        shareBox.currentIndex = host ? others.findIndex(other => other.store === host.store) + 1 : 0;
        noteField.text = host ? host.note : "";
        problem.text = "";
        open();
        nameField.forceActiveFocus();
    }

    title: old ? qsTr("Edit host") : qsTr("Add host")
    preferredWidth: Kirigami.Units.gridUnit * 26
    padding: Kirigami.Units.largeSpacing
    standardButtons: Kirigami.Dialog.Cancel
    customFooterActions: [
        Kirigami.Action {
            text: qsTr("Remove from list")
            icon.name: "list-remove"
            visible: dialog.old.length > 0
            onTriggered: {
                problem.text = dialog.manager.forgetHost(dialog.old);
                if (!problem.text)
                    dialog.close();
            }
        },
        Kirigami.Action {
            id: saveAction
            text: qsTr("Save")
            icon.name: "document-save"
            onTriggered: {
                problem.text = dialog.manager.saveHost(dialog.old, JSON.stringify({
                    name: nameField.text,
                    address: addressField.text,
                    read_only: readOnlyBox.checked,
                    store: shareBox.currentIndex > 0 ? dialog.others[shareBox.currentIndex - 1].store : "",
                    note: noteField.text
                }));
                if (!problem.text)
                    dialog.close();
            }
        }
    ]

    ColumnLayout {
        Kirigami.FormLayout {
            Layout.fillWidth: true
            Controls.TextField {
                id: nameField
                Kirigami.FormData.label: qsTr("Name:")
            }
            Controls.TextField {
                id: addressField
                Kirigami.FormData.label: qsTr("Address:")
                onAccepted: saveAction.trigger()
            }
            Controls.CheckBox {
                id: readOnlyBox
                text: qsTr("Read-only: only run and stop models")
            }
            Controls.ComboBox {
                id: shareBox
                visible: dialog.others.length > 0
                Kirigami.FormData.label: qsTr("Shares models with:")
                model: [qsTr("No other host"), ...dialog.others.map(host => host.name)]
            }
            PlainLabel {
                visible: shareBox.visible
                Layout.fillWidth: true
                Layout.maximumWidth: Kirigami.Units.gridUnit * 16
                wrapMode: Text.Wrap
                font: Kirigami.Theme.smallFont
                opacity: 0.7
                text: qsTr("Choose a host that uses the same model folder on disk. Each model is then shown once.")
            }
            Controls.TextField {
                id: noteField
                Kirigami.FormData.label: qsTr("Note:")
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
