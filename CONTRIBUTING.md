# Contributing

`make test` and `make audit` must pass. Commits are signed and carry a DCO sign-off
(`git commit -s`).

`crates/core` does everything that needs no window and must not depend on Qt. `crates/app` holds the
bridge and the QML. Tests use a pretend host and never touch a real Ollama.

## Before the repository is published

The organisation's rules need an issue for each new runtime dependency and network host:

- runtime dependencies: Qt 6, Kirigami and the QML modules in `packaging/nfpm.yaml`;
- network hosts: none beyond the Ollama hosts the user names. `api.github.com` comes with the
  update check.

Still to add: the GitHub workflows, Dependabot and `site/`.
