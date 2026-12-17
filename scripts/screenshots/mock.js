// Fake backend for the README screenshots: the real interface runs in a browser with invented data.
// Nothing here is shipped with the app and no server is contacted.
(() => {
  const q = new URLSearchParams(location.search);
  const GB = 1024 ** 3, MB = 1024 ** 2, KB = 1024;
  const H = 3600, D = 86400;

  const guest = (srv, vmid, kind, name, ip, port, containers = null, running = true) => ({
    id: `${srv}/${vmid}`, vmid, node: srv, name, kind, running, ip,
    url: `http://${ip}:${port}`, urlIsProxmox: false, proxmoxUrl: "https://192.168.1.10:8006",
    containers, dockerError: null,
  });
  const box = (name, port) => ({ id: name, dockerHost: "docker", name, running: true, url: port ? `http://192.168.1.31:${port}` : null });

  const snapshot = {
    loading: false, flagged: [], lastUpdate: new Date(2026, 0, 15, 18, 42, 7).getTime(),
    sections: [
      { id: "pve1", name: "Mini PC", error: null, errorDetail: null, node: "pve1", rows: [
        guest("pve1", 100, "vm", "homeassistant", "192.168.1.20", 8123),
        guest("pve1", 101, "vm", "truenas", "192.168.1.21", 443),
        guest("pve1", 102, "lxc", "jellyfin", "192.168.1.22", 8096),
        guest("pve1", 103, "lxc", "pi-hole", "192.168.1.23", 80),
      ] },
      { id: "pve2", name: "Server", error: null, errorDetail: null, node: "pve2", rows: [
        guest("pve2", 200, "lxc", "docker", "192.168.1.31", 9443, [
          box("nextcloud", 8080), box("grafana", 3000), box("postgres"), box("n8n", 5678),
        ]),
        guest("pve2", 201, "lxc", "ollama", "192.168.1.32", 11434),
        guest("pve2", 202, "vm", "windows-test", "192.168.1.33", 3389, null, false),
      ] },
    ],
  };

  const server = (n) => ({
    id: n ? "pve2" : "pve1", name: n ? "Server" : "Mini PC", host: n ? "192.168.1.11" : "192.168.1.10",
    tokenId: "root@pam!homelabtray", fingerprint: Array(32).fill("AB").join(":"), hasSecret: true,
    tempReaderUrl: `http://${n ? "192.168.1.11" : "192.168.1.10"}:9402/temps`,
  });
  const config = {
    servers: [server(0), server(1)], dockerHosts: [{ name: "docker", url: "http://192.168.1.31:9403", attachTo: "pve2/200" }],
    urlOverrides: {}, ipOverrides: {}, names: {}, icons: { "pve2/200": "layers" }, gpuMonitors: { "pve2/201": "http://192.168.1.32:9401" },
    refreshSeconds: 300, resourceAlerts: { enabled: true, cpu: 90, ram: 90, disk: 90, minutes: 10 },
    expert: { enabled: true, guestPower: true, nodePower: false, diskHealth: true }, textScale: 1.2, notifications: true, pinned: false,
    detached: q.get("detached"),
    terminalApp: "", menuBarIcon: "rack", language: q.get("lang") || "en",
  };

  const empty = { guest: null, node: null, storages: null, gpuConfigured: false, gpus: null, container: null, temps: null, disks: null };
  const t = (chip, label, celsius) => ({ chip, label, celsius, max: null, crit: 95 });
  const live = {
    "srv:pve1": { ...empty,
      node: { cpu: 0.07, cpus: 4, memUsed: 9.4 * GB, memTotal: 15.5 * GB, uptime: 23 * D + 5 * H },
      storages: [
        { name: "local", used: 21 * GB, total: 94 * GB, avail: 73 * GB },
        { name: "local-lvm", used: 148 * GB, total: 350 * GB, avail: 202 * GB },
      ],
      temps: [t("coretemp", "Package id 0", 47), t("nvme", "Composite", 39)],
      disks: { error: null, items: [
        { label: "SSD 512 GB", node: null, kind: "ssd", size: 512110190592, model: "Example SSD 512", hours: 21301, lifeLeft: 97, level: "ok", reasons: [] },
        { label: "HDD 1 TB", node: null, kind: "hdd", size: 1000204886016, model: "Example HDD 1TB", hours: 25129, lifeLeft: null, level: "warn", reasons: [{ code: "pending", n: 8 }] },
      ] } },
    "pve1/102": { ...empty, guest: { running: true, cpu: 0.18, cpus: 2, mem: 1.1 * GB, maxmem: 2 * GB, disk: 3.6 * GB, maxdisk: 8 * GB, uptime: 9 * D + 2 * H, netin: 1.3 * GB, netout: 24.8 * GB } },
    "c:pve2/200|nextcloud": { ...empty, container: { cpuPct: 12, cpus: 4, memUsed: 412 * MB, memLimit: 8 * GB, netRx: 820 * MB, netTx: 3.4 * GB, uptime: 6 * D + 11 * H } },
    "pve2/201": { ...empty,
      guest: { running: true, cpu: 0.22, cpus: 8, mem: 5.2 * GB, maxmem: 16 * GB, disk: 31 * GB, maxdisk: 64 * GB, uptime: 6 * D + 11 * H, netin: 640 * MB, netout: 95 * MB },
      gpuConfigured: true,
      gpus: [{ name: "NVIDIA GeForce RTX 3060", util: 64, memUsedMb: 7900, memTotalMb: 12288, tempC: 61, powerW: 118, powerLimitW: 170 }] },
  };

  const commands = {
    get_config: () => structuredClone(config),
    get_snapshot: () => snapshot,
    get_panel_state: () => ({ card: !!q.get("detached"), visible: true }),
    get_live: ({ ids }) => Object.fromEntries(ids.filter((i) => live[i]).map((i) => [i, live[i]])),
    get_temp_sensors: () => [
      ["coretemp", "Package id 0", 47, true], ["nvme", "Composite", 39, true], ["nct6779", "SYSTIN", 114, false],
      ["nct6779", "CPUTIN", 128, false], ["nct6779", "AUXTIN0", 72, true], ["nct6779", "AUXTIN3", 13, true],
      ["nct6779", "PCH_CHIP_TEMP", 0, false], ["nct6779", "PECI Agent 0", 47, true],
    ].map(([chip, label, celsius, shown]) => ({ key: `${chip}/${label}`, chip, label, celsius, shown })),
    get_customize_target: () => ({ key: "pve2", original: "Server", kind: "server" }),
    get_container_disk: () => ({ size: 1.4 * GB, guestUsed: 18 * GB, guestTotal: 40 * GB }),
    check_power_permissions: () => ({ guest: true, node: false }),
    list_terminals: () => [{ id: "terminal", name: "Terminal" }],
    "plugin:autostart|is_enabled": () => true,
  };

  let next = 1;
  const callbacks = {};
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: q.get("window") || "main" }, currentWebview: { label: q.get("window") || "main", windowLabel: q.get("window") || "main" } },
    transformCallback: (fn) => ((callbacks[next] = fn), next++),
    unregisterCallback: (id) => delete callbacks[id],
    invoke: async (cmd, args) => {
      if (cmd === "plugin:event|listen") {
        if (args.event === "panel-visible") setTimeout(() => callbacks[args.handler]?.({ event: args.event, id: 1, payload: true }), 20);
        return next++;
      }
      return commands[cmd] ? commands[cmd](args) : null;
    },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
})();
