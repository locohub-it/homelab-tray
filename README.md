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
- **Click a row** (or a server title) to expand live details, refreshed every 3 s while open: CPU, RAM, disk, uptime, network; for a server CPU, RAM and every storage. A guest with a GPU reader shows GPU load, VRAM, temperature and power.
- Hover a row to see its IP and the small arrow that opens its web page (the app probes common ports; you can override URLs and IPs). Click a Docker container to open its URL.
- **Right click** opens a native menu: open the page / Proxmox, copy the IP, connect via SSH (servers, LXC and Docker containers inside an LXC), Customize (name, icon, URL, IP, GPU reader).
- **Notifications** when a running VM / LXC / container stops or a server stops answering (once per event). The row gets a red dot and the tray icon shows a badge until everything runs again. Hover an unreachable server to read the exact error.
- **Pin** keeps the panel on top and lets you drag it by its title; the position is remembered.
- **SSH** opens your terminal (macOS: Terminal, iTerm, Ghostty, Warp; Windows: Windows Terminal, PowerShell, Command Prompt; Linux: the usual emulators). Settings > Servers > **Passwordless SSH access** creates a key and copies it to the server.
- Self-signed Proxmox certificates are supported by **pinning the certificate fingerprint** (trust on first use, you confirm it in Settings).
- Follows the system light / dark theme (also the Windows taskbar theme for the tray icon), adjustable size, English and Italian (add your language by dropping a JSON file, see [CONTRIBUTING.md](CONTRIBUTING.md)).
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

## Optional: show Docker containers (read-only socket proxy)

Run [`extras/docker-socket-proxy.yml`](extras/docker-socket-proxy.yml) on the machine that runs Docker (Portainer stack or `docker compose up -d`). It exposes only the container **list**, no changes are possible. Then add a **Docker reader** in Settings with URL `http://<docker-host>:2375` and choose the guest it should appear under.
Only expose it on a trusted network.

## Optional: NVIDIA GPU reader

[`extras/gpu-reader/install.sh`](extras/gpu-reader/install.sh) installs a tiny read-only service inside the guest that has the GPU (needs `nvidia-smi`); it answers on `http://<guest-ip>:9401/gpu`. Put that URL in the guest's **Customize** window (right click > Customize…, field "GPU reader URL"): the GPU block then appears when you expand the row.

## Configuration

Settings are stored in `config.json` (permissions `0600` on macOS / Linux, it contains the token secrets):

| OS | Folder |
| --- | --- |
| macOS | `~/Library/Application Support/io.github.locohub-it.homelabtray/` |
| Windows | `%APPDATA%\io.github.locohub-it.homelabtray\` |
| Linux | `~/.config/io.github.locohub-it.homelabtray/` |

Settings > General > **Configuration** has three buttons: **Import…** (a HomeLab Tray file or an old ProxmoxBar `config.json`; it replaces the current settings), **Export…** (a backup to move to another computer or to keep before formatting) and **Open config file**. The exported file contains the token secrets in clear text (permissions `0600` on macOS / Linux): keep it private.

Useful keys: `urlOverrides` / `ipOverrides` (`"<serverId>/<vmid>": "…"`), `names` and `icons` (Lucide icon names) for custom names and icons, `gpuMonitors`, `terminalApp`, `refreshSeconds`, `textScale`, `language`. Most of them are set from the **Customize** window. Icons imported from ProxmoxBar (SF Symbol names) are converted to Lucide ones automatically when the file is loaded.

## Build from source

```sh
npm install
npm run tauri dev      # development
npm run tauri build    # release bundles
```

Requires Node 20+, Rust stable and the [Tauri v2 prerequisites](https://v2.tauri.app/start/prerequisites/). Pushing a `v*` tag builds all three platforms with GitHub Actions and creates a draft release.

## License

[MIT](LICENSE). Icons by [Lucide](https://lucide.dev) (ISC / MIT).
