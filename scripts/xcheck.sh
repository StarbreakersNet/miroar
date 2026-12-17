#!/usr/bin/env bash
# Vérifie (sans les exécuter) le code Windows du serveur et le code macOS du client depuis Linux.
# Cibles à installer une fois : rustup target add x86_64-pc-windows-msvc aarch64-apple-darwin
set -euo pipefail
cd "$(dirname "$0")/.."
cargo clippy -p miroar-server -p miroar-update --all-targets --target x86_64-pc-windows-msvc -- -D warnings
cargo clippy -p miroar-client-core -p miroar-update --all-targets --target aarch64-apple-darwin -- -D warnings
echo "Code Windows et macOS : OK"
