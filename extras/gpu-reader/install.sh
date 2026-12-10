#!/usr/bin/env bash
# Read-only NVIDIA GPU reader for HomeLab Tray.
#
# Run it INSIDE the container / VM that can see the GPU (nvidia-smi must work there).
# For a Proxmox LXC, from the Proxmox host shell:
#   pct enter <vmid>
#   bash install.sh          # (or paste the script)
#
# It installs a tiny service that answers on http://<guest-ip>:9401/gpu with GPU usage,
# video memory, temperature and power draw read from nvidia-smi.
# It cannot change anything: it only runs nvidia-smi in query mode.
#
# Then in config.json add (key = "<serverId>/<vmid>"):
#   "gpuMonitors": { "my-server/101": "http://<guest-ip>:9401/gpu" }
# (shown in the panel starting from a later version of HomeLab Tray)
set -euo pipefail

command -v nvidia-smi >/dev/null || { echo "ERROR: nvidia-smi not found in this system."; exit 1; }
command -v python3 >/dev/null || { apt-get update -qq && apt-get install -y -qq python3; }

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
    def do_GET(self):
        if self.path.rstrip("/") != "/gpu":
            self.send_response(404); self.end_headers(); return
        try:
            body = json.dumps(read()).encode()
            self.send_response(200)
        except Exception as e:
            body = json.dumps({"error": str(e)}).encode()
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

[Install]
WantedBy=multi-user.target
UNIT

systemctl daemon-reload
systemctl enable --now homelab-gpu-reader
sleep 2
echo "--- Test:"
python3 -c 'import urllib.request;print(urllib.request.urlopen("http://127.0.0.1:9401/gpu",timeout=5).read().decode())'
