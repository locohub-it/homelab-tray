#!/usr/bin/env bash
# Read-only NVIDIA GPU reader for HomeLab Tray.
#
# Run it as root INSIDE the container / VM that can see the GPU (nvidia-smi must work there).
# For a Proxmox LXC: Proxmox > the CT > Console (or `pct enter <vmid>` on the Proxmox host), then:
#   curl -fsSL https://raw.githubusercontent.com/locohub-it/homelab-tray/main/extras/gpu-reader/install.sh | bash
#
# It installs a tiny systemd service that answers on http://<guest-ip>:9401/gpu with GPU usage,
# video memory, temperature and power draw read from nvidia-smi.
# It cannot change anything: it only runs nvidia-smi in query mode.
# Non-interactive; safe to run again (it just refreshes the files and restarts the service).
#
# Finally it prints the URL to enter in HomeLab Tray: right click the guest > Customize > "GPU reader URL".
set -euo pipefail

if [ "$(id -u)" -ne 0 ]; then
  echo "ERROR: this script must run as root (open the console as root, or use: curl ... | sudo bash)." >&2
  exit 1
fi
command -v nvidia-smi >/dev/null || { echo "ERROR: nvidia-smi not found: run this inside the container/VM that has the NVIDIA GPU." >&2; exit 1; }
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

mkdir -p /opt/homelab-gpu-reader
cat > /opt/homelab-gpu-reader/gpu_reader.py <<'PY'
import json, subprocess
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

FIELDS = "name,utilization.gpu,memory.used,memory.total,temperature.gpu,power.draw,power.limit"

def num(v):
    try:
        return float(v)
    except ValueError:
        return None

def read():
    out = subprocess.run(
        ["nvidia-smi", f"--query-gpu={FIELDS}", "--format=csv,noheader,nounits"],
        capture_output=True, text=True, timeout=5,
    ).stdout
    gpus = []
    for line in out.strip().splitlines():
        p = [x.strip() for x in line.split(",")]
        if len(p) < 7:
            continue
        gpus.append({
            "name": p[0], "util": num(p[1]),
            "mem_used_mb": num(p[2]), "mem_total_mb": num(p[3]),
            "temp_c": num(p[4]), "power_w": num(p[5]), "power_limit_w": num(p[6]),
        })
    return {"gpus": gpus}

class Handler(BaseHTTPRequestHandler):
    timeout = 10  # seconds per connection: a client that stalls cannot hold a thread forever
    def do_GET(self):
        if self.path.rstrip("/") != "/gpu":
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

ThreadingHTTPServer(("0.0.0.0", 9401), Handler).serve_forever()
PY

cat > /etc/systemd/system/homelab-gpu-reader.service <<'UNIT'
[Unit]
Description=Read-only GPU reader for HomeLab Tray
After=network-online.target

[Service]
ExecStart=/usr/bin/python3 /opt/homelab-gpu-reader/gpu_reader.py
Restart=always
DynamicUser=yes
SupplementaryGroups=video
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
CapabilityBoundingSet=
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX
MemoryMax=64M
# no PrivateDevices: nvidia-smi needs /dev/nvidia*

[Install]
WantedBy=multi-user.target
UNIT

systemctl daemon-reload
systemctl enable homelab-gpu-reader
systemctl restart homelab-gpu-reader
sleep 2
echo "--- Test:"
python3 -c 'import urllib.request;print(urllib.request.urlopen("http://127.0.0.1:9401/gpu",timeout=5).read().decode())'

IP="$(hostname -I 2>/dev/null | tr ' ' '\n' | grep -E '^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$' | head -n1 || true)"
echo
echo "Done. Enter this URL in HomeLab Tray (right click the guest > Customize > GPU reader URL):"
echo "  http://${IP:-<this-machine-ip>}:9401/gpu"
