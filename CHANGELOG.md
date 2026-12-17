# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/)
and this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Watch the screen of a Windows host from a macOS client on the local network: HEVC 4:4:4 10-bit, up to 4K at 165 fps, from 20 to 1000 Mbit/s, encoded by NVENC and decoded by VideoToolbox
- HDR10 when Windows shows the host display in HDR, with an adjustable announced peak (1000 nits by default)
- Host sound played on the client, with a margin that follows the measured network jitter
- Stream window with a title bar, without a title bar or fullscreen; centered, on the top half or on the bottom half of the screen
- Statistics over the stream and in the app: frame rates, bitrate, latency, losses, encode and decode times
- Pairing with a 6-digit code shown by the host, then an encrypted connection for the control, the picture and the sound
- Logs of the client and of the host on the Logs page, one file per day
- Automatic updates of the client and of the server, with the release notes in the settings
- French and English interface, language chosen in the settings
- AMD (AMF) and Intel (Quick Sync) graphics cards on the host, experimental: HEVC 4:2:0 on AMD, HEVC 4:4:4 on Intel Arc
- Automatic fallback when the host's GPU or the client's decoder cannot do the requested format (4:4:4 to 4:2:0, 10-bit to 8-bit, HDR to SDR), explained in the logs, in `--check` and in the app
- Server: settings in `miroar-server.toml`, `--check` to test the capture, NVENC and the sound without a client, `--test-pattern` to try without an NVIDIA card
