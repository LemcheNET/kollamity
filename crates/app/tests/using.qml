// Uses the real window, then closes it. Run by using.rs.
import QtQuick
import QtTest
import net.lemche.kollamity

Main {
    id: window

    property int step: 0

    function check(what: string, is: var, expected: var): void {
        if (JSON.stringify(is) !== JSON.stringify(expected)) {
            console.error(`FAILED ${what}: ${JSON.stringify(is)}, not ${JSON.stringify(expected)}`);
            Qt.exit(3);
            throw new Error(what);
        }
    }

    function row(name: string): var {
        table.positionViewAtEnd();
        const index = rows.findIndex(model => model.name === name);
        return table.itemAtIndex(index);
    }

    readonly property bool idle: !jobs.some(job => job.active)

    // Each waits for its condition, then acts.
    readonly property var steps: [
        [() => models.length === 2 && models.some(model => model.thinking), () => {
            check("the running model", row("qwen3:8b").running.length, 1);
            check("only what makes sense is offered", [row("qwen3:8b").runButton.enabled, row("qwen3:8b").stopButton.enabled], [false, true]);
            check("the window opens at the top", table.atYBeginning, true);
            const names = () => rows.map(model => model.title);
            check("sorted by name", names(), ["nomic-embed-text", "qwen3"]);
            sortBy("title");
            check("and backwards", names(), ["qwen3", "nomic-embed-text"]);
            sortBy("size");
            check("sorted by size", names(), ["nomic-embed-text", "qwen3"]);
            sortBy("running");
            check("what runs comes first", names(), ["qwen3", "nomic-embed-text"]);
            check("the capabilities", capabilities, ["completion", "tools", "thinking", "embedding"]);
            check("the levels of thinking", rows.map(levelsOf), ["off · low* · high", ""]);
            sortBy("can_thinking");
            check("what can think comes first", names(), ["qwen3", "nomic-embed-text"]);
            sortBy("can_embedding");
            check("what can do it comes first", names(), ["nomic-embed-text", "qwen3"]);
            sortBy("running");
            check("the version", [rows[0].version, rows[1].version], ["8b", "latest"]);
            check("nothing is checked unasked", rows.map(model => model.update), ["", ""]);
            check("nor is Ollama", [dailyBox.checked, hosts[0].newer, hosts[0].current], [false, "", false]);
            dailyBox.click();
            check("the daily check is on", [dailyBox.checked, manager.daily], [true, true]);
        }],
        [() => hosts[0].newer, () => {
            check("Ollama's update, by itself", hosts[0].newer, "0.40.25");
            check("no model is checked by itself", rows.map(model => model.update), ["", ""]);
            manager.poll();
            manager.checkUpdates();
        }],
        [() => !manager.checking, () => {
            check("the updates", rows.map(model => model.update), ["new", "local"]);
            check("an update is offered", row("qwen3:8b").updateButton.visible, true);
            check("Ollama's update", hosts[0].newer, "0.40.25");
            check("in words", manager.checkResult, "1 model has a newer version");
            row("qwen3:8b").stopButton.clicked();
        }],
        [() => idle, () => {
            pullDialog.show();
            check("a name is needed", pullDialog.pullAction.enabled, false);
            pullDialog.nameField.text = "claude-x";
            pullDialog.pullAction.trigger();
            check("a blocked name keeps the dialog open", pullDialog.visible, true);
            pullDialog.searchField.text = "repo";
            pullDialog.searchField.accepted();
        }],
        [() => pullDialog.found.count === 1, () => pullDialog.choose(pullDialog.results.found[0])],
        [() => pullDialog.results.tags["user/Repo-GGUF"] !== undefined, () => {
            check("the name to pull", pullDialog.nameField.text, "hf.co/user/Repo-GGUF");
            pullDialog.nameField.text += ":Q4_K_M";
            pullDialog.pullAction.trigger();
        }],
        [() => idle && jobs.length === 1 && !pullDialog.visible, () => {
            check("the pull is done", jobs[0].message, "pulled");
            row("qwen3:8b").update();
        }],
        [() => idle && jobs.length === 2, () => {
            check("nothing newer", jobs[0].message, "already current");
            row("qwen3:8b").build();
            buildDialog.nameField.text = "claude-mine";
            buildDialog.parametersField.text = "num_ctx 4096\nstop User:";
            buildDialog.systemField.text = "Be brief.";
            buildDialog.buildAction.trigger();
            check("a blocked name is not built", buildDialog.visible, true);
            buildDialog.nameField.text = "mine";
            buildDialog.buildAction.trigger();
        }],
        [() => idle && jobs.length === 3, () => {
            check("the build is done", jobs[0].message, "built");
            row("qwen3:8b").copy();
            copyDialog.toField.text = "nomic-embed-text";
            copyDialog.copyAction.trigger();
            check("a copy replaces nothing", copyDialog.visible, true);
            copyDialog.toField.text = "mine";
            copyDialog.copyAction.trigger();
        }],
        [() => idle && jobs.length === 4, () => {
            mapDialog.show(hosts);
            check("one store, no choice", mapDialog.storeBox.visible, false);
        }],
        [() => mapDialog.graph.nodes.count === 2, () => {
            check("the map", mapDialog.map.rows.map(row => [row.name, row.depth, row.adds]), [["qwen3:8b", 0, "5.2 GB"], ["nomic-embed-text:latest", 1, "almost nothing"]]);
            check("the disk", mapDialog.summary.text.startsWith("5.2 GB on disk. The listed sizes add up to 5.5 GB"), true);
            const [base, built] = [mapDialog.graph.nodes.itemAt(0), mapDialog.graph.nodes.itemAt(1)];
            check("what is built is to the right", built.x > base.x + base.width, true);
            check("and level with its only origin", built.y, base.y);
            check("the dialog has room for them", mapDialog.contentItem.height >= mapDialog.graph.y + mapDialog.graph.height, true);
            mapDialog.close();
            row("qwen3:8b").remove();
            check("it is being worked out", removeDialog.space.text, "Working out how much space this frees…");
        }],
        [() => !removeDialog.map.busy, () => {
            check("what it frees", removeDialog.space.text, "This frees 4.9 GB. 1 other model uses files of it.");
            removeDialog.removeAction.trigger();
        }],
        [() => idle && jobs.length === 5, () => {
            manager.clearJobs();
            hostDialog.show(null);
            hostDialog.nameField.text = "Absent";
            hostDialog.addressField.text = "nonsense here";
            hostDialog.saveAction.trigger();
            check("a wrong address is refused", hostDialog.visible, true);
            hostDialog.addressField.text = "127.0.0.1:1";
            hostDialog.shareBox.currentIndex = 1;
            hostDialog.saveAction.trigger();
        }],
        [() => hosts.length === 2 && hosts[1].error, () => {
            check("the other host is unharmed", [hosts[0].online, models.length], [true, 2]);
            check("they share", hosts[1].store, hosts[0].store);
            hostDialog.show(hosts[0]);
            check("both sides say so", hostDialog.shareBox.currentText, "Absent");
            hostDialog.close();
            detailsDialog.show(models.find(model => model.name === "qwen3:8b"));
        }],
        [() => detailsDialog.about.modelfile?.startsWith("FROM /m/"), () => {
            check("the levels in the details", detailsDialog.levels, "off, low (default), high");
            Qt.exit(0);
        }]
    ]

    Timer {
        interval: 50
        repeat: true
        // The last step ends the program, but not at once.
        running: window.step < window.steps.length
        onTriggered: {
            const [ready, act] = window.steps[window.step];
            if (ready()) {
                window.step++;
                act();
            }
        }
    }
}
