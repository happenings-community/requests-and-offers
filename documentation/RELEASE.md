# Releasing Requests and Offers

The steps a person takes to release a version, in order.
Everything a tag does on its own is described in [The automated release path](guides/release-automation.md).
The previous checklist's manual procedures are [archived](archive/release-manual.md); do not release from them.

Commands written with `<VERSION>` take the version without the `v`, for example `0.6.0-alpha.2`.

## Before the tag

- [ ] **Version.** Choose it with the rule in [Versioning](guides/versioning.md).
- [ ] **Version files.** In one pull request, set `version` in `package.json` and `ui/package.json`.
  The tag must equal `v` plus the `version` in `package.json`.
- [ ] **CHANGELOG.** `CHANGELOG.md` has a `## [<VERSION>]` section, which becomes the release note.
  Check that `## [Unreleased]` holds nothing this release ships.
- [ ] **README.** It describes the project as this release leaves it (tagline, Where the Project Stands, commands), and its `<!-- release-ready: <VERSION> -->` marker names this version.
- [ ] **Network reset.** Compare the DNA hash with the previous release's; a new hash means a network reset, announced to testers before the release.
- [ ] **Desktop network and Holochain line.** On the wrapper's `release` branch, `kangaroo.config.ts` carries the network seed this release runs (a pre-release takes a new one, see [Versioning](guides/versioning.md#pre-releases)) and a `bins.holochainVersion` on the same Holochain line as the hApp.
- [ ] **Promote.** Merge `dev` into `main`; the tag is cut on `main`.

## 🛑 Production Checks (BLOCKING)

Agreed at the 27 October 2026 dev meeting for alpha 2 and every release after it. A tag publishes the main release straight away (as a full release marked Latest, alphas included), so whatever must be proven before publishing has to be proven before the tag. "Latest" applies to that main release only. The desktop installers are the exception: the workflow puts them in a draft release on the wrapper, never marked Latest, and they stay there until the network's first admin holds the seat and step 5 publishes them. The checks below are one sequence, in this order. The heavy suites test an unkeyed build; the keyed path is covered by the `with_a_progenitor_key_*` Sweettests and by steps 3 and 4b.

- [ ] **0. Set the progenitor key before tagging.**
  A release is built with the steward's progenitor key, and the repository variable `PROGENITOR_PUBKEY` holds it (Settings, Secrets and variables, Actions, Variables).
  Set it to the key `progenitor-steward.ts keygen` printed on the steward conductor, and check it reads `uhCAk` followed by 48 characters.
  The release workflow runs `scripts/release-progenitor.ts` before it packs the hApp: a tag push fails there while the variable is empty or malformed, and a dispatch fails the same way unless **allow_dev_mode** is ticked, which is for a dry run before the key exists and never for a release you publish.
  The key changes the DNA hash of the installed network, so `desktop.installedDnaHashes` in the manifest already reflects it.
  Who holds the key, and the order of the steward's commands: [progenitor.md](progenitor.md), *Release builds: the steward key*.
