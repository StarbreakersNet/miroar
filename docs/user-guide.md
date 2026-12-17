# Miroar user guide

*[Version française](user-guide.fr.md)*

Miroar shows the screen of a **host** (a Windows computer) on a **client** (a Mac), on your local network, with low latency and sharp text. This guide covers installing both sides, pairing them, the settings, updates and what to do when something goes wrong.

## Contents

- [What Miroar does, and does not do](#what-miroar-does-and-does-not-do)
- [Requirements](#requirements)
- [Install the host](#install-the-host)
- [Install the client](#install-the-client)
- [Pair the client with the host](#pair-the-client-with-the-host)
- [Watch the host](#watch-the-host)
- [Client settings](#client-settings)
- [Host settings](#host-settings)
- [Updates](#updates)
- [Logs](#logs)
- [Troubleshooting](#troubleshooting)
- [Remove Miroar](#remove-miroar)

## What Miroar does, and does not do

Miroar is for **watching** a screen, not for controlling a computer:

- **Viewing only.** No keyboard, mouse or gamepad input goes from the client to the host. Use the host's own keyboard, mouse and controllers; the client only shows the picture and plays the sound.
- **Protected content shows black.** Video protected by DRM (streaming services, some players and games) is blacked out by Windows when the screen is captured, as in every capture tool. Miroar does not work around it: watch such content directly on the client instead.
- **One client at a time.** While a client watches the host, another client that tries to connect is told the host is busy.
- **Local network first.** The host and the client must reach each other directly, on the same network. To watch from elsewhere, connect the client to your home network through a VPN (WireGuard, Tailscale…); Miroar does not cross routers on its own.

## Requirements

### Host

- Windows 11 (64-bit).
- An NVIDIA graphics card with a recent driver. A GeForce GTX 16 series, RTX 20 series or newer encodes the best format (HEVC 4:4:4, 10-bit); an older card falls back to what it can encode.
- The display you want to show connected and turned on: Miroar captures a real display, at its resolution and refresh rate.
- For HDR: an HDR display, with **Use HDR** turned on in Windows (Settings > System > Display).

### Client

- A Mac with Apple silicon (M1 or later), macOS 13 Ventura or later.
- For 165 fps: a display that runs at 165 Hz. A MacBook's built-in screen goes up to 120 Hz.

### Network

- A **wired** (Ethernet) connection on both sides is strongly recommended: the stream uses 300 to 800 Mbit/s by default. Over Wi-Fi, lower the bitrate (see [Client settings](#client-settings)).
- The host's IP address on your network (for example `192.168.1.20`). On the host: Settings > Network & internet > Ethernet (or Wi-Fi) > **IPv4 address**. Giving the host a fixed address in your router avoids typing a new one later.

## Install the host

1. Download `Miroar-Server-Windows.zip` from the latest [release](https://github.com/StarbreakersNet/miroar/releases/latest).
2. Extract it to a folder of your own that you keep, for example `C:\Users\<you>\Miroar`. Avoid `C:\Program Files`: Miroar updates itself and needs to write to its folder.
3. Start `miroar-server.exe`. A console window opens and shows what the server does; leave it open while you want to be watched.

### First launch on Windows

- **"Windows protected your PC"** (SmartScreen): Miroar is not known to SmartScreen. Click **More info**, then **Run anyway**. Windows only asks for the file you downloaded: automatic updates start without this step.
- **Windows Firewall** asks whether `miroar-server` may communicate on networks: allow it on **Private networks**. The client connects to the host on TCP port **47300**.
- Your network must be set as **private** in Windows (Settings > Network & internet > Ethernet or Wi-Fi > **Network profile type** > Private). On a public network, the firewall blocks the client.

If you dismissed the firewall prompt, allow the app afterwards: Windows Security > Firewall & network protection > **Allow an app through firewall** > Change settings > tick `miroar-server` for **Private**.

### Check the host

Before the first connection, you can check that the host can capture and encode without a client. Open a terminal in the Miroar folder (in File Explorer, right-click the folder background > **Open in Terminal**) and run:

```
.\miroar-server.exe --check
```

For a few seconds, it captures the display, encodes it with NVENC and records the sound, then reports what works: capture, encoding format (4:4:4 or 4:2:0, 8 or 10-bit), HDR and sound. A line in red says what failed; see [Troubleshooting](#troubleshooting).

## Install the client

1. Download `Miroar-macOS.zip` from the latest [release](https://github.com/StarbreakersNet/miroar/releases/latest). Safari unzips it on its own; otherwise, double-click the zip.
2. Move `Miroar.app` to the **Applications** folder. Keep it there: macOS gives network access more reliably to apps in Applications, and updates replace it in place.

### First launch on macOS

Miroar is not notarized by Apple, so macOS refuses to open it the first time:

1. Open Miroar. macOS says it cannot check that it is free of malware: click **Done** (or **OK**).
2. Open System Settings > **Privacy & Security**, scroll down to the **Security** section: a line says Miroar was blocked. Click **Open Anyway**, then confirm with your password or Touch ID.
3. Open Miroar again and click **Open**.

macOS only asks once; updates open without this step.

Two more questions from macOS, the first time Miroar connects:

- **"Miroar would like to find and connect to devices on your local network"**: click **Allow**. Without it, the client cannot reach the host. To change your answer later: System Settings > Privacy & Security > **Local Network** > Miroar.
- If the macOS firewall is on (System Settings > Network > Firewall), it asks whether Miroar may accept incoming connections: click **Allow**. The picture and the sound come in over UDP.

## Pair the client with the host

Pairing happens once per client: it proves to the host that this client is yours, and gives both a shared key that encrypts everything that follows (control, picture and sound).

1. Start the server on the host.
2. In the Miroar app on the client, under **Hosts**, fill in **Add a host**: a **Name** of your choice and the host's **IP address**, then click **Add**.
3. Click **Watch** on the new host. The client asks for a **6-digit code**.
4. On the host, the console shows `Pairing code to enter on the client: 123456`. Type it on the client and click **Pair**.

The host is then marked **Paired**, and the next connections go straight to the picture. A wrong code is refused: click **Watch** again for a new code.

## Watch the host

Click **Watch** on a paired host. A separate stream window opens with the host's picture and sound; the app shows **Watching** next to the host.

- **Stop** in the app, or close the stream window, ends the stream.
- In fullscreen, **Esc** leaves fullscreen. No other key does anything: keys are not sent to the host.
- **Stats over the stream** (see below) shows the frame rates, bitrate, latency and losses on top of the picture.

## Client settings

The **Settings** page applies to the next stream: stop and watch again to use new values.

### Video stream

| Setting | What it does |
|---|---|
| **Resolution** | The stream size asked of the host. Today the host sends its display at its own resolution. |
| **Frames per second** | Up to 165. The host cannot send more frames than its display shows: set the host display to 165 Hz for 165 fps. |
| **Color** | **4:4:4** keeps text and thin lines sharp (recommended). **4:2:0** is lighter for the network and the decoder, with blurrier colored text. |
| **Bit depth** | **10-bit** (recommended: smoother gradients, required for HDR) or 8-bit. |
| **HDR** | Asks for HDR. The host sends HDR only when its display is in HDR in Windows (Settings > System > Display > **Use HDR**); otherwise the stream stays SDR. |
| **Announced HDR peak** | The peak brightness announced to macOS for the HDR picture, 1000 nits by default. Highlights up to your display's peak are shown as they are; macOS compresses the brighter ones to keep their detail. If highlights look dull or clipped, try a value close to your host display's peak. |
| **Bitrate** | From 20 to 1000 Mbit/s, 500 by default. Higher is closer to the original picture, but needs a fast, wired network. Over Wi-Fi, start around 100 to 150 Mbit/s. The host can cap it (see [Host settings](#host-settings)). |

The line under these settings tells what this client's decoder can handle. If a setting goes beyond it, the app says so and the host lowers the frame rate to fit. **Defaults** restores the default values.

### Stream window

| Setting | What it does |
|---|---|
| **Presentation** | **Window**: a normal window with a title bar. **No title bar**: only the host's picture is visible, handy to place a wide stream (3840 × 1080 for instance) on half of a large screen. **Full screen**: the picture fills the screen. |
| **Position** | **Last position** (default): the window opens where you left it, remembered separately for each presentation. **Center**, **Top half**, **Bottom half**: the window is placed there on the screen, at the stream's aspect ratio. |
| **Stats over the stream** | Shows the statistics on top of the picture. |
| **Host sound** | Plays the host's sound on the client. Turn it off to watch without sound. |

### Interface

**Language**: French, English, or the system language.

## Host settings

The host's settings are in `miroar-server.toml`, next to `miroar-server.exe`. Open it with Notepad, change a value, save, then restart the server. A missing line keeps its default value.

| Setting | Default | What it does |
|---|---|---|
| `port` | `47300` | TCP port the client connects to. If you change it, allow the new port in the firewall. |
| `name` | the computer's name | Name the host gives itself in its logs. |
| `display` | `0` | Display to capture: `0` for the first one, `1` for the second, in Windows order. |
| `max_bitrate_kbps` | `1000000` | Highest bitrate a client may ask for, in kbit/s (1,000,000 = 1000 Mbit/s). |
| `audio` | `true` | Sends the computer's sound (what plays on the default output). |
| `auto_update` | `true` | Installs new versions on its own (see [Updates](#updates)). |
| `test_pattern` | `false` | Sends a test pattern instead of the display (see [Troubleshooting](#troubleshooting)). |

## Updates

Both sides look for a new version 30 seconds after they start, then every six hours, among the [releases](https://github.com/StarbreakersNet/miroar/releases) of this repository. A new version is downloaded in the background and checked before it is installed.

- **Client**: when a version is ready, a button appears under the menu, and the **Updates** card of the settings says so. Click **Restart to install**, or the update installs when you quit Miroar. The card also shows what changed: the notes of the coming version, otherwise those of the installed one. **Check now** looks for a version right away.
- **Host**: the update installs as soon as no client is watching, and the server restarts by itself. Your `miroar-server.toml` is kept. Set `auto_update = false` to update by hand instead.

The client and the host should run the same version. If one updated before the other, the app says the server runs a different version: wait for the host to update (it does so as soon as nobody watches), or update it by hand from the releases page.

## Logs

The **Logs** page of the app shows what Miroar recorded, in two tabs:

- **Client**: this Mac's logs.
- **Host**: the logs of the host you are watching, read from the host on demand. Watch a host to see them.

Filter by level (errors, warnings, info, debug), search for a word, **Follow** new lines as they come, load **Older** lines, and **Copy** the visible lines to share them when reporting a problem.

The log files are kept one per day:

- Client: `~/Library/Logs/Miroar` (in Finder: Go > Go to Folder…).
- Host: `%LOCALAPPDATA%\Miroar\logs` (type it in the File Explorer address bar).

## Troubleshooting

### The client can't reach the host

"Can't reach … is the Miroar server running?":

1. Check that the server's console is open on the host and shows `listening on port 47300`.
2. Check the IP address you typed against the host's (see [Requirements](#network)).
3. Check that the network is **private** in Windows and that the firewall allows `miroar-server` (see [First launch on Windows](#first-launch-on-windows)).
4. On the client, check System Settings > Privacy & Security > **Local Network**: Miroar must be on.
5. Over a VPN: the host and the client must see each other's addresses (the VPN must route between them).

### The window stays black

- **Protected content** (DRM) is black by design: see [What Miroar does, and does not do](#what-miroar-does-and-does-not-do).
- The **statistics** tell where it stops: if frames are received but none are decoded, look at the client logs; if the host shows 0 encoded frames, run `--check` on the host.
- The **Windows lock screen** and administrator prompts (User Account Control) cannot be captured: the picture freezes, then comes back once you are on the desktop again.
- A game in **exclusive fullscreen** can stop the capture: choose **borderless** (or "windowed fullscreen") in the game's display settings.

### Test without capture

To check the network, pairing and sound without the display or the NVIDIA card, start the server with a test pattern:

```
.\miroar-server.exe --test-pattern
```

The stream window stays black (the test pattern is not a video the Mac can decode), but the statistics move and the sound plays. If this works and the real stream does not, the problem is on the host's capture or encoding side: run `--check`.

### The stream stops on its own

Changing the host display's **resolution**, or turning **HDR** on or off in Windows, ends the stream: click **Watch** again.

### Stutters, artifacts or crackles

- Look at **Frames lost / repaired** in the statistics. Losses mean the network does not keep up: lower the **Bitrate**, use a cable rather than Wi-Fi, or check the cables and switch between the two.
- A low **host** frame rate with an idle desktop is normal: Windows only produces a frame when something on the screen changes.
- Sound crackles: look at **Sound dropouts** in the statistics and copy the logs of both sides (Logs page) when reporting the problem.

### Pairing

- "This client is no longer paired" or "Authentication … failed": the host forgot this client (or the reverse). Click **Watch** again and type the new code.
- "… is already streaming to another client": stop the other client first.

### Reporting a problem

Open an [issue](https://github.com/StarbreakersNet/miroar/issues) with the version of both sides (Settings > Updates on the client, the line `Miroar host … started` in the host's console), what you did, and the lines copied from the Logs page (both tabs).

## Remove Miroar

- **Client**: quit Miroar and move `Miroar.app` to the Trash. Its settings and paired hosts are in `~/Library/Application Support/Miroar`, its logs in `~/Library/Logs/Miroar`.
- **Host**: close the server and delete its folder. Its paired clients are in `%APPDATA%\Miroar`, its logs in `%LOCALAPPDATA%\Miroar\logs`.
- To forget a client without uninstalling: on the client, **Remove** the host from the list; the next connection asks for a new code.
