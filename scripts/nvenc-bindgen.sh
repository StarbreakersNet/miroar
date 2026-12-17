#!/usr/bin/env bash
# Régénère server/src/windows/nvenc_sys.rs, les liaisons Rust de l'API NVENC, depuis nvEncodeAPI.h.
# Usage : ./scripts/nvenc-bindgen.sh chemin/vers/nvEncodeAPI.h
# L'en-tête vient de https://github.com/FFmpeg/nv-codec-headers (étiquette n12.1.14.1, licence MIT) ;
# il faut bindgen (cargo install bindgen-cli) et libclang. La version de l'API est NVENCAPI_*_VERSION
# dans le fichier produit : la changer demande de relire server/src/windows/nvenc.rs.
set -euo pipefail
cd "$(dirname "$0")/.."
header="$1"
stub="$(mktemp -d)"
trap 'rm -rf "$stub"' EXIT
# Sans _WIN32, l'en-tête n'inclut pas windows.h ; la cible garde la disposition mémoire de Windows.
touch "$stub/stdlib.h"
{
    echo "//! Liaisons de nvEncodeAPI.h (NVENC 12.1), produites par scripts/nvenc-bindgen.sh : ne pas modifier à la main."
    echo
    bindgen "$header" \
        --allowlist-type 'NV_ENC_(OPEN_ENCODE_SESSION_EX_PARAMS|CAPS_PARAM|PRESET_CONFIG|INITIALIZE_PARAMS|CREATE_BITSTREAM_BUFFER|REGISTER_RESOURCE|MAP_INPUT_RESOURCE|PIC_PARAMS|LOCK_BITSTREAM|CAPS|BUFFER_FORMAT|TUNING_INFO|PIC_FLAGS|PIC_TYPE|PARAMS_RC_MODE|INPUT_RESOURCE_TYPE|BUFFER_USAGE|DEVICE_TYPE|PIC_STRUCT|SPLIT_ENCODE_MODE|MULTI_PASS|HEVC_CUSIZE)|NVENCSTATUS|NV_ENCODE_API_FUNCTION_LIST' \
        --allowlist-var 'NVENCAPI_(MAJOR|MINOR)_VERSION|NVENCAPI_VERSION|NVENC_INFINITE_GOPLENGTH' \
        --no-layout-tests --no-doc-comments --use-core --default-enum-style consts --no-prepend-enum-name \
        --with-derive-default --no-derive-debug \
        --rust-target 1.85 --override-abi '.*=system' \
        -- --target=x86_64-pc-windows-msvc -U_WIN32 -U_MSC_VER -ffreestanding -I"$stub"
} > server/src/windows/nvenc_sys.rs
