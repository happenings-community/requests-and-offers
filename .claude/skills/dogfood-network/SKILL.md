---
name: Dogfood Network
description: This skill should be used when building desktop installers of a branch or PR for a dogfooding session on a throwaway network, replacing the dogfood pre-release on the Kangaroo wrapper repository, running the fresh-device joiner check before a release, or cleaning up test builds once dogfooding is over
---

# Dogfood Network

A dogfood build is the real desktop app, built from any branch of this repository, on a network seed nobody else uses.
The updater of an installed release never sees it, and its own version number keeps its data, and so its network, apart from the release's (The throwaway network, below).

## What done looks like

- One test pre-release on `happenings-community/requests-and-offers-kangaroo-electron`, tagged `test-v<version>-dryrun-…`, with installers for Linux (AppImage, deb), macOS (arm64, x64) and Windows, and a `SHA256SUMS.txt`.
- Its webhapp is the one built from the branch under test, and its sha256 is the one printed when it was packed.
- Its network seed is a throwaway seed, `<version>-dogfood-<YYYY-MM-DD>` style, new for each build, never the seed in the wrapper's `main` or `release`.
- Its version is its own too, new for each build, so its data stays apart from the release's and from the previous build's.
- The previous dogfood pre-release is gone: there is only ever one, and it is replaced at each new build.
- When dogfooding is over, every test pre-release and every hosting release is deleted, so only real releases remain.

## The pieces

**The webhapp.** Packed from a worktree of the branch under test:

```bash
nix develop --command bun install   # a fresh worktree has no node_modules, and no workdir/hrea.dna
env -u CARGO_TARGET_DIR nix develop --command bun run package
sha256sum workdir/requests_and_offers.webhapp
```

`CARGO_TARGET_DIR` must be unset: the Sweettest target dir (`target/native-tests`) makes `hc` pack the previous wasm, silently.
`bun run package` runs `build:happ`, the UI package with mock buttons off, and `hc web-app pack`.
This packs a keyless build, where the first profile takes the administrator seat.
A release is keyed: to dogfood the keyed path, write a progenitor key into `workdir/happ.yaml` before packing and put the file back after, with the commands in `documentation/guides/release-automation.md` (*Packing a keyed build by hand*); which key, and who holds it, is in `documentation/progenitor.md`.

**The throwaway network.** A branch of the wrapper repository, `dogfood/<slug>-<YYYY-MM-DD>`, cut from the wrapper's `main`, with two changes in `kangaroo.config.ts`:

- `networkSeed`: the throwaway seed, new for each build as well (`-2` for a second one the same day). On a seed used before, the administrator seat stays with a key in the previous build's data folder.
- `version`: the release's version with a dogfood suffix, new for each build: `0.6.0-alpha.2.dogfood.20261123`, or `0.6.0-dogfood.20261123` when the release has no pre-release part; a second build on the same day adds `.2`.

The desktop app names its data folder after its version, and ignores the seed when that folder already holds the hApp (`breakingVersion` and `installHappIfNecessary` in the wrapper).
A dogfood build with the release's own version would therefore open the **release network** on a machine where the release has run, and leave the dogfood network in the folder the release opens later.

The branch is never merged; its commit message says so.

**Hosting the webhapp.** `test-installers` takes either a hApp Release dry-run run id or an https URL.
On a throwaway seed it is always the URL: a dry run is measured with the seed of the wrapper's `release` branch, and the workflow refuses it on a branch with another seed.
Upload the webhapp to a hosting pre-release on the wrapper repository, tagged `test-webhapp-<slug>-<YYYY-MM-DD>` (not semver, so the updater ignores it), with `--prerelease --latest=false`, and check that the downloaded file has the same sha256.

**The installers.**

```bash
gh workflow run test-installers.yaml \
  --repo happenings-community/requests-and-offers-kangaroo-electron \
  --ref dogfood/<slug>-<YYYY-MM-DD> \
  -f webhapp_url=<URL> -f webhapp_sha256=<SHA256> -f webhapp_seed=<SEED>
```

The workflow refuses a seed that differs from the branch's `kangaroo.config.ts`, builds all four platforms, and publishes only if all four succeed (about seven minutes).
Its tag carries the version and the first twelve hex characters of the webhapp's sha256, so each build makes a new pre-release: the old one is not updated, it is deleted once the new one is published and checked.

Once it is published: check the five installers (two .dmg, the setup .exe, the .AppImage and the .deb) and `SHA256SUMS.txt` are there, attach the webhapp to the new pre-release, point its notes' `Webhapp:` line at that copy (with the branch and commit it was built from), check the attached copy's sha256, then delete the hosting release and the previous dogfood pre-release with `--cleanup-tag`.

## The session

- **Before anyone joins, check that the build is apart**: on a machine where the release has run, open the dogfood build and see that it asks for a new profile, and that its data sits in a folder named after the dogfood version (**Help**, **Open Logs** opens its `logs` folder).
- One person takes the administrator seat first.
  On a keyless build that is the first profile with "I am creating this network" ticked; on a keyed build it is the steward (`documentation/progenitor.md`).
- **The joiner check, every release** (`documentation/RELEASE.md`, step 4b): a second person installs on a fresh device, creates a profile without ticking anything, and must be a pending member, never an administrator, even with a poor connection.
  The 22 November rehearsal failed this check (#600, fixed since).
- Findings go to Field Notes or issues, each with a test once fixed.

## Cleanup

Deleting a release is outward-facing: a maintainer confirms it, and only test and hosting pre-releases are ever deleted this way.

```bash
gh release delete <test-tag> --cleanup-tag --yes \
  --repo happenings-community/requests-and-offers-kangaroo-electron
```

The `dogfood/*` wrapper branches are left in place unless a maintainer asks for them to go.

## Gotchas

- Installing a dogfood build replaces the installed release, since both are the same application to the system (the AppImage, a plain file, is the exception).
  Testers uninstall it and reinstall the real release when done: the release then opens its own data, untouched.
  The notes the workflow writes say the build has the release's version; correct that line when editing the `Webhapp:` one.
- Quit the running app, from its tray icon too, before opening the other build.
- Every build has its own data folder and its own network: whatever changed in it, everyone starts again with a new key and a new profile, and nothing created on an earlier dogfood network carries over.
- Installers are not signed; the release notes carry the macOS quarantine command.
