# Miroar

Watch the screen of a **host** from a **client**, on the local network, with low latency and high fidelity: sharp text (HEVC 4:4:4), 10 bits, up to 4K at 165 frames per second.

The host is a Windows computer with an NVIDIA card today (other systems will be looked at later). The client will be multi-platform: macOS for the MVP, then Windows and Linux, maybe iOS and Android.

Miroar is for **watching**, not for controlling: no keyboard, mouse or gamepad input goes from the client to the host. The original use case: a gaming host that streams a 3840 × 1080 ultrawide desktop, shown on the bottom half of a Samsung Odyssey Ark 2 (4K, 165 Hz) plugged into a Mac mini M4 (the client).

## Contents

- [Architecture](#architecture)
- [Stream format](#stream-format)
- [Updates](#updates)
- [Plan](#plan)
- [Development](#development)
- [Conventions](#conventions)

## Architecture

```
Windows host (miroar-server)                        macOS client (Miroar app)
┌──────────────────────────────────┐               ┌──────────────────────────────────────────┐
│ DXGI capture  ──► NVENC HEVC     │   UDP + FEC   │ Receive   ──► Reassembly  ──► Decode     │
│ (GPU texture)     4:4:4 10 bits  │ ────────────► │ (encrypted)   + FEC            VideoToolbox│
│                                  │               │                                   │      │
│ WASAPI audio (loopback) ─────────┼──────────────►│ CoreAudio audio      Metal render ◄┘      │
│                                  │   TCP         │                      native window        │
│ Control channel (pairing,        │ ◄───────────► │ Client core     ◄──► Tauri + Vue 3 app    │
│ format, keyframe, statistics)    │               │ (miroar-client-core)  (hosts, stats)      │
└──────────────────────────────────┘               └──────────────────────────────────────────┘
```

One repository, one Cargo workspace:

| Folder | Crate | Role |
|---|---|---|
| `protocol/` | `miroar-protocol` | What the server and the client share: video format and negotiation, packet header, frame splitting, FEC, encryption, control messages. No dependency on a system. |
| `logging/` | `miroar-logging` | The logs, shared by the server and the client: readable lines (local time, level, module), one file per day, history read back for the Logs page. |
| `update/` | `miroar-update` | The updates, shared by the server and the client: GitHub Releases, SHA-256 checksums, program replacement. |
| `server/` | `miroar-server` | The server, on the Windows host: screen capture, NVENC encoding, audio, UDP send, control channel. |
| `client-core/` | `miroar-client-core` | The client core: connection, receive, VideoToolbox decode, Metal render in a native window, audio, statistics. It does not know Tauri: a native UI (SwiftUI) could reuse it. |
| `app/` | `miroar` (in `app/src-tauri/`) | The client app: Tauri 2, Vue 3, TypeScript, Naive UI. Host list, stream settings, statistics, client and host logs. |
| `locales/` | | UI text, in French and English. |

Choices that matter:

- **Video never goes through the WebView.** From the socket to the screen, everything stays in native Rust: the WebView only shows the UI. The stream is shown in a separate native window, with a `CAMetalLayer`.
- **Zero-copy when the system allows it**: the texture captured by DXGI goes as is to NVENC; the frame decoded by VideoToolbox (an `IOSurface`) goes as is to Metal.
- **UDP with forward error correction (FEC)** rather than retransmission: a loss is repaired without waiting for a round trip. If it cannot be repaired, the client asks for a keyframe.
- **Stream window** in three modes: classic window, window without title bar (only the host's picture is visible, to place a 3840 × 1080 stream on half a screen) and fullscreen.
- **Local network first.** Remote access will go through a VPN (WireGuard, Tailscale…): Miroar does not traverse NATs itself, but the protocol does not assume a local network (encryption, no broadcast required).
- **Protected content (DRM)**: it shows as black in the capture, as in Sunshine or OBS. Miroar does not work around it.

## Stream format

| Setting | Target | Fallback |
|---|---|---|
| Codec | HEVC (H.265) | |
| Chroma | 4:4:4 (sharp text) | 4:2:0 |
| Bit depth | 10 bits | 8 bits |
| Resolution | up to 3840 × 2160; 3840 × 1080 by default | reduced, keeping the aspect ratio |
| Frame rate | up to 165 fps | reduced to what the decoder handles |
| Bitrate | 300 to 800 Mbit/s (near lossless) | adjustable from 20 to 1000 Mbit/s |
| HDR | after the MVP | SDR |

The top target is 4K at 165 fps in 4:4:4 10 bits; a less powerful client gets a stream it can decode. The client announces its decoder's capabilities, and the server brings the requested format within those limits (`protocol/src/capabilities.rs`).

## Updates

Like Baskul: the server and the client look for a new version among the repository's [Releases](https://github.com/StarbreakersNet/miroar/releases) 30 seconds after they start, then every six hours. The archive for their system (`Miroar-Server-Windows.zip`, `Miroar-macOS.zip`) is downloaded in the background with `curl` and checked: size, then SHA-256 checksum from the `SHA256SUMS` file published by `release`. The GitHub API is called without an account: the repository must stay public.

- **Client**: the ready version installs with "Restart to install" (Settings, or the button under the menu), otherwise when Miroar closes. On macOS, `Miroar.app` is replaced in place.
- **Server**: the ready version installs as soon as no client is watching; the server then restarts with the same arguments. A client that arrives during the install is refused as if the host were busy. Only `miroar-server.exe` is replaced, `miroar-server.toml` is kept. `auto_update = false` in that file turns updates off.
- **Development builds** (`cargo run`, `yarn tauri dev`): never updated.
- **Publish a version**: bump `version` in `Cargo.toml` (`[workspace.package]`), then run `release` (Actions tab) or push a tag with the same number.

## Plan

1. **Foundations**: repository, workspace, Tauri + Vue 3 + Naive UI app, CI.
2. **Picture**: DXGI capture + NVENC HEVC 4:4:4 → UDP with FEC → VideoToolbox decode, Metal render, window with or without title bar, fullscreen.
3. **Sound and security**: WASAPI → CoreAudio audio, PIN pairing and encryption, statistics overlay.
4. **Next**: HDR, virtual display matching the client, mDNS discovery, adaptive bitrate, Opus for remote access.

Ideas noted for later:
- **Losses over Wi-Fi or VPN**: when a frame is lost, invalidate its references in NVENC (`nvEncInvalidateRefFrames`) rather than ask for a full keyframe. With no loss on a wired network, this is not useful yet.
- **Intra-refresh** (refreshing the picture in bands instead of keyframes): set aside for now. VideoToolbox handles it poorly in 4:4:4, and it brings nothing while the network loses nothing.

## Development

### Requirements

- [Rust](https://rustup.rs) stable (2024 edition).
- [Node.js](https://nodejs.org) LTS (26) and Corepack, which provides the Yarn version pinned in `app/package.json`: `npm install --global corepack` then `corepack enable` (Node 25 and later no longer ship it).
- **macOS client**: Xcode Command Line Tools.
- **Windows host** (server): an NVIDIA card with NVENC and a recent driver.
- **Linux** (development only): WebKitGTK to build the Tauri app (`libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libssl-dev`).

### Client (macOS)

```bash
cd app
yarn install
yarn tauri dev          # full app, reloaded on every change
yarn dev:mock           # the front end alone in a browser, with a fake Rust core
yarn tauri build --bundles app
```

### Server (Windows)

```bash
cargo run --release -p miroar-server
```

### Checks

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
./scripts/xcheck.sh     # Windows and macOS code checked from Linux

cd app
yarn format && yarn lint && yarn type-check && yarn test
```

### CI

The repository is public: Actions minutes are free. The Windows and macOS builds are still started by hand and grouped (one build per batch of changes, not one per fix).

| Workflow | When | What |
|---|---|---|
| `checks` | PR ready for review (never a draft or a push), or by hand | Linux only: format, clippy, tests, cross-check of the Windows and macOS code, front end, commit messages. The Rust and front-end jobs only run if their files changed. |
| `build` | By hand | Windows server and macOS client, with the native tests (VideoToolbox included), in the run's artifacts. |
| `release` | Tag pushed, or by hand | `checks`, `build` with full optimizations, then a GitHub Release. |

#### Signing certificates

Every version is signed with **the same certificate**, free and self-signed, created once. It does not remove the first-launch warnings (macOS Gatekeeper, Windows SmartScreen): that takes a certificate from a recognized authority (Apple Developer account and notarization; SignPath Foundation, free for open source projects, or Azure Trusted Signing on Windows). Without the secrets below, `build` still works: ad hoc signature on macOS, no signature on Windows, with a warning in the run.

Keep each certificate in your keychain or certificate store and in these secrets only: it can sign a program that would pass for Miroar. If it is lost or replaced, the next version is seen as another app once.

**macOS (client).** macOS ties some permissions to the app's signature: local network access, incoming connections when the firewall is on, and later the keychain. With the same certificate, the client keeps them after an update. On a Mac:

1. Open *Keychain Access → Certificate Assistant → Create a Certificate*. Name: `Miroar`; identity type: *Self-Signed Root*; certificate type: *Code Signing*.
2. In *My Certificates*, right-click **Miroar** → *Export* as `.p12`, with a password.
3. Copy the file as base64:
   ```bash
   base64 -i Miroar.p12 | pbcopy
   ```
4. In the repository's *Settings → Secrets and variables → Actions*, create `MACOS_CERTIFICATE` (the copied text) and `MACOS_CERTIFICATE_PASSWORD` (the password).

Baskul's certificate can be reused instead: the signature also names the app's identifier (`net.starbreakers.miroar`), so the two apps keep separate permissions.

**Windows (server).** Every version shows the same publisher (`Miroar`) in the file properties. Windows ties no permission to it (the firewall rule follows the program's path, which updates keep), and updates are downloaded by `curl`, without the "downloaded from the Internet" mark, so SmartScreen only shows up for the first download from a browser. In PowerShell, on any Windows computer:

```powershell
$cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject "CN=Miroar" -KeyAlgorithm RSA -KeyLength 3072 `
  -NotAfter (Get-Date).AddYears(10) -CertStoreLocation Cert:\CurrentUser\My
$password = Read-Host -AsSecureString "Password"
Export-PfxCertificate -Cert $cert -FilePath Miroar.pfx -Password $password
[Convert]::ToBase64String([IO.File]::ReadAllBytes("Miroar.pfx")) | Set-Clipboard
```

Then create `WINDOWS_CERTIFICATE` (the copied text) and `WINDOWS_CERTIFICATE_PASSWORD` (the password), as for macOS.

## Conventions

The code conventions are those of the other Starbreakers projects, taken from Baskul: [`AGENTS.md`](AGENTS.md) and [`docs/conventions/`](docs/conventions/README.md). Visual identity: [`docs/identity.md`](docs/identity.md).
