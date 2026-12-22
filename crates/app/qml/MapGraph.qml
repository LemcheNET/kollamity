import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

// Models as boxes, with a line from each to those built from it. A step to the right is a step down
// the family.
Item {
    id: graph

    // The models in the order of a tree, each with its depth.
    property var rows: []
    readonly property alias nodes: nodes

    readonly property real boxHeight: Kirigami.Units.gridUnit * 2.8
    readonly property real gap: Kirigami.Units.gridUnit * 3
    // Each model and where its box is: its parent, column and place from the top, counted in boxes.
    readonly property var places: {
        const found = rows.map(row => ({ model: row, parent: -1, column: row.depth, top: 0, children: [] }));
        const path = [];
        found.forEach((place, at) => {
            path[place.column] = at;
            if (place.column > 0) {
                place.parent = path[place.column - 1];
                found[place.parent].children.push(at);
            }
        });
        // Boxes with nothing after them are stacked; the others go to the middle of what follows.
        let next = 0;
        const settle = at => {
            const place = found[at];
            if (place.children.length === 0) {
                place.top = next;
                next += 1.2;
                return;
            }
            place.children.forEach(settle);
            place.top = (found[place.children[0]].top + found[place.children[place.children.length - 1]].top) / 2;
        };
        found.forEach((place, at) => {
            if (place.column === 0) {
                settle(at);
                next += 0.4;
            }
        });
        return found;
    }
    readonly property int columns: Math.max(1, ...places.map(place => place.column + 1))
    // The first column has the longest names.
    readonly property real boxWidth: (width - gap * (columns - 1)) / (columns + 0.35)

    function startOf(column: int): real {
        return column === 0 ? 0 : boxWidth * (column + 0.35) + gap * column;
    }
    function widthOf(column: int): real {
        return column === 0 ? boxWidth * 1.35 : boxWidth;
    }

    implicitHeight: Math.max(0, ...places.map(place => (place.top + 1) * boxHeight))

    Canvas {
        id: lines
        readonly property color ink: Kirigami.Theme.textColor
        anchors.fill: parent
        opacity: 0.6
        onInkChanged: requestPaint()
        onWidthChanged: requestPaint()
        onHeightChanged: requestPaint()
        Connections {
            target: graph
            function onPlacesChanged(): void {
                lines.requestPaint();
            }
        }
        onPaint: {
            const pen = getContext("2d");
            pen.reset();
            pen.strokeStyle = ink;
            pen.fillStyle = ink;
            pen.lineWidth = 1.5;
            graph.places.forEach((place, at) => {
                if (place.parent < 0)
                    return;
                const from = graph.places[place.parent];
                const start = graph.startOf(from.column) + graph.widthOf(from.column);
                const end = graph.startOf(place.column);
                const middle = (start + end) / 2;
                const [y1, y2] = [from, place].map(one => (one.top + 0.5) * graph.boxHeight);
                pen.setLineDash(place.model.recorded ? [] : [3, 3]);
                pen.beginPath();
                pen.moveTo(start, y1);
                pen.bezierCurveTo(middle, y1, middle, y2, end - 6, y2);
                pen.stroke();
                pen.beginPath();
                pen.moveTo(end, y2);
                pen.lineTo(end - 8, y2 - 4);
                pen.lineTo(end - 8, y2 + 4);
                pen.closePath();
                pen.fill();
            });
        }
    }

    Repeater {
        id: nodes
        model: graph.places
        Rectangle {
            id: box
            required property var modelData
            readonly property var place: modelData
            readonly property var about: place.model
            readonly property string base: graph.places[place.parent]?.model.name ?? ""
            readonly property string origin: !base ? "" : about.recorded ? qsTr("Built from %1").arg(base) : qsTr("Same weights as %1; Ollama did not record where it came from").arg(base)

            x: graph.startOf(place.column)
            y: place.top * graph.boxHeight
            width: graph.widthOf(place.column)
            height: graph.boxHeight
            radius: Kirigami.Units.cornerRadius
            color: place.column === 0 ? Kirigami.Theme.alternateBackgroundColor : Kirigami.Theme.backgroundColor
            border.color: place.column === 0 ? Kirigami.Theme.highlightColor : Kirigami.ColorUtils.linearInterpolation(Kirigami.Theme.backgroundColor, Kirigami.Theme.textColor, 0.4)

            Accessible.role: Accessible.StaticText
            Accessible.name: [about.name, origin, space.text].filter(part => part).join(". ")

            HoverHandler {
                id: hover
            }
            Controls.ToolTip.visible: hover.hovered
            Controls.ToolTip.text: [about.name, origin].filter(part => part).join("\n")

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: Kirigami.Units.smallSpacing
                anchors.leftMargin: Kirigami.Units.largeSpacing
                anchors.rightMargin: Kirigami.Units.largeSpacing
                spacing: 0
                PlainLabel {
                    Layout.fillWidth: true
                    elide: Text.ElideMiddle
                    font.bold: box.place.column === 0
                    text: box.about.name
                }
                PlainLabel {
                    id: space
                    Layout.fillWidth: true
                    font: Kirigami.Theme.smallFont
                    opacity: 0.8
                    text: qsTr("Adds %1 · listed as %2").arg(box.about.adds).arg(box.about.size)
                }
            }
        }
    }
}
