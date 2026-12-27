# Miroar

Watch the screen of a **host** from a **client**, on the local network, with low latency and high fidelity: sharp text (HEVC 4:4:4), 10 bits, up to 4K at 165 frames per second.

The host is a Windows computer with an NVIDIA card today; AMD and Intel cards are supported experimentally (other systems will be looked at later). The client will be multi-platform: macOS for the MVP, then Windows and Linux, maybe iOS and Android.

Miroar is for **watching**, not for controlling: no keyboard, mouse or gamepad input goes from the client to the host. The original use case: a gaming host that streams a 3840 × 1080 ultrawide desktop, shown on the bottom half of a Samsung Odyssey Ark 2 (4K, 165 Hz) plugged into a Mac mini M4 (the client).

**To install and use Miroar, read the [user guide](docs/user-guide.md)** ([en français](docs/user-guide.fr.md)). This README is about how Miroar is built.

## Contents

- [Architecture](#architecture)
- [Stream format](#stream-format)
- [Updates](#updates)
- [Releases](#releases)
- [Plan](#plan)
- [Development](#development)
- [Conventions](#conventions)

## Architecture

```
Windows host (Miroar app, host mode)                macOS client (Miroar app)
┌──────────────────────────────────┐               ┌──────────────────────────────────────────┐
│ DXGI capture  ──► NVENC HEVC     │   UDP + FEC   │ Receive   ──► Reassembly  ──► Decode     │
│ (GPU texture)     4:4:4 10 bits  │ ────────────► │ (encrypted)   + FEC            VideoToolbox│
│                                  │               │                                   │      │
│ WASAPI audio (loopback) ─────────┼──────────────►│ CoreAudio audio      Metal render ◄┘      │
│                                  │   TCP         │                      native window        │
│ Control channel (pairing,        │ ◄───────────► │ Client core     ◄──► Tauri + Vue 3 app    │
│ format, keyframe, stats, logs)   │               │ (miroar-client-core)  (hosts, settings)   │
└──────────────────────────────────┘               └──────────────────────────────────────────┘
```

One repository, one Cargo workspace:

| Folder | Crate | Role |
|---|---|---|
| `protocol/` | `miroar-protocol` | What the server and the client share: video format and negotiation, packet header, frame splitting, FEC, encryption, control messages. No dependency on a system. |
| `logging/` | `miroar-logging` | The logs, shared by the server and the client: readable lines (local time, level, module), one file per day, history read back for the Logs page. |
| `update/` | `miroar-update` | The app updates, on every system: GitHub Releases, SHA-256 checksums, program replacement. |
| `server/` | `miroar-server` | The server, on the Windows host: screen capture, NVENC encoding (AMF and Quick Sync: experimental), audio, UDP send, control channel, and the host service the app runs (settings changed while running, status). |
| `client-core/` | `miroar-client-core` | The client core: connection, receive, VideoToolbox decode, Metal render in a native window, audio, statistics. It does not know Tauri: a native UI (SwiftUI) could reuse it. |
| `app/` | `miroar` (in `app/src-tauri/`) | The app, one per system: Tauri 2, Vue 3, TypeScript, Naive UI, French or English. **Host mode** (Windows): runs the server from the notification area, with its status, the pairing code, its settings, its logs and a hardware check. **Client mode** (macOS): host list and pairing, stream settings, statistics, client and host logs. Updates and release notes in both. |
| `locales/` | | UI text, in French and English. |
| `site/` | | The presentation website, in English and French: Vite, Vue 3, prerendered, served by GitHub Pages (see [Website](#website)). |

Choices that matter:

- **Video never goes through the WebView.** From the socket to the screen, everything stays in native Rust: the WebView only shows the UI. The stream is shown in a separate native window, with a `CAMetalLayer`.
- **Zero-copy when the system allows it**: the texture captured by DXGI goes as is to NVENC; the frame decoded by VideoToolbox (an `IOSurface`) goes as is to Metal.
- **UDP with forward error correction (FEC)** rather than retransmission: a loss is repaired without waiting for a round trip. If it cannot be repaired, the client reports the lost frames: NVENC stops referencing them (reference frame invalidation) and the next frame repairs the picture; the other encoders send a keyframe.
- **Host display choice**: the stream start carries the host's displays (monitor name, resolution, refresh rate, primary, HDR, supported GPU). The client remembers them per host and the user picks one on the host's card; the request names it by the monitor's device path, which survives restarts and rearrangements. An unplugged display falls back to the host's default one (`display` in the host settings file, `host.toml`). Picking another display while watching restarts the stream on it.
- **Stream window** in three modes: classic window, window without title bar (only the host's picture is visible, to place a 3840 × 1080 stream on half a screen) and fullscreen.
- **Picture scaling**, chosen in the settings: fit (whole, black bars; the window keeps the stream's proportions), fill (edges cut off), stretch, integer (each stream pixel becomes a whole number of screen pixels, nearest filtering) and 1:1. The drawable keeps the stream's pixels; the window places the Metal layer inside its content (`placement::image_rect`) on every resize, fullscreen change or move to a display of another density.
- **Side bars of a game**: the host looks for them on the captured desktop, where black is exact, with a light compute pass run after the frame has left for the encoder (`server/src/windows/side_scan.hlsl`). Plain, tested logic decides when they are hidden (`server/src/side_bars.rs`) and tells the client, which only narrows its window: the Metal layer keeps the whole picture, so the stream itself never changes (`client-core/src/macos/stage.rs`).
- **The host's windows without its desktop**: when the client asks, each frame carries where the host's windows and pointer are (`protocol/src/layout.rs`), at the head of its data: losing one never leaves the mask late, and the video stays the same. Windows tells where the windows are now, while the captured image is slightly older: their positions are dated and the ones of the image's moment are sent (`server/src/desktop_layout.rs`, read by `server/src/windows/window_list.rs`, every millisecond while one moves). How long Windows takes between reading them and showing the image is learnt from the image itself (`server/src/compose_delay.rs`), and a moving window is cut down to what it covered around that moment. The system's surfaces (Start, quick settings, tooltips) are often larger than what they draw: the elements that assistive technologies read tell the rest (`server/src/surface_outline.rs`, `server/src/windows/surfaces.rs`). Each window is sent without its border, through which the desktop shows. The client can adjust these cuts while the stream plays (`protocol/src/desktop_tuning.rs`). It draws only these parts of the picture (`client-core/src/macos/host_windows.rs`) in a see-through window, which ignores the pointer outside them (`client-core/src/macos/desktop.rs`).
- **Maximum resolution**: the client asks for a size limit, `0 × 0` meaning native. The host reduces a larger display to fit in it, keeping its proportions (never enlarged), in the conversion shader: each stream pixel averages up to 4 × 4 desktop pixels over its footprint. Native still never exceeds what the client's decoder can take.
- **Discovery on the local network (mDNS)**: the server announces `_miroar._tcp` with its id, name and protocol version; the client lists the hosts it hears and adds them in one click. The announcement is only a hint, anyone on the network can send one: a paired host unreachable at its saved address is tried at the address announced with its id, without ever starting a pairing there, and its entry moves only once it has authenticated with the pairing secret.
- **Commands for other apps**: `miroar watch HOST`, `locate`, `stop`, `status` and `hosts` (`app/src-tauri/src/cli.rs`) reach the running client app over 127.0.0.1 (`client-core/src/local_api.rs`). Its port and a random token are in `api.json`, next to `client.json`, readable by the user only. `watch` starts the app first when needed (through `open` on macOS, so that the Local Network permission is asked for Miroar). The session lives in the app's core, not in the window: closing the window keeps the stream, and the window follows the session through events.
- **Local network first.** Remote access will go through a VPN (WireGuard, Tailscale…): Miroar does not traverse NATs itself, but the protocol does not assume a local network (encryption, no broadcast required).
- **Protected content (DRM)**: it shows as black in the capture, as in Sunshine or OBS. Miroar does not work around it.

## Stream format

| Setting | Target | Fallback |
|---|---|---|
| Codec | HEVC (H.265) | |
| Chroma | 4:4:4 (sharp text) | 4:2:0 |
| Bit depth | 10 bits | 8 bits |
| Resolution | the host display's (native) by default, up to 3840 × 2160 targeted | reduced by the host, keeping the aspect ratio, to a chosen maximum or to what the decoder handles |
| Frame rate | up to 165 fps | reduced to what the decoder handles |
| Bitrate | 300 to 800 Mbit/s (near lossless) | adjustable from 20 to 1000 Mbit/s |
| HDR | HDR10 (PQ, BT.2020, 10 bits), when Windows shows the host display in HDR | SDR (BT.709) |
| Sound | uncompressed 16-bit PCM, 48 kHz stereo, in 5 ms packets, each sent twice (about 3 Mbit/s) | off in the settings |

The top target is 4K at 165 fps in 4:4:4 10 bits; a less powerful client gets a stream it can decode. The client announces its decoder's capabilities, and the server brings the requested format within those limits (`protocol/src/capabilities.rs`).

- **HDR**: the client asks for it (setting "HDR", 10 bits only) and gets it only if the host display is in HDR in Windows; otherwise the stream stays SDR. The client hands the PQ picture to macOS as is, with an announced peak (1000 nits by default, adjustable in the settings): highlights up to the client display's peak are shown as they are.
- **Sound**: captured on the host by WASAPI in loopback (what goes to the default output), played by CoreAudio. The client's jitter buffer follows the measured network jitter and corrects the drift between the two clocks.

## Updates

Like Baskul: the app looks for a new version of its channel (stable, beta or alpha, picked in Settings > General, that of the installed version by default; see [Releases](#releases)) among the repository's [releases](https://github.com/StarbreakersNet/miroar/releases) 30 seconds after it starts, then every six hours. The archive for its system (`Miroar-Windows.zip`, `Miroar-macOS.zip`) is downloaded in the background with `curl` and checked: size, then SHA-256 checksum from the `SHA256SUMS` file published by `release`. An archive without its checksum, or from anywhere but this repository's releases, is never installed; downloads only follow HTTPS. The GitHub API is called without an account: the repository must stay public.

- **Client**: the ready version installs with "Restart to install" (Settings > General, or the button under the menu), otherwise when Miroar closes. On macOS, `Miroar.app` is replaced in place. The Updates card shows the release notes of the coming version, otherwise those of the installed one, in the app's language, or in English when they are not translated. Both come from the GitHub release: the answer of the check already holds the installed version's, so there is no request of their own. They are kept in the cache folder, saved with the download so that the new version shows them from its first start. The changelogs built into the app only stand in for them when nothing was fetched yet.
- **Host**: the ready version installs on its own as soon as no client is watching (unless "Install updates automatically" is off in the settings), and Miroar restarts in the notification area. A client that arrives during the install is refused as if the host were busy. Only `miroar.exe` is replaced, also when the installer put it there: the app then corrects its version in the list of installed apps (`host/installation.rs`). The settings are in `%APPDATA%\Miroar`.
- **From the client**: a client that watches the host sees the host's update state (control message `hostUpdate`, sent only to a client whose `hello` says it follows it) and can ask the host to look for a version or install the ready one (`checkHostUpdate`, `installHostUpdate`, only to a host that sent `hostUpdate`). The host installs while still watched and restarts; the client waits for it and watches it again. "Update both" installs the client once the host is gone, and the new client (`--resume ADDRESS`) does the waiting. Older hosts and clients never see these messages, and both sides now ignore message types they do not know.
- **Channel**: a change drops the version found on the previous channel and starts a check; the host waits two more minutes before installing on its own. A version newer than the channel's latest stays installed until the channel passes it, unless the user clicks "Go back to … now" (never below 0.11.0). When the client has a version that the watched host's channel does not give, "Update the host" first moves the host to the client's channel (`followChannel`), then installs.
- **Development builds** (`cargo run`, `yarn tauri dev`): never updated.

## Releases

Versions follow [Semantic Versioning](https://semver.org/). The server and the client share one version number (`version` in `[workspace.package]` of `Cargo.toml`), that `release` computes: nobody writes it.

User-facing changes are listed under `## [Unreleased]` in [`CHANGELOG.md`](CHANGELOG.md) ([Keep a Changelog](https://keepachangelog.com/) format) by the PR that makes them, and translated in [`CHANGELOG.fr.md`](CHANGELOG.fr.md), which starts after 0.10.8. `checks` refuses a line missing on one side. Tooling, CI or dev dependency changes are not listed. This section always describes the difference with the latest stable: a PR that changes or drops something only published in beta edits or deletes its line, and a bug that only existed in a beta has none.

### Channels

| Channel | What it is | Published from | Number |
|---|---|---|---|
| **stable** | What was tried in beta | `main`, or a `fix/…` branch for an urgent fix | `0.12.0` |
| **beta** | The state of `main`, to try | `main` | `0.12.0-beta.2` |
| **alpha** | A risky idea, not merged yet | the branch of that idea | `0.12.0-alpha.1` |

A beta gets the stables too, and an alpha gets everything newer: the app takes the highest version its channel accepts, in SemVer order (alpha, beta, then stable).

### Publishing

Run `release` (Actions tab → release → Run workflow) on the branch to publish, with three fields:

- **Channel**: `beta` by default. The branch each one is published from is in the table above, any other is refused;
- **Version bump**: `patch`, `minor` or `major`, the type of the changes, counted from the latest stable. The largest type of a cycle wins: after `0.11.1-beta.1`, a minor beta is `0.12.0-beta.1`, and what follows stays in `0.12.0`;
- **Dry run**: shows the number, the notes and what was merged since the latest beta, and publishes nothing.

The steps shared by every StarbreakersNet app live in [`release-workflows`](https://github.com/StarbreakersNet/release-workflows), called at a fixed version that Dependabot proposes to update; [`.github/release.json`](.github/release.json) lists the files that Miroar publishes. They compute the number from the tags, refuse what must not be published (nothing under `Unreleased`, the wrong branch) and write the notes. `release` then runs `checks` and `build` with full optimizations, and what follows depends on the channel:

- **Beta or alpha**: published once the `release-approvers` team approves the run (**Review deployments** on its page), with no commit and no PR: the number is only written during the build. The notes start with what is new since the previous one, found by comparing `Unreleased` with the changelog of its tag, then list everything since the latest stable. To withdraw one, delete its release and keep its tag.
- **Stable**: nothing is published yet. `release` opens a version PR labeled `release`, with the number and the dated changelogs, only if the checks and the build succeeded. It asks the `release-approvers` team for a review, which the merge needs. **Merging this PR publishes the files already built; closing it publishes nothing.** The notes can be edited in the PR before the merge, without building again: the app shows those of the published release. The PR needs Settings > Actions > General > "Allow GitHub Actions to create and approve pull requests".
- **Urgent fix** while `main` holds changes that are not ready: start a `fix/…` branch from the latest stable tag, with the fix and its changelog line, open its PR, then run `release` on this branch (channel `stable`). The version commit and the label join this PR, whose merge publishes the fix without the rest of `main`. When it conflicts with `main` in the changelogs, keep both: the lines of `main` under `Unreleased`, then the new dated section.

Publishing means a GitHub Release with the two archives that the updates download, the two files of a [first install](#first-install), `SHA256SUMS` and the notes, which the app shows before installing the update: in English, with the French ones folded below. Pushing a tag by hand publishes nothing.

What to know about a version PR:

- **It publishes what it contains**, not `main` at the time of the merge: a PR merged in between waits for the next version. To include it, run `release` again: a new version PR replaces the first one. A changelog line that git then leaves in the published section goes back under `Unreleased` at the next release, on its own.
- **Its checks and its build ran before it was opened**, which its `release` status says with a link to them. GitHub does not start `checks` on a PR opened by a workflow, and offers to approve the run: there is no need to.
- **The files wait as an artifact of the `release` run**, named after the content of the version commit, changelogs aside: the merge only takes the one of the content it publishes, built by `release` on this repository, and checks its `SHA256SUMS`. Nothing is on the releases page and the app offers nothing, but like those of any test build, a signed-in GitHub user can download them from the run. When something else than the changelogs changed in the PR, or when they expired (90 days by default), the merge builds again.
- **If publishing fails after the merge**, open the run (Actions tab → main, named "Release") and choose "Re-run failed jobs": same commit, same number. If the code has to be fixed, merge the fix, then run `release` again: the number was not used, a new version PR takes it with all its notes.
- Only a PR merged from a branch of this repository, with the `release` label and its version commit, publishes something.

## Plan

1. ✅ **Foundations**: repository, workspace, Tauri + Vue 3 + Naive UI app, CI.
2. ✅ **Picture**: DXGI capture + NVENC HEVC 4:4:4 → UDP with FEC → VideoToolbox decode, Metal render, window with or without title bar, fullscreen.
3. ✅ **Sound and security**: WASAPI → CoreAudio audio, PIN pairing and encryption, statistics overlay.
4. **Next**: ✅ HDR, ✅ logs in the app, ✅ automatic updates, ✅ mDNS discovery, ✅ pairing secrets sealed with DPAPI on the host, ✅ host app in the notification area; to do: virtual display matching the client, adaptive bitrate, Opus for remote access, pairing secrets in the macOS Keychain (a file readable by its owner only today), client mode in the Windows app.

Ideas noted for later:
- **Intra-refresh** (refreshing the picture in bands instead of keyframes): set aside for now. VideoToolbox handles it poorly in 4:4:4, and it brings nothing while the network loses nothing.

## Development

### Requirements

- [Rust](https://rustup.rs) (2024 edition): rustup installs the version pinned in [`rust-toolchain.toml`](rust-toolchain.toml) by itself. The CI uses the same one, and Dependabot opens a PR when a new version comes out.
- [Node.js](https://nodejs.org) LTS (26) and Corepack, which provides the Yarn version pinned in `app/package.json`: `npm install --global corepack` then `corepack enable` (Node 25 and later no longer ship it).
- **macOS client**: Xcode Command Line Tools.
- **Windows host**: an NVIDIA card with NVENC and a recent driver, WebView2 (included in Windows 11). Experimental: an AMD card (AMF, HEVC 4:2:0) or an Intel Iris Xe or Arc GPU (Quick Sync; HEVC 4:4:4 on Arc). When the card or the client cannot do the requested format, the stream falls back to 4:2:0, 8-bit or SDR and says why.
- **Linux** (development only): WebKitGTK to build the Tauri app (`libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libssl-dev`).

### Client (macOS)

```bash
cd app
yarn install
yarn tauri dev          # full app, reloaded on every change
yarn dev:mock           # the front end alone in a browser, with a fake Rust core
yarn tauri build --bundles app
```

### Host (Windows)

```bash
cd app
yarn tauri dev                  # the app in host mode, on Windows
MIROAR_MODE=host yarn tauri dev # host mode on another system, with the test pattern
yarn dev:mock-host              # the host pages alone in a browser, with a fake Rust core
yarn tauri build --no-bundle    # target/release/miroar.exe, the front end inside
yarn tauri bundle --bundles nsis --no-binary-patching # then its installer
```

`Miroar-Windows.zip` holds `miroar.exe` alone: updates replace it in place, so it must be in a folder the user can write to. The app lives in the notification area; closing its window keeps the host running, Quit in the icon's menu stops it. It starts at sign-in by default (Settings), hidden in the notification area. Its settings (name shown to clients, port, default captured display, bitrate cap, sound, announcement on the local network, automatic updates, test pattern) are in `%APPDATA%\Miroar\host.toml`, the paired clients in `%APPDATA%\Miroar\server.json`. A `miroar-server.toml` left next to the executable by the former console server is imported on the first start. The Status page shows the address to type on the client, who is watching, the paired clients (with Forget) and a hardware check (capture, encoder and GPU, format fallbacks, HDR, sound, for a few seconds without a client).

**Start with Windows, before sign-in** (Settings > General > The host answers from > With Windows), like Sunshine: after one UAC prompt (`miroar.exe --install-service`), `miroar.exe` is copied to `%ProgramFiles%\Miroar` and registered as the `MiroarHost` service (LocalSystem, automatic start, restart on failure), with a firewall rule for private and domain networks. The service (`--service`, `server/src/windows/boot/`) keeps one agent (`--agent`, `app/src-tauri/src/host/agent.rs`) running as the system in the console session, on its interactive desktop; the capture threads follow the input desktop, so the sign-in screen, the lock screen and UAC prompts are captured. The agent's files are in `%ProgramData%\Miroar` (system and administrators only; pairing secrets sealed with machine DPAPI), its logs in `%ProgramData%\Miroar\logs` (readable by signed-in users). The window, started at sign-in from Program Files, drives the agent over 127.0.0.1 with the port and token of `%ProgramData%\Miroar\agent.json` (`host/agent_api.rs`). The agent installs updates, then exits with code 75: the service stops in error and Windows starts it again, from the new executable. In development, `MIROAR_MODE=host cargo run -p miroar -- --agent` runs an agent by hand, and `MIROAR_AGENT=1` makes the window drive it.

### First install

`Miroar-Windows-Setup.exe` and `Miroar-macOS.dmg` are only for people who do not have Miroar yet: installed versions update from the zips, whose names must not change. `build` makes them with `tauri bundle`, from the executable it has just compiled.

- **Windows**: Tauri's NSIS installer, for the current user, in `%LOCALAPPDATA%\Programs\Miroar`. `app/src-tauri/installer/hooks.nsh` holds what Tauri does not know: it closes a Miroar already running from elsewhere, and the uninstaller runs `miroar.exe --prepare-uninstall` when the host starts with Windows, which removes the service, its firewall rule and `%ProgramData%\Miroar` after a UAC prompt, and gives the settings and pairings back to the user. `scripts/test-installer.ps1` tries all of it on the Windows runner, in the builds started by hand.
- **macOS**: a disk image whose window shows the app and the Applications folder. The app inside is signed like the one of the zip, the image itself is not.
- **Pictures**: `brand/installer/*.svg`, exported at twice their size to `app/src-tauri/installer/` (`setup-sidebar.bmp` in 24 bits, `dmg-background.png` at 144 dpi so that the Finder shows it at its size).

The console server stays, for development and headless use (not published): `cargo run --release -p miroar-server`, with the same settings file. Options:

- `--check`: the hardware check, in the console.
- `--test-pattern`: a test pattern instead of the display and NVENC, to try the network, pairing and sound without an NVIDIA card (the client window stays black, the statistics move).
- `--config <file.toml>`: another settings file.

### Website

`site/` is a separate project, with nothing shared with the app but the conventions:

```bash
cd site
yarn install
yarn dev                # English at /, French at /fr/
yarn build              # site/dist, one ready-made page per language
```

Its texts are in `site/src/locales/`. It shows drawings rather than captures of the app, which would age with each version. The landscape is a WebGL shader driven by the scroll (`site/src/utils/landscape/`); without WebGL, a simpler drawing replaces it. `site/public/preview.jpg` is the picture shown by the apps where the address is shared.

The download buttons give the installer and the disk image of the latest stable: the `site` workflow refuses to publish the pages if that version does not have them. It also links to Baskul's own site as soon as there is one, otherwise to its repository.

### Checks

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
./scripts/xcheck.sh     # Windows and macOS code checked from Linux

cd app
yarn format && yarn lint && yarn type-check && yarn test

cd site
yarn format && yarn lint && yarn type-check && yarn test
```

### CI

The repository is public: Actions minutes are free. The Windows and macOS builds are still started by hand and grouped (one build per batch of changes, not one per fix).

| Workflow | When | What |
|---|---|---|
| `checks` | PR ready for review (never a draft), or by hand | Linux only: format, clippy, tests, cross-check of the Windows and macOS code, front end, website, commit messages. The Rust, front-end and website jobs only run if their files changed. |
| `build` | By hand | Windows app (host) and macOS app (client), with the native tests (VideoToolbox included), in the run's artifacts. **Systems** picks one or both; **Full optimizations** builds like a published version, several times slower. |
| `main` | Each push on `main` | The merge of a version PR publishes its version: the run is named "Release". Any other merge runs `checks` on what changed since the last commit of `main` whose checks passed, so a failure stays red until it is fixed. A later merge may replace these checks, never a publication. |
| `release` | By hand | `checks`, `build` with full optimizations, then a GitHub Release (beta, alpha) or the version PR (stable). See [Publishing](#publishing). |
| `site` | `site/` changed on `main`, or by hand | Builds the website and puts it on GitHub Pages (repository settings: Pages > Source > GitHub Actions). |

## Conventions

The code conventions are those of the other Starbreakers projects, taken from Baskul: [`AGENTS.md`](AGENTS.md) and [`docs/conventions/`](docs/conventions/README.md). Visual identity: [`docs/identity.md`](docs/identity.md).
