# Deployment Guide

How a version of Requests and Offers goes from a tag to the installers and hApp files people run.
The steps a releaser takes, and the checks that block a release, are in the [Release Checklist](../RELEASE_CHECKLIST.md).

## What is released, and where

| Artefact | Repository | Made by |
|---|---|---|
| `requests_and_offers.webhapp`, `requests_and_offers.happ`, `release-manifest.json`, `edge-node-config.json` | [requests-and-offers](https://github.com/happenings-community/requests-and-offers/releases) | [`release.yml`](https://github.com/happenings-community/requests-and-offers/blob/dev/.github/workflows/release.yml) |
| Desktop installers for Windows, macOS (arm64 and x64) and Linux (AppImage and deb) | [requests-and-offers-kangaroo-electron](https://github.com/happenings-community/requests-and-offers-kangaroo-electron/releases) | the wrapper's `release.yaml` workflow |
| Homebrew cask | [homebrew-requests-and-offers](https://github.com/happenings-community/homebrew-requests-and-offers) | by hand |

## The tag-triggered chain

Pushing a `v*` tag runs `release.yml`, in this order:

1. **README check.** The tag must match the `<!-- release-ready: X.Y.Z -->` marker in `README.md`, and the repository variable `PROGENITOR_PUBKEY` must be set.
2. **Heavy suites.** Sweettest and e2e run, and a failure stops the release.
3. **Build.** The hApp is keyed with the progenitor key, packed under Nix with `bun run package`, and described: release manifest, release note and edge node config.
4. **Publish.** The GitHub release is created on this repository and marked Latest. A manifest that names no progenitor key is refused.
5. **Desktop handoff.** One commit on the wrapper's `release` branch points its `kangaroo.config.ts` at the published webhapp URL and sha256, and the wrapper's `v<version>` release is created as a **draft**.

The push to the wrapper's `release` branch starts the installer builds, which upload to that draft.
A person publishes the draft after the checks in the Release Checklist.

Dispatching **Release** from the Actions tab runs the build without publishing anything (a dry run).

## The desktop wrapper

The wrapper is a fork of Holochain's Kangaroo for Electron, in its own repository.
Releases are built from its `release` branch, whose `kangaroo.config.ts` is the source of truth for what desktop installs run:

- the bundled Holochain and lair binaries (`bins`), checked by sha256;
- the network seed, bootstrap URL and relay URL;
- the app version, which also decides which installs share a data folder.

The release manifest records the values each release was built with.
Setup, local builds, versioning and code signing are described in the [wrapper's README](https://github.com/happenings-community/requests-and-offers-kangaroo-electron#readme).

The `deployment/kangaroo-electron` submodule of this repository is pinned to an older wrapper commit, on the Holochain 0.6.1 line.
Do not build a release from it: use a checkout of the wrapper's `release` branch.

## What is not automated

- **The network's first administrator** is seated before the tag ([progenitor.md](../progenitor.md), *Release builds: the steward key*).
- **Publishing the wrapper's draft release.**
- **The Homebrew cask** (`Casks/requests-and-offers.rb`: version and the two dmg checksums).
- **Edge nodes**, which their operators upgrade ([Running an Edge Node](edge-node-setup.md)).

## Code signing

The wrapper builds with `macOSCodeSigning: false` and `windowsEVCodeSigning: false`, so no installer is signed.
macOS quarantines the app on first install; the Homebrew cask removes the quarantine attribute.

## Secrets and variables

| Name | Kind | Used for |
|---|---|---|
| `PROGENITOR_PUBKEY` | repository variable | keying the release build |
| `KANGAROO_PAT` | repository secret, `contents: write` on the wrapper | the desktop handoff |
