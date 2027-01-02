# 🚀 Release Checklist

> **Comprehensive guide for deploying new versions of Requests and Offers**

This checklist ensures consistent, reliable releases by following a systematic process that addresses common failure points and edge cases.

## 📋 Pre-Release Checklist

### ✅ **Environment Verification**
- [ ] **Git Authentication**: Ensure you can push to main repository and submodules
- [ ] **GitHub CLI Access**: Verify `gh auth status` shows proper authentication
- [ ] **Branch Status**: Confirm you're on the correct branch (`dev` for development, `main` for releases in main repo; `release` for kangaroo submodule)
- [ ] **Clean Working Directory**: No uncommitted changes in main repository or submodules
- [ ] **Submodule Status**: Verify submodules are initialized and up to date
  ```bash
  git submodule status
  git submodule update --init --recursive
  ```
- [ ] **Network Access**: Confirm internet connectivity for GitHub operations

#### **GitHub CLI Authentication Setup**

**Prerequisites**: GitHub CLI requires proper authentication for release operations

**Step 1: Install GitHub CLI**
```bash
# macOS
brew install gh

# Ubuntu/Debian
sudo apt install gh

# Other platforms: https://github.com/cli/cli#installation
```

**Step 2: Authenticate with GitHub**
```bash
# Authenticate (will open browser for OAuth)
gh auth login

# Select scope:
# - What account do you want to log into? → GitHub.com
# - What is your preferred protocol for Git operations? → HTTPS
# - Authenticate Git with your GitHub credentials? → Yes
# - How would you like to authenticate GitHub CLI? → Login with a web browser

# Verify authentication
gh auth status
# Should show: "Logged in to github.com as username ✓"
```

**Step 3: Verify Repository Access**
```bash
# Test repository access
gh repo view happenings-community/requests-and-offers
gh repo view happenings-community/requests-and-offers-kangaroo-electron
gh repo view happenings-community/homebrew-requests-and-offers

# Test release permissions
gh release list --repo happenings-community/requests-and-offers --limit 1
```

**Step 4: Configure Git Credentials (if needed)**
```bash
# Configure git to use gh for authentication
git config --global credential.helper "!gh auth git-credential"

# Verify git authentication
git ls-remote https://github.com/happenings-community/requests-and-offers.git
```

#### **Multi-Repository Management**

**Repository Structure**:
```bash
# Main repository (primary working directory)
https://github.com/happenings-community/requests-and-offers

# Submodules (accessed via deployment/ directory)
https://github.com/happenings-community/requests-and-offers-kangaroo-electron    # deployment/kangaroo-electron
https://github.com/happenings-community/homebrew-requests-and-offers  # deployment/homebrew
```

**Submodule Workflow**:
```bash
# Initialize all submodules
git submodule update --init --recursive

# Navigate to specific submodule
cd deployment/kangaroo-electron

# Work in submodule (independent git operations)
git status
git checkout main
git pull origin main

# Return to main repository
cd ../..

# Update submodule reference in main repo
git add deployment/kangaroo-electron
git commit -m "submodule: Update kangaroo-electron to latest"
git push origin dev
```

**Branch Management Strategy**:
```bash
# Main Repository: work on dev branch (default); main is reserved for releases
git checkout dev
git pull origin dev

# Kangaroo Submodule:
# - Development on main branch
# - Releases trigger from release branch
cd deployment/kangaroo-electron
git checkout main      # Development
git checkout release   # Release builds

# Homebrew Submodule: work on main branch only
cd deployment/homebrew
git checkout main
```

**Cross-Repository Operations**:
```bash
# Create coordinated releases across repositories
gh release create v0.2.3 --repo happenings-community/requests-and-offers
gh release create v0.2.3 --repo happenings-community/requests-and-offers-kangaroo-electron

# Copy assets between repositories
gh release download v0.2.3 --repo happenings-community/requests-and-offers-kangaroo-electron --pattern "*.dmg"

# Synchronize tags across repositories
git tag -a v0.2.3 -m "Coordinated release v0.2.3"
git push origin v0.2.3

# In each submodule:
cd deployment/kangaroo-electron
git tag -a v0.2.3 -m "Desktop apps v0.2.3"
git push origin v0.2.3
```

