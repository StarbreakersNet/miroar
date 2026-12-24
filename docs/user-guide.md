# Miroar user guide

*[Version française](user-guide.fr.md)*

Miroar shows the screen of a **host** (a Windows computer) on a **client** (a Mac), on your local network, with low latency and sharp text. This guide covers installing both sides, pairing them, the settings, updates and what to do when something goes wrong.

## Contents

- [What Miroar does, and does not do](#what-miroar-does-and-does-not-do)
- [Requirements](#requirements)
- [Install the host](#install-the-host)
- [Install the client](#install-the-client)
- [Add the host on the client](#add-the-host-on-the-client)
- [Pair the client with the host](#pair-the-client-with-the-host)
- [Watch the host](#watch-the-host)
- [Commands for other apps](#commands-for-other-apps)
- [Client settings](#client-settings)
- [Host settings](#host-settings)
- [Updates](#updates)
- [Logs](#logs)
- [Troubleshooting](#troubleshooting)
- [Remove Miroar](#remove-miroar)

## What Miroar does, and does not do

Miroar is for **watching** a screen, not for controlling a computer:

- **Viewing only.** No keyboard, mouse or gamepad input goes from the client to the host. Use the host's own keyboard, mouse and controllers; the client only shows the picture and plays the sound. A tool that shares the keyboard and mouse between machines (Baskul…) can take over with a click on the picture: see [Take control of the host](#control).
- **Protected content shows black.** Video protected by DRM (streaming services, some players and games) is blacked out by Windows when the screen is captured, as in every capture tool. Miroar does not work around it: watch such content directly on the client instead.
- **One client at a time.** While a client watches the host, another client that tries to connect is told the host is busy.
- **Local network first.** The host and the client must reach each other directly, on the same network. To watch from elsewhere, connect the client to your home network through a VPN (WireGuard, Tailscale…); Miroar does not cross routers on its own.

## Requirements

### Host

- Windows 11 (64-bit).
- A graphics card with a recent driver:
  - **NVIDIA** (recommended): a GeForce GTX 16 series, RTX 20 series or newer encodes the best format (HEVC 4:4:4, 10-bit); an older card falls back to what it can encode.
  - **AMD** or **Intel** (Iris Xe, Arc), **experimental**: not tried on real hardware yet. AMD cards encode HEVC 4:2:0 only (colored text a little less sharp); Intel Arc cards also encode 4:4:4.
- The display you want to show connected and turned on: Miroar captures a real display, at its refresh rate. With several displays, you choose which one on the client.
- For HDR: an HDR display, with **Use HDR** turned on in Windows (Settings > System > Display).

### Client

- A Mac with Apple silicon (M1 or later), macOS 13 Ventura or later.
- For 165 fps: a display that runs at 165 Hz. A MacBook's built-in screen goes up to 120 Hz.

### Network

- A **wired** (Ethernet) connection on both sides is strongly recommended: the stream uses 300 to 800 Mbit/s by default. Over Wi-Fi, lower the bitrate (see [Client settings](#client-settings)).
- On the same local network, the client finds the host on its own. Through a VPN or from another subnet, you type the host's IP address: the host's **Status** page shows it.

## Install the host

On Windows, Miroar is an app that runs in the **notification area** (the icons next to the clock).

1. Download `Miroar-Windows-Setup.exe` from the latest [release](https://github.com/StarbreakersNet/miroar/releases/latest).
2. Open it and follow the steps (see [First launch on Windows](#first-launch-on-windows) for the warning of Windows). It installs Miroar for you alone, without administrator rights, in `%LOCALAPPDATA%\Programs\Miroar`, with a shortcut in the Start menu.
3. On the last page, leave **Run Miroar** ticked. The Miroar window opens on its **Status** page, and its icon appears in the notification area.

If you already use a `miroar.exe` extracted from the zip, there is nothing to do: it keeps updating itself. To move to the installed version, run the installer: it closes Miroar and finds your settings and paired clients. You can then delete the old `miroar.exe`, and Windows Firewall may ask its question again.

Without the installer: `Miroar-Windows.zip` holds `miroar.exe` alone. Extract it first, to a folder of your own: Miroar updates itself and needs to write to its folder, which rules out `C:\Program Files`.

Miroar starts by itself when you sign in to Windows, hidden in the notification area (**The host answers from** > **At sign-in** in **Settings** > **General**). Closing the window keeps the host running: clients can still watch it. To open the window again, click the icon (or start `miroar.exe` again); to stop the host, choose **Quit** in the icon's menu. The menu also says whether the host is ready or who is watching it.

### Start with Windows, before sign-in

With **The host answers from** > **With Windows** in **Settings** > **General**, the host runs from the moment Windows starts: a client can watch the sign-in screen, sign-in itself, the lock screen and the administrator prompts (UAC), and the host keeps running when you sign out or switch users. Miroar only shows the screen: to type your password from the client, use a keyboard and mouse sharing app alongside it.

- Windows asks once for **administrator rights** (UAC prompt). Miroar then installs itself as a service, copies `miroar.exe` to `C:\Program Files\Miroar`, allows itself in the firewall on private networks, moves your settings and paired clients there, and restarts. From then on, the icon in the notification area is only a window for the host: **Quit** closes the window, not the host.
- **Pairing** a new client needs a signed-in session: the code shows in the window, which opens once you sign in. Clients already paired watch without it.
- The service installs the updates, as soon as no client is watching, and the window follows.
- To go back, choose **At sign-in** or **By hand**: Windows asks for administrator rights again, the service is removed, and your settings and paired clients come back to your session.

### First launch on Windows

- **"Windows protected your PC"** (SmartScreen): Miroar is not known to SmartScreen. Click **More info**, then **Run anyway**. Windows only asks for the file you downloaded: automatic updates start without this step.
- **Smart App Control**, when it is on, may block Miroar with no button to go on, since Miroar is not signed by a publisher that Windows recognizes. It is in Windows Security > App & browser control > **Smart App Control settings**. Windows has no exception for a single app: Miroar only runs with this protection off, which then no longer covers your other apps either. Before you decide, know that Windows 11 only lets you turn it back on without resetting the computer since version 25H2, updated in April 2026.
- **Windows Firewall** asks whether Miroar may communicate on networks: allow it on **Private networks**. The client connects to the host on TCP port **47300**, and finds it on the local network through mDNS (UDP port 5353).
- Your network must be set as **private** in Windows (Settings > Network & internet > Ethernet or Wi-Fi > **Network profile type** > Private). On a public network, the firewall blocks the client.

If you dismissed the firewall prompt, allow the app afterwards: Windows Security > Firewall & network protection > **Allow an app through firewall** > Change settings > tick `miroar` for **Private**.

### The Status page

At the top, the host's screen: its sun is on the horizon when the host is ready, up while a client watches, and down when nothing listens.

- **Address to type on the client**: the host's IP address, for a client that does not find it on its own. **Copy the address** copies it.
- Whether the host is **Ready**. If it says **Not listening**, another program uses the port: close it, or change the **Port** in the settings (**Network** section), then click **Try again**.
- A warning when Windows treats one of the host's networks as **public**: its firewall then drops the clients that come through it, unless Miroar was allowed on public networks. Set that network to private (see [First launch on Windows](#first-launch-on-windows)).
- While streaming: who is watching, and the main statistics of the host's side. **All measures** unfolds the rest.
- **Paired clients**: the clients allowed to watch, under the device name of their system settings (updated at each connection). **Forget** removes one: if it is watching, its stream stops, and it will have to pair again with a code.
- **Hardware check**: before the first connection, click **Check**. For a few seconds, Miroar captures the display, encodes it and records the sound without a client, then shows what works: the encoder and graphics card, the format it can send (4:4:4 or 4:2:0, 8 or 10-bit, and why it was lowered), HDR and sound. The details are also in the logs.

## Install the client

1. Download `Miroar-macOS.dmg` from the latest [release](https://github.com/StarbreakersNet/miroar/releases/latest) and open it.
2. In the window that opens, drag **Miroar** onto the **Applications** folder. Keep it there: macOS gives network access more reliably to apps in Applications, and updates replace it in place.
3. Eject the **Miroar** disk in the Finder, then open Miroar from Applications. Do not open it from the disk's window: it could not update itself.

`Miroar-macOS.zip` holds the same app: it is the file that updates download.

### First launch on macOS

Miroar is not notarized by Apple, so macOS refuses to open it the first time:

1. Open Miroar. macOS says it cannot check that it is free of malware: click **Done** (or **OK**).
2. Open System Settings > **Privacy & Security**, scroll down to the **Security** section: a line says Miroar was blocked. Click **Open Anyway**, then confirm with your password or Touch ID. The button stays for about an hour after you tried to open Miroar: if it is gone, open Miroar again.
3. Open Miroar again and click **Open**.

macOS only asks once; updates open without this step.

Two more questions from macOS, the first time Miroar connects:

- **"Miroar would like to find and connect to devices on your local network"**: click **Allow**. Without it, the client cannot reach the host. To change your answer later: System Settings > Privacy & Security > **Local Network** > Miroar.
- If the macOS firewall is on (System Settings > Network > Firewall), it asks whether Miroar may accept incoming connections: click **Allow**. The picture and the sound come in over UDP.

## Add the host on the client

In the Miroar app on the client, the **Hosts** page lists, under **On the local network**, the Miroar hosts it hears that are not added yet. Click **Add** next to yours. If yours is missing, click the **Search again** icon next to the title.

If the host does not show there (through a VPN, on another subnet, or with **Visible on the local network** turned off on the host), open **Add a host by its address** instead: a **Name** of your choice and the **Address to type on the client** shown on the host's Status page, then click **Add**.

A host added from the local network that later changes address (a new address from the router, another network card) is found again on its own.

## Pair the client with the host

Pairing happens once per client: it proves to the host that this client is yours, and gives both a shared key that encrypts everything that follows (control, picture and sound).

1. On the client, click **Pair** on the host (a host not paired yet shows **Pair** instead of **Watch**). The stream window opens on its **Pairing** step, and the app's window comes back to ask for a **6-digit code**.
2. On the host, a **Pair a client** window opens by itself, even if Miroar was hidden, and shows the code. If another app keeps the focus, Miroar's taskbar button flashes; the code is also in the menu of its notification area icon. Type it on the client and click **Pair**.

If the client says the host does not answer, no code is shown: the client never reached the host. See [The client can't reach the host](#the-client-cant-reach-the-host).

The host then shows **Watch** on the client, and the client is listed under **Paired clients** on the host; the next connections go straight to the picture. A code is only valid for one request: after a wrong code, click **Try again** in the stream window, or **Watch** in the app, for a new one. After 5 wrong codes in a row, the host refuses pairing for 10 minutes.

## Watch the host

Each added host is drawn with its displays, in their real proportions. The sun tells how it is doing: on the horizon, the host is **Ready**; it rises during the connection and stays up during the stream. A host without a sun was not seen on the local network: it may be off, or reachable through a VPN. To remove a host, open its **…** menu.

Click **Watch** on a paired host. The stream window opens at once, where you left it, and the app's window steps aside. Until the host's picture and sound arrive, the stream window shows the connection's steps: **Host connection**, **Pairing**, **Video stream** and **Audio**. Each one shows for a moment, even when it is instant; once they are all done, the sun is fully up and the title says **The stream is ready**, just before the picture shows. **Cancel**, at the bottom right, stops the connection. If it fails, the stream window says why: **Try again** connects again, **Close** goes back to the app.

- **Stop** in the app or in the stream window's menu, or closing the stream window, ends the stream. The app's window then comes back, as it does when the host stops the stream.
- When the stream window is in the Dock, click Miroar's icon there to bring it back, even if macOS minimizes windows into the app's icon.
- While the stream window is open, click Miroar's icon in the Dock to bring the app's window back: the host shows **Watching**, and the page shows the stream's statistics with **Stop**. Closing it again does not stop the stream. When the stream was started from a command (`miroar watch`) with the app's window closed, Miroar quits once the stream ends. **Quit Miroar** (⌘Q) ends everything.
- Leave full screen with the green light or the **…** menu of the bar, or with ⌃⌘F. **Esc** does not leave it, and keys are not sent to the host.
- **Display**: when the host has several displays, they all show on its card (after a first connection). Click the one to watch, or pick it in the menu of a small card; while watching, the stream switches to it right away. The choice is remembered for each host.
- While watching, the host's card shows the total latency, its last minute and the time spent in each step (**Encoding**, **Network**, **Decoding**, **Display**), then the frames, bitrate and losses. **All measures** unfolds the rest, with the format received and the **Host encoder**. On the other pages, a small tile at the bottom of the menu keeps the stream in sight: click it to go back to it, or stop the stream from there. When the format was lowered (4:2:0 instead of 4:4:4, 8-bit, SDR…), it says why under **Format lowered**. AMD and Intel encoders are marked **Experimental**.
- **Stats over the stream** (see below) shows a panel at the top left of the picture: the connection's quality and latency in large, then the frames, bitrate, losses and sound. With **Detailed stats**, it shows every measure instead, step by step: **Host**, **Link**, **Client** and **Sound**. What needs attention is in orange. The latency in large is the total one: from the image on the host's screen to the same image on the client's screen. The detailed panel shows its steps: **Encoding** and **Sending** on the host; in **Link**, **Received after** (from the host's screen to the frame received by the client), of which **Transfer** is the time on the network, shorter on a faster wired network (2.5 or 10 Gbit/s), and **Round trip** a small message's trip to the host and back; in **Client**, **Decoding**, **To screen**, which includes the wait for the client display's next refresh, and **Evenness**, the average gap between the pace of the frames on the host and on the client: the smaller it is, the smoother the motion.

### The stream window's menu

Move the pointer near the top center of the stream: a bar appears over the picture, and hides again 2.5 seconds after the pointer leaves it. The picture itself no longer moves the window: drag the host's name, on the left of the bar, to move it (or the title bar in **Window**). The pointer hides over the stream once it stops moving.

- The red, yellow and green lights, in **No title bar** and **Full screen**: close the window (which stops the stream), put it in the Dock, enter or leave full screen, for this stream only.
- The dot next to the host's name shows the connection's quality and its latency: **Excellent**, **Fair** or **Poor**.
- **Statistics** shows or hides the statistics over the picture.
- **Crop** hides the black bars on the left and right of a game, and **Back to the whole picture** shows them again (see [Black bars on the sides](#black-bars-on-the-sides)).
- **Hide the host's desktop** leaves only the host's windows, and **Show the host's desktop** brings the desktop back (see [The host's windows without its desktop](#the-hosts-windows-without-its-desktop)).
- **Mute** and the slider set the stream's volume, without changing the client's.
- **Control**, when a command to take control is set, runs it like a click on the picture (see [Take control of the host](#control)).
- **Reconnect** connects to the host again. **Stop** ends the stream, like closing the window.
- **More options** (**…**): **Take control of the host** (⌘ ↩), when a command is set, **Presentation** (**Window**, **No title bar**, **Full screen**, switched without leaving the stream), **Always on top**, which keeps the stream above the other windows, **Automatic crop**, **Reset window position**, which puts the window back where it opened, and **Detailed statistics**, which switches the statistics panel between its main figures and every measure (and shows it).
- **Settings…** (⌘ ,), at the bottom of the same menu, opens the app's settings without stopping the stream. Closing the app's window does not stop it either.

The presentation, the statistics and their detail, the volume, **Always on top**, **Automatic crop** and the hidden desktop chosen here are kept for the next streams, like the settings. The green light does not change the presentation kept. In full screen, macOS's menu bar stays hidden so that it does not cover the bar. In a narrow window, the volume slider leaves the bar; **Mute** stays.

### Black bars on the sides

A game that forces 16:9 on a wider display leaves black bars on its left and right. With **Automatic crop** (on by default), the window tightens around the game a second and a half after the bars appear: they close like a curtain, the game does not move, and the window keeps its height. A shared window then shows only the game. In full screen, the game grows instead.

- As soon as something shows in a hidden bar, such as a notification, the window takes its whole size back. It tightens again a few seconds after the bars are black again, and waits longer each time this happens in the same game.
- Only black, symmetric bars around a usual format (4:3, 16:10, 16:9, 21:9…) are cropped, never the top or the bottom. A game that shows something permanently in a bar, such as a frame rate counter, is not cropped by itself.
- The **Crop** button works in every case, even with **Automatic crop** off: it takes the last bars found in this stream, otherwise those of a 16:9 picture. What is already in the bars is ignored; anything new still brings the whole picture back. Your choice lasts until you click again or another game comes to the front.
- The window comes back to its whole size where you moved it meanwhile, and that size is the one remembered.
- The host must run Miroar 0.9.0 or later. With an older one, only the **Crop** button works, in 16:9, and nothing brings the whole picture back but the button.

### The host's windows without its desktop

**Hide the host's desktop** (off by default) removes the wallpaper and the icons: the host's windows seem to be on the client's own desktop, and what is behind the stream shows between them. The taskbar, the menus and the notifications always show.

- A click between the host's windows goes to what is behind the stream. The host's windows all stay together, in front of the client's windows or behind them.
- The stream window's menu still comes near the top center of the stream: at once over a host window, after a short stop elsewhere. A dashed line then shows the edges of the whole stream.
- In **Window**, the title bar hides too: move the window with the host's name in the menu, which has the red, yellow and green lights meanwhile.
- With **Window outline**, each window of the host gets a shadow and a thin outline.
- The whole picture comes back by itself while the host shows its lock screen or an administrator prompt.
- It has no effect in full screen. An app that shares the stream window shows black instead of the desktop.
- This mode is **experimental**: if the wallpaper still shows at the edge of a window, or if a bit of it is missing, open **Advanced settings of the hidden desktop** in **Settings > Window**. The edge, the rounding and the margin while moving are adjusted there by eye, on the running stream. The host needs version 0.10.4 or later.
- The host must run Miroar 0.10.0 or later; the button says so with an older one.

## Commands for other apps

Shortcuts, Keyboard Maestro, Raycast or a script can start watching a host without opening the app, with the `miroar` command inside the app: `/Applications/Miroar.app/Contents/MacOS/miroar` on macOS.

| Command | What it does |
|---|---|
| `miroar watch Tower` | Watches the host named "Tower" (the name shown in the app, case ignored), as **Watch** does. Its address (`192.168.1.20`) or its id also work |
| `miroar watch Tower --window borderless` | Same, with the stream window `windowed`, `borderless` or `fullscreen`, this time only |
| `miroar watch Tower --display 2` | Same, on the host's display number 2 (its number in the **Display** menu), or `--display "Odyssey Ark"` by its name, this time only |
| `miroar locate Tower --at 0.25,0.6` | Where this point of the watched host is on the client's screen (see below) |
| `miroar stop` | Stops watching |
| `miroar status` | What is watched, one item per line (`running`, `watching`, `host`, `address`, `display`, `connecting`) |
| `miroar hosts` | Saved hosts and those announced on the local network, one per line: name, address, `paired`, `unpaired` or `unsaved`, `announced` or `-` |

- `watch` starts Miroar if needed (without its window) and waits until the stream is shown. A host announced on the local network but not added yet is added. A host not paired yet shows the pairing window first.
- `locate` is for a tool that shares the mouse: when you come back from the host, it can put the cursor back at the same point of the picture. `--at` takes a point of the host's display, from 0 to 1 from its top left corner, and `--display` says which display. The host can be called by the name it has for the commands (see [Control](#control)); an empty host or display means the watched one. The answer is one line, `X,Y DISPLAY`: the position on the client's display, counted the same way, then this display's number. Without an answer, the exit code is 1: nothing watched, another host or display, stream window closed, minimized or covered, or point cut out of the picture. A point in a side bar hidden by the crop gives the nearest edge of the picture. Miroar never moves the cursor itself. The command is ready to copy in **Settings** > **Control**, with the path of Miroar.
- When a command fails (unknown host, host unreachable…), the reason is written on the error output and the exit code is 1; otherwise it is 0.
- `miroar --help` lists the commands. Only the user who runs Miroar can send it commands.

## Client settings

The settings are in the side menu, under **Settings**, in four sections: **Stream**, **Window**, **Control** and **General**. They are saved as you change them. Those of the first three sections apply at the next **Watch**: while a stream runs, the page says so. Stop and watch again to use the new values.

### Stream

#### Video stream

At the top of the card, a drawing shows what the settings do: the size of the picture sent within the host's display, the bands in the sky with 8-bit, the glow of the sun with HDR. The magnifier enlarges text: click it to compare **4:4:4** and **4:2:0**. Below it are the resolution received, the time between two frames, the compression (how many times lighter than the raw picture the stream is) and the share of this client's decoder the stream takes.

| Setting | What it does |
|---|---|
| **Maximum resolution** | **Native** (default): the host display's resolution. A smaller size (2560 × 1440, 1920 × 1080…): a larger host display is reduced by the host before sending, keeping its proportions. Less bitrate and less work for the client, softer picture. Never enlarged: the client scales it with **Picture scaling**. |
| **Frames per second** | Up to 165. The host cannot send more frames than its display shows: set the host display to 165 Hz for 165 fps. |
| **Color** | **4:4:4** keeps text and thin lines sharp (recommended). **4:2:0** is lighter for the network and the decoder, with blurrier colored text. |
| **Bit depth** | **10-bit** (recommended: smoother gradients, required for HDR) or 8-bit. |
| **HDR** | Asks for HDR. The host sends HDR only when its display is in HDR in Windows (Settings > System > Display > **Use HDR**); otherwise the stream stays SDR. |
| **Announced HDR peak** | The peak brightness announced to macOS for the HDR picture, 1000 nits by default. Highlights up to your display's peak are shown as they are; macOS compresses the brighter ones to keep their detail. If highlights look dull or clipped, try a value close to your host display's peak. |
| **Bitrate** | From 20 to 1000 Mbit/s, 500 by default. Higher is closer to the original picture, but needs a fast, wired network. Over Wi-Fi, start around 100 to 150 Mbit/s. The host can cap it (see [Host settings](#host-settings)). |

The line under **Frames per second** tells what this client's decoder can handle. If a setting goes beyond it, the app says so and the host lowers the frame rate to fit. **Defaults** restores the default values of this card.

#### Sound and network

**Host sound**: plays the host's sound on the client. Turn it off to watch without sound.

**Network interface**: **Automatic** (default) lets the system choose the way to the host. Pick an interface (a direct cable to the host, a VPN…) to force the stream through it, even when another route exists. The list shows each interface with its addresses; one that has disappeared shows as *missing*. With an interface chosen, a host found on the local network is reached at the address it announces on that interface. The host needs an address reachable through it: otherwise the app says the interface cannot reach the host.

### Window

At the top of the page, a drawing of this client's screen shows where the window will open and how the picture will fill it. Click its top, middle or bottom part to choose the **Position**.

| Setting | What it does |
|---|---|
| **Presentation** | **Window**: a normal window with a title bar. **No title bar**: only the host's picture is visible, handy to place a wide stream (3840 × 1080 for instance) on half of a large screen. **Full screen**: the picture fills the screen. |
| **Position** | **Last position** (default): the window opens where you left it, remembered separately for each presentation. With **Integer** and **1:1**, only the position is kept: the size follows the stream's pixels. **Center**, **Top half**, **Bottom half**: the window is placed there on the screen. |
| **Picture scaling** | **Integer** (default): each host pixel becomes 1, 2, 3… whole screen pixels, with no blur (a 1080p picture on a 4K screen: ×2), black bars around. **Fit**: the whole picture, as large as possible, with black bars if the proportions differ; the window keeps the stream's proportions. **Fill**: the picture covers the whole window, the edges that overflow are cut off. **Stretch**: the picture covers the whole window, deformed. **1:1**: one host pixel per screen pixel, edges cut off if the picture is larger than the window. |
| **Stats over the stream** | Shows the statistics on top of the picture. |
| **Detailed stats** | Off by default. The statistics panel shows every measure, from host to client, instead of the main ones. |
| **Automatic crop** | On by default. When a game leaves black bars on the left and right, the window tightens around it, then takes its size back as soon as something shows there (see [Black bars on the sides](#black-bars-on-the-sides)). |
| **Hide the host's desktop** | Off by default. Only the host's windows, taskbar, menus and notifications show, over what is behind the stream (see [The host's windows without its desktop](#the-hosts-windows-without-its-desktop)). |
| **Advanced settings of the hidden desktop** | Folded by default. How the host's windows, menus and panels are cut out, applied at once to the running stream; **Defaults** brings the original ones back. |
| **Window outline** | On by default. With **No title bar**, the stream keeps the shadow and thin outline of the other windows, so it lines up with them to the pixel. Turn it off to show only the picture, with nothing around it. |
| **Pause once the stream is ready** | 1 s by default. Once all its steps are done, the connection animation stays this long before the stream shows. Set 0 to see the stream right after the last step. |

### Control

Miroar sends no keyboard or mouse to the host. It can however run a command when you click the picture, so that a tool that shares the keyboard and mouse (Baskul, a script, Shortcuts…) moves them to the watched host.

The horizon line shows the four moments of a stream: **Stream started**, **Control taken**, **Control given back** and **Stream stopped**. A sun rises on those that have a command. Click a moment to see and change its command.

| Setting | What it does |
|---|---|
| **Trigger on the picture** | **Click** (default): a click on the picture, without ⌘, ⌃, ⌥ or ⇧. **Double-click**, **⌥ click**, or **None**: the picture ignores clicks. The bar's **Control** button and ⌘ ↩ always work. |
| **Command to take control** | Runs on a click, the **Control** button or ⌘ ↩. Only one at a time, then a one-second pause: repeated clicks don't run it several times. |
| **Command to give control back** | Runs when the stream ends (stopped, dropped, window closed), if control was taken during it, so the keyboard and mouse never stay on a host you no longer see. During the stream, come back to the client with your tool's shortcut. |
| **Host names for the commands** | Each host's name for the tool, when it knows the host by another name (with Baskul: the host's name shown in Baskul). Empty: the host's name. |
| **Command when the stream starts**, **Command when the stream stops** | Run at the start and the end of each stream. |

**Fill in for Baskul** sets both commands for Baskul, whether the host is its primary machine or a controlled one: `baskul switch "$MIROAR_HOST_ALIAS" --at "$MIROAR_X,$MIROAR_Y" --display "$MIROAR_DISPLAY" --no-bubble` to take control, `baskul switch here` to give it back. The cursor arrives on the host where you clicked in the picture; with the **Control** button or ⌘ ↩, it resumes where it was. Miroar looks for Baskul on the client and writes its full path, even in a subfolder of Applications; when it cannot find it, it says so and uses `/Applications/Baskul.app`. If you move Baskul later, click the button again. It takes Baskul 0.10.0 or later, on all your machines. Commands filled in with an earlier version of Miroar do not change by themselves: click **Fill in for Baskul** again for the cursor to arrive where you click.

**Coming back from the host** gives the command that says where to put the cursor back: when you come back from the host, it can reappear at the same point of the picture, in the stream window, instead of going back to its last position on the client. It suits any tool that shares the keyboard and mouse, as long as it can run a command on the way back and use its answer. That tool moves the cursor, never Miroar. Unfold **With another tool** and replace `HOST`, `X,Y` and `DISPLAY` with what the tool knows of the place it left; the full format is in [Commands for other apps](#commands-for-other-apps). The command holds the path of Miroar: if you move the app, copy it again.

For Baskul, for example, the command is already filled in: click **Copy** under **Example: Baskul**, then paste it once in Baskul, on the client: **Settings**, **Advanced**, **Pointer arrival point**. It takes a version of Baskul later than 0.10.0, on all your machines. When the point is not visible (nothing watched, window minimized or covered), Baskul leaves the cursor at its last position.

**Test** runs the command right away with the watched host, otherwise the first host, and shows its result.

- Commands run through your login shell (zsh, with your `PATH`), in the background, and are stopped after 5 seconds. Their output goes to the client logs. When a command fails, a message appears at the top of the stream window, with the first line of its error.
- The host's details come as environment variables, never pasted into the command: `MIROAR_EVENT`, `MIROAR_TRIGGER`, `MIROAR_HOST_NAME`, `MIROAR_HOST_ALIAS`, `MIROAR_HOST_ID`, `MIROAR_HOST_ADDRESS`, `MIROAR_DISPLAY`, and `MIROAR_X` and `MIROAR_Y`, where the click was in the picture, from 0 to 1 from the top left corner. So a host name cannot run anything. The full list is at the bottom of the section, under **Available variables**.
- The click doesn't get in the way of the window: it moves by the host's name in the bar and resizes by its edges. Clicks in the bar's area, while connecting, with ⌘, ⌃ or ⇧, or drags, run nothing. To only bring the window forward, click its bar.
- Only these settings set the commands: neither the host nor the `miroar` command can change them.

### General

**Language**: **System** (the system language), **Français** or **English**.

**Reset all** puts the stream and window settings back to their original values; the added hosts, the commands and the language are kept.

At the top of the page, the installed version, the updates and the **Update channel**: see [Updates](#updates).

## Host settings

On the host, the settings are in the side menu, under **Settings**, in three sections: **Broadcast**, **Network** and **General**. Changes are kept while you go from one section to another, and lost if you leave the settings without saving. As soon as a setting changes, the bar at the bottom of the window offers **Cancel** and **Save**; it stays in view on the three sections. Click **Save** to apply them all: the port, the visibility and the network interface change at once, the bitrate and the sound apply to the next stream. **Defaults** fills the three sections with the default values, applied once you click **Save**.

### Broadcast

The drawing shows what goes from the host to the client: the width of the link is the maximum bitrate, its bright part the bitrate asked by the client that is watching, and the line below is the sound. Click the host's screen to switch to the test pattern and back.

| Setting | Default | What it does |
|---|---|---|
| **Maximum bitrate** | 1000 Mbit/s | Highest bitrate a client may ask for. |
| **Host sound** | on | Sends the computer's sound (what plays on the default output). |
| **Test pattern (no capture)** | off | Sends a test pattern instead of the display (see [Troubleshooting](#troubleshooting)). |

### Network

At the top of the page, what clients see: the host's name, whether they find it on their own, and the address to type otherwise, with a button to copy it.

| Setting | Default | What it does |
|---|---|---|
| **Name shown to clients** | the computer's name | Name under which clients find the host on the local network. |
| **Visible on the local network** | on | Clients find the host without typing its address. |
| **Port** | `47300` | TCP port clients connect to. If you change it, allow the new port in the firewall, and add `:port` after the address on a client that types it. |
| **Network interface** | Automatic | **Automatic**: clients connect through any interface. Pick one (a direct cable to the client, a VPN…) to accept only the clients that come through it and announce the host only there; the stream leaves by it. If that interface disappears (cable unplugged, VPN off), the Status page says so and no client can connect until it is back or you pick **Automatic**. |

### General

| Setting | Default | What it does |
|---|---|---|
| **The host answers from** | At sign-in | **At sign-in**: starts Miroar, hidden in the notification area, when you sign in to Windows. **With Windows**: the host runs from the sign-in screen on, as a service (see [Start with Windows, before sign-in](#start-with-windows-before-sign-in)). **By hand**: Miroar only runs when you start it. |
| **Install updates automatically** | on | Installs new versions on their own (see [Updates](#updates)). |

The **General** section also holds the installed version, the updates with their **Update channel** (applied at once, without **Save**), and the **Language**. The display to watch is chosen on the client.

## Updates

Both sides look for a new version 30 seconds after they start, then every six hours, among the [releases](https://github.com/StarbreakersNet/miroar/releases) of this repository. A new version is downloaded in the background and checked before it is installed.

- **Client**: when a version is ready, a button appears under the menu, and the **Miroar on this client** card (**Settings** > **General**) says so; its sun rises during the download. Click **Restart to install**, or the update installs when you quit Miroar. The card also shows what changed, in the app's language: the notes of the coming version, otherwise those of the installed one. Notes older than the French translation stay in English. **Check now** looks for a version right away.
- **Host**: the update installs as soon as no client is watching, and Miroar restarts in the notification area. Your settings and paired clients are kept. Turn off **Install updates automatically** to install by hand instead, with **Restart to install** on the **Miroar on this host** card (refused while a client is watching).

### Update channel

**Settings** > **General** > **Update channel**, on the client and on the host, says which versions Miroar installs:

| Channel | What you get |
|---|---|
| **Stable** | Versions already tried in beta. The one to keep if you don't want surprises. |
| **Beta** | New features early, with some bugs possible, and the stable versions too. |
| **Alpha** | Experiments that may not work at all, and everything the other channels get. An alpha may stop the app from starting: you would then reinstall the stable version by hand. Miroar asks for a confirmation. |

A beta or an alpha shows its name beside its number, for example **0.12.0** `beta 2`. Changing the channel looks for a version right away; a version found on the previous channel and not installed yet is dropped, so picking **Beta** then **Stable** again installs nothing.

When you leave **Beta** or **Alpha**, you keep the installed version until your channel has a newer one. To leave it now, click **Go back to … now**: Miroar downloads that version, installs it and restarts, with your settings and pairings kept. On the host, this is refused while a client is watching. Miroar never goes back below 0.11.0.

If a version no longer starts, download the latest stable from the [releases page](https://github.com/StarbreakersNet/miroar/releases/latest) and install it over the current one, as for a first install.

### Update the host from the client

While you watch a host, you don't need to stop to update it. When a new version is ready on the host, the stream's card on the **Hosts** page says so (the button under the menu leads there too), and so does the **General** section of the client's settings:

- **Update the host** installs it on the host. The stream stops while the host restarts, the client shows "… is updating", then watches the host again on its own, on the same display and in the same window mode. This takes a few seconds, up to a minute for a host started with Windows. **Stop waiting** gives up.
- **Update both**, when the client has the same version ready: the host installs first, then the client, and the new client watches the host again once it is back.

When the client is on a more adventurous channel than the host and has a version the host cannot get, the host's card in the client's settings offers it: the same buttons then move the host to the client's channel, and install that version. The host never changes channel without this click.

When the client finds a new version first, it asks the watched host to look for it too. A host or a client older than 0.4.0 does not offer this: update it once by hand, or let it update when nobody watches.

The client and the host may run different versions, on different channels, as long as they understand each other. When they don't, the app says which of the two is too old: update that one. The host does it on its own as soon as nobody watches, otherwise update it by hand from the releases page.

## Logs

The **Logs** page of the app shows what Miroar recorded. On the host, it shows the host's own logs. On the client, it has two tabs:

- **Client**: this Mac's logs.
- **Host**: the logs of the host you are watching, read from the host on demand. Watch a host to see them.

Filter by level (errors, warnings, info, debug), search for a word, **Follow** new lines as they come, load **Older** lines, and **Copy** the visible lines to share them when reporting a problem.

The log files are kept one per day:

- Client: `~/Library/Logs/Miroar` (in Finder: Go > Go to Folder…).
- Host: `%LOCALAPPDATA%\Miroar\logs` (type it in the File Explorer address bar); `%ProgramData%\Miroar\logs` when the host starts with Windows, with the service's own `service-…` files.

## Troubleshooting

### The client can't reach the host

"Can't reach … is the Miroar server running?", or "… does not answer: the host's firewall is most likely blocking Miroar":

1. Check that Miroar runs on the host (its icon in the notification area) and that its Status page says **Ready**.
2. If you typed the address, compare it with **Address to type on the client** on the host's Status page.
3. Check that the network is **private** in Windows and that the firewall allows `miroar` (see [First launch on Windows](#first-launch-on-windows)). "Does not answer" almost always comes from there: the host's Status page warns about a public network. The client may still list the host on the local network, since the host announces itself on its own.
4. On the client, check System Settings > Privacy & Security > **Local Network**: Miroar must be on.
5. Over a VPN: the host and the client must see each other's addresses (the VPN must route between them).
6. If a **Network interface** is chosen on the client or the host, check that the other side has an address reachable through it, or go back to **Automatic**.

### The window stays black

- **Protected content** (DRM) is black by design: see [What Miroar does, and does not do](#what-miroar-does-and-does-not-do).
- The **statistics** tell where it stops: if frames are received but none are decoded, look at the client logs; if the host shows 0 encoded frames, run the **Hardware check** on the host's Status page.
- The host's card on the client greys out a display and says **graphics card not supported** when the mouse is over it: that display is connected to a card Miroar cannot encode with. Pick another display, or plug it into the main card.
- The **Windows lock screen** and administrator prompts (User Account Control) cannot be captured: the picture freezes, then comes back once you are on the desktop again.
- A game in **exclusive fullscreen** can stop the capture: choose **borderless** (or "windowed fullscreen") in the game's display settings.

### Test without capture

To check the network, pairing and sound without the display or the graphics card, turn on **Test pattern (no capture)** in the host's settings (**Broadcast** section), then watch the host. The stream window stays black (the test pattern is not a video the Mac can decode), but the statistics move and the sound plays. If this works and the real stream does not, the problem is on the host's capture or encoding side: run the **Hardware check**. Turn the test pattern off afterwards.

### The stream stops on its own

Changing the host display's **resolution**, or turning **HDR** on or off in Windows, ends the stream: click **Watch** again.

### Stutters, artifacts or crackles

- The picture lags or jerks from time to time: note the hour, then look for the **Latency over** lines in the client's logs. There is one a minute while you watch, with the time of each step on average and in the worst second: the **host** (capture and encoding), the **network**, **decoding** and the **display** of the client.
- Look at **Frames lost / repaired** in the statistics. Losses mean the network does not keep up: lower the **Bitrate**, use a cable rather than Wi-Fi, or check the cables and switch between the two. With an NVIDIA host, a lost frame is repaired by the next one and the picture only pauses for a few milliseconds; AMD and Intel hosts send a full keyframe instead, which can show as a short stutter.
- A low **host** frame rate with an idle desktop is normal: Windows only produces a frame when something on the screen changes.
- Sound crackles: look at **Sound dropouts** and **Longest audio wait** in the statistics (also under **Sound** in the detailed statistics over the stream: **Dropouts** and **Longest wait**), and copy the logs of both sides (Logs page) when reporting the problem. A long wait between arrivals points at the host or the network, a long wait between renders at the client. For each long wait between arrivals, the client's log says how old the sound and the last video frame were when they arrived, which tells whether the host held the sound back or the whole stream was late; the host's log reports its sound read or sent late.

### Pairing

- "This client is no longer paired": the host forgot this client. Click **Watch** again and type the new code.
- "Authentication … failed": the host and this client no longer have the same pairing, or another device answers at the host's address. Check the address shown on the host's Status page. If it is the right one, on the client, **Remove** the host from the list, add it again and type the new code.
- "… is not accepting pairing right now": too many wrong codes, or another pairing in progress. Wait a few minutes.
- "… is already streaming to another client": stop the other client first. A client that vanished without stopping (network cut, Mac asleep) frees the host after 15 seconds.
- A host found on the local network shows "Version … is not compatible": update the older of the two.

### Reporting a problem

Open an [issue](https://github.com/StarbreakersNet/miroar/issues) with the version of both sides (Settings > General, on the client and on the host), what you did, and the lines copied from the Logs page (both tabs).

## Remove Miroar

- **Client**: quit Miroar and move `Miroar.app` to the Trash. Its settings and paired hosts are in `~/Library/Application Support/Miroar`, its logs in `~/Library/Logs/Miroar`.
- **Host**: in Windows, Settings > Apps > **Installed apps** > Miroar > **Uninstall**. If the host starts with Windows, Windows asks for administrator rights: the service, its firewall rule and its logs go too. Your settings and paired clients are kept for a later install, unless you tick **Delete the application data**. The network permission you gave in the firewall prompt stays in the list of Windows Firewall, without effect.
- **Host without the installer** (`miroar.exe` extracted from the zip): set **The host answers from** to **By hand** in **Settings** > **General** (this also removes the service of the start with Windows), choose **Quit** in the icon's menu, then delete `miroar.exe` and its folder. Its settings and paired clients are in `%APPDATA%\Miroar`, its logs in `%LOCALAPPDATA%\Miroar\logs` (and in `%ProgramData%\Miroar\logs` after a start with Windows).
- To stop a client from watching without uninstalling anything: on the host, **Forget** it on the Status page. On the client, **Remove** takes the host off the list.
