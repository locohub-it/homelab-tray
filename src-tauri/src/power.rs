//! Expert mode: power commands (start / shut down / reboot / force stop) for guests and the node.
//! Opt-in (`expert` in the config). Everything that decides something is pure and tested here:
//! request paths and form bodies, permission parsing, confirmation texts. `run` sends the command.

use crate::commands;
use crate::proxmox::{GuestKind, ProxmoxClient, PveError};
use crate::state::AppState;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_notification::NotificationExt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Start,
    Shutdown,
    Reboot,
    /// hard stop (pulling the plug)
    Stop,
    NodeReboot,
    NodeShutdown,
}

impl PowerAction {
    /// Key of the texts the UI sends ("start.menu", "start.title", ...).
    pub fn text_key(self) -> &'static str {
        match self {
            PowerAction::Start => "start",
            PowerAction::Shutdown => "shutdown",
            PowerAction::Reboot => "reboot",
            PowerAction::Stop => "stop",
            PowerAction::NodeReboot => "nodeReboot",
            PowerAction::NodeShutdown => "nodeShutdown",
        }
    }

    pub fn is_node(self) -> bool {
        matches!(self, PowerAction::NodeReboot | PowerAction::NodeShutdown)
    }

    /// Last part of the guest endpoint (`.../status/<this>`).
    fn guest_verb(self) -> &'static str {
        match self {
            PowerAction::Start => "start",
            PowerAction::Shutdown => "shutdown",
            PowerAction::Reboot => "reboot",
            _ => "stop",
        }
    }

    /// How long "it went down" is expected afterwards (None: nothing goes down).
    pub fn expected_down_for(self) -> Option<Duration> {
        match self {
            PowerAction::Start => None,
            PowerAction::Shutdown | PowerAction::Stop | PowerAction::NodeShutdown => Some(Duration::from_secs(600)),
            PowerAction::Reboot | PowerAction::NodeReboot => Some(Duration::from_secs(300)),
        }
    }

    /// Needs the stronger warning style in the confirmation dialog.
    pub fn is_dangerous(self) -> bool {
        matches!(self, PowerAction::Stop | PowerAction::NodeShutdown | PowerAction::NodeReboot)
    }
}

/// One power command, as chosen in the context menu.
#[derive(Debug, Clone, PartialEq)]
pub struct PowerCall {
    pub server_id: String,
    pub node: String,
    /// `Some` for a guest action
    pub guest: Option<(GuestKind, i64)>,
    pub action: PowerAction,
    /// display name (custom name if set)
    pub name: String,
    /// node actions: guests running on that node
    pub running_guests: usize,
}

impl PowerCall {
    /// API path (after /api2/json) and form fields.
    pub fn request(&self) -> (String, Vec<(&'static str, &'static str)>) {
        match (self.guest, self.action) {
            (Some((kind, vmid)), a) if !a.is_node() => {
                (format!("/nodes/{}/{}/{}/status/{}", self.node, kind.path_name(), vmid, a.guest_verb()), vec![])
            }
            (_, PowerAction::NodeShutdown) => (format!("/nodes/{}/status", self.node), vec![("command", "shutdown")]),
            _ => (format!("/nodes/{}/status", self.node), vec![("command", "reboot")]),
        }
    }

    /// Key the detector knows: "<serverId>/<vmid>" or "srv:<serverId>".
    pub fn detector_key(&self) -> String {
        match self.guest {
            Some((_, vmid)) if !self.action.is_node() => format!("{}/{vmid}", self.server_id),
            _ => format!("srv:{}", self.server_id),
        }
    }
}

// ---- permissions -------------------------------------------------------------------------------

/// What the token is allowed to do (from GET /access/permissions).
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, Default)]
pub struct PowerPerms {
    pub guest: bool,
    pub node: bool,
}

fn has_priv(data: &Value, path: &str, privilege: &str) -> bool {
    match data.get(path).and_then(|p| p.get(privilege)) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().map_or(false, |f| f != 0.0),
        _ => false,
    }
}