### ✅ **Version Planning**
- [ ] **Version Number**: Determine the next version with the rule in [Versioning](guides/versioning.md): before 1.0, minor for a release that changes the DNA hash, patch otherwise
- [ ] **Change Documentation**: Update CHANGELOG.md with new version details
- [ ] **README**: The README describes the project as this release leaves it: the tagline, Where the Project Stands (shipped, known gaps, next, following the milestones) and the commands it names; then raise its `<!-- release-ready: X.Y.Z -->` marker to this version, in the version bump pull request. The release workflow refuses a tag the marker does not name, and the script tests fail on `dev` while the marker and `package.json` disagree
- [ ] **Breaking Changes**: Compare the DNA hash with the previous release's; a new hash means a network reset, announced to testers before the release (alpha 2: `documentation/releases/v0.6.0-alpha.2-network-reset.md`)
- [ ] **Feature Scope**: Confirm all intended features are complete and tested
- [ ] **Release Day**: Not a Friday, and nobody works the weekend to rescue it (see [Production Checks](#-production-checks-blocking))

### ✅ **Code Quality Checks**
- [ ] **Tests Passing**: Run full test suite (`bun test` in main repo)
- [ ] **Lint Clean**: No linting errors (`cd ui && bun run lint`)
- [ ] **Type Safety**: TypeScript compilation successful (`cd ui && bun run check`)
- [ ] **Build Verification**: Ensure project builds without errors (`bun build:happ`)

## 🔧 Release Preparation

### ✅ **Main Repository Setup**
```bash
cd /home/soushi888/Projets/Holochain/requests-and-offers
```

- [ ] **Update Version Files**: Ensure version consistency across:
  - `dnas/requests_and_offers/dna.yaml`
  - `ui/package.json`
  - `CHANGELOG.md`
- [ ] **Set Test Mode Environment**: Ensure test mode (no development features) before building:
  ```bash
  # This ensures development features are disabled in the build
  export VITE_MOCK_BUTTONS_ENABLED=false
  ```
- [ ] **Build WebHapp**: `bun package` (creates `workdir/requests_and_offers.webhapp`)
- [ ] **Verify WebHapp**: Confirm file exists and has reasonable size (>5MB)
- [ ] **Verify Test Mode**: Ensure the webhapp was built with test mode (no development features)
- [ ] **Commit Changes**: Commit any version updates with clear message

### ✅ **Kangaroo Repository Setup**
```bash
# Option 1: Work in submodule directory
cd deployment/kangaroo-electron

# Option 2: Work from main repo with submodule commands
git submodule update --remote kangaroo-electron
cd deployment/kangaroo-electron
```

- [ ] **Update Version**: Edit `kangaroo.config.ts` with new version number
- [ ] **Update Release Notes**: Create/update `RELEASE_BUILD_NOTES.md`
- [ ] **Copy WebHapp**: Copy latest webhapp from main repo to `pouch/` directory
  ```bash
  cp ../../workdir/requests_and_offers.webhapp pouch/
  ```
- [ ] **Verify Correct WebHapp**: Ensure the webhapp in pouch/ is built in test mode (no development features)
- [ ] **Verify Configuration**: Ensure network servers are configured for the target network:
  - For dev-test: `bootstrapUrl: 'https://dev-test-bootstrap2.holochain.org/'` / `signalUrl: 'wss://dev-test-bootstrap2.holochain.org/'`
  - For production: `bootstrapUrl: 'https://holostrap.elohim.host/'` / `signalUrl: 'wss://holostrap.elohim.host/'`
- [ ] **Commit Changes**: Commit version and configuration updates in submodule

## 🌿 Branch Synchronization

### ✅ **Main Repository Branch Sync**

> ⚠️ **CRITICAL**: Complete ALL commits (including submodule reference updates) on `dev` BEFORE promoting to `main` and creating the tag. The tag must point to a commit that exists on both branches. Never commit to `main` after tagging — sync `dev` first, then promote, then tag.

```bash
# Ensure dev branch is current and has ALL commits for the release
# (including submodule updates committed on dev, not just main)
git checkout dev
git pull origin dev

# Promote dev to main for release
git checkout main
git merge dev --no-edit
git push origin main

# Verify main is up to date with dev
git log --oneline dev..main | wc -l
# Should be 0 — main must be a fast-forward of dev

# ⚠️ BEFORE TAGGING: verify both branches are at the same commit
git rev-parse dev && git rev-parse main
# Both hashes must match — if not, sync before proceeding

# After tag creation, if any commit is needed, do it on dev first:
# git checkout dev && git commit ... && git push origin dev
# git checkout main && git merge dev --no-edit && git push origin main
# Then re-tag if the tag was already created (delete remote + local, recreate)
```

### ✅ **Kangaroo Submodule Branch Sync**
```bash
# Work in kangaroo submodule
cd deployment/kangaroo-electron

# Update main branch
git checkout main
git pull origin main

# Sync release branch with main
git checkout release
git merge main --no-edit
git push origin release

# Verify branches are synchronized
git log --oneline main..release | wc -l
# Should be 0 after sync

# Return to main repository
cd ../..
```

## 🛑 Production Checks (BLOCKING)

Agreed at the 27 October 2026 dev meeting for alpha 2 and every release after it. A tag publishes the main release straight away (as a full release marked Latest, alphas included), so whatever must be proven before publishing has to be proven before the tag. "Latest" applies to that main release only. The desktop installers are the exception: the workflow puts them in a draft release on the wrapper, never marked Latest, and they stay there until the network's first admin holds the seat and step 5 publishes them. The checks below are one sequence, in this order. The heavy suites test an unkeyed build; the keyed path is covered by the `with_a_progenitor_key_*` Sweettests and by steps 3 and 4b.

- [ ] **0. Set the progenitor key before tagging.**
  A release is built with the steward's progenitor key, and the repository variable `PROGENITOR_PUBKEY` holds it (Settings, Secrets and variables, Actions, Variables).
  Set it to the key `progenitor-steward.ts keygen` printed on the steward conductor, and check it reads `uhCAk` followed by 48 characters.
  The release workflow runs `scripts/release-progenitor.ts` before it packs the hApp: a tag push fails there while the variable is empty or malformed, and a dispatch fails the same way unless **allow_dev_mode** is ticked, which is for a dry run before the key exists and never for a release you publish.
  The key changes the DNA hash of the installed network, so `desktop.installedDnaHashes` in the manifest already reflects it.
  Who holds the key, and the order of the steward's commands: [progenitor.md](progenitor.md), *Release builds: the steward key*.
- [ ] **1. Never on a Friday.** Tag Monday to Thursday, early enough in the day that the releaser can watch the first installs. Nobody works the weekend to rescue a release.
- [ ] **2. Run the built app before the tag.** Dispatch **Release** from the Actions tab with the tag string (the dry run described under Automated Release), from the exact commit you will tag. It publishes nothing and uploads a `release-artefacts` run artefact holding the `.happ`, the `.webhapp` and `release-manifest.json`. Download it, put the `.webhapp` into the wrapper's `pouch/`, build the wrapper for your platform (its `scripts/fetch-webhapp.js` refuses a `pouch/` webhapp while `kangaroo.config.ts` names a `webhapp.url`, which the `release` branch does, so build from a checkout without that field: the tag's run writes one into the `release` branch, so check its `kangaroo.config.ts` before building), and launch it with a scratch profile on the desktop seed (`desktop.networkSeed` in that manifest). Build Acceptance A's checks apply: `Conductor ready`, then `Happ installed`, then the UI. On a keyed release (step 0) the seat is the steward's, and this install only measures the network: it is the install the steward grants administrator to, so keep it until the release is announced. Build Acceptance A launches a different profile (`release-check`), never this one.
  Build that wrapper from its `release` branch, which holds commit `3bcc7767`, never from the `deployment/kangaroo-electron` submodule: the submodule points at `ad97a9bc`, which lacks that commit and would put the seat profile in alpha 1's data folder.
- [ ] **3. Before the tag: the network's first admin takes the seat from the dry run.**
  On a keyed release (step 0) the seat is the steward's, and no desktop install can take it: the steward installs the dry run's `.happ` under its key, creates its profile, and grants administrator to the team's desktop agents once they have created theirs ([progenitor.md](progenitor.md), *Release builds: the steward key*). In this order, for every release:
  1. Note `desktop.installedDnaHashes` in the dry run's `release-manifest.json`. That field is a prediction computed in CI from the build, not a reading of any conductor.
  2. In the install from step 2, check that the installed DNA hashes equal it: that is the one measurement of the network the tag will publish.
  3. Check that the steward's `install` printed the same hashes, then run `grant`. Each team member creates a profile on their own install of the dry run's build (pending, no box), and the steward runs `status`, then `grant --agent <key>` for each.
  A dry run dispatched with **allow_dev_mode** builds without a key, in development mode, and only exercises the chain: take no seat from it, and dispatch again keyed before the tag. A build without a key cannot be tagged (step 0).
- [ ] **4. Tag the same commit, then check the hashes against the tag's own manifest.** Push the tag (Automated Release). The workflow creates the wrapper's `v<version>` release as a **draft**, which neither the releases page nor the updater of installed Linux alphas sees, so the installers stay hidden while they build. When the tag's run has written its manifest, check that its `desktop.installedDnaHashes` equal the dry run's note from step 3.1. These are CI predictions on both sides, so they confirm that the two builds agree, not that the install matches; step 3.2 was the measurement. If they differ, the seat sits on another network. The steward then installs the tag's `.happ` as a second app (`install --app-id requests_and_offers_<version>`, since the dry run's app holds the default id; the DNA differs, so the same key can hold both) and runs `grant` again for each team member, passing the same `--app-id` to `grant` and `status`; no desktop install can take that seat. Publish nothing until that is done.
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

