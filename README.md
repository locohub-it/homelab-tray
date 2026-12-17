# HomeLab Tray

A small tray / menu-bar app for **Windows, macOS and Linux** that lists the VMs, LXC containers and Docker containers of your Proxmox VE servers, shows whether they are running and opens their web page with one click. It is **read-only**: it never starts, stops or changes anything.

<p align="center">
  <img src="docs/panel-light.png" width="46%" alt="Panel, light theme: two Proxmox servers with their VMs, LXC and Docker containers and live statistics">
  <img src="docs/panel-dark.png" width="46%" alt="Panel, dark theme">
</p>

<details>
<summary>Settings window</summary>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/settings-dark.png">
  <img src="docs/settings-light.png" width="780" alt="Settings window, General tab">
</picture>
</details>

_Pictures of version 0.2 (preview) with invented data._

Features

- One section per Proxmox server, one row per VM / LXC with a status dot; Docker containers are shown under the guest that runs Docker.
- **Click a row** (or a server title) to expand live details, refreshed every 3 s while open: CPU, RAM, disk, uptime, network; for a server CPU, RAM and every storage. A guest with a GPU reader shows GPU load, VRAM, temperature and power. Docker containers work the same way: click the row to expand live CPU, RAM, network and uptime of that container, read through the same read-only Docker reader. Its **Disk** bar is nested: the bar is the disk of the machine the container runs in (LXC only; for a VM only the container size is shown), the blue part is everything used on that disk and the orange part inside it is this container (image and its own files). Images shared by several containers are counted in each of them, and volumes are not counted. It is read once when the row is opened. A server with a temperature reader also lists its temperatures.
- **Disk health (SMART)**, an option of expert mode: an expanded server lists its physical disks (SSD / HDD / NVMe) with a green, yellow or red dot, the life left and the reasons (for example pending sectors). The read-only API key is enough. The disks are read at most every 6 hours (reading can wake a sleeping hard disk), and you get a notification when a disk gets worse.
- Hover a row to see its IP (or port, for Docker containers) and the small arrow that opens its web page (the app probes common ports; you can override URLs and IPs). The arrow is the same on VMs, LXC and Docker containers; clicking the row itself only shows or hides details.
- **Right click** opens a native menu: open the page / Proxmox, copy the IP, connect via SSH (servers, LXC and Docker containers inside an LXC), Customize (name, icon, URL, IP, GPU reader).
- **Notifications** when a running VM / LXC / container stops or a server stops answering (once per event). The row gets a red dot and the tray icon shows a badge until everything runs again. Hover an unreachable server to read the exact error.
- **Pin** keeps the panel on top and lets you drag it by its title; the position is remembered.
- **Detach card**: right click a server, VM, LXC or Docker container > Detach card to keep one machine's live stats in a small always-on-top card you can drag (position remembered). A tray click still shows the full panel; the card's "Back to the panel" button brings the panel back.
- **SSH** opens your terminal (macOS: Terminal, iTerm, Ghostty, Warp; Windows: Windows Terminal, PowerShell, Command Prompt; Linux: the usual emulators). Settings > Servers > **Passwordless SSH access** creates a key and copies it to the server.
- Self-signed Proxmox certificates are supported by **pinning the certificate fingerprint** (trust on first use, you confirm it in Settings).
- Follows the system light / dark theme (also the Windows taskbar theme for the tray icon), adjustable size, a choice of eight tray icons (rack, stack, drive, chip, home, cube, pulse, cloud; Settings > Appearance), English and Italian (add your language by dropping a JSON file, see [CONTRIBUTING.md](CONTRIBUTING.md)).
- Refreshes when you open the panel and every 30 minutes in the background (`refreshSeconds`, minimum 300). Only one instance runs: starting the app again shows the panel.

## Install

Download the latest build from the [Releases](../../releases) page. The builds are **not signed**, so each OS shows a warning the first time.

### macOS

