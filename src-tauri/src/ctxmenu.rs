//! Native context menu of the panel rows (guest, server, Docker container).
//! `entries` decides what is in the menu (pure, tested); `show` builds and pops it up;
//! `handle_event` runs the chosen action.

use crate::commands;
use crate::config::AppConfig;
use crate::panel;
use crate::power::{self, PowerAction, PowerCall};
use crate::proxmox::{host_with_port, GuestKind};
use crate::refresh::Snapshot;
use crate::ssh;
use crate::state::AppState;
use crate::terminal::{self, Job};
use serde::{Deserialize, Serialize};
use tauri::menu::{ContextMenu, Menu, MenuItem, PredefinedMenuItem};
use tauri::{AppHandle, Manager};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_notification::NotificationExt;

/// What the Customize window edits.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CustomizeTarget {
    /// key in names / icons / urlOverrides ...: "<serverId>/<vmid>", "<serverId>" or "docker:<host>/<name>"
    pub key: String,
    pub original: String,
    /// "guest" | "server" | "container"
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CtxAction {
    OpenUrl(String),
    CopyText(String),
    Ssh(Job),
    Customize(CustomizeTarget),
    /// Shows this machine as the detached card; the value is its live id (see `live_id`).
    Detach(String),
    /// expert mode: asks for confirmation, then sends the command
    Power(PowerCall),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Label {
    Open(String),
    OpenProxmox,
    CopyIp,
    Ssh,
    Customize,
    Detach,
    Power(PowerAction),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    Item { label: Label, enabled: bool, action: Option<CtxAction> },
    Separator,
}

fn item(label: Label, action: CtxAction) -> Entry {
    Entry::Item { label, enabled: true, action: Some(action) }
}

fn display_name(cfg: &AppConfig, key: &str, original: &str) -> String {
    let n = cfg.names.get(key).map(|s| s.trim()).unwrap_or("");
    if n.is_empty() { original.to_string() } else { n.to_string() }
}

/// The id the panel passes to `get_live` for a row (also the value stored in `detached`).
pub fn live_id(kind: &str, id: &str, parent: Option<&str>) -> String {
    match (kind, parent) {
        ("server", _) => format!("srv:{id}"),
        ("container", Some(p)) => format!("c:{p}|{id}"),
        _ => id.to_string(),
    }
}

fn power_item(action: PowerAction, call: PowerCall) -> Entry {
    item(Label::Power(action), CtxAction::Power(call))
}

/// The menu for a row. `kind`: "guest" (id = "<serverId>/<vmid>"), "server" (id = server id),
/// "container" (id = container id, `parent` = id of the guest it is shown under).
pub fn entries(snap: &Snapshot, cfg: &AppConfig, kind: &str, id: &str, parent: Option<&str>) -> Vec<Entry> {
    let mut out = Vec::new();
    match kind {
        "guest" => {
            let Some((sec, row)) = snap.sections.iter().find_map(|s| s.rows.iter().find(|r| r.id == id).map(|r| (s, r))) else {
                return out;
            };
            if !row.url_is_proxmox {
                out.push(item(Label::Open(row.url.clone()), CtxAction::OpenUrl(row.url.clone())));
            }
            out.push(item(Label::OpenProxmox, CtxAction::OpenUrl(row.proxmox_url.clone())));
            out.push(Entry::Item {
                label: Label::CopyIp,
                enabled: row.ip.is_some(),
                action: row.ip.clone().map(CtxAction::CopyText),
            });
            if let Some(s) = cfg.server(&sec.id) {
                if let Some(argv) = ssh::lxc_argv(&s.ssh_user_or_root(), &s.host, row.vmid, row.kind == GuestKind::Lxc) {
                    out.push(item(Label::Ssh, CtxAction::Ssh(Job::Command(argv))));
                }
            }
            out.push(Entry::Separator);
            if cfg.expert.guest_actions() {
                let call = |action| PowerCall {
                    server_id: sec.id.clone(),
                    node: row.node.clone(),
                    guest: Some((row.kind, row.vmid)),
                    action,
                    name: display_name(cfg, &row.id, &row.name),
                    running_guests: 0,
                };
                let actions: &[PowerAction] =
                    if row.running { &[PowerAction::Shutdown, PowerAction::Reboot, PowerAction::Stop] } else { &[PowerAction::Start] };
                for a in actions {
                    out.push(power_item(*a, call(*a)));
                }
                out.push(Entry::Separator);
            }
            out.push(item(Label::Detach, CtxAction::Detach(live_id("guest", &row.id, None))));
            out.push(item(
                Label::Customize,
                CtxAction::Customize(CustomizeTarget { key: row.id.clone(), original: row.name.clone(), kind: "guest".into() }),
            ));
        }
        "server" => {
            let Some(sec) = snap.sections.iter().find(|s| s.id == id) else { return out };
            if let Some(s) = cfg.server(id) {
                out.push(item(Label::OpenProxmox, CtxAction::OpenUrl(format!("https://{}/", host_with_port(&s.host)))));
                if let Some(argv) = ssh::server_argv(&s.ssh_user_or_root(), &s.host) {
                    out.push(item(Label::Ssh, CtxAction::Ssh(Job::Command(argv))));
                }
                out.push(Entry::Separator);
            }
            // Only for a single-node section: in a cluster we can't be sure which node the
            // header stands for, and shutting down the wrong one is not acceptable.
            let single_node = sec.node.as_ref().filter(|n| sec.rows.iter().all(|r| &r.node == *n));
            if let (true, Some(node)) = (cfg.expert.node_actions(), single_node) {
                let call = |action| PowerCall {
                    server_id: sec.id.clone(),
                    node: node.clone(),
                    guest: None,
                    action,
                    name: display_name(cfg, &sec.id, &sec.name),
                    running_guests: sec.rows.iter().filter(|r| r.running && &r.node == node).count(),
                };
                out.push(power_item(PowerAction::NodeReboot, call(PowerAction::NodeReboot)));
                out.push(power_item(PowerAction::NodeShutdown, call(PowerAction::NodeShutdown)));
                out.push(Entry::Separator);
            }
            out.push(item(Label::Detach, CtxAction::Detach(live_id("server", &sec.id, None))));
            out.push(item(
                Label::Customize,
                CtxAction::Customize(CustomizeTarget { key: sec.id.clone(), original: sec.name.clone(), kind: "server".into() }),
            ));
        }
        "container" => {
            let Some((sec, row)) = parent
                .and_then(|p| snap.sections.iter().find_map(|s| s.rows.iter().find(|r| r.id == p).map(|r| (s, r))))
            else {
                return out;
            };
            let Some(c) = row.containers.iter().flatten().find(|c| c.id == id) else { return out };
            if let Some(u) = &c.url {
                out.push(item(Label::Open(u.clone()), CtxAction::OpenUrl(u.clone())));
            }
            if let Some(s) = cfg.server(&sec.id) {
                if let Some(argv) = ssh::docker_argv(&s.ssh_user_or_root(), &s.host, row.vmid, row.kind == GuestKind::Lxc, &c.name) {
                    out.push(item(Label::Ssh, CtxAction::Ssh(Job::Command(argv))));
                }
            }
            if !out.is_empty() {
                out.push(Entry::Separator);
            }
            out.push(item(Label::Detach, CtxAction::Detach(live_id("container", &c.id, Some(&row.id)))));
            out.push(item(
                Label::Customize,
                CtxAction::Customize(CustomizeTarget {
                    key: format!("docker:{}/{}", c.docker_host, c.name),
                    original: c.name.clone(),
                    kind: "container".into(),
                }),
            ));
        }
        _ => {}
    }
    out
}

/// Translated texts, sent by the UI with every request.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuLabels {
    /// contains "{url}"
    pub open: String,
    pub open_proxmox: String,
    pub copy_ip: String,
    pub ssh: String,
    pub customize: String,
    pub detach: String,
    /// Expert mode texts: "<action>.menu" / ".title" / ".body" / ".doing" and the shared ones (see `power::texts`).
    #[serde(default)]
    pub power: std::collections::HashMap<String, String>,
}

