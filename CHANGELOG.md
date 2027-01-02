# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/)
and this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Changed

- On macOS, hidden statistics no longer take any processor time: their panel is only laid out while it shows

## [0.13.0] - 2026-12-27

### Added

- An installer for Windows, `Miroar-Windows-Setup.exe`: Miroar goes to the right folder and the Start menu, without administrator rights, and is removed from the installed apps, service of the start with Windows included. Settings and paired clients are kept unless you ask otherwise. A Miroar already in use has nothing to do
- A disk image for macOS, `Miroar-macOS.dmg`: drag Miroar onto Applications

### Changed

- In French, the "Deprecated" title of the release notes is now "Déprécié" instead of "Bientôt retiré"

### Fixed

- Turning off the start of the host with Windows also removes its rule from Windows Firewall

## [0.12.0] - 2026-12-23

### Added

- The client's logs follow the latency of the stream: a line a minute gives the time of each step, from the host's screen to the client's, on average and in the worst second

### Changed

- The release notes of the installed version are those of its GitHub page, kept for offline reading: a correction made there shows in the app too

### Removed

- "Showing frames (experimental)", in the stream window's "…" menu: frames are always synced with the display again. Leaving early gained nothing in games, and some frames never showed

### Fixed

- On macOS 26, hovering the red, yellow and green buttons of the stream's bar shows their three symbols at once

## [0.11.0] - 2026-12-23

### Added

- Update channel, in the general settings of the client and the host: stable, beta (new features early) or alpha (experiments)
- "Go back to … now", after leaving the beta or alpha channel: the latest version of the chosen channel is installed at once, settings and pairings kept
- "Update the host" and "Update both" also move the host to the client's channel when the client has a version the host cannot get otherwise
- The release notes follow the app's language: they are now written in French too, older ones stay in English

### Changed

- When the client and the host do not understand each other, the message says which of the two is too old

### Fixed

- Pairings and settings are no longer lost when their file cannot be read, for example after going back to an older version: the file is kept aside instead of being replaced, and the client keeps its hosts and pairings even when its settings cannot be read
- The host ignores a setting it does not know instead of going back to its default settings

## [0.10.8] - 2026-12-23

### Fixed

- Hovering the red, yellow and green buttons of the stream's bar shows their symbols, on all three at once
- These three buttons have no tooltip anymore, as in Apple's apps

## [0.10.7] - 2026-12-23

### Added

- "Settings…" in the stream window's "…" menu, or ⌘ , (comma): the app's settings open while the stream goes on

### Changed

- The connection's steps show one after the other, 0.4 s each at least, down to the last one, Audio. Once they are all done, the sun is fully up, its halo brightens and the title says "The stream is ready"
- "Pause once the stream is ready" (1 s by default) replaces the minimum time of the connection animation: it only starts after the last step. A time chosen before is not kept, as it did not measure the same thing

### Fixed

- The halo of the connection animation is centered on the sun
- The buttons of the connection animation and of the stream's bar appear at their final place and size
- The stream window (connection, bar, "…" menu, statistics) is in the app's language even when a command such as `miroar watch` starts the app, and follows a change of language during a stream

## [0.10.6] - 2026-12-23

### Changed

- "Forget" on the host also ends the stream of a client that is watching. The host needs this version
- The client keeps its pairing when the authentication with a host fails, and says what to do: another device may be answering at the host's address

### Fixed

- The host keeps listening when a client drops its connection at the wrong moment: it could stop answering until it was started again. The host needs this version

### Security

- Turning on the start with Windows is stricter: Miroar only uses the tools and the DLLs of Windows itself, and starts from a folder of its own that only administrators can change. If it is already on, the update is enough
- The host's window only starts again from the installed app after an update
- The client refuses a pointer with an impossible size in the stream of a host whose desktop is hidden

## [0.10.5] - 2026-12-23

### Added

- "Showing frames (experimental)" in the stream window's "…" menu, outside full screen: frames can leave for the display as early as possible, alone or with the window, instead of synced with it. It applies at once to the running stream, to compare the latency and the smoothness of each. The default does not change
- "Evenness" in the detailed statistics: how closely the pace of the frames on the client follows the host's

