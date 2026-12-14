#!/usr/bin/env python3
"""HomeLab Tray - read-only Docker reader.

A tiny HTTP server (Python standard library only) that talks to the local Docker
socket and answers ONLY these three GET requests, with the same JSON shape that
Docker uses, but stripped down to the few fields HomeLab Tray reads:

  GET /containers/json?all=1                -> container list: Id, Names[0], State,
                                               Ports[] (PrivatePort, PublicPort, Type, IP)
  GET /containers/{name}/stats?stream=false -> CPU, memory and network counters
  GET /containers/{name}/json[?size=1]      -> State.Running, State.StartedAt, SizeRootFs

What it exposes: names, running/stopped state, published ports, CPU/RAM/network
numbers, start time and disk size of each container.

What it NEVER exposes (nothing is passed through, every answer is rebuilt from a
whitelist): environment variables (passwords), settings, mounts, labels, images,
logs, files (archive/export), exec, volumes, networks, host info. Any other path
is 404, any method other than GET is 405. It cannot start, stop or change anything.

There is no authentication: run it only on a trusted LAN (see docker-compose.yml).

Environment: BIND (default 0.0.0.0), PORT (default 9403), HOSTNAME (set by Docker,
used to hide this reader's own container from the list).
"""
import http.client
import json
import os
import re
import socket
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlsplit

DOCKER_SOCKET = "/var/run/docker.sock"
DOCKER_TIMEOUT = 25          # seconds; ?size=1 can be slow on big hosts
MAX_DOCKER_BYTES = 32 * 1024 * 1024
CLIENT_TIMEOUT = 10          # seconds per client socket (slowloris)
MAX_REQUEST_LINE = 2048
MAX_CONCURRENT = 16          # parallel calls to Docker
SELF_NAME = "homelab-tray-docker-reader"
NAME_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9_.-]{0,127}$")
PATH_RE = re.compile(r"^/containers/([^/]+)/(stats|json)$")

# few headers allowed (stdlib default is 100)
http.client._MAXHEADERS = 30

_slots = threading.BoundedSemaphore(MAX_CONCURRENT)


class DockerError(Exception):
    def __init__(self, status):
        super().__init__(status)
        self.status = status


class _UnixConnection(http.client.HTTPConnection):
    def __init__(self, path, timeout):
        super().__init__("localhost", timeout=timeout)
        self._path = path

    def connect(self):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.settimeout(self.timeout)
        self.sock.connect(self._path)


def docker_get(path, sock_path=None):
    """GET `path` from Docker, return the parsed JSON. Raises DockerError(status)."""
    if not _slots.acquire(blocking=False):
        raise DockerError(503)
    conn = None
    try:
        conn = _UnixConnection(sock_path or DOCKER_SOCKET, DOCKER_TIMEOUT)
        conn.request("GET", path, headers={"Host": "docker", "Connection": "close"})
        resp = conn.getresponse()
        body = resp.read(MAX_DOCKER_BYTES + 1)
        if len(body) > MAX_DOCKER_BYTES:
            raise DockerError(502)
        if resp.status == 404:
            raise DockerError(404)
        if resp.status != 200:
            raise DockerError(502)
        return json.loads(body)
    except DockerError:
        raise
    except Exception:
        raise DockerError(502)
    finally:
        if conn is not None:
            conn.close()
        _slots.release()


# ---- whitelists: build NEW dicts, never pass Docker's objects through ----------------------------

def _num(v):
    """A plain number or None (booleans and strings are dropped)."""
    if isinstance(v, bool) or not isinstance(v, (int, float)):
        return None
    return v


def _str(v, limit=256):
    return v[:limit] if isinstance(v, str) else None


def _only(d, **kinds):
    """Copy from dict d only the numeric keys listed in kinds (value ignored)."""
    out = {}
    if isinstance(d, dict):
        for k in kinds:
            n = _num(d.get(k))
            if n is not None:
                out[k] = n
    return out


def clean_list(data, self_id_prefix=None):
    out = []
    for c in data if isinstance(data, list) else []:
        if not isinstance(c, dict):
            continue
        cid = _str(c.get("Id"), 128) or ""
        names = [n for n in (c.get("Names") or []) if isinstance(n, str)][:1]
        names = [n[:256] for n in names]
        if SELF_NAME in "".join(names):
            continue
        if self_id_prefix and len(self_id_prefix) >= 12 and cid.startswith(self_id_prefix):
            continue
        ports = []
        for p in (c.get("Ports") or [])[:64]:
            if not isinstance(p, dict):
                continue
            q = _only(p, PrivatePort=0, PublicPort=0)
            t, ip = _str(p.get("Type"), 16), _str(p.get("IP"), 64)
            if t is not None:
                q["Type"] = t
            if ip is not None:
                q["IP"] = ip
            ports.append(q)
        item = {"Id": cid, "Names": names, "Ports": ports}
        state = _str(c.get("State"), 32)
        if state is not None:
            item["State"] = state
        out.append(item)
    return out