fn label_text(l: &Label, t: &MenuLabels) -> String {
    match l {
        Label::Open(url) => t.open.replace("{url}", url),
        Label::OpenProxmox => t.open_proxmox.clone(),
        Label::CopyIp => t.copy_ip.clone(),
        Label::Ssh => t.ssh.clone(),
        Label::Customize => t.customize.clone(),
        Label::Detach => t.detach.clone(),
        Label::Power(a) => t.power.get(&format!("{}.menu", a.text_key())).cloned().unwrap_or_else(|| a.text_key().to_string()),
    }
}

pub fn show(app: &AppHandle, kind: &str, id: &str, parent: Option<&str>, labels: &MenuLabels) -> Result<(), String> {
    let st = app.state::<AppState>();
    let cfg = commands::load_config(app);
    let list = {
        let snap = st.snapshot.lock().unwrap();
        entries(&snap, &cfg, kind, id, parent)
    };
    if list.is_empty() {
        return Ok(());
    }
    let menu = Menu::new(app).map_err(|e| e.to_string())?;
    let mut actions = std::collections::HashMap::new();
    for (i, e) in list.iter().enumerate() {
        match e {
            Entry::Separator => {
                let sep = PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?;
                menu.append(&sep).map_err(|e| e.to_string())?;
            }
            Entry::Item { label, enabled, action } => {
                let mid = format!("ctx:{i}");
                let mi = MenuItem::with_id(app, &mid, label_text(label, labels), *enabled, None::<&str>).map_err(|e| e.to_string())?;
                menu.append(&mi).map_err(|e| e.to_string())?;
                if let Some(a) = action {
                    actions.insert(mid, a.clone());
                }
            }
        }
    }
    *st.ctx_actions.lock().unwrap() = actions;
    *st.ctx_power_texts.lock().unwrap() = labels.power.clone();
    let window = app.get_webview_window(panel::PANEL).ok_or("panel window missing")?;
    *st.ctx_until.lock().unwrap() = Some(std::time::Instant::now() + std::time::Duration::from_secs(20));
    let res = menu.popup(window.as_ref().window().clone()).map_err(|e| e.to_string());
    if cfg!(any(target_os = "macos", windows)) {
        // popup() blocks until the menu is closed on these systems.
        *st.ctx_until.lock().unwrap() = None;
    }
    res
}

