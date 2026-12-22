import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts

// The hosts that may change their store, with a tick for each that is meant.
ColumnLayout {
    id: choice

    property var hosts: []
    property var chosen: []

    // Ticks the only host there is.
    function reset(): void {
        chosen = hosts.length === 1 ? [hosts[0].address] : [];
    }

    PlainLabel {
        visible: choice.hosts.length === 0
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        text: qsTr("No host is available that may change its models.")
    }
    Repeater {
        model: choice.hosts
        Controls.CheckBox {
            required property var modelData
            text: modelData.name
            checked: choice.chosen.includes(modelData.address)
            onToggled: choice.chosen = checked ? [...choice.chosen, modelData.address] : choice.chosen.filter(address => address !== modelData.address)
        }
    }
}
