# Contributing

`make test` and `make audit` must pass. Commits are signed and carry a DCO sign-off
(`git commit -s`).

`crates/core` does everything that needs no window and must not depend on Qt. `crates/app` holds the
bridge and the QML. Tests use a pretend host and never touch a real Ollama.

The tests need `qml6-module-qttest` besides the packages in [README.md](README.md#build), and
`shellcheck`. `make audit` needs `cargo-deny`, `make deb` needs `nfpm`, and
`make flatpak` needs `flatpak-builder`.

Qt's QML compiler is run through `tools/qt/`, which `.cargo/config.toml` names in `QMAKE`. It makes byte
code only, because the C++ that it makes otherwise ties the package to one exact version of Qt. If you
set `QMAKE` yourself, that is lost, and `make deb` refuses to build the package.

Run the tests without `QML_DISABLE_DISK_CACHE` in the environment. With it, Qt ignores the byte code, and
the tests do not see faults in it.

## Open the pull request

Push a branch and open a pull request to `main`. These checks run on it:

| Check | What it runs |
| :-- | :-- |
| `dco` | Every commit has a `Signed-off-by:` line |
| `test` | `make test`, on Ubuntu 26.04 |
| `audit` | `make audit`; also every week, since a library can get an advisory at any time |
| `Build and smoke-test .deb` | `make deb`, installs the package with apt, opens the window offscreen, removes the package |
| `Build and smoke-test Flatpak` | `make flatpak`, installs the bundle, opens the window offscreen in its sandbox |
| `dependency-review` | No new dependency with a known vulnerability |
| `analyze (actions)`, `analyze (python)`, `analyze (rust)` | CodeQL code scanning |

All of them are required, except the Flatpak one. `main` also takes only signed commits, a linear history (squash or rebase)
and resolved conversations, and release tags cannot be moved or deleted.

Forgot a sign-off? `git rebase --signoff origin/main && git push --force-with-lease`.

## Workflows and dependencies

- Every action is pinned to a full commit SHA with its version in a comment. Dependabot proposes
  updates of the actions and the Rust libraries weekly.
- Give a workflow the least permissions it needs, at job level. Only the `Publish release` job may
  write to the repository's contents, and it runs nothing but pinned GitHub actions and `gh`.
- A tool a workflow downloads is pinned to a version and checked against its sha256: `nfpm` in
  `release.yml`, `cargo-deny` in `test.yml`. Dependabot does not update these, nor `RUST_VERSION`.

A new runtime dependency or network host needs an issue first. These are agreed:

- runtime dependencies: Qt 6, Kirigami and the QML modules in `packaging/nfpm.yaml`
  ([issue 5](https://github.com/LemcheNET/kollamity/issues/5));
- network hosts: `huggingface.co`, for the search and the update check; `registry.ollama.ai` and
  `api.github.com`, for the update check
  ([issue 4](https://github.com/LemcheNET/kollamity/issues/4)).

## The product page

`site/` is <https://products.lemche.net/kollamity/>. The `Pages` workflow publishes it when a push to
`main` changes it. The page describes the released version; what is only on `main` is marked as such. The
pictures show the real window with pretend hosts. Never use a picture of real ones.

## Releasing (maintainers)

Raise `VERSION` in a pull request, and with it the version in `Cargo.toml` and
a `<release>` in `packaging/net.lemche.kollamity.metainfo.xml`. When a push to `main`
changes `VERSION`, the `Release` workflow builds the `.deb`, attests its build provenance, creates the
release `v<VERSION>` and asks products.lemche.net to add it to the apt repository. A push that leaves
`VERSION` alone never releases, even when that version has no release yet.

To release the version that `main` already holds, as was done for 0.1.0, or when the run was cancelled, start the workflow by hand. **This publishes:**

```bash
gh workflow run release.yml --repo LemcheNET/kollamity --ref main
```

The request to products.lemche.net needs the organisation secret `LEMCHENET_APT_DISPATCH_TOKEN`. Without
it, the release reaches the apt repository at the nightly rebuild.
