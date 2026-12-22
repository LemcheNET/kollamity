import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.Dialog {
    id: dialog

    required property var manager
    property var model: ({ name: "", hosts: [] })
    readonly property alias removeAction: removeAction
    readonly property alias space: space
    readonly property var map: JSON.parse(manager.families)

    function show(which: var): void {
        model = which;
        problem.text = "";
        manager.mapModels(which.writer);
        open();
    }

    title: qsTr("Remove a model")
    preferredWidth: Kirigami.Units.gridUnit * 24
    padding: Kirigami.Units.largeSpacing
    standardButtons: Kirigami.Dialog.Cancel
    customFooterActions: Kirigami.Action {
        id: removeAction
        text: qsTr("Remove")
        icon.name: "edit-delete"
        onTriggered: {
            problem.text = dialog.manager.remove(dialog.model.writer, dialog.model.name);
            if (!problem.text)
                dialog.close();
        }
    }

    ColumnLayout {
        PlainLabel {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: qsTr("Remove %1 from the disk of %2? To get it back it must be pulled or built again.").arg(dialog.model.name).arg(dialog.model.hosts.map(host => host.name).join(", "))
        }
        PlainLabel {
            id: space
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: dialog.map.busy ? qsTr("Working out how much space this frees…") : dialog.map.removing?.[dialog.model.name] ?? qsTr("How much space this frees is not known.")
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