/// Menu event of the app-level handler; ignores ids that are not ours.
pub fn handle_event(app: &AppHandle, id: &str) {
    if !id.starts_with("ctx:") {
        return;
    }
    let st = app.state::<AppState>();
    *st.ctx_until.lock().unwrap() = None;
    let Some(action) = st.ctx_actions.lock().unwrap().remove(id) else { return };
    match action {
        CtxAction::OpenUrl(url) => {
            let _ = commands::open_http(app, &url);
        }
        CtxAction::CopyText(text) => {
            let _ = app.clipboard().write_text(text);
        }
        CtxAction::Ssh(job) => {
            panel::hide_unless_pinned(app);
            run_job(app, &job);
        }
        CtxAction::Customize(target) => {
            panel::hide_unless_pinned(app);
            panel::open_customize(app, target);
        }
        CtxAction::Detach(id) => panel::detach_card(app, id),
        CtxAction::Power(call) => {
            // Native confirmation dialog (non-blocking); the command is sent only after "yes".
            let texts = st.ctx_power_texts.lock().unwrap().clone();
            power::confirm_and_run(app, call, texts);
        }
    }
}

/// Opens a job in the terminal; a failure is reported as an OS notification.
pub fn run_job(app: &AppHandle, job: &Job) {
    let cfg = commands::load_config(app);
    if let Err(e) = terminal::run(&cfg.terminal_app, job) {
        let title = app.state::<AppState>().labels.lock().unwrap().error_title.clone();
        let _ = app.notification().builder().title(title).body(e).show();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::parse_config;
    use crate::refresh::{ContainerRow, GuestRow, Section};

    fn cfg() -> AppConfig {
        parse_config(r#"{"servers":[{"id":"s1","name":"S","host":"10.0.0.2","sshUser":"admin"}]}"#).unwrap()
    }

    fn guest(id: &str, kind: GuestKind, url_is_proxmox: bool, ip: Option<&str>, containers: bool) -> GuestRow {
        GuestRow {
            id: id.into(),
            vmid: id.split('/').nth(1).unwrap().parse().unwrap(),
            node: "pve".into(),
            name: "g".into(),
            kind,
            running: true,
            ip: ip.map(String::from),
            url: "http://10.0.0.9:8080".into(),
            url_is_proxmox,
            proxmox_url: "https://10.0.0.2:8006/#v1:0:=lxc%2F101".into(),
            containers: containers.then(|| {
                vec![ContainerRow { id: "dk/app".into(), docker_host: "dk".into(), name: "app".into(), running: true, url: Some("http://10.0.0.9:80".into()) }]
            }),
            docker_error: None,
        }
    }

    fn expert_cfg(guest: bool, node: bool, enabled: bool) -> AppConfig {
        let mut c = cfg();
        c.expert = crate::config::ExpertConfig { enabled, guest_power: guest, node_power: node, disk_health: false };
        c.names.insert("s1/101".into(), "Jellyfin".into());
        c
    }

    fn snap(rows: Vec<GuestRow>) -> Snapshot {
        Snapshot {
            sections: vec![Section { id: "s1".into(), name: "S".into(), error: None, error_detail: None, node: Some("pve".into()), rows }],
            ..Default::default()
        }
    }

    fn labels(e: &[Entry]) -> Vec<String> {
        e.iter()
            .map(|x| match x {
                Entry::Separator => "-".to_string(),
                Entry::Item { label, enabled, .. } => format!("{:?}{}", label, if *enabled { "" } else { "(off)" }),
            })
            .collect()
    }

    #[test]
    fn lxc_guest_menu() {
        let s = snap(vec![guest("s1/101", GuestKind::Lxc, false, Some("10.0.0.9"), false)]);
        let e = entries(&s, &cfg(), "guest", "s1/101", None);
        assert_eq!(labels(&e), ["Open(\"http://10.0.0.9:8080\")", "OpenProxmox", "CopyIp", "Ssh", "-", "Detach", "Customize"]);
        match &e[3] {
            Entry::Item { action: Some(CtxAction::Ssh(Job::Command(a))), .. } => {
                assert_eq!(ssh::render_sh(a), "ssh -t admin@10.0.0.2 pct enter 101");
            }
            _ => panic!(),
        }
    }

    #[test]
    fn vm_without_ip_and_proxmox_page() {
        let s = snap(vec![guest("s1/100", GuestKind::Vm, true, None, false)]);
        let e = entries(&s, &cfg(), "guest", "s1/100", None);
        assert_eq!(labels(&e), ["OpenProxmox", "CopyIp(off)", "-", "Detach", "Customize"]);
    }

    #[test]
    fn server_menu() {
        let s = snap(vec![]);
        let e = entries(&s, &cfg(), "server", "s1", None);
        assert_eq!(labels(&e), ["OpenProxmox", "Ssh", "-", "Detach", "Customize"]);
        match &e[0] {
            Entry::Item { action: Some(CtxAction::OpenUrl(u)), .. } => assert_eq!(u, "https://10.0.0.2:8006/"),
            _ => panic!(),
        }
    }

    #[test]
    fn container_menu_ssh_only_inside_lxc() {
        let lxc = snap(vec![guest("s1/101", GuestKind::Lxc, true, None, true)]);
        let e = entries(&lxc, &cfg(), "container", "dk/app", Some("s1/101"));
        assert_eq!(labels(&e), ["Open(\"http://10.0.0.9:80\")", "Ssh", "-", "Detach", "Customize"]);
        match &e[1] {
            Entry::Item { action: Some(CtxAction::Ssh(Job::Command(a))), .. } => {
                assert_eq!(ssh::render_sh(a), "ssh -t admin@10.0.0.2 pct exec 101 -- docker exec -it app sh");
            }
            _ => panic!(),
        }
        let vm = snap(vec![guest("s1/101", GuestKind::Vm, true, None, true)]);
        let e = entries(&vm, &cfg(), "container", "dk/app", Some("s1/101"));
        assert_eq!(labels(&e), ["Open(\"http://10.0.0.9:80\")", "-", "Detach", "Customize"]);
    }

    #[test]
    fn detach_item_for_every_row_kind_with_the_live_id() {
        let lxc = snap(vec![guest("s1/101", GuestKind::Lxc, true, None, true)]);
        let find = |e: Vec<Entry>| {
            e.into_iter().find_map(|x| match x {
                Entry::Item { action: Some(CtxAction::Detach(id)), .. } => Some(id),
                _ => None,
            })
        };
        assert_eq!(find(entries(&lxc, &cfg(), "guest", "s1/101", None)).as_deref(), Some("s1/101"));
        assert_eq!(find(entries(&lxc, &cfg(), "server", "s1", None)).as_deref(), Some("srv:s1"));
        assert_eq!(find(entries(&lxc, &cfg(), "container", "dk/app", Some("s1/101"))).as_deref(), Some("c:s1/101|dk/app"));
        assert_eq!(live_id("container", "dk/app", Some("s1/101")), "c:s1/101|dk/app");
    }

    #[test]
    fn expert_off_has_no_power_items() {
        let s = snap(vec![guest("s1/101", GuestKind::Lxc, false, Some("10.0.0.9"), false)]);
        for c in [expert_cfg(true, true, false), cfg()] {
            assert_eq!(labels(&entries(&s, &c, "guest", "s1/101", None)), ["Open(\"http://10.0.0.9:8080\")", "OpenProxmox", "CopyIp", "Ssh", "-", "Detach", "Customize"]);
            assert_eq!(labels(&entries(&s, &c, "server", "s1", None)), ["OpenProxmox", "Ssh", "-", "Detach", "Customize"]);
        }
        // master on, both features off
        let c = expert_cfg(false, false, true);
        assert_eq!(labels(&entries(&s, &c, "guest", "s1/101", None)).len(), 7);
        assert_eq!(labels(&entries(&s, &c, "server", "s1", None)).len(), 5);
    }

    #[test]
    fn guest_power_items_follow_status() {
        let mut g = guest("s1/101", GuestKind::Lxc, true, None, false);
        let c = expert_cfg(true, false, true);
        let e = entries(&snap(vec![g.clone()]), &c, "guest", "s1/101", None);
        assert_eq!(
            labels(&e),
            ["OpenProxmox", "CopyIp(off)", "Ssh", "-", "Power(Shutdown)", "Power(Reboot)", "Power(Stop)", "-", "Detach", "Customize"]
        );
        match &e[5] {
            Entry::Item { action: Some(CtxAction::Power(p)), .. } => {
                assert_eq!(p.name, "Jellyfin");
                assert_eq!(p.request().0, "/nodes/pve/lxc/101/status/reboot");
            }
            _ => panic!(),
        }
        g.running = false;
        let e = entries(&snap(vec![g]), &c, "guest", "s1/101", None);
        assert_eq!(labels(&e), ["OpenProxmox", "CopyIp(off)", "Ssh", "-", "Power(Start)", "-", "Detach", "Customize"]);
        // guest power off, node power on: guests get nothing
        let e = entries(&snap(vec![guest("s1/101", GuestKind::Lxc, true, None, false)]), &expert_cfg(false, true, true), "guest", "s1/101", None);
        assert!(!labels(&e).iter().any(|l| l.starts_with("Power")));
    }

    #[test]
    fn server_power_items_and_docker_has_none() {
        let mut stopped = guest("s1/102", GuestKind::Vm, true, None, false);
        stopped.running = false;
        let s = snap(vec![guest("s1/101", GuestKind::Lxc, true, None, false), stopped]);
        let c = expert_cfg(true, true, true);
        let e = entries(&s, &c, "server", "s1", None);
        assert_eq!(labels(&e), ["OpenProxmox", "Ssh", "-", "Power(NodeReboot)", "Power(NodeShutdown)", "-", "Detach", "Customize"]);
        match &e[4] {
            Entry::Item { action: Some(CtxAction::Power(p)), .. } => {
                assert_eq!(p.running_guests, 1);
                assert_eq!(p.request(), ("/nodes/pve/status".to_string(), vec![("command", "shutdown")]));
                assert_eq!(p.name, "S");
            }
            _ => panic!(),
        }
        // node power off: no server items even with guest power on
        assert_eq!(labels(&entries(&s, &expert_cfg(true, false, true), "server", "s1", None)).len(), 5);
        // Docker rows never get power actions
        let lxc = snap(vec![guest("s1/101", GuestKind::Lxc, true, None, true)]);
        let e = entries(&lxc, &c, "container", "dk/app", Some("s1/101"));
        assert!(!labels(&e).iter().any(|l| l.starts_with("Power")));
    }
}
