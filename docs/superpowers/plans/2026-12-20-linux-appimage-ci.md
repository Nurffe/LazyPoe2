# Linux AppImage pipeline Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use the `subagent-driven-development` or `executing-plans` skill to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every push to `linux-port` on `Nurffe/LazyPoe2` builds and tests the Linux app on GitHub Actions and produces an AppImage artifact. A `linux-v*` tag publishes that AppImage as a GitHub release in the fork.

**Architecture:** One new workflow, `.github/workflows/linux-appimage.yml`, which exists only on the port branches. A Tauri platform config, `src-tauri/tauri.linux.conf.json`, is merged automatically on Linux builds only. It switches the bundle target to `appimage` and turns off updater artifacts, which would otherwise need upstream's signing key. Windows builds and upstream's workflows stay as they are.

**Tech Stack:** GitHub Actions (ubuntu-24.04), Tauri 2 CLI bundler (linuxdeploy AppImage), Node 22, Rust stable, xvfb.

**Spec:** none; the user's request on 2026-12-20: "a pipeline that builds linux-port and creates an AppImage that can be used to install it on Linux". Port design: `docs/superpowers/specs/2026-12-16-linux-port-design.md`.

## Global Constraints

- Branch `linux-appimage-ci` is made from `origin/linux-port` (5058a0f) and merged into `linux-port` when it is green. Fork `main` stays an exact mirror of upstream, so no workflow is added there.
- Only the files listed in the tasks change. No Rust or Vue source changes. `--no-bundle` builds (PKGBUILD) are untouched.
- The workflow needs no repository secrets. Permissions are `contents: read`, and the release job alone gets `contents: write`.
- Action versions follow upstream's `ci.yml` (`actions/checkout@v4`, `actions/setup-node@v4`, node 22, `cache: npm`). The only new third-party actions are `Swatinem/rust-cache@v2` and `actions/upload-artifact@v4`.
- Triggers: `push` to `linux-port` and `linux-appimage-ci`, `pull_request` into `linux-port`, and `push` of tags `linux-v*`. There is no `workflow_dispatch`: a dispatch only works from the default branch, which is the upstream mirror.
- Tag scheme: `linux-v<upstream version>-<n>` (for example `linux-v0.3.15-1`). This keeps clear of upstream's `v*` tags, which are fetched into the clone.
- Never push without the user's confirmation, and that includes test tags.

## Review Focus

1. **Bundled WebKitGTK differs from the desktop's.** The AppImage bundles the runner's webkit2gtk-4.1 (Ubuntu 24.04), while the port's compositing workarounds (`main.rs`) were verified on CachyOS WebKitGTK 2.54. Transparent overlay and labels must still render. The workflow logs the bundled `libwebkit2gtk` version (Task 2), and checkpoint 3 checks transparency in the game.
2. **EGL/Mesa clash on a rolling distro.** Tauri AppImages on Arch-based systems can start with a white or blank window, or fail with `EGL_BAD_PARAMETER`, because of bundled graphics or Wayland libraries. The AppImage must start on pinguluola from a plain `./LazyPoe2_*.AppImage`. Checkpoint 2 checks this. If it fails, the fix is an `excludelist`/env change in Task 1's config, not a source change.
3. **Autostart points at the temporary mount.** `tauri-plugin-autostart` may register `/tmp/.mount_*/…` instead of `$APPIMAGE`. After turning "start with the system" on, `~/.config/autostart/*.desktop` must name the `.AppImage` path. Checkpoint 5 checks this. If it is wrong, it is recorded as a follow-up and not fixed in this plan.
4. **Updater artifacts break the build.** `createUpdaterArtifacts: true` without `TAURI_SIGNING_PRIVATE_KEY` makes `tauri build` fail. The Linux config turns them off. Task 1 is green only if the build passes with no secrets set.
5. **A release built from the wrong commit.** The tag job must build the tagged commit and attach exactly one `.AppImage` plus its `.sha256`. Task 3 checks this by downloading the asset and running `sha256sum -c`.

---

### Task 1: Linux bundle config and build workflow

**Files:**
- Create: `src-tauri/tauri.linux.conf.json`
- Create: `.github/workflows/linux-appimage.yml`

**Produces:** workflow `Linux AppImage`, job `build`, artifact `LazyPoe2-linux-appimage` containing `LazyPoe2_<version>_amd64.AppImage`.

- [ ] **Step 1: `tauri.linux.conf.json`**: `{"bundle": {"targets": ["appimage"], "createUpdaterArtifacts": false}}`. Tauri merges it over `tauri.conf.json` on Linux only.
- [ ] **Step 2: Workflow job `build`** (`runs-on: ubuntu-24.04`). Steps, in this order:
  1. Checkout.
  2. Install with apt: `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf libxdo-dev xvfb file`.
  3. setup-node 22 with npm cache, then `Swatinem/rust-cache@v2` (`workspaces: src-tauri`).
  4. `npm ci`, `npm test`.
  5. `cargo test --manifest-path src-tauri/Cargo.toml --locked`.
  6. `npm run tauri build`.
  7. Upload `src-tauri/target/release/bundle/appimage/*.AppImage` with `if-no-files-found: error`.
