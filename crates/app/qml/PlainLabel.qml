import QtQuick
import QtQuick.Controls as Controls

// What a host or a website sends is text, never markup.
Controls.Label {
    textFormat: Text.PlainText
    elide: Text.ElideRight
}