### Changed

- The frames shown, in the statistics, no longer count those replaced before the display showed them
- "To screen" is marked as uncertain when the system's times do not fall on the display's refreshes

## [0.10.4] - 2026-12-23

### Added

- Advanced settings for the hidden desktop, in Settings > Window: the edge and the rounding of the windows, menus and panels, and the margin while a window moves. They apply at once to the running stream. The host needs this version too

### Changed

- "Hide the host's desktop" is marked as experimental
- With the host's desktop hidden, one more pixel is taken off the edges of the windows, menus and panels. The host needs this version

### Fixed

- With the host's desktop hidden, all the menus, tooltips and panels of Windows have rounded corners, tooltips and context menus no longer keep a strip of wallpaper around them, and Start is cut closer to its panel. The host needs this version

## [0.10.3] - 2026-12-22

### Changed

- Esc no longer leaves fullscreen in the stream window: use the green light, the "…" menu or ⌃⌘F

### Fixed

- The stream window leaves fullscreen again: it stayed stuck there until the stream was closed
- The green light changes the window for the current stream only: a click by accident no longer opens the next streams in fullscreen. The presentation chosen in the "…" menu or in the settings is still kept

## [0.10.2] - 2026-12-22

### Fixed

- With the host's desktop hidden, the windows show up to their very edge: a line of pixels was missing all around them. The host needs this version
- With the host's desktop hidden, Start, quick settings, notifications, tooltips and the snap layouts show without the wallpaper around them. The host needs this version
- With the host's desktop hidden, a window dragged fast no longer trails a strip of wallpaper. The host needs this version
- With the host's desktop hidden, no small square of wallpaper stays when a tool that shares the mouse hides the host's pointer. The host needs this version

## [0.10.1] - 2026-12-22

### Fixed

- With the host's desktop hidden, no strip of its wallpaper shows around the windows anymore, nor in their rounded corners. The host needs this version
- With the host's desktop hidden, the outline of a window follows it closely while it is dragged. The host needs this version

## [0.10.0] - 2026-12-22

### Added

- "Hide the host's desktop", a button in the stream window's menu and a choice in Settings > Window, off by default: the wallpaper and the icons go, and the host's windows seem to be on the client's own desktop. The taskbar, the menus and the notifications always show, and a click between the windows goes to what is behind the stream. No effect in fullscreen. The host needs this version too

## [0.9.0] - 2026-12-22

### Added

- When a game leaves black bars on the left and right of a wider screen, the stream window tightens around the game: the bars close like a curtain, and a shared window shows only the game. As soon as something shows in a hidden bar, such as a notification, the whole picture comes back. The host needs this version too
- A Crop button in the stream window's menu, to hide or show these bars yourself, and an "Automatic crop" choice in its "…" menu and in Settings > Window to turn the automatic part off

### Changed

- In a narrow stream window, the volume slider leaves the menu so that it still fits; Mute stays

## [0.8.2] - 2026-12-22

### Added

- In Settings > Control, the command that lets a tool that shares the mouse put the cursor back at the same point of the picture when you come back from the host, with what it expects and what it answers. It is ready to copy for Baskul, in a version later than 0.10.0 on all your machines
- `miroar locate HOST --at X,Y`: tells a tool that shares the mouse where a point of the watched host is on the client's screen, so that the cursor comes back at the same point of the picture

### Fixed

- Pages and the side menu scroll with a thin scrollbar in the app's style, shown on hover, instead of the system's own
- On macOS, the whole window no longer stretches past the end of a scroll: only the pages, lists and menus that scroll keep the bounce

## [0.8.0] - 2026-12-22

### Added

- With Baskul, the cursor arrives on the host at the very point you click in the picture, on the display you watch. In Settings > Control, click "Fill in for Baskul" again to get it: commands already filled in are not changed. It takes Baskul 0.10.0 or later on all your machines

### Changed