## 🚀 Release Execution

### ✅ **Manual Release Process**

**Not for a keyed release** (Production Checks, step 0): this path packs and publishes without the progenitor key or the publish gate, and on a webhapp without a key anyone can claim the seat with "I am creating this network". Use Automated Release. If you must pack by hand, key the hApp first and put `happ.yaml` back after, so the key is never committed:

```bash
PROGENITOR_PUBKEY=<the steward key> bun scripts/release-progenitor.ts
nix develop --command bun package
git checkout -- workdir/happ.yaml
```

**Step 1: Update Main Repository**
```bash
cd /home/soushi888/Projets/Holochain/requests-and-offers

# Update changelog using the command
/update-changelog

# Update version in package.json
# Edit package.json: "version": "0.1.X"
```

**Step 2: Build WebHapp Package**
```bash
# Enter Nix shell for proper environment
nix develop

# Build the webhapp package
bun package

# Verify the webhapp was created
ls -la workdir/requests_and_offers.webhapp
```

**Step 3: Create Main Repository Release**
```bash
# Create a tag for the new version
git tag v0.1.X

# Create a basic draft release with initial notes
gh release create v0.1.X \
  --title "🚀 Requests and Offers v0.1.X" \
  --notes "### What's New

[Feature highlights from changelog]

### Installation
[WebApp installation instructions]

### Desktop Apps
🔄 Desktop applications are building... [Links will appear here when ready]

### Technical Specifications
- **Network**: Holostrap alpha network
- **Holochain Version**: 0.7.0
- **UI Framework**: SvelteKit + Svelte 5
- **Architecture**: 7-Layer Effect-TS

### Getting Started
[Quick start guide for new users]

---

⚠️ **Note**: Desktop applications are currently being built. Download links will be added automatically when the build process completes."

# Upload the webhapp (desktop; keyed, so not for Moss groups, where it would give the group no administrator)
gh release upload v0.1.X workdir/requests_and_offers.webhapp --clobber

# Upload the happ (for edge node operators — see documentation/guides/edge-node-setup.md)
gh release upload v0.1.X workdir/requests_and_offers.happ --clobber
```

**Step 4: Update Kangaroo Repository**
```bash
# Navigate to kangaroo submodule
cd deployment/kangaroo-electron

# Copy the fresh webhapp to kangaroo pouch
cp ../../workdir/requests_and_offers.webhapp pouch/

# Update version in package.json (if needed)
# Edit package.json: "version": "0.1.X"

# Update version in kangaroo.config.ts (already at 0.1.9)
# Edit kangaroo.config.ts: version: '0.1.X'
```

**Step 5: Create Kangaroo GitHub Release (BEFORE triggering CI/CD)**

> ⚠️ **CRITICAL ORDERING**: The GitHub release MUST exist before pushing to the `release` branch. CI/CD builds will attempt to upload artifacts to this release — if it doesn't exist, the upload step fails (commonly the Ubuntu build fails first).

```bash
# Create the kangaroo release FIRST — CI needs this to upload artifacts
gh release create v0.1.X \
  --title "Requests and Offers v0.1.X — Desktop Apps" \
  --notes "Desktop application builds for v0.1.X.
See main release: https://github.com/happenings-community/requests-and-offers/releases/tag/v0.1.X"
```

