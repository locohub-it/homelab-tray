//! "Something went down" detection between two refreshes (port of the macOS app's logic).
//!
//! Keys: "srv:<serverId>" for a server, "<serverId>/<vmid>" for a guest,
//! "c:<guestKey>|<dockerHost>/<name>" for a Docker container.
//! A transition running -> stopped / unreachable produces exactly one event; the key stays
//! "flagged" (red dot) until it runs again or the panel is closed after being seen; the alert
//! tray icon is on from the event until the panel is opened (same as the macOS app).

use crate::refresh::Section;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
pub enum EventKind {
    /// guest / container stopped
    Stopped,
    /// server (or an item that is no longer listed) does not answer
    NoResponse,
    /// item no longer in the list
    Gone,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DownEvent {
    pub key: String,
    pub kind: EventKind,
    pub name: String,
    pub server: String,
    /// error text (server events)
    pub detail: String,
}

#[derive(Default)]
pub struct Detector {
    last_state: HashMap<String, bool>,
    last_names: HashMap<String, String>,
    owner_server: HashMap<String, String>,
    owner_row: HashMap<String, String>,
    first_done: bool,
    flagged: HashSet<String>,
    /// Alert tray icon on: set by a new "went down" event while the panel is hidden,
    /// switched off when the panel is opened (the user has seen it), like ProxmoxBar.
    alert_active: bool,
}

fn display(names: &HashMap<String, String>, key: &str, original: &str) -> String {
    let n = names.get(key).map(|s| s.trim()).unwrap_or("");
    if n.is_empty() { original.to_string() } else { n.to_string() }
}

impl Detector {
    pub fn flagged(&self) -> Vec<String> {
        let mut v: Vec<String> = self.flagged.iter().cloned().collect();
        v.sort();
        v
    }

    pub fn has_alert(&self) -> bool {
        self.alert_active
    }

    /// Panel opened: the user has seen the red dots, the tray icon goes back to normal.
    pub fn acknowledge(&mut self) {
        self.alert_active = false;
    }

    /// Panel closed after being seen: red dots are cleared too.
    pub fn clear_flags(&mut self) {
        self.flagged.clear();
    }

    /// Feeds the result of a refresh; returns the new "went down" events (empty on the first refresh).
    pub fn update(&mut self, secs: &[Section], names: &HashMap<String, String>) -> Vec<DownEvent> {
        let mut new_state: HashMap<String, bool> = HashMap::new();
        let mut events: Vec<DownEvent> = Vec::new();
        let mut unknown: HashSet<String> = HashSet::new(); // state cannot be known in this round

        for sec in secs {
            let sname = display(names, &sec.id, &sec.name);
            let srv = format!("srv:{}", sec.id);
            self.last_names.insert(srv.clone(), sname.clone());
            new_state.insert(srv.clone(), sec.error.is_none());
            if self.last_state.get(&srv) == Some(&true) && sec.error.is_some() {
                events.push(DownEvent {
                    key: srv.clone(),
                    kind: EventKind::NoResponse,
                    name: sname.clone(),
                    server: sname.clone(),
                    detail: sec.error_detail.clone().or(sec.error.clone()).unwrap_or_default(),
                });
            }
            if sec.error.is_some() {
                for k in self.last_state.keys() {
                    if self.owner_server.get(k) == Some(&sec.id) && *k != srv {
                        unknown.insert(k.clone());
                    }
                }
                continue;
            }
            for row in &sec.rows {
                let n = display(names, &row.id, &row.name);
                self.last_names.insert(row.id.clone(), n.clone());
                self.owner_server.insert(row.id.clone(), sec.id.clone());
                new_state.insert(row.id.clone(), row.running);
                if self.last_state.get(&row.id) == Some(&true) && !row.running {
                    events.push(DownEvent {
                        key: row.id.clone(),
                        kind: EventKind::Stopped,
                        name: n,
                        server: sname.clone(),
                        detail: String::new(),
                    });
                }
                if row.docker_error.is_some() {
                    for k in self.last_state.keys() {
                        if self.owner_row.get(k) == Some(&row.id) {
                            unknown.insert(k.clone());
                        }
                    }
                }
                for c in row.containers.iter().flatten() {
                    let ck = format!("c:{}|{}", row.id, c.id);
                    let cn = display(names, &format!("docker:{}/{}", c.docker_host, c.name), &c.name);
                    self.last_names.insert(ck.clone(), cn.clone());
                    self.owner_server.insert(ck.clone(), sec.id.clone());
                    self.owner_row.insert(ck.clone(), row.id.clone());
                    new_state.insert(ck.clone(), c.running);
                    if self.last_state.get(&ck) == Some(&true) && !c.running {
                        events.push(DownEvent {
                            key: ck,
                            kind: EventKind::Stopped,
                            name: cn,
                            server: sname.clone(),
                            detail: String::new(),
                        });
                    }
                }
            }
        }
        for k in unknown {
            if let Some(v) = self.last_state.get(&k) {
                new_state.insert(k, *v);
            }
        }
        // Gone from the list altogether.
        let gone: Vec<String> =
            self.last_state.iter().filter(|(k, was)| **was && !new_state.contains_key(*k)).map(|(k, _)| k.clone()).collect();
        for k in gone {
            events.push(DownEvent {
                key: k.clone(),
                kind: EventKind::Gone,
                name: self.last_names.get(&k).cloned().unwrap_or_else(|| k.clone()),
                server: String::new(),
                detail: String::new(),
            });
            new_state.insert(k, false);
        }
        let notify = self.first_done;
        self.last_state = new_state;
        self.first_done = true;

        // Items that run again lose the flag.
        let state = &self.last_state;
        self.flagged.retain(|k| state.get(k) != Some(&true));
        if !notify {
            return Vec::new();
        }
        for e in &events {
            self.flagged.insert(e.key.clone());
        }
        if !events.is_empty() {
            self.alert_active = true;
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proxmox::GuestKind;
    use crate::refresh::{ContainerRow, GuestRow};

    fn row(running: bool, with_container: Option<bool>) -> GuestRow {
        GuestRow {
            id: "s1/100".into(),
            vmid: 100,
            node: "pve".into(),
            name: "web".into(),
            kind: GuestKind::Lxc,
            running,
            ip: None,
            url: String::new(),
            url_is_proxmox: true,
            proxmox_url: String::new(),
            containers: with_container.map(|r| {
                vec![ContainerRow { id: "dk/app".into(), docker_host: "dk".into(), name: "app".into(), running: r, url: None }]
            }),
            docker_error: None,
        }
    }

    fn sec(error: Option<&str>, rows: Vec<GuestRow>) -> Section {
        Section {
            id: "s1".into(),
            name: "Server".into(),
            error: error.map(String::from),
            error_detail: error.map(|e| format!("detail {e}")),
            node: Some("pve".into()),
            rows,
        }
    }

    #[test]
    fn stop_and_restart_notify_once_and_clear_flag() {
        let names = HashMap::new();
        let mut d = Detector::default();
        assert!(d.update(&[sec(None, vec![row(true, None)])], &names).is_empty(), "first refresh never notifies");
        let ev = d.update(&[sec(None, vec![row(false, None)])], &names);
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].key, "s1/100");
        assert_eq!(ev[0].kind, EventKind::Stopped);
        assert_eq!(d.flagged(), vec!["s1/100".to_string()]);
        assert!(d.has_alert());
        // still stopped: no second notification, still flagged
        assert!(d.update(&[sec(None, vec![row(false, None)])], &names).is_empty());
        assert!(d.has_alert());
        // running again: flag cleared, no notification; alert icon stays until the panel is opened
        assert!(d.update(&[sec(None, vec![row(true, None)])], &names).is_empty());
        assert!(d.flagged().is_empty());
        assert!(d.has_alert());
        d.acknowledge();
        assert!(!d.has_alert());
        // and a new stop notifies again
        assert_eq!(d.update(&[sec(None, vec![row(false, None)])], &names).len(), 1);
    }

