#!/usr/bin/env python3
"""Print the licences of every library that is built into the programs.

Most of them ask that their notice goes with every copy. Development and build dependencies are
not in the programs, so they are left out.
"""

import json
import pathlib
import subprocess
import sys

PROGRAMS = {"kollamity"}
TARGET = "x86_64-unknown-linux-gnu"

# For the libraries that name the licence but leave its text out. All of them offer MIT.
MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
associated documentation files (the "Software"), to deal in the Software without restriction,
including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense,
and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so,
subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial
portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT
LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN
NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE
SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""


def main() -> int:
    command = ["cargo", "metadata", "--locked", "--format-version=1", f"--filter-platform={TARGET}"]
    data = json.loads(subprocess.run(command, check=True, stdout=subprocess.PIPE).stdout)
    packages = {p["id"]: p for p in data["packages"]}
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}

    todo = [i for i, p in packages.items() if p["name"] in PROGRAMS]
    seen = set()
    while todo:
        package = todo.pop()
        if package in seen:
            continue
        seen.add(package)
        for dep in nodes[package]["deps"]:
            if any(kind["kind"] is None for kind in dep["dep_kinds"]):
                todo.append(dep["pkg"])

    missing = []
    print("kollamity contains these libraries. Each keeps its own licence.")
    for package in sorted((packages[i] for i in seen), key=lambda p: (p["name"], p["version"])):
        if package["source"] is None:
            continue  # kollamity itself
        folder = pathlib.Path(package["manifest_path"]).parent
        names = ("licen", "copying", "notice", "unlicense")
        files = sorted(f for f in folder.iterdir() if f.is_file() and f.name.lower().startswith(names))
        print(f"\n{'=' * 78}\n{package['name']} {package['version']}: {package['license']}")
        print(package["repository"] or "")
        for file in files:
            print(f"\n--- {file.name}\n\n{file.read_text(errors='replace').strip()}")
        if not files:
            if "MIT" not in package["license"]:
                sys.exit(f"{package['name']} has no licence file and does not offer MIT")
            missing.append(f"{package['name']} {package['version']} ({package['license']})")
            print(f"\nCopyright (c) {', '.join(package['authors']) or 'the authors of ' + package['name']}\n\n{MIT}")
    if missing:
        print(f"no licence file in: {', '.join(missing)}", file=sys.stderr)
    return 0


sys.exit(main())
