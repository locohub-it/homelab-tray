#!/usr/bin/env bash
# Read-only temperature reader for HomeLab Tray.
#
# Run it as root ON THE PROXMOX HOST (Proxmox > the node > Shell), then:
#   curl -fsSL https://raw.githubusercontent.com/locohub-it/homelab-tray/main/extras/temp-reader/install.sh | bash
#
# It installs a tiny systemd service that answers on http://<host-ip>:9402/temps with the
# temperatures the kernel exposes in /sys/class/hwmon (CPU, NVMe disks, ...). No extra packages.
# It cannot change anything: it only reads those files and exposes nothing else.
# Non-interactive; safe to run again (it just refreshes the files and restarts the service).
#
# Finally it prints the URL to enter in HomeLab Tray: Settings > Servers > "Temperature reader URL".
set -euo pipefail

if [ "$(id -u)" -ne 0 ]; then
  echo "ERROR: this script must run as root (open the shell as root, or use: curl ... | sudo bash)." >&2
  exit 1
fi
command -v systemctl >/dev/null || { echo "ERROR: systemd (systemctl) not found." >&2; exit 1; }
if ! command -v python3 >/dev/null; then
  if command -v apt-get >/dev/null; then
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq && apt-get install -y -qq python3
  else
    echo "ERROR: python3 is required and could not be installed automatically." >&2
    exit 1
  fi
fi

mkdir -p /opt/homelab-temp-reader
cat > /opt/homelab-temp-reader/temp_reader.py <<'PY'
import glob, json, os
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

def text(path):
    try:
        with open(path) as f:
            return f.read().strip()
    except OSError:
        return None

def milli(path):
    v = text(path)
    try:
        return round(int(v) / 1000, 1) if v is not None else None
    except ValueError:
        return None

def read():
    sensors = []
    for hw in sorted(glob.glob("/sys/class/hwmon/hwmon*")):
        chip = text(hw + "/name") or os.path.basename(hw)
        for f in sorted(glob.glob(hw + "/temp*_input")):
            base = f[:-6]
            c = milli(f)
            if c is None:
                continue
            sensors.append({
                "chip": chip,
                "label": text(base + "_label") or os.path.basename(base),
                "celsius": c,
                "max": milli(base + "_max"),
                "crit": milli(base + "_crit"),
            })
    return {"sensors": sensors}

class Handler(BaseHTTPRequestHandler):
    timeout = 10  # seconds per connection: a client that stalls cannot hold a thread forever
    def do_GET(self):
        if self.path.rstrip("/") != "/temps":
            self.send_response(404); self.end_headers(); return
        try:
            body = json.dumps(read()).encode()
            self.send_response(200)
        except Exception:
            body = json.dumps({"error": "read failed"}).encode()
            self.send_response(500)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)
    def log_message(self, *a):
        pass

ThreadingHTTPServer(("0.0.0.0", 9402), Handler).serve_forever()
PY

cat > /etc/systemd/system/homelab-temp-reader.service <<'UNIT'
[Unit]
Description=Read-only temperature reader for HomeLab Tray
After=network-online.target

[Service]
ExecStart=/usr/bin/python3 /opt/homelab-temp-reader/temp_reader.py
Restart=always
DynamicUser=yes
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
PrivateDevices=yes
CapabilityBoundingSet=
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX
MemoryMax=64M

[Install]
WantedBy=multi-user.target
UNIT

systemctl daemon-reload
systemctl enable homelab-temp-reader
systemctl restart homelab-temp-reader
sleep 2
echo "--- Test:"
python3 -c 'import urllib.request;print(urllib.request.urlopen("http://127.0.0.1:9402/temps",timeout=5).read().decode())'

IP="$(hostname -I 2>/dev/null | tr ' ' '\n' | grep -E '^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$' | head -n1 || true)"
echo
echo "Done. Enter this URL in HomeLab Tray (Settings > Servers > Temperature reader URL):"
echo "  http://${IP:-<this-machine-ip>}:9402/temps"