- "Fill in for Baskul" finds Baskul where it is installed, even in a subfolder of Applications, and says so when it cannot find it
- With this version of Baskul, a host is always called by its name: if you gave it the name "primary" for the commands, put the name Baskul shows instead

## [0.7.0] - 2026-12-22

### Added

- Each host is drawn with its displays in their real proportions: click the one to watch. The logo's sun tells its state: on the horizon when it is ready, rising during the connection, up while you watch
- While watching, the total latency is shown in large with its last minute, and a bar shows where the time goes: encoding, network, decoding, display
- The Window page draws this client's screen and where the stream window will open; click in it to choose the position
- The Stream page draws what the settings do to the picture: its size, 8-bit bands, HDR highlights, and a magnifier on text to compare 4:4:4 and 4:2:0
- The Control page shows the moments of a stream on a horizon line: a sun rises on those that have a command
- On the host, Broadcast draws what is sent to the client (click the screen to try the test pattern), Network shows what clients see, and General shows from when the host answers
- On the other pages, a small tile at the bottom of the menu keeps the stream in sight, to go back to it or stop it
- A button to copy the host's address on its Status page, and a "Saved" sign when a client setting is saved

### Changed

- The app follows the window's width: the menu folds to its icons in a narrow window, and hosts are side by side in a wide one
- The statistics show the main figures first; the others unfold under "All measures"
- On the Logs page, only the lines scroll: the filters and buttons stay in view
- Bitrates are set with a slider as well as a number
- On the host, the bar with Defaults, Cancel and Save floats at the bottom of the window, whatever the length of the page
- The installed version and the updates come first on the General page, and "Start automatically" is now called "The host answers from"
- The side menu takes the system's own translucent material. On macOS the title bar is gone: the window's buttons sit on the menu, and the window moves by its top edge. On Windows 11 the title bar blends into the menu, and Windows 10 keeps its plain look

## [0.6.0] - 2026-12-21

### Added