/// `data`: map path -> {privilege: 1}. A grant on "/" or "/vms" counts for every guest, a grant on
/// "/vms/<id>" only for some: "partial" counts as granted. Node: "/", "/nodes", "/nodes/<node>"
/// (any node when `node` is unknown).
pub fn parse_power_perms(data: &Value, node: Option<&str>) -> PowerPerms {
    let Some(map) = data.as_object() else { return PowerPerms::default() };
    let guest = ["/", "/vms"].iter().any(|p| has_priv(data, p, "VM.PowerMgmt"))
        || map.keys().any(|p| p.starts_with("/vms/") && has_priv(data, p, "VM.PowerMgmt"));
    let node_ok = ["/", "/nodes"].iter().any(|p| has_priv(data, p, "Sys.PowerMgmt"))
        || match node {
            Some(n) => has_priv(data, &format!("/nodes/{n}"), "Sys.PowerMgmt"),
            None => map.keys().any(|p| p.starts_with("/nodes/") && has_priv(data, p, "Sys.PowerMgmt")),
        };
    PowerPerms { guest, node: node_ok }
}

pub async fn check_permissions(app: &AppHandle, server_id: &str) -> Result<PowerPerms, String> {
    let cfg = commands::load_config(app);
    let server = cfg.server(server_id).ok_or("unknown server")?;
    let client = ProxmoxClient::new(server, server.token_secret.clone(), true).map_err(|e| e.code())?;
    let data = client.get("/access/permissions").await.map_err(|e| e.code())?;
    let node = app
        .state::<AppState>()
        .snapshot
        .lock()
        .unwrap()
        .sections
        .iter()
        .find(|s| s.id == server_id)
        .and_then(|s| s.node.clone());
    Ok(parse_power_perms(&data, node.as_deref()))
}

// ---- texts -------------------------------------------------------------------------------------

/// Everything shown to the user for one command, rendered from the UI's templates.
#[derive(Debug, Clone, PartialEq)]
pub struct Texts {
    pub title: String,
    pub body: String,
    pub ok: String,
    pub cancel: String,
    /// notification after sending ("Shutting down jellyfin…")
    pub doing: String,
    pub forbidden: String,
    pub failed: String,
    pub error_title: String,
}

fn tx(m: &HashMap<String, String>, k: &str) -> String {
    m.get(k).cloned().unwrap_or_else(|| k.to_string())
}

pub fn texts(call: &PowerCall, m: &HashMap<String, String>) -> Texts {
    let k = call.action.text_key();
    let name = |s: String| s.replace("{name}", &call.name);
    let menu = tx(m, &format!("{k}.menu")).trim_end_matches('…').trim().to_string();
    let mut body = tx(m, &format!("{k}.body"));
    if call.action.is_node() && call.running_guests > 0 {
        let key = if call.running_guests == 1 { "guests.one" } else { "guests.many" };
        body = format!("{body}\n\n{}", tx(m, key).replace("{count}", &call.running_guests.to_string()));
    }
    Texts {
        title: name(tx(m, &format!("{k}.title"))),
        body,
        ok: menu.clone(),
        cancel: tx(m, "cancel"),
        doing: name(tx(m, &format!("{k}.doing"))),
        forbidden: tx(m, "forbidden").replace("{action}", &menu.to_lowercase()),
        failed: tx(m, "failed").replace("{action}", &menu),
        error_title: tx(m, "errorTitle"),
    }
}

/// Error text for the user.
pub fn error_text(t: &Texts, e: &PveError, detail: Option<&str>) -> String {
    match e {
        PveError::Auth(_) => t.forbidden.clone(),
        PveError::Http(c) => t.failed.replace("{error}", &detail.map(String::from).unwrap_or_else(|| format!("HTTP {c}"))),
        other => t.failed.replace("{error}", &detail.map(String::from).unwrap_or_else(|| other.code())),
    }
}

// ---- running -----------------------------------------------------------------------------------

fn notify(app: &AppHandle, title: &str, body: &str) {
    let _ = app.notification().builder().title(title).body(body).show();
}

