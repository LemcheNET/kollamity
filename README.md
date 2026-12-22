# Kollamity

A KDE Plasma application that will manage the models on several Ollama hosts from one window.
[docs/SPEC.md](docs/SPEC.md) describes what it is meant to become.

**This version lists the models of one host.** It changes nothing on the host.

## Install

There is no release yet. Build from source.

## Build

Needs Rust 1.93 or later and, on Kubuntu 26.04:

```bash
sudo apt install build-essential qt6-base-dev qt6-declarative-dev qml6-module-org-kde-desktop qml6-module-org-kde-kirigami qml6-module-qtqml-workerscript qml6-module-qtquick-controls qml6-module-qtquick-layouts qml6-module-qtquick-window
```

```bash
make run
```

## Usage

```text
kollamity [--host <address>] [--picture <file.png>]
```

The default host is `http://localhost:11434`. Another address can be typed in the window; it is not
saved. `--picture` saves a picture of the window and closes it, for the tests.

## Network

Requests go only to the host you name. No proxy from the environment is used, redirects are not
followed and TLS certificates are checked against the system's store. There is no telemetry.

## Status

Tested on 2026-12-22 on Kubuntu 26.04, amd64.

| What | How | Result |
| :-- | :-- | :-- |
| Client: healthy, error, redirect, nonsense, silent and absent host | `make test`, pretend host | Passed |
| Window opens against a healthy and a broken host | `make test`, offscreen | Passed |
| Model list from a real local Ollama 0.40.21 | Offscreen picture | Listed |
| Libraries: advisories, licences, sources | `make audit` | Passed |
| `.deb` package, nfpm 2.49.0 | `make deb`; contents and dependencies inspected; `apt-get install -s`; unpacked program run offscreen | Passed |
| `.deb` installed on the system, started from the menu | | **Untested** |
| Window on a Plasma desktop, light theme, keyboard use | | **Untested** |
| Remote host, HTTPS | | **Untested** |
| Shell scripts | `make test` with shellcheck | Passed |

## Licence

MIT. See [LICENSE](LICENSE).
