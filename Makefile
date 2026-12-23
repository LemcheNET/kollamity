# Kollamity: manages the models on Ollama hosts.
#
#   make test       formatting, clippy with warnings as errors, then the tests
#   make run        open the window (HOST=<address> chooses another host)
#   make audit      known security holes, licences and origin of every library; needs cargo-deny
#   make deb        build dist/kollamity_<VERSION>_amd64.deb for this Ubuntu release; needs nfpm
#   make flatpak    build dist/kollamity_<VERSION>_x86_64.flatpak; needs flatpak-builder
#   make install, make uninstall
#                   put it in your own application menu, or take it out; no sudo

SHELL  := /bin/bash
HOST   ?=
PREFIX ?= $(HOME)/.local
ENTRY  := $(PREFIX)/share/applications/net.lemche.kollamity.desktop

.PHONY: help test run audit deb flatpak install uninstall
.DEFAULT_GOAL := help

help:
	@sed -n '3,10s/^#   //p' Makefile

test:
	cargo fmt --check
	cargo clippy --locked --workspace --all-targets -- -D warnings
	cargo test --locked --workspace
	@if command -v shellcheck > /dev/null; then shellcheck -S warning tools/*.sh tools/qt/* && echo "shellcheck clean"; \
	 else echo "shellcheck not installed: sudo apt install shellcheck"; fi

run:
	cargo run --locked --release -p kollamity -- $(if $(HOST),--host '$(HOST)')

audit:
	cargo deny --locked check

deb:
	tools/build-deb.sh

flatpak:
	tools/build-flatpak.sh

install:
	cargo build --locked --release -p kollamity
	install -D -m 0755 target/release/kollamity "$(PREFIX)/bin/kollamity"
	install -D -m 0644 packaging/net.lemche.kollamity.desktop "$(ENTRY)"

uninstall:
	rm -f "$(PREFIX)/bin/kollamity" "$(ENTRY)"
