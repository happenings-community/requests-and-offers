# The Automated Release Path

What a `v*` tag does on its own, what it writes, and what a dry run proves.
The steps a person takes around it are in [Releasing Requests and Offers](../RELEASE.md).

The workflow is [`.github/workflows/release.yml`](https://github.com/happenings-community/requests-and-offers/blob/dev/.github/workflows/release.yml).

## Jobs, in order

| Job | Does | Stops the release when |
|---|---|---|
| `readme` | checks the README's release-ready marker (`scripts/release-readme.ts`) and that the progenitor key is set | the marker names another version, or `PROGENITOR_PUBKEY` is empty |
| `heavy-tests` | runs Sweettest and e2e | either suite fails |
| `build` | keys the hApp (`scripts/release-progenitor.ts`), packs it under Nix with `bun run package`, writes the manifest, the edge node config and the release note | the key is malformed, the tag and `package.json` disagree, the wrapper bundles another Holochain line, or a note placeholder cannot be filled |
| `publish` | creates the GitHub release on this repository and marks it Latest, alphas included | the manifest names no progenitor key |
| `desktop` | points the wrapper's `release` branch at the published webhapp and creates the wrapper's release as a draft | only the desktop handoff stops, since the main release is already published: `KANGAROO_PAT` is missing or lacks `contents: write` on the wrapper |

## What it writes

**On this repository**, a release with four assets:

- `requests_and_offers.webhapp` and `requests_and_offers.happ`;
- `release-manifest.json`: version, Holochain version, artefact digests, the hApp's network seeds, the desktop network (seed, bootstrap, relay) and the predicted installed DNA hashes;
- `edge-node-config.json`: a Holo Edge Node config on the desktop network.

The release note is the `## [version]` section of `CHANGELOG.md`, passed through [the template](../templates/release-notes-template.md).
The title ends in `(new network)` when the installed DNA hashes differ from the previous release's (`scripts/release-network.ts`).

**On the wrapper**, one commit on `release` that sets the version and the webhapp URL and sha256 in `kangaroo.config.ts` (`scripts/release-wrapper.ts`), and a draft `v<version>` release.
The push starts the installer builds, which upload to the draft.

`CHANGELOG.md` is written by hand: Release Please is not set up ([#146](https://github.com/happenings-community/requests-and-offers/issues/146)).

## Two network seeds

`network` in the manifest holds the hApp's per-role defaults from `workdir/happ.yaml`, which only a development sandbox runs.
`desktop.networkSeed` holds the wrapper's `networkSeed`, which every desktop install runs, and edge nodes run it too.
`desktop.installedDnaHashes` is a prediction computed in CI from that seed; Build Acceptance E checks it against a real install.

## Dry run

Dispatch **Release** from the Actions tab with a tag string.

It proves that the README marker matches, the heavy suites pass (unless `skip_tests` is ticked), the keyed hApp and webhapp build, and the manifest, note and edge node config can be written.
It uploads them as the `release-artefacts` run artefact and publishes nothing.

It does not exercise the `publish` and `desktop` jobs: not `KANGAROO_PAT`, not the push to the wrapper, not the installer builds.
To build installers from a dry run without a tag, the wrapper has a [`test-installers`](https://github.com/happenings-community/requests-and-offers-kangaroo-electron/blob/main/.github/workflows/test-installers.yaml) workflow that takes the run id.

`allow_dev_mode` builds without a progenitor key while `PROGENITOR_PUBKEY` is empty, for exercising the chain only.

## Auto-update

The wrapper's builds publish update metadata for Linux, macOS and Windows (`latest-linux.yml`, `latest-mac.yml`, `latest.yml`) since v0.6.0-alpha.2.
No update on macOS or Windows is on record, and the builds are unsigned.
A pre-release is never offered as an update to another pre-release, since each has its own data folder.

## Re-running

An existing release gets its files and notes replaced.
A wrapper already pointed at the release gets an empty commit, which starts the installer builds again.
Replacing files under a tag testers have installed tells them nothing, so prefer a new version; whether replacing is ever acceptable is not settled.
When it happens, Build Acceptance G applies.

## Packing a keyed build by hand

For a dogfood network, not for a release: key the hApp, pack, and put `happ.yaml` back so the key is never committed.

```bash
PROGENITOR_PUBKEY=<the steward key> bun scripts/release-progenitor.ts
nix develop --command bun package
git checkout -- workdir/happ.yaml
```
