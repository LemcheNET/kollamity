import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import net.lemche.kollamity

Kirigami.ApplicationWindow {
    id: window

    readonly property var hosts: JSON.parse(manager.hosts)
    readonly property var models: JSON.parse(manager.models)
    readonly property var jobs: JSON.parse(manager.jobs)
    readonly property var meters: JSON.parse(manager.meters)
    // Those a model can be pulled to or built on. One is enough for hosts that share a store.
    readonly property var writers: hosts.filter(host => host.online && !host.readOnly)
    property bool quitting: false

    property string sortedBy: "title"
    property bool descending: false
    // Sorted once, with the keys built once per model. Sorting compares many times, and the "Changed"
    // column parses a date every time, which is a waste for every comparison.
    readonly property var rows: {
        const words = filter.text.trim().toLowerCase();
        const shown = models.filter(model => model.name.toLowerCase().includes(words) && (!runningOnly.checked || model.hosts.some(host => host.running)));
        const order = descending ? -1 : 1;
        const scored = shown.map(model => ({ model, key: sortKey(model) }));
        scored.sort((a, b) => {
            const [x, y] = [a.key, b.key];
            return x < y ? -order : x > y ? order : a.model.name.toLowerCase() < b.model.name.toLowerCase() ? -1 : 1;
        });
        return scored.map(entry => entry.model);
    }
    // Everything any model can do, the best known first. Joined, so that it changes only when it differs.
    readonly property string capabilityList: {
        const known = ["completion", "tools", "thinking", "vision", "embedding", "insert"];
        const found = new Set(models.reduce((all, model) => all.concat(model.capabilities), []));
        return [...known.filter(name => found.has(name)), ...[...found].filter(name => !known.includes(name)).sort()].join();
    }
    readonly property var capabilities: capabilityList ? capabilityList.split(",") : []

    // The widths of the columns after the name; 0 hides one. In a narrow window the name keeps some
    // room, and the rest goes to the other columns in this order.
    readonly property var columns: {
        const unit = Kirigami.Units.gridUnit;
        const gap = Kirigami.Units.largeSpacing;
        const widths = {
            version: unit * 10,
            size: unit * 4.5,
            running: unit * 6.5,
            update: unit * 5.5,
            actions: unit * 6.5
        };
        let room = page.width - unit * 13 - gap * 3;
        for (const name in widths)
            room -= widths[name] + gap;
        const wanted = [
            ...capabilities.map(name => ["can_" + name, unit * Math.max(3.2, name.length * 0.5 + 0.4)]),
            ["quantisation", unit * 6.2], ["parameters", unit * 5.5], ["modified", unit * 5.2]];
        // The levels of thinking need more than a tick does. Where there is no room, they are cut short.
        const levels = unit * (Math.max(0, ...models.map(model => levelsOf(model).length)) * 0.34 + 0.3);
        for (let [name, width] of wanted) {
            if (name === "can_thinking" && room >= levels + gap)
                width = Math.max(width, levels);
            widths[name] = room >= width + gap ? width : 0;
            room -= widths[name] ? width + gap : 0;
        }
        return widths;
    }

    // How much a model can be asked to think, with a star at the default: `off · low* · high`.
    function levelsOf(model: var): string {
        if (!model.capabilities.includes("thinking"))
            return "";
        // Null: the host is being asked. None at all: it does not say.
        if (!model.thinking)
            return "✓";
        return model.thinking.levels.map(level => level === model.thinking.default ? level + "*" : level).join(" · ") || "✓ ?";
    }

    function capabilityTitle(name: string): string {
        const titles = {
            completion: qsTr("Completion"),
            tools: qsTr("Tools"),
            thinking: qsTr("Thinking"),
            vision: qsTr("Vision"),
            embedding: qsTr("Embedding"),
            insert: qsTr("Insert")
        };
        return titles[name] ?? name.charAt(0).toUpperCase() + name.slice(1);
    }

    // `8.0B` and `566.70M` as numbers.
    function parameterCount(text: string): real {
        const scale = { K: 1e3, M: 1e6, B: 1e9, T: 1e12 };
        return (parseFloat(text) || 0) * (scale[text.slice(-1).toUpperCase()] ?? 1);
    }

    function sortKey(model: var): var {
        switch (sortedBy) {
        case "size":
            return model.bytes;
        case "parameters":
            return parameterCount(model.parameters);
        case "modified":
            return new Date(model.modified).getTime() || 0;
        case "running":
            // What runs comes first.
            return model.hosts.filter(host => host.running).map(host => host.name.toLowerCase()).join() || "\uffff";
        case "update":
            return ["new", "failed", "current", "local", ""].indexOf(model.update);
        default:
            // Those with levels of their own, those that are on or off, those that do not say, the rest.
            if (sortedBy === "can_thinking") {
                const levels = model.thinking?.levels ?? [];
                return !model.capabilities.includes("thinking") ? 3 : levels.length === 0 ? 2 : levels.every(level => level === "on" || level === "off") ? 1 : 0;
            }
            // What can do it comes first.
            if (sortedBy.startsWith("can_"))
                return model.capabilities.includes(sortedBy.slice(4)) ? 0 : 1;
            return model[sortedBy].toLowerCase();
        }
    }

    function sortBy(column: string): void {
        descending = sortedBy === column && !descending;
        sortedBy = column;
    }

    // A new list starts at the top; the reader should stay where they were.
    onRowsChanged: {
        const position = list.contentY - list.originY;
        const started = list.count > 0;
        list.model = rows;
        if (started) {
            list.forceLayout();
            list.contentY = list.originY + Math.max(0, Math.min(position, list.contentHeight - list.height));
        }
    }

    // For the tests.
    readonly property alias manager: manager
    readonly property alias page: page
    readonly property alias table: list
    readonly property alias hostDialog: hostDialog
    readonly property alias pullDialog: pullDialog
    readonly property alias buildDialog: buildDialog
    readonly property alias copyDialog: copyDialog
    readonly property alias removeDialog: removeDialog
    readonly property alias detailsDialog: detailsDialog
    readonly property alias mapDialog: mapDialog
    property Controls.CheckBox dailyBox

    title: "Kollamity"
    width: Kirigami.Units.gridUnit * 99
    height: Kirigami.Units.gridUnit * 42

    onClosing: close => {
        if (!quitting && jobs.some(job => job.active && job.canCancel)) {
            close.accepted = false;
            quitDialog.open();
        }
    }

    Manager {
        id: manager
    }

    Timer {
        interval: 5000
        repeat: true
        triggeredOnStart: true
        running: window.visible && window.visibility !== Window.Minimized
        onTriggered: manager.poll()
    }

    // Set by --picture, for the tests.
    Timer {
        interval: 500
        running: manager.picture.length > 0 && manager.settled
        onTriggered: page.grabToImage(result => {
            if (!result.saveToFile(manager.picture))
                console.error("cannot save the picture");
            Qt.quit();
        })
    }

    HostDialog {
        id: hostDialog
        manager: manager
        hosts: window.hosts
    }
    PullDialog {
        id: pullDialog
        manager: manager
        hosts: window.writers
    }
    BuildDialog {
        id: buildDialog
        manager: manager
        hosts: window.writers
    }
    CopyDialog {
        id: copyDialog
        manager: manager
    }
    RemoveDialog {
        id: removeDialog
        manager: manager
    }
    DetailsDialog {
        id: detailsDialog
        manager: manager
    }
    MapDialog {
        id: mapDialog
        manager: manager
    }
    Kirigami.PromptDialog {
        id: quitDialog
        title: qsTr("Work is not finished")
        subtitle: qsTr("Pulls and builds stop when Kollamity closes. A pull goes on where it stopped when it is started again.")
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: Kirigami.Action {
            text: qsTr("Stop and quit")
            icon.name: "application-exit"
            onTriggered: {
                window.quitting = true;
                window.close();
            }
        }
    }

    pageStack.initialPage: Kirigami.ScrollablePage {
        id: page

        title: qsTr("Dashboard")
        // In a colour of its own, so that the cards stand out.
        Kirigami.Theme.colorSet: Kirigami.Theme.Window
        Kirigami.Theme.inherit: false

        actions: [
            Kirigami.Action {
                text: qsTr("Check for updates")
                icon.name: "update-none"
                enabled: !manager.checking && window.models.length > 0
                tooltip: qsTr("Asks the models' registries and GitHub. Nothing is installed.")
                onTriggered: manager.checkUpdates()
            },
            Kirigami.Action {
                text: qsTr("Pull model")
                icon.name: "download"
                enabled: window.writers.length > 0
                onTriggered: pullDialog.show()
            },
            Kirigami.Action {
                text: qsTr("Build model")
                icon.name: "run-build"
                enabled: window.writers.length > 0
                onTriggered: buildDialog.show("")
            },
            Kirigami.Action {
                text: qsTr("Model map")
                icon.name: "view-list-tree"
                enabled: window.models.length > 0
                tooltip: qsTr("Shows which models use the same weights, and what each adds on disk.")
                onTriggered: mapDialog.show(window.hosts.filter(host => host.online))
            },
            Kirigami.Action {
                text: qsTr("Add host")
                icon.name: "list-add"
                onTriggered: hostDialog.show(null)
            }
        ]

        header: Kirigami.InlineMessage {
            position: Kirigami.InlineMessage.Position.Header
            type: Kirigami.MessageType.Warning
            visible: manager.problem.length > 0
            text: manager.problem
        }

        footer: JobsPanel {
            jobs: window.jobs
            onCancel: job => manager.cancel(job)
            onClear: manager.clearJobs()
        }

        ListView {
            id: list

            // The header grows upwards as the hosts answer. What is in view should stay as far from
            // the top as it was, so that a window that has just opened shows the top.
            property real knownOrigin: 0
            onOriginYChanged: {
                contentY += originY - knownOrigin;
                knownOrigin = originY;
            }

            // The headings stay in sight: they move with the header until they reach the top.
            component Heading: Controls.ToolButton {
                id: heading
                required property string column
                required property string title
                readonly property bool current: window.sortedBy === column
                visible: column === "title" || (window.columns[column] ?? 0) > 0
                Layout.fillWidth: column === "title"
                Layout.preferredWidth: column === "title" ? -1 : window.columns[column] ?? 0
                Accessible.name: current ? (window.descending ? qsTr("%1, sorted downwards").arg(title) : qsTr("%1, sorted upwards").arg(title)) : qsTr("Sort by %1").arg(title)
                leftPadding: 0
                rightPadding: 0
                contentItem: PlainLabel {
                    font.bold: true
                    horizontalAlignment: heading.column === "size" ? Text.AlignRight : Text.AlignLeft
                    text: heading.title + (heading.current ? (window.descending ? " ▾" : " ▴") : "")
                }
                onClicked: window.sortBy(column)
            }

            delegate: ModelRow {
                width: ListView.view.width
                columns: window.columns
                capabilities: window.capabilities
                levels: window.levelsOf(modelData)
                onRun: address => manager.runModel(address, entry.name)
                onStop: address => manager.stopModel(address, entry.name)
                onDetails: detailsDialog.show(entry)
                onUpdate: manager.pull(JSON.stringify([entry.writer]), entry.name)
                onCopy: copyDialog.show(entry)
                onBuild: buildDialog.show(entry.name)
                onRemove: removeDialog.show(entry)
            }

            header: Item {
                width: ListView.view.width
                height: top.height + headings.height + Kirigami.Units.largeSpacing

                ColumnLayout {
                    id: top
                    x: Kirigami.Units.largeSpacing
                    width: parent.width - x * 2
                    spacing: Kirigami.Units.largeSpacing

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.gridUnit
                        Image {
                            source: "qrc:/qt/qml/net/lemche/kollamity/qml/logo.png"
                            Layout.preferredWidth: Kirigami.Units.gridUnit * 3
                            Layout.preferredHeight: Layout.preferredWidth
                            fillMode: Image.PreserveAspectFit
                            mipmap: true
                            Accessible.ignored: true
                        }
                        Meter {
                            title: qsTr("CPU")
                            reading: window.meters.cpu
                        }
                        Meter {
                            title: qsTr("Memory")
                            reading: window.meters.ram
                        }
                        Meter {
                            title: qsTr("GPU")
                            reading: window.meters.gpu
                        }
                        Meter {
                            title: qsTr("VRAM")
                            reading: window.meters.vram
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        Kirigami.Heading {
                            Layout.fillWidth: true
                            level: 2
                            text: qsTr("Hosts")
                        }
                        Controls.CheckBox {
                            id: daily
                            text: qsTr("Look for a new Ollama daily")
                            checked: manager.daily
                            onToggled: {
                                manager.checkDaily(checked);
                                // A click breaks the binding, and the change may have failed.
                                checked = Qt.binding(() => manager.daily);
                            }
                            Component.onCompleted: window.dailyBox = daily
                            Controls.ToolTip.visible: hovered
                            Controls.ToolTip.text: qsTr("Asks GitHub for the latest release, while this window is open. Nothing is installed.")
                        }
                    }
                    GridLayout {
                        Layout.fillWidth: true
                        columns: Math.max(1, Math.floor(page.width / (Kirigami.Units.gridUnit * 20)))
                        columnSpacing: Kirigami.Units.largeSpacing
                        rowSpacing: Kirigami.Units.largeSpacing
                        uniformCellWidths: true
                        Repeater {
                            model: window.hosts
                            HostCard {
                                onEdit: hostDialog.show(host)
                                onStop: model => manager.stopModel(host.address, model)
                            }
                        }
                    }

                    PlainLabel {
                        visible: list.count === 0
                        opacity: 0.7
                        text: window.models.length > 0 ? qsTr("No model matches.") : qsTr("No models yet.")
                    }
                }
            }

            Rectangle {
                id: headings
                parent: list
                z: 3
                width: list.width
                height: bar.implicitHeight
                y: Math.max(0, (list.headerItem ? list.headerItem.y + list.headerItem.height - height : 0) - list.contentY)
                color: Kirigami.Theme.backgroundColor

                ColumnLayout {
                    id: bar
                    width: parent.width
                    spacing: 0
                    RowLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: Kirigami.Units.largeSpacing
                        Layout.rightMargin: Kirigami.Units.largeSpacing
                        Kirigami.Heading {
                            level: 2
                            text: qsTr("Models")
                        }
                        PlainLabel {
                            Layout.fillWidth: true
                            Layout.leftMargin: Kirigami.Units.largeSpacing
                            opacity: 0.8
                            text: manager.checkResult
                        }
                        Controls.CheckBox {
                            id: runningOnly
                            text: qsTr("Running only")
                        }
                        Kirigami.SearchField {
                            id: filter
                            placeholderText: qsTr("Filter")
                        }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: Kirigami.Units.largeSpacing
                        Layout.rightMargin: Kirigami.Units.largeSpacing
                        spacing: Kirigami.Units.largeSpacing
                        Heading {
                            column: "title"
                            title: qsTr("Name")
                        }
                        Heading {
                            column: "version"
                            title: qsTr("Version")
                        }
                        Heading {
                            column: "parameters"
                            title: qsTr("Parameters")
                        }
                        Heading {
                            column: "quantisation"
                            title: qsTr("Quantisation")
                        }
                        Repeater {
                            model: window.capabilities
                            Heading {
                                required property string modelData
                                column: "can_" + modelData
                                title: window.capabilityTitle(modelData)
                            }
                        }
                        Heading {
                            column: "size"
                            title: qsTr("Size")
                        }
                        Heading {
                            column: "modified"
                            title: qsTr("Changed")
                        }
                        Heading {
                            column: "running"
                            title: qsTr("Running on")
                        }
                        Heading {
                            column: "update"
                            title: qsTr("Update")
                        }
                        Item {
                            Layout.preferredWidth: window.columns.actions
                        }
                    }
                    Kirigami.Separator {
                        Layout.fillWidth: true
                    }
                }
            }
        }
    }
}
