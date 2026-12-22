# Security

Kollamity sends commands to your Ollama hosts, and can remove and replace the models on them. It has no
service and needs no special rights. The README lists [what it connects to](README.md#network).

## Reporting a vulnerability

Report it privately through
[GitHub's private vulnerability reporting](https://github.com/LemcheNET/kollamity/security/advisories/new),
not in a public issue or pull request. Fixes are released as a new version, with a GitHub security
advisory.

## Supported versions

Only the latest release gets fixes.

## Verifying a release

Every `.deb` comes from the `Release` workflow on `main`, never from a laptop:

- the `.deb` has a build provenance attestation, which you can check with the GitHub CLI (2.49 or later):

  ```sh
  gh release download <tag> --repo LemcheNET/kollamity --pattern '*.deb'
  gh attestation verify kollamity_*_amd64.deb --repo LemcheNET/kollamity
  ```

- `SHA256SUMS` in each release lists the checksums;
- the apt repository is signed; `apt` checks the signature against the key the
  `lemchenet-archive-keyring` package installs.

Release 0.1.0 is not an immutable release: a rule of the repository protects its tag, but GitHub does
not lock its files. Its attestation still shows whether a `.deb` is the one that the workflow built.
