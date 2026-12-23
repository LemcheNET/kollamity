#!/usr/bin/env python3
"""Print the libraries in Cargo.lock as sources for flatpak-builder, which builds without a network.

Each is fetched from crates.io and checked against the sha256 in Cargo.lock.
"""

import json
import pathlib
import sys
import tomllib

CRATES_IO = "registry+https://github.com/rust-lang/crates.io-index"
FOLDER = "cargo/vendor"
CONFIG = """[source.crates-io]
replace-with = "vendored"

[source.vendored]
directory = "/run/build/kollamity/cargo/vendor"
"""


def main() -> int:
    lock = pathlib.Path(__file__).parent.parent / "Cargo.lock"
    sources = [{"type": "inline", "contents": CONFIG, "dest": "cargo", "dest-filename": "config.toml"}]
    for package in tomllib.loads(lock.read_text())["package"]:
        if "source" not in package:
            continue  # kollamity itself
        name = f"{package['name']}-{package['version']}"
        if package["source"] != CRATES_IO:
            sys.exit(f"{name} is not from crates.io but from {package['source']}")
        checksum = package["checksum"]
        folder = f"{FOLDER}/{name}"
        sources.append({
            "type": "archive",
            "archive-type": "tar-gzip",
            "url": f"https://static.crates.io/crates/{package['name']}/{name}.crate",
            "sha256": checksum,
            "dest": folder,
        })
        sources.append({
            "type": "inline",
            "contents": json.dumps({"package": checksum, "files": {}}),
            "dest": folder,
            "dest-filename": ".cargo-checksum.json",
        })
    json.dump(sources, sys.stdout, indent=1)
    return 0


sys.exit(main())
