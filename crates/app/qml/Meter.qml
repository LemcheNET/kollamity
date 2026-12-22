import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

ColumnLayout {
    id: meter

    required property string title
    // {value, text}, or null if it cannot be read.
    required property var reading

    Layout.fillWidth: true
    Layout.preferredWidth: 1
    spacing: Kirigami.Units.smallSpacing

    RowLayout {
        PlainLabel {
            text: meter.title
            font: Kirigami.Theme.smallFont
            opacity: 0.8
        }
        PlainLabel {
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignRight
            font: Kirigami.Theme.smallFont
            text: meter.reading ? meter.reading.text : qsTr("unavailable")
        }
    }
    Rectangle {
        Layout.fillWidth: true
        implicitHeight: Kirigami.Units.smallSpacing * 1.5
        radius: height / 2
        color: Qt.alpha(Kirigami.Theme.textColor, 0.15)
        Accessible.role: Accessible.ProgressBar
        Accessible.name: meter.title + " " + (meter.reading ? meter.reading.text : qsTr("unavailable"))

        Rectangle {
            width: parent.width * (meter.reading ? Math.min(1, meter.reading.value) : 0)
            height: parent.height
            radius: height / 2
            // Cluster Blue to Telemetry Cyan, from the branding kit.
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop {
                    position: 0
                    color: "#2B7DE9"
                }
                GradientStop {
                    position: 1
                    color: "#22C3E6"
                }
            }
        }
    }
}
