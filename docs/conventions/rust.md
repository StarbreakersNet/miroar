# Rust

Rules marked **`lint`** are checked by `cargo clippy` or `cargo fmt`. The shared rules (naming, language, comments) are in [`AGENTS.md`](../../AGENTS.md).

## The crates

| Crate | Folder | Contents | Depends on |
|---|---|---|---|
| `miroar-protocol` | `protocol/` | Video format and negotiation, packet header, splitting and FEC, encryption, control messages, pairing | No system, no UI |
| `miroar-logging` | `logging/` | Host and client logs: line format, files per day and per size, pruning of the oldest, history read back by pages | `miroar-protocol` |
| `miroar-update` | `update/` | App updates: latest GitHub Release of the channel (stable, beta, alpha), download with `curl`, SHA-256 checksum, replacement of the executable (Windows) or the app (macOS), restart | No other Miroar crate, no Tauri |
| `miroar-server` | `server/` | Windows server: capture (DXGI), encoding (NVENC; AMF and Quick Sync, experimental), audio (WASAPI), UDP send, control channel, the host service the app runs (`service.rs`), the start with Windows before sign-in (`windows/boot/`). The Windows code is in `server/src/windows/` | `miroar-protocol`, `miroar-logging` |
| `miroar-client-core` | `client-core/` | Client core: connection, receive, reassembly, decode (VideoToolbox), render (Metal), stream window, audio, statistics. The macOS code is in `client-core/src/macos/` | `miroar-protocol` |
| `miroar` | `app/src-tauri/` | The Tauri executable, one per system: host mode on Windows (tray icon, runs `miroar-server`), client mode elsewhere (relays the client core). The Vue window drives both | `miroar-server`, `miroar-client-core`, `miroar-logging`, `miroar-update`, Tauri |

- **The protocol depends on nothing else**: no system, no Tauri. The server and the client apply the same rules (negotiation, splitting, FEC, encryption) because they are written once.
- **The client core and the server do not know Tauri.** A native UI (SwiftUI) must be able to reuse it as is. It reports changes through callbacks, and the app relays them as Tauri events.
- **Video never goes through the WebView**: from the UDP socket to the screen, everything stays in native Rust, with no copy to main memory when the system allows it.
- **The app stays thin**: it relays, it does not decide.
- **Code specific to a system** is in `server/src/windows/` or `client-core/src/macos/`, and nowhere else, except the update install (`update/src/install.rs`), which only calls the system's tools (`tar`, `ditto`). Elsewhere, a fallback implementation (test pattern, fake decoder) allows building and testing on Linux. `./scripts/xcheck.sh` checks the Windows and macOS code from Linux.

## Code

- `cargo fmt` decides the formatting. **`lint`**
- `cargo clippy -- -D warnings` with no warning; an `#[allow(…)]` says why in one line. **`lint`**
- **Short, single-purpose functions**: a function does one thing, and its name says which. A block you would want to precede with a comment saying what it does becomes a function, and the comment becomes its name.
- **Nesting**: beyond three levels of blocks, extract a function. `let … else`, `?` and early returns stay idiomatic in Rust, unlike in the front end.
- **Errors**: `Result` and `?`; `unwrap()` and `expect()` only when failure is impossible, with the reason in `expect`. A poisoned lock is recovered (`unwrap_or_else(|e| e.into_inner())`).
- **`unsafe`**: the smallest possible block, preceded by `// SAFETY:` saying why the call is sound. **`lint`**
- **Hot path** (capture, encoding, send, receive, decode, render): no allocation per packet and no lock shared with the UI; buffers are reused.
- **Saved files** (settings, pairings) stay readable by an older version, since the app can go back to the latest stable: a new field is optional, an unknown field is ignored, a field never changes meaning, and an unreadable file is set aside, never overwritten.
- **Tests**: the logic (protocol, reassembly, FEC, encryption, audio jitter) is tested with no system or hardware. The end-to-end test sends a test-pattern stream through real loopback sockets.

## Text and logs

- **Displayed text**: the Rust shows none; it returns error codes (`kind`) that the front end translates.
- **Logs**: `log::error!`, `warn!`, `info!`, `debug!`, **in English**, a sentence that starts with a capital letter, with no final period: `log::info!("Connecting to {name:?}")`. A quoted value uses `{:?}`, which writes it between straight quotes. Say `host` and `client`, never `PC`, `Mac` or `server` in a message.
- **Levels**: `error` when an expected function fails (stream interrupted, file not saved), `warn` for a fallback or a degradation (sound cut, setting refused), `info` for the steps of a session (connection, negotiated format, end), `debug` for detail useful to a diagnosis. Nothing per frame or per packet above `debug`.
- **Format**: `miroar-logging` writes `2026-12-17 10:45:47.123 INFO  capture    Capturing display 0` (local time, level and module aligned) to `host-YYYY-MM-DD.log` or `client-YYYY-MM-DD.log`: `%LOCALAPPDATA%\Miroar\logs` on Windows, `~/Library/Logs/Miroar` on macOS. On a terminal (host console, client launched from a shell), the same line is colored: dimmed time, colored level, cyan module; `NO_COLOR=1` turns colors off, and files always stay plain text. `MIROAR_LOG=debug` shows the detail.

## Comments

The rules of [`AGENTS.md`](../../AGENTS.md) apply: no comment by default, and in English. In Rust in particular:

- `//!` at the top of a module: its role and what the code does not show (a system constraint, an architecture choice), in a few lines.
- `///` on a public item only when its name is not enough: unit, edge case, calling constraint.
- `// SAFETY:` before every `unsafe`, always.
- No comment that paraphrases the code, names a field that is already clear, or tells the history.