/// Asks for confirmation with a native dialog (callback API: never blocks the menu / main thread),
/// then sends the command.
pub fn confirm_and_run(app: &AppHandle, call: PowerCall, m: HashMap<String, String>) {
    let t = texts(&call, &m);
    let kind = if call.action.is_dangerous() { MessageDialogKind::Warning } else { MessageDialogKind::Info };
    let app2 = app.clone();
    app.dialog()
        .message(t.body.clone())
        .title(t.title.clone())
        .kind(kind)
        .buttons(MessageDialogButtons::OkCancelCustom(t.ok.clone(), t.cancel.clone()))
        .show(move |yes| {
            if yes {
                tauri::async_runtime::spawn(async move { run(&app2, call, t).await });
            }
        });
}

async fn run(app: &AppHandle, call: PowerCall, t: Texts) {
    let cfg = commands::load_config(app);
    let Some(server) = cfg.server(&call.server_id) else { return };
    let client = match ProxmoxClient::new(server, server.token_secret.clone(), true) {
        Ok(c) => c,
        Err(e) => return notify(app, &t.error_title, &error_text(&t, &e, None)),
    };
    let (path, form) = call.request();
    let key = call.detector_key();
    // Mark it as expected BEFORE sending: the next refresh may already see it down.
    let st = app.state::<AppState>();
    if let Some(ttl) = call.action.expected_down_for() {
        st.detector.lock().unwrap().expect_down(&key, ttl, Instant::now());
    }
    match client.post(&path, &form).await {
        Ok(_) => {
            notify(app, &t.error_title, &t.doing);
            for secs in [5u64, 20] {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(Duration::from_secs(secs)).await;
                    commands::request_refresh(&app, true);
                });
            }
        }
        Err(e) => {
            st.detector.lock().unwrap().cancel_expected(&key);
            notify(app, &t.error_title, &error_text(&t, &e, client.last_detail().as_deref()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn call(guest: Option<(GuestKind, i64)>, action: PowerAction) -> PowerCall {
        PowerCall { server_id: "s1".into(), node: "pve".into(), guest, action, name: "jellyfin".into(), running_guests: 3 }
    }

    #[test]
    fn guest_requests() {
        let c = call(Some((GuestKind::Lxc, 101)), PowerAction::Shutdown);
        assert_eq!(c.request(), ("/nodes/pve/lxc/101/status/shutdown".to_string(), vec![]));
        assert_eq!(c.detector_key(), "s1/101");
        let c = call(Some((GuestKind::Vm, 100)), PowerAction::Stop);
        assert_eq!(c.request().0, "/nodes/pve/qemu/100/status/stop");
        assert_eq!(call(Some((GuestKind::Vm, 100)), PowerAction::Start).request().0, "/nodes/pve/qemu/100/status/start");
        assert_eq!(call(Some((GuestKind::Vm, 100)), PowerAction::Reboot).request().0, "/nodes/pve/qemu/100/status/reboot");
    }

    #[test]
    fn node_requests() {
        let c = call(None, PowerAction::NodeReboot);
        assert_eq!(c.request(), ("/nodes/pve/status".to_string(), vec![("command", "reboot")]));
        assert_eq!(c.detector_key(), "srv:s1");
        let c = call(None, PowerAction::NodeShutdown);
        assert_eq!(c.request(), ("/nodes/pve/status".to_string(), vec![("command", "shutdown")]));
        assert_eq!(crate::proxmox::form_body(&c.request().1), "command=shutdown");
    }

    #[test]
    fn expected_down_durations() {
        assert_eq!(PowerAction::Start.expected_down_for(), None);
        assert_eq!(PowerAction::Shutdown.expected_down_for(), Some(Duration::from_secs(600)));
        assert_eq!(PowerAction::Stop.expected_down_for(), Some(Duration::from_secs(600)));
        assert_eq!(PowerAction::Reboot.expected_down_for(), Some(Duration::from_secs(300)));
        assert_eq!(PowerAction::NodeReboot.expected_down_for(), Some(Duration::from_secs(300)));
        assert_eq!(PowerAction::NodeShutdown.expected_down_for(), Some(Duration::from_secs(600)));
    }

    #[test]
    fn permissions_samples() {
        // nothing (token with only PVEAuditor)
        let none = json!({"/": {"Sys.Audit": 1, "VM.Audit": 1}, "/vms": {"VM.Audit": 1}});
        assert_eq!(parse_power_perms(&none, Some("pve")), PowerPerms { guest: false, node: false });
        assert_eq!(parse_power_perms(&json!({}), None), PowerPerms::default());
        assert_eq!(parse_power_perms(&json!(null), None), PowerPerms::default());
        // role on "/"
        let root = json!({"/": {"VM.PowerMgmt": 1, "Sys.PowerMgmt": 1}});
        assert_eq!(parse_power_perms(&root, Some("pve")), PowerPerms { guest: true, node: true });
        // only VMs
        let vm_only = json!({"/": {"VM.PowerMgmt": 1, "VM.Audit": 1}});
        assert_eq!(parse_power_perms(&vm_only, Some("pve")), PowerPerms { guest: true, node: false });
        // "/vms" only
        let vms = json!({"/vms": {"VM.PowerMgmt": 1}});
        assert_eq!(parse_power_perms(&vms, None), PowerPerms { guest: true, node: false });
        // "/nodes/pve" Sys.PowerMgmt: right node only
        let n = json!({"/nodes/pve": {"Sys.PowerMgmt": 1}});
        assert_eq!(parse_power_perms(&n, Some("pve")), PowerPerms { guest: false, node: true });
        assert_eq!(parse_power_perms(&n, Some("other")), PowerPerms { guest: false, node: false });
        assert!(parse_power_perms(&n, None).node);
        // "/nodes" covers every node
        assert!(parse_power_perms(&json!({"/nodes": {"Sys.PowerMgmt": 1}}), Some("x")).node);
        // a single VM: partial = granted
        assert!(parse_power_perms(&json!({"/vms/100": {"VM.PowerMgmt": 1}}), None).guest);
        // a value of 0 is not a grant
        assert!(!parse_power_perms(&json!({"/": {"VM.PowerMgmt": 0}}), None).guest);
    }

    fn labels() -> HashMap<String, String> {
        [
            ("shutdown.menu", "Shut down"),
            ("shutdown.title", "Shut down «{name}»?"),
            ("shutdown.body", "Clean shutdown."),
            ("shutdown.doing", "Shutting down {name}…"),
            ("nodeShutdown.menu", "Shut down server…"),
            ("nodeShutdown.title", "Shut down server «{name}»?"),
            ("nodeShutdown.body", "The server will power off."),
            ("nodeShutdown.doing", "Shutting down {name}…"),
            ("guests.one", "1 running machine will be stopped."),
            ("guests.many", "{count} running machines will be stopped."),
            ("cancel", "Cancel"),
            ("forbidden", "This API token is not allowed to {action}: see Settings → Expert"),
            ("failed", "{action} failed: {error}"),
            ("errorTitle", "HomeLab Tray"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
    }

    #[test]
    fn confirmation_and_error_texts() {
        let t = texts(&call(Some((GuestKind::Lxc, 101)), PowerAction::Shutdown), &labels());
        assert_eq!(t.title, "Shut down «jellyfin»?");
        assert_eq!(t.body, "Clean shutdown.");
        assert_eq!((t.ok.as_str(), t.cancel.as_str()), ("Shut down", "Cancel"));
        assert_eq!(t.doing, "Shutting down jellyfin…");
        assert_eq!(error_text(&t, &PveError::Auth(403), None), "This API token is not allowed to shut down: see Settings → Expert");
        assert_eq!(error_text(&t, &PveError::Http(500), Some("VM is locked")), "Shut down failed: VM is locked");
        assert_eq!(error_text(&t, &PveError::Http(500), None), "Shut down failed: HTTP 500");
        // node actions mention the running guests; the button has no ellipsis
        let t = texts(&call(None, PowerAction::NodeShutdown), &labels());
        assert_eq!(t.ok, "Shut down server");
        assert!(t.body.ends_with("3 running machines will be stopped."), "{}", t.body);
        let mut c = call(None, PowerAction::NodeShutdown);
        c.running_guests = 1;
        assert!(texts(&c, &labels()).body.ends_with("1 running machine will be stopped."));
        c.running_guests = 0;
        assert_eq!(texts(&c, &labels()).body, "The server will power off.");
    }
}
