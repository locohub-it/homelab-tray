"""Tests for reader.py with a fake Docker daemon on a temporary unix socket."""
import http.client
import json
import os
import socket
import socketserver
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler

import reader

SECRET = "SuperSecretPassw0rd"

LIST = [
    {"Id": "a" * 64, "Names": ["/web"], "Image": "nginx", "State": "running", "Status": "Up 2 hours",
     "Labels": {"password": SECRET}, "Command": "run --token=" + SECRET,
     "Ports": [{"IP": "0.0.0.0", "PrivatePort": 80, "PublicPort": 8081, "Type": "tcp"},
               {"PrivatePort": 53, "Type": "udp"}],
     "Mounts": [{"Source": "/srv/secret-dir"}], "HostConfig": {"NetworkMode": "bridge"}},
    {"Id": "b" * 64, "Names": ["/db"], "State": "exited", "Ports": [], "Env": ["X=" + SECRET]},
    {"Id": "c" * 64, "Names": ["/homelab-tray-docker-reader"], "State": "running", "Ports": []},
    {"Id": "deadbeefcafe" + "0" * 52, "Names": ["/other"], "State": "running", "Ports": []},
]
STATS = {
    "read": "2024-05-01T12:00:00Z", "name": "/web", "id": "a" * 64,
    "cpu_stats": {"cpu_usage": {"total_usage": 2000, "percpu_usage": [1, 2, 3, 4], "usage_in_kernel": 5},
                  "system_cpu_usage": 20000, "online_cpus": 4, "throttling_data": {"periods": 1}},
    "precpu_stats": {"cpu_usage": {"total_usage": 1900}, "system_cpu_usage": 19000, "online_cpus": 4},
    "memory_stats": {"usage": 300, "limit": 1000, "max_usage": 400,
                     "stats": {"anon": 100, "inactive_file": 50, "cache": 7, "file": 150}},
    "networks": {"eth0": {"rx_bytes": 1000, "tx_bytes": 500, "rx_packets": 9},
                 "eth1": {"rx_bytes": 24, "tx_bytes": 12}},
    "blkio_stats": {"x": SECRET},
}
INFO = {
    "Id": "a" * 64, "LogPath": "/var/lib/docker/containers/x/x-json.log",
    "Config": {"Env": ["DB_PASSWORD=" + SECRET, "API_KEY=abc"], "Cmd": ["run"]},
    "HostConfig": {"Binds": ["/srv/secret-dir:/data"]},
    "Mounts": [{"Source": "/srv/secret-dir", "Destination": "/data"}],
    "State": {"Running": True, "StartedAt": "2024-05-01T12:00:00.123456789Z", "Pid": 42, "Error": SECRET},
    "SizeRw": 5, "SizeRootFs": 1234567,
}
calls = []