**Step 5b: Trigger Kangaroo CI/CD Build**
```bash
# Commit the webhapp update
git add pouch/requests_and_offers.webhapp
git commit -m "build: update webhapp for v0.1.X release"

# Push to dev first (dev is the integration branch)
git push origin dev

# Now push to release branch to trigger GitHub Actions
git checkout release
git merge main --no-edit
git push origin release
```

**Step 6: Monitor Kangaroo Build**
```bash
# Monitor GitHub Actions progress
gh run list --limit=5

# View specific run logs if needed
gh run view [RUN_ID] --log-failed

# Verify all platform builds complete:
# - macOS ARM64 (Apple Silicon)
# - macOS x64 (Intel)
# - Windows x64
# - Linux x64
```

**Step 7: Update Release Notes from Template**

> Use the release notes template at [`documentation/templates/release-notes-template.md`](templates/release-notes-template.md).
> The template matches the format used in v0.3.0 and v0.4.0 releases.

```bash
# 1. The only variable in the download URLs is {VERSION} — replace it globally
# 2. Fill in features/bugfixes from CHANGELOG.md
# 3. Set the network and Holochain version in Technical Specifications
# 4. Apply to GitHub release:
gh release edit v0.X.Y --notes "$(cat /tmp/release-notes.md)"
```

See the template's **Variable Reference** table for all placeholders.

### ✅ **Automated Release (the normal path)**

Push the tag once the network's first admin holds the seat from the dry run (🛑 Production Checks, step 3); the wrapper's desktop release it creates is a draft, published by hand in step 5. `.github/workflows/release.yml` does the rest.

```bash
git tag v0.6.0-alpha.2 && git push origin v0.6.0-alpha.2
```