    #[test]
    fn panel_open_acknowledges_and_close_clears_dots() {
        let names = HashMap::new();
        let mut d = Detector::default();
        d.update(&[sec(None, vec![row(true, None)])], &names);
        d.update(&[sec(None, vec![row(false, None)])], &names);
        assert!(d.has_alert());
        d.acknowledge(); // panel opened
        assert!(!d.has_alert());
        assert_eq!(d.flagged(), vec!["s1/100".to_string()], "red dot still visible while the panel is open");
        d.clear_flags(); // panel closed
        assert!(d.flagged().is_empty());
        // still stopped at the next refresh: no new event, no dot, no alert
        assert!(d.update(&[sec(None, vec![row(false, None)])], &names).is_empty());
        assert!(d.flagged().is_empty() && !d.has_alert());
    }

    #[test]
    fn server_down_and_containers() {
        let names = HashMap::new();
        let mut d = Detector::default();
        d.update(&[sec(None, vec![row(true, Some(true))])], &names);
        // container stops
        let ev = d.update(&[sec(None, vec![row(true, Some(false))])], &names);
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].key, "c:s1/100|dk/app");
        // running again
        d.update(&[sec(None, vec![row(true, Some(true))])], &names);
        assert!(d.flagged().is_empty());
        d.acknowledge();
        assert!(!d.has_alert());
        // server unreachable: one event for the server, children are "unknown" (no event, no flag)
        let ev = d.update(&[sec(Some("unreachable"), vec![])], &names);
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].key, "srv:s1");
        assert_eq!(ev[0].kind, EventKind::NoResponse);
        assert_eq!(ev[0].detail, "detail unreachable");
        assert_eq!(d.flagged(), vec!["srv:s1".to_string()]);
        // still down: nothing new; back up: cleared and the guests are not reported as stopped
        assert!(d.update(&[sec(Some("unreachable"), vec![])], &names).is_empty());
        assert!(d.update(&[sec(None, vec![row(true, Some(true))])], &names).is_empty());
        assert!(d.flagged().is_empty());
    }

    #[test]
    fn custom_names_are_used() {
        let mut names = HashMap::new();
        names.insert("s1/100".to_string(), "Home".to_string());
        let mut d = Detector::default();
        d.update(&[sec(None, vec![row(true, None)])], &names);
        let ev = d.update(&[sec(None, vec![row(false, None)])], &names);
        assert_eq!(ev[0].name, "Home");
    }
}