- Take control of the watched host with a click: Miroar runs a command of your choice (for example Baskul's `switch`) when you click the stream, press the bar's new "Control" button or ⌘ ↩, and another one to give control back when the stream ends. Commands for when a stream starts and stops, a name per host for the commands, and a "Test" button are in the settings

### Changed

- The settings are split into sections in the side menu instead of one long page: Stream, Window, Control and General on the client; Broadcast, Network and General on the host
- The list of command variables is folded until you open it
- On the host, the Save button stays in view and changes are kept while you go from one section to another

### Fixed

- Clicking Miroar's icon in the Dock brings back a minimized stream window, instead of only the app's window. With macOS set to minimize windows into the app's icon, the stream could not be brought back

## [0.5.5] - 2026-12-20

### Added

- The statistics' latency is now the total one, from the image on the host's screen to the same image on the client's screen, decoding and display included
- A setting for the minimum time the connection animation stays on screen, 2.5 s by default (0 removes it as soon as the stream is ready)
- The detailed statistics break it down step by step: under **Link**, when the frame is received, its **Transfer** over the network and the **Round trip** to the host; under **Client**, the time to reach the screen (**To screen**)

### Changed

- Every latency now starts when the host's screen shows the image, not when Miroar picks it up, so the host's encoding time is a little higher than before for the same stream
- Decoding time now runs from the frame received, including its wait for the decoder
- The host and client clocks are compared four times per second instead of once, for steadier latency figures

## [0.5.4] - 2026-12-20

### Fixed

- The detailed statistics keep their columns in place from one second to the next, and the format line is no longer cut off

## [0.5.3] - 2026-12-20

### Fixed

- The stream window's menu and statistics panel use macOS's regular glass again, easier to read over bright pictures than the clear glass of 0.5.2
- The detailed statistics no longer shift or overflow the panel, which keeps its width while the figures change
- More room around the statistics and between the volume slider and its value

## [0.5.2] - 2026-12-20

### Added

- A statistics panel over the stream in the menu's glass: the connection's quality and latency, frames, bitrate, losses and sound, or with **Detailed stats** (settings, or **…** in the stream window's menu) every measure from host to client; what needs attention is in orange, and it follows the app's language

### Fixed

- On macOS 26 and later, the stream window's menu uses clearer glass and the system's own glass buttons, tinted pink when turned on and red for **Stop**, and its window buttons light up on hover

## [0.5.1] - 2026-12-20

### Changed

- The stream window's menu follows macOS's look: Liquid Glass on macOS 26 and later (a blurred backdrop before), the system's colors and separators, a pink tint on what is turned on, including **…** while its menu is open

## [0.5.0] - 2026-12-20

### Added

- A menu at the top of the stream window, shown when the pointer comes near it: the window's lights, the connection's quality, the statistics, the stream's volume and mute, **Reconnect**, **Stop**, and under **…** the presentation, **Always on top** and **Reset window position**. Its choices are kept for the next streams
- **Window outline** in the settings, on by default: without a title bar, the stream window keeps the shadow and thin outline of the other windows, so it lines up with them to the pixel

### Changed

- The stream window only moves by its menu's grip (the host's name) or its title bar, no longer by dragging the picture. The pointer hides over the stream once it stops moving

## [0.4.0] - 2026-12-20

### Added

- **Watch** opens the stream window at once: until the host's picture and sound arrive, it shows each step of the connection (host connection, pairing, video stream, audio) with **Cancel**, and if the connection fails, why, with **Try again** and **Close**. The app's window steps aside while you watch and comes back when the stream ends
- Update the host from the client while you watch it: the stream's card shows the host's new version, and **Update the host** installs it. The stream stops while the host restarts, then comes back on its own. When the client has the same version ready, **Update both** installs the host, then the client, and the new client watches the host again
- The client asks the watched host to look for the version it just found, so that both get it together

## [0.3.1] - 2026-12-19

### Fixed

- Fewer sound dropouts while the host is busy (a game in front, the host started with Windows): the host's sound threads run at Windows' audio priority and the host is never put in efficiency mode, and on the client the picture's decoding can no longer hold the sound back

## [0.3.0] - 2026-12-19

### Added

- The host can start with Windows, before anyone signs in: **Start automatically** > **With Windows** in its settings. A client then sees the sign-in screen, the lock screen and the administrator prompts, and the host keeps running through sign-outs and user switches. Turning it on asks for administrator rights once and installs Miroar in `C:\Program Files\Miroar`

### Changed

- **Start at sign-in** in the host's settings becomes **Start automatically**: Off, At sign-in (as before) or With Windows

## [0.2.1] - 2026-12-19

### Added

- The host's Status page warns when Windows treats one of its networks as public: Windows' firewall then drops the clients that come through it
- A host not paired yet shows **Pair** instead of **Watch** on the client, with a word on where the code appears
- **Search again** on the client, for a host that does not show on the local network
- **Reset all** at the bottom of the client's settings, and **Defaults** in the host's settings

### Changed

- When the host does not answer, the client now says that the host's firewall most likely blocks Miroar, instead of asking whether Miroar runs
- While a pairing code waits, the host's taskbar button flashes and the code also shows in the menu of its notification area icon
- The client's settings say, while a stream runs, that they apply on the next Watch

### Fixed

- **Defaults** in the client's video stream settings did nothing
- The host's pairing code could be missed if the window's page was not loaded yet when the client asked for it
- After a change of name, port, visibility or network interface on the host, the old announcement on the local network is withdrawn before the new one goes out

## [0.2.0] - 2026-12-18

### Added

- Network interface choice, on the client and on the host: force the stream through a direct cable or a VPN instead of the system's route; **Automatic** by default
- Commands for other apps (Shortcuts, Keyboard Maestro, Raycast, scripts): `miroar watch HOST` starts watching a host, Miroar included, with `--window` and `--display` for this time only; `miroar stop`, `miroar status` and `miroar hosts`

### Changed

- Integer scaling is now the default picture scaling, for sharp pixels; a scaling already chosen in the settings is kept
- The stream overlay shows the sound on its own line: buffered sound, clock drift, underruns, overflows, losses, and the longest wait between sound arrivals and between client renders
- After a lost frame, an NVIDIA host repairs the picture with a frame of normal size instead of a full keyframe: the picture pauses for a few milliseconds only, without a burst of data
- Tidier settings: each setting on its own row, its explanation under its name and its control on the right
- The language option for the system's language is now simply "System"
- Closing the client app's window no longer stops the stream: Miroar quits once the stream ends

### Fixed

- The stream window opens again at the chosen position (center, top half, bottom half) instead of always where it was last left
- With integer scaling and 1:1, the remembered window keeps its size from the stream: only its position is restored, so the picture is no longer cut off in a window without a title bar
- Sound dropouts every few seconds, even when nothing plays on the host: each sound packet now travels a second time with the next one, so an isolated network loss is repaired, and a loss that remains is filled in instead of emptying the client's sound buffer
- Sound arriving ahead is caught up by playing slightly faster instead of being dropped
- A damaged picture for a moment after a lost frame: the frames that depend on it are no longer shown
- The host lists paired clients under their device name instead of "Client"; clients paired before take their name at their next connection
- On the host, **Start at sign-in** showed off while Windows started Miroar at sign-in; it now shows what Windows does, including a switch turned off in Task Manager or in the Startup apps settings
- Turning off **Start at sign-in** on the host no longer comes back on at the next start
- The host's own name is no longer cut at 15 characters and upper-cased
- Larger, sharper app icon on Windows, in the taskbar and the notification area

## [0.1.0] - 2026-12-17

### Added

- Watch the screen of a Windows host from a macOS client on the local network: HEVC 4:4:4 10-bit, up to 4K at 165 fps, from 20 to 1000 Mbit/s, encoded by NVENC and decoded by VideoToolbox
- HDR10 when Windows shows the host display in HDR, with an adjustable announced peak (1000 nits by default)
- Host sound played on the client, with a margin that follows the measured network jitter
- Stream window with a title bar, without a title bar or fullscreen; centered, on the top half or on the bottom half of the screen
- Statistics over the stream and in the app: frame rates, bitrate, latency, losses, encode and decode times
- Pairing with a 6-digit code shown by the host, then an encrypted connection for the control, the picture and the sound
- Logs of the client and of the host on the Logs page, one file per day
- Automatic updates of the app, with the release notes in the settings; the host installs them as soon as no client is watching
- Hosts on the local network listed automatically (mDNS) and added in one click; a host added by its address stays possible, for a VPN. A paired host that changes address is found again on the local network
- Maximum resolution in the settings: native by default, or a smaller size that the host reduces its display to before sending, keeping its proportions
- Picture scaling to choose in the settings: fit with black bars, fill, stretch, integer scaling for sharp pixels, or 1:1
- Choice of the watched host display when the host has several, remembered per host; the stream restarts on the new display right away
- French and English interface, language chosen in the settings
- AMD (AMF) and Intel (Quick Sync) graphics cards on the host, experimental: HEVC 4:2:0 on AMD, HEVC 4:4:4 on Intel Arc
- Automatic fallback when the host's GPU or the client's decoder cannot do the requested format (4:4:4 to 4:2:0, 10-bit to 8-bit, HDR to SDR), explained in the logs, in `--check` and in the app
- Windows host app in the notification area: status, address to type on the client, pairing code in a window, paired clients (with Forget), settings changed without restarting, logs, hardware check (capture, encoder and GPU, format fallbacks, HDR, sound), start at sign-in

### Security

- The host seals pairing secrets with Windows DPAPI: a copy of its settings file no longer gives them away. Existing pairings are sealed at startup, nothing to pair again
- The client keeps its pairings in a file readable by the macOS user only
- An update is only installed when its SHA-256 checksum is published with it, and only from this repository's releases, over HTTPS
- Pairing locks for 10 minutes after 5 wrong codes in a row, and only one pairing runs at a time: guessing the code from the network would take years
- The host gives up on a connection that has not authenticated within 2 minutes, and frees its slot when the watching client stays silent for 15 seconds: an unknown device can no longer keep the host "busy"