class FakeDocker(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        calls.append(self.path)
        p = self.path.split("?")[0]
        body = None
        if p == "/containers/json":
            body = LIST
        elif p == "/containers/web/stats":
            body = STATS
        elif p == "/containers/web/json":
            body = dict(INFO) if "size=1" in self.path else {k: v for k, v in INFO.items() if k != "SizeRootFs"}
        code = 200 if body is not None else 404
        data = json.dumps(body if body is not None else {"message": "No such container: " + SECRET}).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


class UnixServer(socketserver.ThreadingMixIn, socketserver.UnixStreamServer):
    daemon_threads = True

    def get_request(self):
        r, _ = super().get_request()
        return r, ("fake", 0)


class ReaderTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.mkdtemp()
        cls.sock = os.path.join(cls.tmp, "docker.sock")
        cls.fake = UnixServer(cls.sock, FakeDocker)
        threading.Thread(target=cls.fake.serve_forever, daemon=True).start()
        reader.Handler.docker_socket = cls.sock
        cls.srv = reader.Server(("127.0.0.1", 0), reader.Handler)
        cls.port = cls.srv.server_address[1]
        threading.Thread(target=cls.srv.serve_forever, daemon=True).start()

    @classmethod
    def tearDownClass(cls):
        cls.srv.shutdown()
        cls.fake.shutdown()
        reader.Handler.docker_socket = None

    def req(self, path, method="GET"):
        c = http.client.HTTPConnection("127.0.0.1", self.port, timeout=10)
        c.request(method, path)
        r = c.getresponse()
        raw = r.read().decode()
        c.close()
        self.assertNotIn(SECRET, raw)
        self.assertNotIn("secret-dir", raw)
        self.assertNotIn("json.log", raw)
        return r.status, json.loads(raw)

    def test_list(self):
        os.environ["HOSTNAME"] = "deadbeefcafe"
        st, v = self.req("/containers/json?all=1")
        self.assertEqual(st, 200)
        self.assertEqual(v, [
            {"Id": "a" * 64, "Names": ["/web"], "State": "running", "Ports": [
                {"PrivatePort": 80, "PublicPort": 8081, "Type": "tcp", "IP": "0.0.0.0"},
                {"PrivatePort": 53, "Type": "udp"}]},
            {"Id": "b" * 64, "Names": ["/db"], "State": "exited", "Ports": []},
        ])  # own container (by name and by HOSTNAME) is omitted

    def test_list_passes_only_all(self):
        calls.clear()
        self.req("/containers/json?all=1&filters=x&size=1")
        self.assertEqual(calls, ["/containers/json?all=1"])
        calls.clear()
        self.req("/containers/json")
        self.assertEqual(calls, ["/containers/json"])

    def test_stats(self):
        calls.clear()
        st, v = self.req("/containers/web/stats?stream=true&foo=1")
        self.assertEqual(st, 200)
        self.assertEqual(calls, ["/containers/web/stats?stream=false"])
        self.assertEqual(v, {
            "cpu_stats": {"cpu_usage": {"total_usage": 2000, "percpu_usage": [0, 0, 0, 0]},
                          "system_cpu_usage": 20000, "online_cpus": 4},
            "precpu_stats": {"cpu_usage": {"total_usage": 1900}, "system_cpu_usage": 19000, "online_cpus": 4},
            "memory_stats": {"usage": 300, "limit": 1000, "stats": {"inactive_file": 50, "cache": 7}},
            "networks": {"n0": {"rx_bytes": 1000, "tx_bytes": 500}, "n1": {"rx_bytes": 24, "tx_bytes": 12}},
        })

    def test_info(self):
        st, v = self.req("/containers/web/json")
        self.assertEqual(st, 200)
        self.assertEqual(v, {"State": {"Running": True, "StartedAt": "2024-05-01T12:00:00.123456789Z"}})
        st, v = self.req("/containers/web/json?size=1")
        self.assertEqual(v["SizeRootFs"], 1234567)
        self.assertEqual(set(v), {"State", "SizeRootFs"})

    def test_bad_names(self):
        for n in ["-x", ".x", "a%20b", "a%2e%2e", "a" * 129, "a;b", "a$b", "..", "a:b"]:
            st, _ = self.req("/containers/%s/json" % n)
            self.assertEqual(st, 400, n)
            st, _ = self.req("/containers/%s/stats" % n)
            self.assertEqual(st, 400, n)

    def test_unknown_container(self):
        st, v = self.req("/containers/nope/json")
        self.assertEqual(st, 404)

    def test_other_paths_404(self):
        for p in ["/containers/x/logs", "/containers/x/archive", "/containers/x/export", "/info",
                  "/images/json", "/v1.43/containers/json", "/", "/containers/x/exec",
                  "/containers/web/json/extra", "/containers/web/top", "/volumes", "/containers//json"]:
            st, _ = self.req(p)
            self.assertEqual(st, 404, p)

    def test_methods_405(self):
        for m in ["POST", "PUT", "DELETE", "PATCH", "HEAD", "OPTIONS", "FOO"]:
            c = http.client.HTTPConnection("127.0.0.1", self.port, timeout=10)
            c.request(m, "/containers/json")
            self.assertEqual(c.getresponse().status, 405, m)
            c.close()

    def test_long_request_line(self):
        c = http.client.HTTPConnection("127.0.0.1", self.port, timeout=10)
        c.request("GET", "/containers/" + "a" * 5000 + "/json")
        self.assertEqual(c.getresponse().status, 414)

    def test_docker_down(self):
        old = reader.Handler.docker_socket
        reader.Handler.docker_socket = os.path.join(self.tmp, "missing.sock")
        try:
            st, v = self.req("/containers/json")
            self.assertEqual(st, 502)
            self.assertEqual(v, {"error": "docker not reachable"})
        finally:
            reader.Handler.docker_socket = old


class CleanTest(unittest.TestCase):
    def test_garbage_input(self):
        self.assertEqual(reader.clean_list({"a": 1}), [])
        self.assertEqual(reader.clean_stats([]), {})
        self.assertEqual(reader.clean_info(None), {})
        self.assertEqual(reader.clean_info({"State": {"Running": "yes"}}), {"State": {"Running": False}})
        self.assertNotIn("SizeRootFs", reader.clean_info({"SizeRootFs": True}))


if __name__ == "__main__":
    unittest.main()
