#!/usr/bin/env bash
# Checks (without running it) the server's Windows code and the client's macOS code from Linux.
# Targets to install once: rustup target add x86_64-pc-windows-msvc aarch64-apple-darwin
# The app's Windows resources need llvm-rc (Debian/Ubuntu package: llvm).
set -euo pipefail
cd "$(dirname "$0")/.."
cargo clippy -p miroar-server -p miroar-logging -p miroar-update -p miroar --all-targets --target x86_64-pc-windows-msvc -- -D warnings
cargo clippy -p miroar-client-core -p miroar-logging -p miroar-update --all-targets --target aarch64-apple-darwin -- -D warnings
echo "Windows and macOS code: OK"
