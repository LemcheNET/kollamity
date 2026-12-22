import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Controls.ToolBar {
    id: panel

    required property var jobs

    signal cancel(int job)
    signal clear

    visible: jobs.length > 0
    position: Controls.ToolBar.Footer

    contentItem: ColumnLayout {
        RowLayout {
            Kirigami.Heading {
                Layout.fillWidth: true
                level: 4
                text: qsTr("Activity")
            }
            Controls.ToolButton {
                text: qsTr("Clear finished")
                icon.name: "edit-clear-history"
                enabled: panel.jobs.some(job => !job.active)
                onClicked: panel.clear()
            }
        }
        Controls.ScrollView {
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(list.contentHeight, Kirigami.Units.gridUnit * 9)
            ListView {
                id: list
                model: panel.jobs
                clip: true
                spacing: Kirigami.Units.smallSpacing
                delegate: RowLayout {
                    id: row
                    required property var modelData
                    width: ListView.view.width - Kirigami.Units.gridUnit
                    PlainLabel {
                        Layout.preferredWidth: Kirigami.Units.gridUnit * 18
                        elide: Text.ElideMiddle
                        text: qsTr("%1 · %2").arg(row.modelData.title).arg(row.modelData.host)
                    }
                    Controls.ProgressBar {
                        Layout.preferredWidth: Kirigami.Units.gridUnit * 8
                        visible: row.modelData.active
                        indeterminate: row.modelData.progress === null
                        value: row.modelData.progress ?? 0
                    }
                    PlainLabel {
                        Layout.fillWidth: true
                        wrapMode: row.modelData.failed ? Text.Wrap : Text.NoWrap
                        color: row.modelData.failed ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.textColor
                        text: row.modelData.message
                    }
                    Controls.ToolButton {
                        visible: row.modelData.active && row.modelData.canCancel
                        icon.name: "dialog-cancel"
                        display: Controls.AbstractButton.IconOnly
                        text: qsTr("Cancel")
                        Accessible.name: qsTr("Cancel %1").arg(row.modelData.title)
                        onClicked: panel.cancel(row.modelData.id)
                    }
                }
            }
        }
    }
}