The workflow runs the heavy suites first through `workflow_call`, and a red sweettest or e2e stops the run before anything is published. It then keys the hApp with `PROGENITOR_PUBKEY` (`scripts/release-progenitor.ts`, step 0), packs the hApp and the webhapp under Nix with `bun run package`, writes `release-manifest.json` (version, the hApp's network seeds, the desktop wrapper's network seed, artefact digests, Holochain version and the predicted installed DNA hashes, all measured from the build or from the wrapper's `kangaroo.config.ts` on its `release` branch), generates the release note from the `## [version]` section of `CHANGELOG.md` through `documentation/templates/release-notes-template.md`, compares the desktop network with the previous release's manifest and writes a Holo Edge Node config (`scripts/release-network.ts`: a release whose `desktop.installedDnaHashes` differ from the previous one is titled `(new network)` and says so in its note, and one with no previous manifest says the network was not compared), refuses to publish if the manifest names no progenitor key, creates the GitHub release with all four assets attached, creates the wrapper's `v<version>` release as a draft (its build only uploads to a release that exists, and finds a draft by its pending tag; it is published by hand after the first admin's seat, Production Checks), and pushes one commit to the wrapper's `release` branch pointing `kangaroo.config.ts` at the published webhapp URL and its sha256. That push triggers the desktop builds. Before anything is published, the build stops if the wrapper's `bins.holochainVersion` is on a different Holochain line from the one that packed the hApp ([#260](https://github.com/happenings-community/requests-and-offers/issues/260), [#261](https://github.com/happenings-community/requests-and-offers/issues/261)), so the wrapper's Holochain bump must reach its `release` branch first. Every step can be re-run: an existing release gets its files replaced, and a wrapper already pointed at the release gets an empty commit, which still starts the build.

**To exercise the chain without releasing**: dispatch **Release** from the Actions tab with a tag string. It builds, writes the manifest and the note, uploads them as a run artefact, and publishes nothing. The same three preconditions as a real tag apply, so a dry run checks them: the tag must equal `v` plus the `version` in `package.json`, `CHANGELOG.md` must have a `## [version]` section, and the wrapper's `release` branch must be on the hApp's Holochain line.

**What is still a human decision**, and stays one: that this commit is the release, whether the network seed changes (which resets the network for everyone), the manual test pass, and the Build Acceptance section below.

**Two network seeds.** `network` in the manifest holds the hApp's per-role defaults from `workdir/happ.yaml`, which only a development sandbox runs. `desktop.networkSeed` holds the wrapper's `networkSeed` from `kangaroo.config.ts`, which every desktop install runs and which replaces the hApp's at install time. Edge nodes run the desktop seed too, since they exist to serve the desktop testers: the release note names that one seed for both, and `edge-node/health-check.sh` fails a node on any other. `desktop.installedDnaHashes` is the DNA hash each role gets once that seed is applied, computed in CI with `hc dna unpack`, a seed rewrite, `hc dna pack` and `hc dna hash`. It is a prediction that rests on the install seed replacing every role's seed, and Build Acceptance E checks it against a real install.

**Decisions left to a human** (the workflow does not decide them, and neither does this checklist):

- **Auto-update is untested outside Linux.** v0.6.0-alpha.1 published only `latest-linux.yml`; v0.6.0-alpha.2 published `latest.yml` and `latest-mac.yml` too, on unsigned builds, and no update on macOS or Windows is on record. A pre-release is never offered as an update to another pre-release, since each has its own data folder.
- **`--clobber` on a published tag.** Replacing assets under a tag that testers already installed leaves them on a build nothing tells them is replaced. A version bump is the preferred answer. Whether `--clobber` is ever acceptable is open, and when it is used, Build Acceptance G applies.

**Not yet automated**: the Homebrew cask, and upgrading the edge nodes. The cask steps below still apply. For edge nodes, the release's `edge-node-config.json` installs it on the desktop network with `install_happ`, and `edge-node/health-check.sh --manifest <release-manifest.json>` says whether a node is actually on the release it claims.

**Prerequisite**: the `KANGAROO_PAT` repository secret, a token with `contents: write` on `requests-and-offers-kangaroo-electron`: it creates the wrapper's release and pushes to its `release` branch. Without it the release still publishes and only the desktop handoff fails.

### ✅ **Manual Release (fallback)**

Not for a keyed release: upload only a webhapp packed after `scripts/release-progenitor.ts` (Manual Release Process, above). If you prefer manual release process:

- [ ] **Main Repository Release**: Create GitHub release for main repo
  ```bash
  gh release create v0.1.X --title "🚀 Requests and Offers v0.1.X - Feature Name" --notes "Initial release notes"
  ```
- [ ] **Kangaroo Submodule Release**: Create GitHub release for kangaroo submodule
  ```bash
  cd deployment/kangaroo-electron
  gh release create v0.1.X --title "v0.1.X - Feature Name" --notes "Desktop release notes"
  cd ../..
  ```
- [ ] **Upload WebHapp**: Add webhapp to main repository release
  ```bash
  gh release upload v0.1.X /path/to/requests_and_offers.webhapp --clobber
  ```

### ✅ **Desktop Build Trigger**
- [ ] **Trigger Builds**: Push to kangaroo submodule release branch triggers GitHub Actions
  ```bash
  # Create trigger commit in kangaroo submodule if needed
  cd deployment/kangaroo-electron
  echo "$(date)" > .trigger
  git add .trigger
  git commit -m "trigger: release v0.1.X build"
  git push origin release
  cd ../..
  ```
- [ ] **Monitor Builds**: Track build progress
  ```bash
  gh run list --limit 1
  gh run view [RUN_ID] --log-failed  # If builds fail
  ```

### ✅ **Build Verification**
- [ ] **All Platforms Complete**: Verify builds complete successfully
  - ✅ macOS ARM64 (Apple Silicon)
  - ✅ macOS x64 (Intel)
  - ✅ Windows
  - ✅ Linux (DEB + AppImage)
- [ ] **Asset Upload Confirmation**: Check all expected assets are uploaded
  ```bash
  gh release view v0.1.X  # alpha.1 had 10 assets and no checksums.txt, see the expected assets under Missing Release Assets
  ```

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

## 📝 Release Notes Finalization

### ✅ **Main Repository Release Notes**
- [ ] **Update Release Description**: Add comprehensive release notes including:
  - **Feature highlights** with clear descriptions
  - **Platform-specific download links** pointing to kangaroo repo
  - **Installation instructions** for each platform
  - **Technical specifications** and network information
  - **Getting started guide** for new users
- [ ] **Verify Asset Links**: Test all download links work correctly
- [ ] **Cross-Repository Links**: Ensure links between main and kangaroo repos work

### ✅ **Communication & Documentation**
- [ ] **Update README**: Reflect any new features or installation changes
- [ ] **Documentation Updates**: Update any relevant documentation
- [ ] **Community Notification**: Prepare announcement for community channels

## 🍺 Homebrew Formula Management

### ✅ **Homebrew Integration Overview**

The Requests and Offers application is distributed via Homebrew using a custom formula that automatically downloads the correct platform-specific binaries from GitHub releases.

**Repository Structure**:
- **Main Repository**: `https://github.com/happenings-community/requests-and-offers`
- **Homebrew Repository**: `https://github.com/happenings-community/homebrew-requests-and-offers` (submodule)
- **Submodule Path**: `deployment/homebrew`

### ✅ **Formula Update Process**

**Prerequisites**:
- [ ] Desktop builds completed successfully
- [ ] All GitHub release assets uploaded and verified
- [ ] Homebrew submodule initialized and up to date

**Step 1: Navigate to Homebrew Repository**
```bash
cd deployment/homebrew
```

**Step 2: Calculate SHA256 Checksums**
```bash
# Download release assets to calculate checksums
wget https://github.com/happenings-community/requests-and-offers-kangaroo-electron/releases/download/v0.2.3/requests-and-offers.happenings-community.kangaroo-electron-0.2.3-arm64.dmg
wget https://github.com/happenings-community/requests-and-offers-kangaroo-electron/releases/download/v0.2.3/requests-and-offers.happenings-community.kangaroo-electron-0.2.3-x64.dmg
wget https://github.com/happenings-community/requests-and-offers-kangaroo-electron/releases/download/v0.2.3/requests-and-offers.happenings-community.kangaroo-electron-0.2.3-setup.exe
wget https://github.com/happenings-community/requests-and-offers-kangaroo-electron/releases/download/v0.2.3/requests-and-offers.happenings-community.kangaroo-electron_0.2.3_amd64.deb
wget https://github.com/happenings-community/requests-and-offers-kangaroo-electron/releases/download/v0.2.3/requests-and-offers.happenings-community.kangaroo-electron-0.2.3.AppImage

# Calculate checksums for all binaries
sha256sum requests-and-offers.happenings-community.kangaroo-electron-0.2.3-arm64.dmg
sha256sum requests-and-offers.happenings-community.kangaroo-electron-0.2.3-x64.dmg
sha256sum requests-and-offers.happenings-community.kangaroo-electron-0.2.3-setup.exe
sha256sum requests-and-offers.happenings-community.kangaroo-electron_0.2.3_amd64.deb
sha256sum requests-and-offers.happenings-community.kangaroo-electron-0.2.3.AppImage

# Clean up downloaded files
rm requests-and-offers.happenings-community.kangaroo-electron*-0.2.3*
```

**Step 3: Update Formula Configuration**
```bash
# Edit the formula file
vim Casks/requests-and-offers.rb
```

**Required Updates**:
```ruby
cask "requests-and-offers" do
  # Update version number
  version "0.2.3"

  on_arm do
    # Update SHA256 for Apple Silicon
    sha256 "NEW_ARM64_SHA256_CHECKSUM"

    url "https://github.com/happenings-community/requests-and-offers-kangaroo-electron/releases/download/v#{version}/requests-and-offers.happenings-community.kangaroo-electron-#{version}-arm64.dmg"
  end
  on_intel do
    # Update SHA256 for Intel
    sha256 "NEW_X64_SHA256_CHECKSUM"

    url "https://github.com/happenings-community/requests-and-offers-kangaroo-electron/releases/download/v#{version}/requests-and-offers.happenings-community.kangaroo-electron-#{version}-x64.dmg"
  end

  # No other changes needed - URLs are template-based
end
```

**Step 4: Test Formula Updates**
```bash
# Test installation from local formula
brew install --build-from-source ./Casks/requests-and-offers.rb

# Verify installation works
brew list requests-and-offers
ls /usr/local/Caskroom/requests-and-offers/*/Requests\ and\ Offers.app
```

**Step 5: Commit and Push Changes**
```bash
git add Casks/requests-and-offers.rb
git commit -m "v0.2.3: Update formula with new release checksums

- Update version to 0.2.3
- Update SHA256 checksums for all binaries
- Verified installation on both ARM64 and x64 macOS"
git push origin main

# Return to main repository
cd ../..
```

**Step 6: Update Submodule Reference**
```bash
# Update submodule reference in main repository
git add deployment/homebrew
git commit -m "submodule: Update homebrew formula for v0.2.3 release"
git push origin main
```

### ✅ **Homebrew User Installation**

**For End Users**:
```bash
# Add our tap (one-time setup)
brew tap happenings-community/requests-and-offers

# Install the application. The full name is required: Homebrew 6 and later
# only load casks from other taps once trusted, and installing by full name
# trusts this cask alone.
brew install --cask happenings-community/requests-and-offers/requests-and-offers

# Launch the application
open -a "Requests and Offers"

# Upgrade to new version
brew upgrade --cask requests-and-offers

# Uninstall (if needed)
brew uninstall --cask requests-and-offers
```

**Verification Commands**:
```bash
# Check installed version
brew info requests-and-offers

# Verify installation location
ls -la "$(brew --prefix)/Caskroom/requests-and-offers"

# Check application bundle
ls -la "/usr/local/Caskroom/requests-and-offers/*/Requests and Offers.app"
```

### ✅ **Common Homebrew Issues**

**Untrusted Tap** (Homebrew 6 and later):
```bash
# Error: Refusing to load cask ... from untrusted tap happenings-community/requests-and-offers
# Solution: install by full name, which trusts this cask only
brew install --cask happenings-community/requests-and-offers/requests-and-offers
```

**App Already Exists** (previous DMG install):
```bash
# Error: It seems there is already an App at '/Applications/Requests and Offers.app'
# Solution: quit the app, then let Homebrew replace it
brew install --cask --force happenings-community/requests-and-offers/requests-and-offers
```

**Checksum Mismatch**:
```bash
# Error: SHA256 mismatch
# Solution: Recalculate checksums and update formula
sha256sum downloaded-file.dmg
# Update the sha256 value in Casks/requests-and-offers.rb
```

**Download URL Issues**:
```bash
# Error: No available file with URL
# Solution: Verify GitHub release assets exist
gh release view v0.2.3  # Check available assets
# Ensure URL pattern matches actual file names
```

**Permission Issues**:
```bash
# Error: Permission denied
# Solution: Use sudo or fix homebrew permissions
sudo chown -R $(whoami) /usr/local/Caskroom/
# Or use: brew install --cask requests-and-offers --force
```

**Architecture Detection**:
```bash
# The cask picks its dmg with on_arm / on_intel blocks, not Hardware::CPU.
# Verify which architecture the machine reports:
uname -m  # arm64 selects on_arm, x86_64 selects on_intel
```

## 🔄 Post-Release Verification

### ✅ **Download Testing**

> The launch check moved to **🔬 Build Acceptance**, which runs BEFORE the announcement. What remains here is the wider platform sweep, which happens after, because it needs other people's machines.

- [ ] **Test Downloads**: Verify downloads work from the wrapper's GitHub release page, which exists only once Production Checks step 5 has published the draft (before that, `gh release download v<VERSION> --repo happenings-community/requests-and-offers-kangaroo-electron` reads the draft)
- [ ] **Installation on the platforms not launched pre-release**: each one reaching a started conductor, reported by whoever owns that machine
- [ ] **Network Connectivity**: the two-peer discovery check is Build Acceptance E and runs before the announcement. What remains here is the same check on each platform that was not part of it.
- [ ] **Basic Functionality**: Confirm core features work in released version

### ✅ **Repository Cleanup**
- [ ] **Branch Synchronization**: Ensure main and release branches are in sync
- [ ] **Tag Verification**: Confirm git tags are properly created
- [ ] **Asset Verification**: Double-check all assets are available and working

## 🚨 Troubleshooting Common Issues

### **Authentication Issues**
```bash
# GitHub CLI authentication failures
gh auth login          # Re-authenticate
gh auth status         # Check current status
gh auth logout         # Logout and re-authenticate

# Git permission issues
git config --global credential.helper "!gh auth git-credential"
git config --global --unset credential.helper  # Reset if needed

# Repository access verification
gh repo view happenings-community/requests-and-offers
gh repo view happenings-community/requests-and-offers-kangaroo-electron
```

### **Submodule Issues**
```bash
# Submodule not initialized or out of sync
git submodule deinit -f deployment/kangaroo-electron
git submodule update --init --recursive

# Submodule in detached HEAD state
cd deployment/kangaroo-electron
git checkout main
cd ../..

# Submodule reference not updated
git add deployment/kangaroo-electron
git commit -m "submodule: Update reference"
git push origin main
```

### **Kangaroo Submodule Branch Sync Issues**
```bash
# If kangaroo release branch has commits ahead of main
cd deployment/kangaroo-electron
git checkout main
git merge release --no-edit
git push origin main

# Reset kangaroo release branch to match main
git checkout release
git reset --hard main
git push --force-with-lease origin release
cd ../..

# Main repo: if main has drifted behind dev (should not happen in normal flow)
git checkout dev
git pull origin dev
git checkout main
git merge dev --no-edit
git push origin main
```

### **Missing GitHub Release**
```bash
# Create missing release before builds
gh release create v0.2.3 --title "Release Title" --notes "Release notes"

# Check if release exists
gh release view v0.2.3

# List all releases
gh release list --limit 10
```

### **Build Failures**
```bash
# Check build logs
gh run list --limit 5
gh run view [RUN_ID] --log-failed

# Monitor running builds
gh run watch [RUN_ID]

# Common fixes:
# 1. Ensure release exists on GitHub
# 2. Check webhapp file is in pouch/ directory
# 3. Verify version consistency across files
# 4. Confirm submodule reference is updated
```

### **Asset Upload Issues**

#### **Checksum Calculation Errors**
```bash
# Recalculate checksums for Homebrew formula
cd deployment/homebrew

# Download assets to verify checksums
wget https://github.com/happenings-community/requests-and-offers-kangaroo-electron/releases/download/v0.2.3/requests-and-offers.happenings-community.kangaroo-electron-0.2.3-arm64.dmg

# Calculate correct checksums
sha256sum requests-and-offers.happenings-community.kangaroo-electron-0.2.3-arm64.dmg

# Update formula with correct checksums
vim Casks/requests-and-offers.rb
```

#### **Missing Release Assets**
```bash
# Check what assets are uploaded
gh release view v0.2.3 --json assets

# Expected assets, as published for v0.6.0-alpha.1 (verified against the live releases):
# Main repository, 4 with this release chain (2 before it):
# - requests_and_offers.webhapp  (desktop; keyed since #601, so not for Moss groups)
# - requests_and_offers.happ     (for edge node operators)
# - release-manifest.json        (added by release.yml)
# - edge-node-config.json        (added by release.yml: Holo Edge Node config on the desktop network)
# Wrapper repository, 10 assets, and no checksums.txt:
# - requests-and-offers.happenings-community.kangaroo-electron-<version>-arm64.dmg
# - requests-and-offers.happenings-community.kangaroo-electron-<version>-x64.dmg
# - requests-and-offers.happenings-community.kangaroo-electron-<version>-setup.exe
# - requests-and-offers.happenings-community.kangaroo-electron-<version>.AppImage
# - requests-and-offers.happenings-community.kangaroo-electron_<version>_amd64.deb
# - requests-and-offers.happenings-community.kangaroo-electron.exe  (no version in its name)
# - holochain-v<holochain-version>-requests-a.exe
# - lair-keystore-requests-a.exe
# - elevate.exe
# - latest-linux.yml  (the only auto-update metadata file, see the decisions below)

# Re-trigger builds if assets missing
cd deployment/kangaroo-electron
git commit --allow-empty -m "trigger: rebuild v0.2.3"
git push origin release
```

### **Template Population Issues**
```bash
# Release notes template variables not replaced
# Check template file exists
ls -la documentation/templates/release-notes-template.md

# Verify variable replacement
sed -n 's/{[^}]*}/VAR/gp' /tmp/release-notes-v0.2.3.md

# Manual template population example
cp documentation/templates/release-notes-template.md /tmp/release-notes-v0.2.3.md
sed -i 's/{VERSION}/0.2.3/g' /tmp/release-notes-v0.2.3.md
sed -i 's/{RELEASE_DATE}/2025-12-18/g' /tmp/release-notes-v0.2.3.md
```

### **Version Mismatch Issues**
```bash
# Check version consistency across files
grep -r "0.2.3" --include="*.json" --include="*.ts" --include="*.yaml" .

# Common version files to check:
# - package.json (root and ui/)
# - kangaroo.config.ts
# - dnas/requests_and_offers/dna.yaml
# - deployment/homebrew/Casks/requests-and-offers.rb

# Update inconsistent versions
find . -name "*.json" -exec sed -i 's/0.2.2/0.2.3/g' {} \;
find . -name "*.ts" -exec sed -i 's/0.2.2/0.2.3/g' {} \;
```

### **Network and Connectivity Issues**
```bash
# Test GitHub connectivity
gh auth status
curl -I https://api.github.com

# Test repository access
git ls-remote origin main
git fetch origin

# Submodule connectivity issues
git submodule sync
git submodule update --init --recursive
```

### **Environment Variable Issues**
```bash
# Check environment variables for build
echo $VITE_MOCK_BUTTONS_ENABLED
echo $VITE_PEERS_DISPLAY_ENABLED

# Verify .env file exists and is correct
cat .env

# Test environment affects build
bun package  # Should build without dev features in production mode
```


## 📊 Release Metrics

Track these metrics for release process improvement:

- **⏱️ Total Release Time**: Target <30 minutes end-to-end
- **🔄 Build Retry Count**: Target 0 retries needed
- **✅ Success Rate**: Target 100% successful releases
- **🐛 Issues Found**: Track common failure modes for process improvement

### **Performance Benchmarks (v0.1.9 Achieved)**
- **Total Release Time**: ~2.5 hours (including issue resolution)
- **Build Retry Count**: 1 retry (for macOS upload fixes)
- **Success Rate**: 100% (5/5 platforms)
- **Platform Build Times**:
  - macOS ARM64: 1m46s
  - macOS x64: 3m2s
  - Windows x64: 2m54s
  - Linux x64: ~4m (includes post-install scripts)

## 🎯 Success Criteria

A successful release includes:

- ✅ All platform builds complete successfully (5 installers: macOS ARM64/x64, Windows, Linux DEB/AppImage)
- ✅ All assets uploaded and downloadable
- ✅ Release notes complete and accurate with working links
- ✅ Download links tested and working for all platforms
- ✅ Branches synchronized between repositories (main + release)
- ✅ Homebrew formula updated with correct checksums
- ✅ Basic functionality verified in released app
- ✅ Cross-platform installation methods available (GitHub + Homebrew)

### **Release Process Evolution**
- **v0.1.8**: 2/5 platforms (40% success) - Linux only
- **v0.1.9**: 5/5 platforms (100% success) - Complete cross-platform support

### **Continuous Improvement Areas**
- **CI/CD Reliability**: Manual upload strategy more robust than electron-builder auto-publishing
- **Asset Upload Strategy**: Wildcard patterns eliminate filename mismatch failures
- **Cross-Repository Coordination**: Established workflow for main repo + kangaroo + homebrew synchronization
- **Documentation Quality**: Enhanced troubleshooting patterns for common failure modes

---

**Next:** Use this checklist for every release to ensure consistency and reliability. Update the checklist based on lessons learned from each release.

## 🔧 Kangaroo CI/CD Process Details

### **Repository Structure**
- **Main Repository**: `https://github.com/happenings-community/requests-and-offers`
- **Kangaroo Repository**: `https://github.com/happenings-community/requests-and-offers-kangaroo-electron` (submodule)
- **Submodule Path**: `deployment/kangaroo-electron`

### **CI/CD Trigger Mechanism**
- **Trigger**: Any commit to `release` branch in kangaroo repository
- **⚠️ PREREQUISITE**: A GitHub release for the target version MUST exist before pushing to `release` branch. CI uploads artifacts to this release — missing release = failed uploads.
- **Required Files**:
  - `pouch/requests_and_offers.webhapp` (the webapp package)
  - Proper version in `package.json` and `kangaroo.config.ts`
- **Build Platforms**: Windows x64, macOS ARM64, macOS x64, Linux x64
- **Expected Assets**: 10 files per release as of v0.6.0-alpha.1 (5 installers plus the Windows helper binaries and `latest-linux.yml`), and no `checksums.txt`. The full list is under **Missing Release Assets**.

### **Critical Integration Points**

1. **WebHapp Transfer**: Main → Kangaroo
   ```bash
   # From main repo root
   cp workdir/requests_and_offers.webhapp deployment/kangaroo-electron/pouch/
   ```

2. **Version Synchronization**:
   - Main `package.json` version must match Kangaroo `package.json`
   - Kangaroo `kangaroo.config.ts` version must match both
   - All three must be updated for consistent release

3. **Cross-Repository Linking**:
   - Main release notes link to Kangaroo release assets
   - Kangaroo release links back to main repository
   - Both repositories should reference each other

### **Common Failure Points**

❌ **Missing GitHub Release Before CI/CD Push**
- **Symptom**: Builds complete but upload step fails with `release not found` (Ubuntu typically fails first)
- **Fix**: Create the GitHub release BEFORE pushing to the `release` branch: `gh release create v0.X.Y --title "..." --notes "..."`
- **Recovery**: Create the release, then re-trigger with `git commit --allow-empty -m "trigger: rebuild vX.Y.Z" && git push origin release`

❌ **Missing WebHapp in Pouch**
- **Symptom**: CI/CD runs but produces empty/broken builds
- **Fix**: Ensure fresh webhapp is copied to `deployment/kangaroo-electron/pouch/`

❌ **Version Mismatch**
- **Symptom**: Builds tagged with wrong version number
- **Fix**: Synchronize all version files before triggering builds

❌ **No GitHub Actions Triggered**
- **Symptom**: Push to release branch but no CI/CD runs
- **Fix**: Ensure proper commit with webhapp changes exists

## 📱 Cross-Platform Asset Verification

### **Expected File Structure**
For each release, the wrapper repository publishes these installers (names as of v0.6.0-alpha.1), plus the helper assets listed under **Missing Release Assets**:
```
requests-and-offers.happenings-community.kangaroo-electron-{version}-arm64.dmg    # macOS Apple Silicon
requests-and-offers.happenings-community.kangaroo-electron-{version}-x64.dmg      # macOS Intel
requests-and-offers.happenings-community.kangaroo-electron-{version}-setup.exe    # Windows
requests-and-offers.happenings-community.kangaroo-electron_{version}_amd64.deb    # Linux (Debian/Ubuntu)
requests-and-offers.happenings-community.kangaroo-electron-{version}.AppImage     # Linux (Universal portable)
```
There is no `checksums.txt`. The Homebrew checksums are computed by hand from the downloaded dmgs.

### **Download Link Format**
Standard GitHub release download URLs:
```
https://github.com/happenings-community/requests-and-offers-kangaroo-electron/releases/download/v{version}/<asset name from the list above>

# Examples (v0.6.0-alpha.1):
# macOS ARM64: requests-and-offers.happenings-community.kangaroo-electron-0.6.0-alpha.1-arm64.dmg
# macOS x64:  requests-and-offers.happenings-community.kangaroo-electron-0.6.0-alpha.1-x64.dmg
# Windows:   requests-and-offers.happenings-community.kangaroo-electron-0.6.0-alpha.1-setup.exe
# Linux DEB: requests-and-offers.happenings-community.kangaroo-electron_0.6.0-alpha.1_amd64.deb
# Linux AppImage: requests-and-offers.happenings-community.kangaroo-electron-0.6.0-alpha.1.AppImage
```

### **Asset Size Expectations**
Sizes of the v0.6.0-alpha.1 assets, for spotting a truncated upload:
- **macOS DMG**: about 137 MB (arm64) and 142 MB (x64)
- **Windows setup.exe**: about 107 MB
- **Linux DEB**: about 115 MB
- **Linux AppImage**: about 148 MB