1. Open the `.dmg` and drag **HomeLab Tray** to Applications.
2. The first launch is blocked. Open **System Settings > Privacy & Security**, scroll down and click **Open Anyway** next to "HomeLab Tray".
3. Alternatively, remove the quarantine flag from a terminal:
   ```sh
   xattr -dr com.apple.quarantine "/Applications/HomeLab Tray.app"
   ```
4. macOS asks for the **Local Network** permission: allow it, otherwise the app cannot see your servers.

The app lives in the menu bar (no Dock icon).

### Windows

Run the `.exe` (or `.msi`) installer. If **SmartScreen** says "Windows protected your PC": click **More info**, then **Run anyway**.
The icon appears in the notification area; drag it out of the overflow (`^`) menu if you want it always visible.

### Linux

- **AppImage**: `chmod +x HomeLab.Tray_*.AppImage` and run it.
- **Debian / Ubuntu**: `sudo apt install ./homelab-tray_*.deb`.
- **GNOME** has no tray by default: install the _AppIndicator and KStatusNotifierItem Support_ extension.
- With AppIndicator trays a left click may only open the menu: use **Show panel** in it.

## Create a read-only Proxmox token

On a Proxmox host shell, create an API token with privilege separation and give it the read-only `PVEAuditor` role:

```sh
pveum user token add root@pam homelabtray --privsep 1
pveum acl modify / --tokens 'root@pam!homelabtray' --roles PVEAuditor
```

The first command prints the token **secret** once: copy it. The token ID is `root@pam!homelabtray`.
(You can use another user instead of `root@pam`, e.g. a dedicated `monitor@pve`.)

Then in HomeLab Tray: **Settings > Servers > Add server**, fill in name, address (IP or host name, port 8006 is assumed), token ID and secret, click **Fetch fingerprint** and confirm it, then **Test connection** and **Save**.

If the token has no permission you will see: _Token has no read permission (role PVEAuditor on /)_.

## Optional: show Docker containers (read-only Docker reader)

Run [`extras/docker-reader/docker-compose.yml`](extras/docker-reader/docker-compose.yml) on the machine that runs Docker (Portainer stack or `docker compose up -d`). It starts our own tiny reader (about 250 lines of Python, [`reader.py`](extras/docker-reader/reader.py)) on port **9403**.

- **It exposes only:** the container list (name, running/stopped, published ports), CPU / RAM / network numbers, uptime and disk size.
- **It never exposes:** settings, environment variables (passwords), logs, files, images, volumes or networks. Every other URL answers 404 and nothing can be started, stopped or changed.

Then add a **Docker reader** in Settings with URL `http://<docker-host>:9403` and choose the guest it should appear under.
There is no login: only expose it on a trusted network, bind it to one address (e.g. `"192.168.1.20:9403:9403"` in the compose file) and/or restrict the port with your firewall. Never forward it to the internet.

Coming from the old socket-proxy (port 2375)? Replace the stack with the new file and change the port in the reader URL in Settings to 9403.

## Optional: NVIDIA GPU reader

[`extras/gpu-reader/install.sh`](extras/gpu-reader/install.sh) installs a tiny read-only service inside the guest that has the GPU (needs `nvidia-smi`); it answers on `http://<guest-ip>:9401/gpu`. Put that URL in the guest's **Customize** window (right click > Customize…, field "GPU reader URL"): the GPU block then appears when you expand the row.

## Optional: temperature reader

[`extras/temp-reader/install.sh`](extras/temp-reader/install.sh) installs a tiny read-only service **on the Proxmox host** (no extra packages, only `python3`, which Proxmox already has). It publishes the sensors the kernel exposes in `/sys/class/hwmon` (CPU, NVMe disks…) on `http://<proxmox-ip>:9402/temps`:

```
curl -fsSL https://raw.githubusercontent.com/locohub-it/homelab-tray/main/extras/temp-reader/install.sh | bash
```