def _cpu(c):
    out = {}
    if not isinstance(c, dict):
        return out
    usage = c.get("cpu_usage")
    cu = _only(usage, total_usage=0)
    if isinstance(usage, dict) and isinstance(usage.get("percpu_usage"), list):
        # the app only counts the entries
        cu["percpu_usage"] = [0] * min(len(usage["percpu_usage"]), 4096)
    out["cpu_usage"] = cu
    out.update(_only(c, system_cpu_usage=0, online_cpus=0))
    return out


def clean_stats(data):
    if not isinstance(data, dict):
        return {}
    mem = data.get("memory_stats")
    mem = mem if isinstance(mem, dict) else {}
    m = _only(mem, usage=0, limit=0)
    m["stats"] = _only(mem.get("stats"), inactive_file=0, cache=0)
    nets = {}
    src = data.get("networks")
    if isinstance(src, dict):
        for i, n in enumerate(list(src.values())[:64]):
            nets["n%d" % i] = _only(n, rx_bytes=0, tx_bytes=0)
    return {
        "cpu_stats": _cpu(data.get("cpu_stats")),
        "precpu_stats": _cpu(data.get("precpu_stats")),
        "memory_stats": m,
        "networks": nets,
    }


def clean_info(data):
    if not isinstance(data, dict):
        return {}
    st = data.get("State")
    st = st if isinstance(st, dict) else {}
    out = {"State": {"Running": st.get("Running") is True}}
    started = _str(st.get("StartedAt"), 40)
    if started is not None:
        out["State"]["StartedAt"] = started
    size = _num(data.get("SizeRootFs"))
    if size is not None:
        out["SizeRootFs"] = size
    return out


# ---- HTTP ----------------------------------------------------------------------------------------

class Handler(BaseHTTPRequestHandler):
    timeout = CLIENT_TIMEOUT
    server_version = "homelab-tray-docker-reader"
    sys_version = ""
    docker_socket = None  # tests can point this to a fake daemon

    def log_message(self, *args):
        pass  # nothing is logged

    def send_error(self, code, message=None, explain=None):
        self._json(code, {"error": {400: "bad request", 404: "not found", 405: "method not allowed",
                                    414: "request too long"}.get(code, "error")})

    def _json(self, status, obj):
        body = json.dumps(obj, separators=(",", ":")).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("Connection", "close")
        self.end_headers()
        self.wfile.write(body)

    def handle_one_request(self):
        try:
            line = self.rfile.readline(MAX_REQUEST_LINE + 1)
            self.raw_requestline = line
            if len(line) > MAX_REQUEST_LINE:
                self.requestline = self.request_version = self.command = ""
                self.close_connection = True
                self.send_error(414)
                return
            if not line:
                self.close_connection = True
                return
            if not self.parse_request():
                return
            if self.command == "GET":
                self.do_GET()
            else:
                self.send_error(405)
            self.wfile.flush()
        except (socket.timeout, OSError):
            self.close_connection = True

    def do_GET(self):
        self.close_connection = True
        u = urlsplit(self.path)
        q = parse_qs(u.query, keep_blank_values=True)
        try:
            if u.path == "/containers/json":
                dq = "?all=1" if q.get("all") == ["1"] else ""
                data = docker_get("/containers/json" + dq, self.docker_socket)
                me = os.environ.get("HOSTNAME", "")
                return self._json(200, clean_list(data, me if re.fullmatch(r"[0-9a-f]{12,64}", me) else None))
            m = PATH_RE.match(u.path)
            if not m:
                return self._json(404, {"error": "not found"})
            name, what = m.groups()
            if not NAME_RE.match(name):
                return self._json(400, {"error": "bad container name"})
            safe = "/containers/%s/" % name  # NAME_RE only allows URL-safe characters
            if what == "stats":
                data = docker_get(safe + "stats?stream=false", self.docker_socket)
                return self._json(200, clean_stats(data))
            dq = "?size=1" if q.get("size") == ["1"] else ""
            data = docker_get(safe + "json" + dq, self.docker_socket)
            return self._json(200, clean_info(data))
        except DockerError as e:
            if e.status == 404:
                return self._json(404, {"error": "not found"})
            if e.status == 503:
                return self._json(503, {"error": "busy"})
            return self._json(502, {"error": "docker not reachable"})
        except Exception:
            return self._json(500, {"error": "internal error"})


class Server(ThreadingHTTPServer):
    daemon_threads = True
    request_queue_size = 32


def main():
    bind = os.environ.get("BIND", "0.0.0.0")
    port = int(os.environ.get("PORT", "9403"))
    Server((bind, port), Handler).serve_forever()


if __name__ == "__main__":
    main()