- [ ] **1. Never on a Friday.** Tag Monday to Thursday, early enough in the day that the releaser can watch the first installs. Nobody works the weekend to rescue a release.
- [ ] **2. Run the built app before the tag.** Dispatch **Release** from the Actions tab with the tag string (the [dry run](guides/release-automation.md#dry-run)), from the exact commit you will tag. It publishes nothing and uploads a `release-artefacts` run artefact holding the `.happ`, the `.webhapp` and `release-manifest.json`. Download it, put the `.webhapp` into the wrapper's `pouch/`, build the wrapper for your platform (its `scripts/fetch-webhapp.js` refuses a `pouch/` webhapp while `kangaroo.config.ts` names a `webhapp.url`, which the `release` branch does, so build from a checkout without that field: the tag's run writes one into the `release` branch, so check its `kangaroo.config.ts` before building), and launch it with a scratch profile on the desktop seed (`desktop.networkSeed` in that manifest). Build Acceptance A's checks apply: `Conductor ready`, then `Happ installed`, then the UI. On a keyed release (step 0) the seat is the steward's, and this install only measures the network: it is the install the steward grants administrator to, so keep it until the release is announced. Build Acceptance A launches a different profile (`release-check`), never this one.
  Build that wrapper from its `release` branch, which holds commit `3bcc7767`, never from the `deployment/kangaroo-electron` submodule: the submodule points at `ad97a9bc`, which lacks that commit and would put the seat profile in alpha 1's data folder.
- [ ] **3. Before the tag: the network's first admin takes the seat from the dry run.**
  On a keyed release (step 0) the seat is the steward's, and no desktop install can take it: the steward installs the dry run's `.happ` under its key, creates its profile, and grants administrator to the team's desktop agents once they have created theirs ([progenitor.md](progenitor.md), *Release builds: the steward key*). In this order, for every release:
  1. Note `desktop.installedDnaHashes` in the dry run's `release-manifest.json`. That field is a prediction computed in CI from the build, not a reading of any conductor.
  2. In the install from step 2, check that the installed DNA hashes equal it: that is the one measurement of the network the tag will publish.
  3. Check that the steward's `install` printed the same hashes, then run `grant`. Each team member creates a profile on their own install of the dry run's build (pending, no box), and the steward runs `status`, then `grant --agent <key>` for each.
  A dry run dispatched with **allow_dev_mode** builds without a key, in development mode, and only exercises the chain: take no seat from it, and dispatch again keyed before the tag. A build without a key cannot be tagged (step 0).
- [ ] **4. Tag the same commit, then check the hashes against the tag's own manifest.** Push the tag (`git tag v<VERSION> && git push origin v<VERSION>`). The workflow creates the wrapper's `v<version>` release as a **draft**, which neither the releases page nor the updater of installed Linux alphas sees, so the installers stay hidden while they build. When the tag's run has written its manifest, check that its `desktop.installedDnaHashes` equal the dry run's note from step 3.1. These are CI predictions on both sides, so they confirm that the two builds agree, not that the install matches; step 3.2 was the measurement. If they differ, the seat sits on another network. The steward then installs the tag's `.happ` as a second app (`install --app-id requests_and_offers_<version>`, since the dry run's app holds the default id; the DNA differs, so the same key can hold both) and runs `grant` again for each team member, passing the same `--app-id` to `grant` and `status`; no desktop install can take that seat. Publish nothing until that is done.
- [ ] **4b. A second person joins as a stranger, on the release or dogfood network.**
  Someone who is not the steward installs on a fresh device, opens the app for the first time and creates a profile at once.
  Their profile must be pending, and the administration area must be closed to them.
  If they see an administrator menu or can accept anyone, the build is not keyed: stop, and check `network.progenitorPubkey` in `release-manifest.json` (#600).
  Do this before the draft installers are published, and again on any release that changes the DNA properties.
- [ ] **5. Check the draft's installers on two peers, then publish them.** Build Acceptance E runs on the installers in the wrapper's draft release before anything is announced: no Discord post, no release discussion, no edge-node upgrade notice until two installs on two networks see each other and agree on the DNA hashes (A and E create no profile, so they do not take the seat). Only when the seat is held, 4b has passed and E has passed, publish the draft:

  ```bash
  gh release edit v<VERSION> --repo happenings-community/requests-and-offers-kangaroo-electron --draft=false --latest
  ```

  `<VERSION>` is the version being released, as in the tag (`0.6.0-alpha.2`). A draft hides the installers, not the source: the progenitor key closes the build-from-source channel, since no other key can write a root grant, and the draft is a second lock on the installer channel in case step 4 finds the hashes differ. State the first admin in the release's `CHANGELOG.md` section, which becomes the release notes (`scripts/release-notes.ts`); the mode is already there. Whether that names a person or says "the network creator" is the maintainers' call.

- [ ] **Name the release's known gaps in its notes**, so testers are not left to find them.
  For alpha 2: the *Known gaps* list in its `CHANGELOG.md` section, which `architecture/validation.md` details.

## 🔬 Build Acceptance (BLOCKING)

**Nothing is announced until this section passes.** A green CI run proves the app compiled. It does not prove the app runs. v0.6.0-alpha.1 shipped twice with five green binaries that could not start a conductor: first because the bundled 0.6.0 conductor could not read a 0.6.1 app manifest (#260), then because the wrapper wrote a 0.6.0 conductor config for the 0.6.1 conductor (#266). Both were found by a human installing the release, not by CI.

**The rule this section encodes:** a packaging change is unverified until a packaged artifact is launched. Reading a dependency proves the dependency. Only running the product proves the product.

### ✅ **A. Launch one packaged artifact**

Do this on whatever platform the releaser has, with a scratch profile so the releaser's own data is untouched.

```bash
# Linux, from the draft's AppImage (the wrapper's v<VERSION> release is a draft until Production Checks step 5)
gh release download v<VERSION> --repo happenings-community/requests-and-offers-kangaroo-electron --pattern '*.AppImage'
chmod +x requests-and-offers.*.AppImage
./requests-and-offers.*.AppImage --profile release-check --print-holochain-logs 2>&1 | tee /tmp/release-check.log
```

- [ ] **Conductor started**: the log contains `Conductor ready`, then `Happ installed`. **This is the gate**, not the window.
- [ ] **UI reached**: the log contains `URL loaded` and the app renders the welcome page.
- [ ] **Status reads connected**: the in-app connection status says the conductor is connected.

> A rendered window is NOT evidence. The broken alpha.1 build reached its setup screen and looked entirely normal with a dead conductor behind it. Always read the conductor line.

### ✅ **B. Check the other platforms' bytes**

A releaser with one machine can still verify all five artifacts, because the file that breaks is inside every bundle. Extract each into its own directory (`OUT_DIR` in the commands below and in C and D) and confirm each extracted `conductor-config.yaml` matches the schema of the Holochain version pinned in `kangaroo.config.ts`.

```bash
# macOS dmg (works on Linux with p7zip)
7z e -y -o out *.dmg "*/Contents/Resources/app.asar.unpacked/resources/conductor-config.yaml" -r

# Windows installer: payload first, then the file
7z e -y -o. *-setup.exe '$PLUGINSDIR/app-64.7z'
7z e -y -o out app-64.7z "resources/app.asar.unpacked/resources/conductor-config.yaml" -r

# Linux AppImage
./*.AppImage --appimage-extract
cat squashfs-root/resources/app.asar.unpacked/resources/conductor-config.yaml
```

- [ ] **All five artifacts carry the same config**, and its fields match the bundled conductor's schema.
- [ ] **Red-test it once**: feed the config to the bundled binary and confirm it parses. A config the conductor rejects fails here rather than on a tester's machine.
  ```bash
  ./holochain-v<VERSION>-<suffix> -c <filled-config>.yaml -p
  # An unknown-field error means the release is broken. Stop.
  ```

### ✅ **C. Verify WHICH conductor binary is bundled**

The config check above proves the conductor's settings. It does not prove which conductor binary reads them. v0.6.0-alpha.1 shipped a go-pion build against an iroh relay, and every config check passed.

In each extracted bundle, hash the conductor and lair binaries. The bundled names are `holochain-v<VERSION>-<first 10 characters of the appId, space replaced by a hyphen>` and `lair-keystore-<same suffix>`, which for this app is `holochain-v<bins.holochainVersion>-requests-a` (`holochain-v0.7.0-requests-a` for v0.6.0-alpha.2), with `.exe` on Windows. Locate them with `find` rather than trusting a path.

```bash
find OUT_DIR -type f \( -name 'holochain-v*' -o -name 'lair-keystore-*' \) -exec shasum -a 256 {} +
```

- [ ] **Each hash matches `kangaroo.config.ts`** for that artifact's platform, under `bins.holochain.sha256` and `bins.lair.sha256`. The keys are `aarch64-apple-darwin` (arm64 dmg), `x86_64-apple-darwin` (x64 dmg), `x86_64-pc-windows-msvc.exe` (setup.exe) and `x86_64-unknown-linux-gnu` (AppImage and deb).
- [ ] **The config's hashes match upstream's default build**, unless `holochainFeature` is set on purpose and the reason is written down in the release issue. Upstream publishes the digest of each asset:
  ```bash
  gh api repos/holochain/holochain/releases/tags/holochain-VERSION --jq '.assets[] | select(.name | test("^(holochain|lair-keystore)-(x86_64|aarch64)")) | "\(.digest)  \(.name)"'
  ```
  A `holochainFeature` entry in the config means the wrapper downloads `holochain-<feature>-<target>` instead of `holochain-<target>`, which is a different binary with a different transport. That is a deliberate choice or a bug, never a default.

### ✅ **D. Check the CPU type of every bundled binary**

The Intel DMG once shipped arm64 binaries. A hash match does not catch it when the config itself lists the wrong platform's digest.

```bash
file PATH_TO_BINARY      # any platform
lipo -archs PATH_TO_BINARY   # macOS Mach-O only
```

- [ ] **The conductor and lair in every artifact** report the artifact's own architecture: arm64 for the arm64 dmg, x86_64 for the x64 dmg, x86-64 for Windows (`PE32+ executable ... x86-64`), x86-64 for the AppImage and the deb.

### ✅ **E. Two peers find each other, and agree on the DNA**

A launch that reaches `Happ installed` proves one machine. "Online, no peers" with a single working install is not a network check, so this is a gate and not a post-release sweep.

- [ ] **Two machines on two different networks**, running the same build with the same network seed, see each other within two minutes. Wait the full two minutes before calling it a failure: Holochain 0.6.x was seen to retry a wrong peer choice at about 118 seconds, and that delay has not been measured on 0.7. The seed is the desktop one: `desktop.networkSeed` in `release-manifest.json`, which is the wrapper's `networkSeed`, not the hApp's.
- [ ] **Their DNA hashes match each other.** The cell folder names under the conductor's `databases` directory carry the DNA hash. Two installs that differ here are on two different networks however alike they look.
- [ ] **Those hashes match `desktop.installedDnaHashes`** in `release-manifest.json`. A mismatch on one role means the prediction's assumption failed for that role (see the manifest script's header), and the question to settle is which side is right before anything is announced.

### ✅ **F. Prove the upgrade path**

Every alpha tester already has a profile from the previous release, and the wrapper reuses what is on disk.

- [ ] **Launch against a previous release's profile** and confirm the conductor starts. If the config shape changed between versions, the wrapper must rebuild it rather than inherit it.
- [ ] **State the answer in the release notes**: either existing profiles survive, or a factory reset is required. Testers should never have to discover this.
- [ ] **Known limit in a wrapper built without commit `3bcc7767`** (the `deployment/kangaroo-electron` submodule, at `ad97a9bc`): pre-releases share one data folder, so an install over an older alpha keeps the old hApp installed.
  The wrapper's `release` branch has the fix.
  Test the new hApp on a clean profile.

### ✅ **G. If assets were replaced under an existing tag**

- [ ] **Every asset's timestamp and size changed**: an unchanged asset means a job silently skipped its upload.
  ```bash
  gh release view vX.Y.Z --repo happenings-community/requests-and-offers-kangaroo-electron \
    --json assets --jq '.assets[] | "\(.updatedAt)  \(.size)  \(.name)"'
  ```
- [ ] **Homebrew checksums recomputed** from the downloaded dmgs, since the version string does not move.
- [ ] **Release notes say the builds were replaced**, and name the re-download and `brew reinstall` commands. Nothing else tells an installed tester they are on the broken build.

### ✅ **H. Record the evidence**

- [ ] **Paste the conductor lines** into the release issue, not just "tested and working".
- [ ] **Name what was NOT verified**: which platforms were checked by bytes rather than by launch, and who is confirming them.

## After publishing

- [ ] **Homebrew cask** (not automated).
  In [homebrew-requests-and-offers](https://github.com/happenings-community/homebrew-requests-and-offers), edit `Casks/requests-and-offers.rb`: the `version`, its comment line, and both `sha256` values, computed from the published dmgs.
  ```bash
  gh release download v<VERSION> --repo happenings-community/requests-and-offers-kangaroo-electron --pattern '*.dmg'
  sha256sum *.dmg
  ```
  Check: `brew install --cask happenings-community/requests-and-offers/requests-and-offers` installs the new version.
- [ ] **Edge nodes.** Tell operators to upgrade with the release's `edge-node-config.json` ([Running an Edge Node](guides/edge-node-setup.md)).
  Check: `edge-node/health-check.sh --manifest release-manifest.json` passes on a node.
- [ ] **Announce** on the community channels, only after Build Acceptance.
- [ ] **Platforms not launched before the release.** Each one reaches a started conductor and finds a peer, reported by whoever owns that machine.