Put that URL in **Settings > Servers > Temperature reader URL** (the **How to install** button next to it shows the command). Expanding the server then lists the temperatures; a value turns orange near the sensor's critical limit and red above its maximum. Boards with many sensors (some of them not connected) can be tidied up: right-click the server > **Customize** > **Temperature sensors** lets you choose which ones the panel shows (sensors with impossible values start hidden). Like the other readers it has no authentication: keep it on a trusted network.

## Expert mode (optional extra features)

By default the app only reads. **Settings > Expert > Enable expert mode** unlocks extra features; the ones that change your servers always ask for confirmation. The **disk health** option only reads and works with the read-only token (see Features). The **power commands** below add, on the right-click menu:

- on a VM / LXC: **Start** (stopped) or **Shut down**, **Reboot**, **Force stop** (running);
- on a server header (if enabled): **Reboot server…** and **Shut down server…** (a server that is shut down cannot be turned on again from the app).

You choose which of the two groups is active. Every command asks for confirmation first, and a guest or server you stop this way does not trigger a "went down" notification.

The read-only token cannot do the power commands, so you must grant it extra rights. Run in the Proxmox shell (use your own token ID if it differs):

```sh
pveum role add HomeLabTrayPower --privs "VM.PowerMgmt Sys.PowerMgmt"
pveum acl modify / --tokens 'root@pam!homelabtray' --roles HomeLabTrayPower
```

The role only allows turning things on, off and rebooting: not creating, deleting or changing machines. For VMs and containers only, create the role with just `VM.PowerMgmt`. **Settings > Expert > Permissions** shows what each token is allowed to do (checked when you open the tab) and has a **How to enable** button with these commands.

To revoke: `pveum acl delete / --tokens 'root@pam!homelabtray' --roles HomeLabTrayPower`, or just switch expert mode off.

## Refresh interval and resource alerts

**Settings > General > Updates** sets how often the list (and the check for stopped guests) is refreshed: 1, 5, 15, 30 minutes or 1 hour (default 30 minutes).

**Settings > General > Notifications** can also warn you when a node, VM, LXC container or storage stays at or above a CPU / RAM / disk percentage for a number of minutes (default off; 90 %, 10 minutes). While it is on, the app asks each Proxmox server once a minute for `/cluster/resources` (read-only); you get one notification per problem and a new one only after the value went back below the limit. Docker containers and temperatures are not part of these alerts.

## Configuration

Settings are stored in `config.json` (permissions `0600` on macOS / Linux, it contains the token secrets):

| OS | Folder |
| --- | --- |
| macOS | `~/Library/Application Support/io.github.locohub-it.homelabtray/` |
| Windows | `%APPDATA%\io.github.locohub-it.homelabtray\` |
| Linux | `~/.config/io.github.locohub-it.homelabtray/` |

Settings > General > **Configuration** has three buttons: **Import…** (a HomeLab Tray file or an old ProxmoxBar `config.json`; it replaces the current settings), **Export…** (a backup to move to another computer or to keep before formatting) and **Open config file**. The exported file contains the token secrets in clear text (permissions `0600` on macOS / Linux): keep it private.

Useful keys: `urlOverrides` / `ipOverrides` (`"<serverId>/<vmid>": "…"`), `names` and `icons` (Lucide icon names) for custom names and icons, `gpuMonitors`, `terminalApp`, `refreshSeconds` (60, 300, 900, 1800 or 3600), `resourceAlerts`, `textScale`, `language`. Most of them are set from the **Customize** window. Icons imported from ProxmoxBar (SF Symbol names) are converted to Lucide ones automatically when the file is loaded.

## Build from source

```sh
npm install
npm run tauri dev      # development
npm run tauri build    # release bundles
```

Requires Node 20+, Rust stable and the [Tauri v2 prerequisites](https://v2.tauri.app/start/prerequisites/). Pushing a `v*` tag builds all three platforms with GitHub Actions and creates a draft release.

## License

[MIT](LICENSE). Icons by [Lucide](https://lucide.dev) (ISC / MIT).
