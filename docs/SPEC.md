# Kollamity: specification

Status: draft, 2026-12-22. Milestones 1 to 4 are built, except what
[Not built yet](#not-built-yet) lists; see the README for what was tested.

## Summary

Kollamity is a KDE Plasma desktop application that manages the models on several Ollama hosts from
one window, shows the state of those hosts and tells you when Ollama needs updating. It is written
in Rust with a QML (Kirigami) interface. It does nothing else.

## Why build it

| Situation | Complication | Resolution |
| :-- | :-- | :-- |
| Models are spread over more than one Ollama instance | The GUIs checked cover parts of the job; none showed Modelfile builds or bulk actions across hosts | A small application that only manages Ollama |

LamaDeck is the nearest existing tool. It is written in Python, and also installs and runs a router,
a chat client and a search engine. Kollamity takes its dashboard and update check as ideas. LamaDeck
is GPL-3.0 and Kollamity is MIT, so **no LamaDeck code, text or artwork is copied**.

## Scope

| In version 1 | Out of version 1 |
| :-- | :-- |
| Saved list of hosts and their status | Chat |
| Dashboard with cards for hosts and a table of models | Router or aggregator (LiteLLM) |
| Hugging Face search for GGUF models | Web search, RAG, MCP; searching ollama.com |
| Pull, update (pull again), delete, copy on the same host | Transferring models between hosts |
| Load and unload | Starting, stopping or configuring the Ollama service |
| Bulk actions across hosts | Resource meters for remote hosts |
| Build from a form or an imported Modelfile | Updating Ollama without a command you configured |
| Ollama update check and per-host update command | Installing Ollama or custom Ollama services (later, see Roadmap) |
| Read-only hosts and shared model stores | Cloud models and ollama.com sign-in |
| Blocked model name prefixes | API keys or other host authentication |

## Terms

| Term | Meaning |
| :-- | :-- |
| Host | One Ollama server, identified by a base URL. Two instances on one machine are two hosts |
| Local host | A host on this computer |
| Model | A model on one host. The same name on two hosts is two models |
| Loaded | In memory on a host, as reported by `/api/ps` |
| Shared store | Two or more hosts serving the same model directory |
| Read-only host | A host that may load and unload but never pull, build, copy or delete |

## Reference deployment: quantum

The first machine Kollamity must work with. Read from `Sovereign-AI-Workstation/quantum` at commit
`956b6b6`; the running services were not inspected.

| Fact | Consequence for Kollamity |
| :-- | :-- |
| `ollama-gpu` on port 11434 and `ollama-cpu` on 11435 share one model store | Show each model once per store, not twice (H7) |
| Only the GPU instance writes the store | The CPU instance is a read-only host (H6) |
| Ansible pins the Ollama version and SHA-256 and reinstalls when the installed version differs | Kollamity must not install Ollama: the next run would revert it, and the official script adds its own service |
| The GPU instance keeps models loaded, and a timer restores the preload model after idle time | A load or unload may be undone. Say so on the host card (H8) |
| Model names starting `claude-` are forbidden, because the gateway would route them to a cloud provider | Kollamity enforces blocked prefixes (M9) |
| The store is shared with Ollama on Windows | The update note must be able to carry that warning (U5) |
| Ansible declares some models and derived models | It can recreate a model deleted in Kollamity |

## Architecture

```mermaid
flowchart LR
  user([User]) --> ui[QML / Kirigami UI]
  subgraph app[Kollamity process]
    ui <--> bridge[CXX-Qt bridge]
    bridge <--> core[Rust core: hosts, jobs, Modelfile parser]
  end
  core -->|HTTP| local[Ollama, this computer]
  core -->|HTTP or HTTPS| remote[Ollama, other hosts]
  core -->|HTTPS| gh[GitHub releases API]
  core --> sys[/proc and /sys/]
  core -->|on confirmation| term[Konsole: the host's update command]
```

| Part | Responsibility |
| :-- | :-- |
| `kollamity-core` (library crate) | API client, host registry, job queue, Modelfile parser, version comparison. No Qt |
| `kollamity` (binary crate) | CXX-Qt objects that expose the core to QML |
| `qml/` | Views only. No network calls, no business logic |

The split keeps everything that can break testable without a display.

## Functional requirements

### Hosts

| ID | Requirement |
| :-- | :-- |
| H1 | Add, edit and remove hosts: name, base URL. `http://localhost:11434` is offered on first start |
| H2 | Show each host as reachable or not, with its Ollama version |
| H3 | An unreachable host never blocks the UI or actions on other hosts |
| H4 | Warn when a remote host uses plain HTTP |
| H5 | Removing a host removes only the entry, never anything on the host |
| H6 | A host can be marked read-only. Actions that write its store are disabled |
| H7 | Hosts can be assigned to a shared store. The table shows one row per model per store, with the hosts that have it loaded. Delete names every affected host |
| H8 | Each host has an optional free-text note, shown on its card |

### Dashboard

| ID | Requirement |
| :-- | :-- |
| D1 | One card per host: status, version, update available, number and total size of models |
| D2 | Loaded models per host: name, VRAM, RAM (`size` minus `size_vram`), context length, time until unload, Unload button |
| D3 | Local host only: CPU, RAM, GPU load and VRAM meters. AMD from `/sys/class/drm`, NVIDIA from `nvidia-smi` |
| D4 | A value that cannot be read is shown as unavailable, never as zero |
| D5 | Refresh every 5 s while visible (configurable); stop when the window is hidden |

Remote hosts have no meters because the Ollama API documents no host statistics.

### Models

| ID | Requirement |
| :-- | :-- |
| M1 | One table of models across hosts: name, version (tag and digest), parameter size, quantisation, size, date, where it runs, update, and a column for each capability that a host reports. Sort by any column; filter by name and by running |
| M12 | For models that can think, the levels that the host reports and the default, in the table and the details. What Ollama does not report is read from the model's template and marked as such. No model is loaded to find out |
| M2 | Details: parameters, template, system prompt, licence, capabilities, Modelfile (read-only) |
| M3 | Pull a model to one or more hosts, with progress and cancel. The name is typed or pasted, or found by searching Hugging Face's public API |
| M4 | Update: pull the selected models again. The result says "updated" or "already current" by comparing digests before and after |
| M11 | On request, compare each model's digest with its registry's manifest, without pulling. Models built on the host are not asked about |
| M5 | Delete, with a confirmation that lists every model and host affected |
| M6 | Copy a model to a new name on the same host |
| M7 | Load with a chosen keep-alive; unload |
| M8 | Multi-select across hosts for pull, update, load, unload and delete |
| M12 | On request, show which models of a store use the same weights, and what each adds on disk. Before a delete, say how much space it frees |
| M9 | A configurable list of blocked name prefixes stops pull, build and copy before any request is sent |
| M10 | Load sends `keep_alive` only when the user chooses a value; otherwise the server's setting applies |

Kollamity does not claim that a model is out of date before pulling it: Ollama documents no API for
that check.

### Jobs

| ID | Requirement |
| :-- | :-- |
| J1 | Every pull, build and bulk action is a job with progress, result and error text |
| J2 | One failing item does not stop the others; the summary lists failures and offers retry |
| J3 | Run one pull or build per host at a time; different hosts run in parallel |
| J4 | Quitting with jobs running asks first |

### Build

| ID | Requirement |
| :-- | :-- |
| B1 | Form: new name, base model, system prompt, parameters, template, quantisation |
| B2 | Import a Modelfile into the form. Supported: `FROM`, `SYSTEM`, `PARAMETER`, `TEMPLATE`, `LICENSE`, `MESSAGE`, `RENDERER`, `PARSER` |
| B3 | Any other instruction, including `ADAPTER`, stops the import with its line number. Nothing is silently dropped |
| B4 | `FROM` a local GGUF file: hash it, upload it to `/api/blobs/:digest` if missing, reference it in `files` |
| B5 | Build on one or more hosts |
| B6 | Export the form as a Modelfile |

`/api/create` takes structured fields, not Modelfile text, so Kollamity parses the file itself.

### Ollama updates

| ID | Requirement |
| :-- | :-- |
| U1 | Compare each host's version with the latest stable release on GitHub |
| U2 | Check on request and, if the user switches it on, once a day. Off by default; Ollama only, never models ([issue 8](https://github.com/LemcheNET/kollamity/issues/8)) |
| U3 | A failed check keeps the last result, and shows its age once that is more than a day. The daily check tries again after an hour |
| U4 | Each host has an optional update command and working directory |
| U5 | "Update" shows that command and the host's note, and on confirmation runs it in Konsole, where any password is typed |
| U6 | Without a command, only report that an update exists |
| U7 | When the terminal closes, read the version again and report what it now is |

Kollamity contains no installer and no privileged code. On quantum the command is the repository's
own update path (`bin/update --groups inference`, then `make ollama`; the exact sequence is to be
confirmed). If the pin is already newer than the installed version, `make ollama` alone applies it.

Kollamity itself is updated through the LemcheNET apt repository. It has no self-updater.

## API mapping

| Action | Call |
| :-- | :-- |
| Version | `GET /api/version` |
| List | `GET /api/tags` |
| Loaded | `GET /api/ps` |
| Details, files a model is made of | `POST /api/show` |
| Pull, update | `POST /api/pull` (streams `status`, `digest`, `total`, `completed`) |
| Build | `POST /api/create`, `HEAD` and `POST /api/blobs/:digest` |
| Copy | `POST /api/copy` |
| Delete | `DELETE /api/delete` |
| Load | `POST /api/generate` with `model` and `keep_alive`, no prompt |
| Unload | `POST /api/generate` with `keep_alive: 0` |
| Load or unload an embedding model | `POST /api/embed` with `keep_alive` (to be verified) |

## Security and privacy

- Ollama's local API has no authentication. Kollamity does not change that and never configures a
  host to listen on the network. For remote hosts, prefer an SSH tunnel or a firewall rule that
  admits only the managing computer.
- Network traffic goes only to the configured hosts and, for the update checks, `api.github.com`,
  `registry.ollama.ai` and `huggingface.co`, and,
  when the user searches, `huggingface.co`. No telemetry.
- Kollamity never runs as root and asks for no password.
- Update commands come only from the user's own configuration file, never from a host or a download.
- Text from hosts (names, templates, licences, errors) is shown as plain text.
- TLS certificates are always verified. There is no option to skip it.

## Non-functional requirements

| Area | Requirement |
| :-- | :-- |
| Platform | Kubuntu 26.04, KDE Plasma, amd64 |
| Appearance | Follows the Plasma colour scheme and fonts, light and dark |
| Start | Window usable within 1 s, before any host has answered |
| Language | British English. Strings are translatable |
| Storage | `~/.config/kollamity/config.toml`; cache in `~/.cache/kollamity/` |
| Accessibility | Every action reachable from the keyboard |

## Decisions

### 1. Toolkit: CXX-Qt with Kirigami (recommended)

| Option | For | Against |
| :-- | :-- | :-- |
| **CXX-Qt + Kirigami** | Native Plasma look; Rust logic | C++ toolchain in the build; CXX-Qt is still before 1.0 |
| egui | Pure Rust, simple build | Does not follow the Plasma theme |
| Tauri | Web ecosystem | Web view and a second language |

Easier: looking like part of the desktop. Harder: building, and following CXX-Qt changes.

On the development machine, apt offers Qt 6.10.2, Kirigami 6.24.0 and rustc 1.93.1. CXX-Qt 0.10.0
builds and runs there. The development machine compiles with rustc 1.99.1; 1.93.1 is untested.

### 2. Updating Ollama: run your own command (recommended)

| Option | For | Against |
| :-- | :-- | :-- |
| **Per-host command, run visibly in Konsole** | Works with quantum's Ansible, containers or a remote `ssh`; no privileged code | You set it up once per host |
| Run Ollama's `install.sh` | Works with no set-up on a standard install | Breaks a managed install such as quantum; runs a remote script as root |
| Only show that an update exists | Simplest | No update action |

Easier: any installation method, and the later move to an installation manager. Harder: nothing
works until a command is configured.

## Repository

`LemcheNET/kollamity` follows the organisation's product baseline: README with a Status section,
CONTRIBUTING, SECURITY, MIT LICENSE, VERSION (`0.1.0`), Makefile (`help`, `test`, `install`,
`uninstall`, `deb`), nfpm packaging, `site/`, Dependabot (GitHub Actions) and the standard
workflows. No SonarQube.

The organisation's rules need an issue first for each of these:

- network hosts: `api.github.com`, `huggingface.co`, `registry.ollama.ai`;
- runtime dependencies: Qt 6, Kirigami, Konsole (recommended, not required).

## Testing

| Level | What |
| :-- | :-- |
| Unit | Modelfile parser, version comparison, progress and job state |
| Integration | The core against a fake Ollama server on localhost, including slow, broken and unreachable cases |
| UI | QML smoke test on an offscreen display |
| Manual | A real local and remote host; recorded in the README Status section |

Automated tests never call a live service or touch a real Ollama installation.

## Milestones

| # | Delivers | Done when |
| :-- | :-- | :-- |
| 1 | Skeleton and toolkit proof | A Kirigami window shows one host's models; `make deb` produces an installable package |
| 2 | Hosts, dashboard, load and unload | H1-H8, D1-D5, M7, M10 |
| 3 | Model management and jobs | M1-M6, M8, M9, J1-J4 |
| 4 | Build | B1-B6 |
| 5 | Updates and release | U1-U7; published in the apt repository |

Milestone 1 tests the riskiest choice first. If CXX-Qt does not work out, only the UI layer changes.

## Not built yet

| ID | What is missing |
| :-- | :-- |
| D3 | NVIDIA graphics cards |
| J2 | A button to try a failed job again |
| M7, M10 | Choosing a keep-alive; the host's setting always applies |
| M8 | Selecting several models at once. Several can be started one after another |
| M9 | Editing the blocked prefixes in the window |
| U4, U5, U7 | Running a host's update command |

## Roadmap: installation manager (not version 1)

Kollamity may later install and manage Ollama and custom Ollama services, and replace the Ansible
roles `ollama` and `ollama_cpu`. Before it can, it must cover what they do today: pinned versions
with checksums, systemd units and environment files, AppArmor profiles, resource limits, GPU
verification, preload, warm-up and re-pin, and derived models. That work gets its own
specification, including how privileged actions are done.

Version 1 prepares for it in one way only: the core library has no Qt dependency.

## Open questions

1. Do any of your hosts sit behind a proxy that needs a token? That would bring authentication into
   version 1.
2. Does Windows on quantum need to appear as a host of its own?
