//! SF Symbol names (used by the macOS ProxmoxBar app) -> Lucide icon names.
//!
//! Imported / old configs may contain SF Symbol names; they are converted when a config is loaded.
//! Every value returned here must exist in the UI registry (`src/lib/icons.ts`): a test checks it.

use std::collections::HashMap;

/// SF Symbol name -> closest Lucide icon name. Unknown -> `None`.
pub fn map_icon(sf: &str) -> Option<&'static str> {
    Some(match sf {
        "film" => "film",
        "house" => "house",
        "externaldrive" | "externaldrive.connected.to.line.below" | "externaldrive.fill" => "hard-drive",
        "arrow.down.circle" => "circle-arrow-down",
        "square.stack.3d.up" => "layers",
        "cpu" => "cpu",
        "doc.text.magnifyingglass" => "file-search",
        "airplane" => "plane",
        "testtube.2" => "test-tubes",
        "cylinder.split.1x2" => "database",
        "tag" => "tag",
        "heart.text.square" => "heart",
        "rectangle.3.group" => "layout-dashboard",
        "rectangle.on.rectangle" => "copy",
        "list.bullet.rectangle" => "list",
        "globe" => "globe",
        "point.3.connected.trianglepath.dotted" => "workflow",
        "wrench.and.screwdriver" => "wrench",
        "star" => "star",
        "bolt" => "zap",
        "music.note" => "music",
        "photo" => "image",
        "gamecontroller" => "gamepad-2",
        "printer" => "printer",
        "wifi" => "wifi",
        "lock" => "lock",
        "terminal" => "terminal",
        "chart.bar" => "chart-bar",
        "calendar" => "calendar",
        "envelope" => "mail",
        "cloud" => "cloud",
        "network" => "network",
        "gearshape" => "settings",
        "folder" => "folder",
        "server.rack" => "server",
        "display" => "monitor",
        "shippingbox" => "package",
        "cube" => "box",
        "square.dashed" => "square-dashed",
        "square.grid.2x2" => "container",
        "cross.case" => "briefcase-medical",
        "paperplane" => "send",
        "flask" => "flask-conical",
        "tray.full" => "inbox",
        "key" => "key",
        "book" => "book",
        "leaf" => "leaf",
        "camera" => "camera",
        "antenna.radiowaves.left.and.right" => "radio-tower",
        "bubble.left.and.bubble.right" => "messages-square",
        "person" => "user",
        "briefcase" => "briefcase",
        "cart" | "cart.fill" => "shopping-cart",
        "bell" | "bell.fill" => "bell",
        "doc.text" => "file-text",
        "pin" | "pin.fill" => "pin",
        "arrow.up.right.square" => "external-link",
        "exclamationmark.triangle.fill" => "triangle-alert",
        "arrow.clockwise" => "refresh-cw",
        "power" => "power",
        _ => return None,
    })
}

/// Menu bar icon: SF Symbol -> "rack" | "stack" | "drive".
pub fn map_menu_icon(sf: &str) -> &'static str {
    match sf {
        "square.stack.3d.up" => "stack",
        "externaldrive.connected.to.line.below" | "externaldrive" => "drive",
        _ => "rack",
    }
}

/// Converts SF Symbol names in an `icons` map to Lucide names. Names that are not SF symbols
/// (no dot, not in the map) are kept; unknown SF symbols (with a dot) are dropped so the
/// automatic icon applies. Returns true when something changed.
pub fn migrate_icons(icons: &mut HashMap<String, String>) -> bool {
    let mut changed = false;
    icons.retain(|_, v| {
        if v.is_empty() {
            changed = true;
            return false;
        }
        match map_icon(v) {
            Some(m) => {
                if m != v {
                    *v = m.to_string();
                    changed = true;
                }
                true
            }
            None if v.contains('.') => {
                changed = true;
                false
            }
            None => true,
        }
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every string literal of ProxmoxBar's Icons.swift (rules, choices, UI symbols, types, menu bar).
    const SWIFT_SYMBOLS: &[&str] = &[
        "square.dashed", "server.rack", "display", "shippingbox", "square.grid.2x2",
        "film", "house", "externaldrive", "arrow.down.circle", "square.stack.3d.up", "cpu",
        "doc.text.magnifyingglass", "airplane", "testtube.2", "cylinder.split.1x2", "tag",
        "heart.text.square", "rectangle.3.group", "globe", "point.3.connected.trianglepath.dotted",
        "wrench.and.screwdriver", "star", "bolt", "music.note", "photo", "gamecontroller", "printer",
        "wifi", "lock", "terminal", "chart.bar", "calendar", "envelope", "cloud", "network",
        "gearshape", "folder", "cube",
        "pin", "pin.fill", "arrow.up.right.square", "exclamationmark.triangle.fill", "arrow.clockwise", "power",
        "externaldrive.connected.to.line.below",
    ];

    /// Extra symbols requested by the owner.
    const EXTRA_SYMBOLS: &[&str] = &[
        "doc.text.magnifyingglass", "globe", "network", "rectangle.3.group", "rectangle.on.rectangle",
        "list.bullet.rectangle", "heart.text.square", "cross.case", "tag", "paperplane", "testtube.2",
        "airplane", "flask", "tray.full", "arrow.down.circle", "film", "house", "externaldrive", "cpu",
        "server.rack", "square.stack.3d.up", "shippingbox", "cube", "terminal", "gamecontroller",
        "music.note", "photo", "cart", "chart.bar", "bell", "lock", "key", "envelope", "calendar", "book",
        "wrench.and.screwdriver", "gearshape", "bolt", "leaf", "camera", "printer", "wifi",
        "antenna.radiowaves.left.and.right", "cloud", "bubble.left.and.bubble.right", "person",
        "briefcase", "doc.text", "folder",
    ];

    #[test]
    fn covers_every_swift_symbol() {
        for s in SWIFT_SYMBOLS {
            assert!(map_icon(s).is_some(), "unmapped Icons.swift symbol: {s}");
        }
    }

    #[test]
    fn covers_requested_extras() {
        for s in EXTRA_SYMBOLS {
            assert!(map_icon(s).is_some(), "unmapped symbol: {s}");
        }
    }

    #[test]
    fn mapped_names_exist_in_ui_registry() {
        let registry = include_str!("../../src/lib/icons.ts");
        for s in SWIFT_SYMBOLS.iter().chain(EXTRA_SYMBOLS) {
            let v = map_icon(s).unwrap();
            assert!(registry.contains(&format!("\"{v}\":")), "Lucide icon '{v}' (from '{s}') missing in icons.ts registry");
        }
    }

    #[test]
    fn migrate_converts_and_keeps() {
        let mut m: HashMap<String, String> = HashMap::new();
        m.insert("a".into(), "externaldrive".into());
        m.insert("b".into(), "some.unknown.symbol".into());
        m.insert("c".into(), "hard-drive".into());
        m.insert("d".into(), "".into());
        assert!(migrate_icons(&mut m));
        assert_eq!(m.get("a").map(String::as_str), Some("hard-drive"));
        assert!(!m.contains_key("b") && !m.contains_key("d"));
        assert_eq!(m.get("c").map(String::as_str), Some("hard-drive"));
        assert!(!migrate_icons(&mut m), "second pass changes nothing");
    }
}
