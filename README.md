# Kollamity

A KDE Plasma application that manages the models on several Ollama hosts from one window: a
graphical front to the `ollama` commands. [docs/SPEC.md](docs/SPEC.md) says what is still to come.
The product page is [products.lemche.net/kollamity](https://products.lemche.net/kollamity/).

| `ollama` | In Kollamity |
| :-- | :-- |
| `list`, `ps` | A table of models, sorted by any column, and a card for each host |
| `run`, `stop` | Run and Stop load and unload a model. There is no chat |
| `pull` | Pull model: type or paste a name, or search Hugging Face |
| `create` | Build model: fill in the form, or import a Modelfile |
| `show`, `cp`, `rm` | The menu at the end of a model's row |
| | Model map: which models use the same weights, and what each really adds on disk |

A column for each capability shows what a model can do; `?` means that the host does not say.
**Thinking** shows how much a model can be asked to think, with a star at the default, such as
`off · low · medium* · xhigh`. Where Ollama does not say, the levels are read from the model's template
and shown in italics. `✓ ?` means that the template does not say either.
The level is chosen by the program that sends the prompt, not in Kollamity.

Files are shown in GB, as `ollama list` does, and memory in GiB, as Plasma does.

The version of a model is its tag and the start of its digest. **Check for updates** compares every
digest with the model's registry, and each host's Ollama with the latest release. It installs nothing:
**Update** on a row pulls the newer model. Ollama itself is updated the way it was installed. A model
built on the host has no registry to compare with, and is shown as local only.

**Look for a new Ollama daily** does the part about Ollama by itself, once a day while the window is open
and not minimised. It is off until you switch it on, and never asks about models. If GitHub does not
answer, the cards keep the last result, say how old it is, and Kollamity tries again after an hour.

Ollama keeps a file once, however many models use it, but counts it in the size of each. **Model map**
draws the models that share their weights as a graph, with what each adds on disk: a solid line for what
Ollama recorded, a dashed one for what it did not. Removing a model first says how much space that
frees. The sizes of shared files are worked out by comparing models, and leave out a few kB for
templates and licences; what cannot be told is shown as not known.

## Install

For Kubuntu 26.04 on amd64, with its Qt 6.10.2 or a newer Qt 6; version 0.1.0 takes 6.10.2 only.
Other Ubuntu releases are not tested. Add the
[repository of all LemcheNET products](https://products.lemche.net/#apt) once, then install:

```bash
curl -fsSLo /tmp/lemchenet-archive-keyring.deb https://products.lemche.net/apt/lemchenet-archive-keyring.deb
sudo apt install /tmp/lemchenet-archive-keyring.deb
sudo apt update && sudo apt install kollamity
```

[SECURITY.md](SECURITY.md#verifying-a-release) explains how to verify a release.

## Build

Needs Rust 1.93 or later and, on Kubuntu 26.04:

```bash
sudo apt install build-essential qt6-base-dev qt6-declarative-dev qml6-module-org-kde-desktop qml6-module-org-kde-kirigami qml6-module-qtqml-workerscript qml6-module-qtquick-controls qml6-module-qtquick-dialogs qml6-module-qtquick-layouts qml6-module-qtquick-window
```

```bash
make run
```

### Flatpak

A Flatpak brings its own Qt and Kirigami, in KDE's runtime 6.11 from Flathub, so it does not depend on the
Qt of the system. It is not published yet; to build and install it (about 1 GB of KDE runtime and Rust is
fetched from Flathub, besides KDE's SDK):

```bash
sudo apt install flatpak-builder
```

```bash
INSTALL_DEPS=1 make flatpak
```

```bash
flatpak install --user dist/kollamity_*_x86_64.flatpak
```

It may use the network and the display, but not your files. **Choose a GGUF file** and **Import Modelfile** open the
desktop's file chooser, which hands over the chosen file only; a path typed by hand is not found. Its
settings are its own, in `~/.var/app/net.lemche.kollamity/config/kollamity/config.toml`. If the `.deb` is
installed too, the menu shows Kollamity once and opens the Flatpak; the command `kollamity` opens the `.deb`'s.

## Usage

```text
kollamity [--host <address>] [--picture <file.png>]
```

`--host` shows that host only and saves nothing. `--picture` saves a picture of the window and closes
it, for the tests.

Hosts are kept in `~/.config/kollamity/config.toml`. Two instances that use the same model
folder are linked with "Shares models with", so that each model is shown once. A read-only host only runs and
stops models. Names that start with one of `blocked_prefixes` cannot be pulled, built or copied to;
that list is edited in the file.

```toml
blocked_prefixes = ["claude-"]

[[host]]
name = "GPU"
address = "http://localhost:11434"

[[host]]
name = "CPU"
address = "http://localhost:11435"
store = "http://localhost:11434"  # shares the models of this host
read_only = true
```

`daily_check = true`, above the hosts, is the daily look for a new Ollama. Version 0.1.0 does not know
this setting and refuses a file that has it; switching it off takes it out again. The last result is
kept in `~/.local/state/kollamity/ollama-release.json`.

How many models can run at once is up to each host (`OLLAMA_MAX_LOADED_MODELS`).

## Network

Requests go to the hosts you add. Only when you search, they also go to `huggingface.co`; only when you
check for updates, to `registry.ollama.ai`, `huggingface.co` and `api.github.com`. If you switch on the
daily look for a new Ollama, `api.github.com` is also asked for Ollama's latest release once a day, or
once an hour while it does not answer; that is the only request you do not start yourself. The registries are
asked for the names of your models, except those that are known to be built on the host. Ollama's own library
has no public search API, so it is not searched. No proxy from the environment is used, redirects are
not followed and TLS certificates are checked against the system's store. There is no telemetry.

## Status

Tested on 2026-12-22 on Kubuntu 26.04, amd64.

| What | How | Result |
| :-- | :-- | :-- |
| Client, Modelfile, settings, meters | `make test`, pretend hosts | Passed |
| Daily look for a new Ollama: switching it on, asking once, the last result kept and its age | `make test`, pretend site and times | Passed |
| Daily look for a new Ollama over real days, against the real GitHub | | **Untested** |
| Window: sort, levels of thinking, check for updates, stop, search, pull, build, copy, remove, add a host | `make test`, script in the real window, offscreen | Passed |
| Model map and the space a removal frees, in the window | `make test`, pretend host | Passed |
| Model map of a real host with 44 models | Compared with Ollama's own files: at most 18 kB off for each model; 1 model could not be read | Passed |
| Build from a GGUF file, derive, run, stop, copy, remove | `crates/core/tests/live.rs`, Ollama 0.40.21 made for it, an embedding model on the CPU | Passed |
| Two real hosts with a shared store, shown | Offscreen picture; nothing was changed on them | Passed |
| Levels of thinking, 27 models that can think on Ollama 0.40.21 | Offscreen picture of the table; nothing was changed on the host | Passed; for 13 of them read from the template |
| Whether a model accepts the levels read from its template | | **Untested** |
| Libraries: advisories, licences, sources | `make audit` | Passed |
| `.deb`, nfpm 2.49.0 | Contents, `apt-get install -s`, unpacked program offscreen | Passed |
| The program built with Qt 6.10.2, on Qt 6.11.3 | 2026-12-23, in KDE's Flatpak SDK 6.11, offscreen, no host answering | Passed; the window opened |
| Installed `.deb` after an upgrade of Qt | | **Untested** |
| Update check against the real registries and GitHub, 40 models | Offscreen, by hand | Passed; one model's repository no longer answers for it |
| Flatpak: window, meters, a host on this computer | Built with this computer's Rust instead of Flathub's, and KDE's SDK 6.11 as the runtime; run in its sandbox, offscreen, pretend host | Passed |
| Flatpak on a desktop: installed with its runtime from Flathub, found and opened from the menu, icons | 2026-12-23, Plasma 6.6.7 in a clean virtual machine, pretend host | Passed |
| Flatpak: import and export a Modelfile, build from a GGUF file, all through the file chooser | The same virtual machine; the file that the host received compared by sha256 | Passed |
| Flatpak: search and update check | The same virtual machine, one of each, against the real sites | Passed |
| `make test`, `make audit`, the `.deb` installed, opened and removed | GitHub Actions, Ubuntu 26.04, offscreen | Passed |
| When the `Release` workflow publishes | Its version step run by hand in a scratch repository | Passed |
| Release 0.1.0 | Published by the `Release` workflow, started by hand. Checksum compared; provenance record read, its signature not verified | Passed |
| Installing 0.1.0 from the apt repository | The steps under Install in a clean Ubuntu 26.04 container; window opened offscreen, package removed | Passed |
| 0.1.0 from the apt repository on a desktop | 2026-12-23, in the same virtual machine as the Flatpak; opened by its command, pretend host | Passed |
| Release 0.2.0 | 2026-12-23, published by the `Release` workflow after `VERSION` was raised, and added to the apt repository at once. Checksums compared; provenance record read, its signature not verified | Passed |
| Upgrading 0.1.0 to 0.2.0 from the apt repository | 2026-12-23, in a clean Ubuntu 26.04 container; window opened offscreen, package removed | Passed |
| 0.2.0 on a desktop | | **Untested** |
| Release 0.3.0 | | **Untested** |
| Updating a model | Pretend host only | **Untested** |
| A successful pull from a real registry | Only a failing one was tried | **Untested** |
| Hugging Face search from the window | Pretend site; the real answers were looked at by hand | **Untested** |
| Dark theme and keyboard use on a desktop | | **Untested** |
| Host on another computer, HTTPS | | **Untested** |
| NVIDIA graphics cards | Not read; shown as unavailable | Missing |

## Licence

MIT. See [LICENSE](LICENSE).
