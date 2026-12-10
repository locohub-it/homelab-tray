# HomeLab Tray

A small tray / menu-bar app for **Windows, macOS and Linux** that lists the VMs, LXC containers and Docker containers of your Proxmox VE servers, shows whether they are running and opens their web page with one click. It is **read-only**: it never starts, stops or changes anything.

> Screenshot: _coming soon_ (`docs/screenshot.png`)

Features (stage A)

- One section per Proxmox server, one row per VM / LXC with a status dot; Docker containers are shown under the guest that runs Docker.
- IP address shown on hover. Click a row to open its web page (the app probes common ports; you can override URLs and IPs in the config file).
- Self-signed Proxmox certificates are supported by **pinning the certificate fingerprint** (trust on first use, you confirm it in Settings).
- Follows the system light / dark theme, adjustable size, English and Italian (add your language by dropping a JSON file, see [CONTRIBUTING.md](CONTRIBUTING.md)).
- Refreshes when you open the panel and every 30 minutes (`refreshSeconds` in the config file).

Planned for the next version: notifications when something stops, live CPU / RAM / disk / GPU details, SSH shortcuts, draggable pinned panel.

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

[`extras/gpu-reader/install.sh`](extras/gpu-reader/install.sh) installs a tiny read-only service inside the guest that has the GPU (needs `nvidia-smi`); it answers on `http://<guest-ip>:9401/gpu`. The GPU details in the panel arrive with the next version.

## Configuration

Settings are stored in `config.json` (permissions `0600` on macOS / Linux, it contains the token secrets):

| OS | Folder |
| --- | --- |
| macOS | `~/Library/Application Support/io.github.locohub-it.homelabtray/` |
| Windows | `%APPDATA%\io.github.locohub-it.homelabtray\` |
| Linux | `~/.config/io.github.locohub-it.homelabtray/` |

Settings > General > **Open configuration file** opens it. Useful keys: `urlOverrides` / `ipOverrides` (`"<serverId>/<vmid>": "…"`), `names` and `icons` (Lucide icon names) for custom names and icons, `refreshSeconds`, `textScale`, `language`.

Coming from the macOS **ProxmoxBar** app? On macOS, Settings > General shows **Import from ProxmoxBar**; the file format is compatible (SF Symbol icons are converted to the closest Lucide icon).

## Build from source

```sh
npm install
npm run tauri dev      # development
npm run tauri build    # release bundles
```

Requires Node 20+, Rust stable and the [Tauri v2 prerequisites](https://v2.tauri.app/start/prerequisites/). Pushing a `v*` tag builds all three platforms with GitHub Actions and creates a draft release.

## License

[MIT](LICENSE). Icons by [Lucide](https://lucide.dev) (ISC / MIT).