- [ ] **Step 3: Lint locally:** `actionlint .github/workflows/linux-appimage.yml` (binary downloaded into the scratch dir), then `node -e 'JSON.parse(require("fs").readFileSync("src-tauri/tauri.linux.conf.json"))'`. Expected: no output, exit 0.
- [ ] **Step 4: Commit:** "Linux: AppImage bundle config and build workflow".
- [ ] **Step 5: Push `linux-appimage-ci`** (after the user confirms). The run `Linux AppImage` / `build` turns green. Download the artifact through the API: `file *.AppImage` reports `ELF 64-bit LSB executable, x86-64`, and the size is over 50 MB.

### Task 2: Smoke-run the AppImage in CI

**Files:** Modify `.github/workflows/linux-appimage.yml` (job `build`, after the bundle step).

- [ ] **Step 1: Bundled WebKit version (Review Focus 1):** step `Bundled WebKit` runs `--appimage-extract` into `$RUNNER_TEMP/appdir`, then `ls $RUNNER_TEMP/appdir/usr/lib | grep -i webkit2gtk`. That step fails if nothing matches.
- [ ] **Step 2: Start-up smoke:** `timeout 15 xvfb-run -a ./LazyPoe2_*.AppImage --appimage-extract-and-run > run.log 2>&1 || true`, then fail the job if `grep -i -E 'panicked|error while loading shared libraries|EGL_BAD'` matches `run.log`. Always print `run.log`.
- [ ] **Step 3: Prove the check bites:** on a throwaway local commit, point the smoke at a missing binary path and confirm in the run that the step fails. Drop that commit without pushing it to `linux-port`.
- [ ] **Step 4: Commit:** "Linux CI: start the AppImage under xvfb and log the bundled WebKit". Push. Green, and the log shows the WebKit library name.

### Task 3: Release on `linux-v*` tags

**Files:** Modify `.github/workflows/linux-appimage.yml` (new job `release`).

- [ ] **Step 1: Job `release`**: `needs: build`, `if: startsWith(github.ref, 'refs/tags/linux-v')`, `permissions: contents: write`.
  1. Download the artifact.
  2. `sha256sum LazyPoe2_*.AppImage > LazyPoe2_*.AppImage.sha256`.
  3. `gh release create "$GITHUB_REF_NAME" *.AppImage *.sha256 --repo "$GITHUB_REPOSITORY" --title "LazyPoe2 Linux $GITHUB_REF_NAME" --prerelease --notes-file -`. The notes are a heredoc with install steps:
     - `chmod +x LazyPoe2_*.AppImage`, then run it.
     - Needs an X11/XWayland session. On KDE Wayland, XWayland is used automatically.
     - Update: download the new one and replace the file.
     - Verify: `sha256sum -c LazyPoe2_*.AppImage.sha256`.
     - Built from commit `$GITHUB_SHA`.
- [ ] **Step 2: Lint:** `actionlint` → no output.
- [ ] **Step 3: Commit:** "Linux CI: publish the AppImage on linux-v tags".
- [ ] **Step 4: Test tag (Review Focus 5),** after the user confirms: push the tag `linux-v0.3.15-0` on this commit. The release exists with exactly two assets, and `gh release download` followed by `sha256sum -c` gives `OK`. The release body names the tagged commit. After the user confirms again, delete the test release and tag.

### Task 4: Land on `linux-port`

- [ ] **Step 1:** Whole-branch review (`ponytail-review`) of `git diff origin/linux-port..linux-appimage-ci`.
- [ ] **Step 2:** `git switch linux-port && git merge --ff-only linux-appimage-ci`. After the user confirms, push. The push run on `linux-port` is green.
- [ ] **Step 3:** Rebase or merge the sync branch (`linux-port-sync-0.3.28`) onto this, so the 0.3.28 sync is built by the pipeline from its first push.

### Task 5: Checkpoint on pinguluola (user)

- [ ] 1. Download the `linux-v0.3.15-1` asset, check it with `sha256sum -c`, then `chmod +x` it.
- [ ] 2. `./LazyPoe2_*.AppImage` starts; there is a tray icon and the main window draws (Review Focus 2).
- [ ] 3. With PoE2 under Proton: the overlay is transparent and above the game, price check works, and screen-read labels are drawn (Review Focus 1).
- [ ] 4. Running the AppImage while the pacman-installed `lazypoe2` is already running: single-instance keeps just one running.
- [ ] 5. Options → start with the system: `grep Exec ~/.config/autostart/*.desktop` shows the `.AppImage` path (Review Focus 3).
