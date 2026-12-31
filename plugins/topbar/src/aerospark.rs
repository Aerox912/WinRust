//! AeroSpark's opt-in Dock profile and the top status-panel scope.

use super::*;
use std::{path::PathBuf, sync::OnceLock};
use winrust_common::style::Pal;

pub(crate) const PALETTE: Pal = Pal {
    bg: rgb(28, 17, 40),
    line: rgb(76, 52, 94),
    hover: rgb(48, 32, 66),
    active: rgb(61, 40, 82),
    accent: rgb(190, 132, 255),
    text: rgb(249, 244, 255),
    dim: rgb(176, 157, 196),
};

static OPT_IN: OnceLock<bool> = OnceLock::new();

fn opted_in() -> bool {
    *OPT_IN.get_or_init(|| {
        let Some(app_data) = std::env::var_os("APPDATA") else { return false };
        let path = PathBuf::from(app_data).join("topbar-aerospark.txt");
        std::fs::read_to_string(path).is_ok_and(|value| value.trim() == "1")
    })
}

fn matches_panel(panel: panels::Panel) -> bool {
    let modules = panel.modules;
    panel.enabled
        && panel.edge == workarea::Edge::Top
        && modules.start
        && !modules.pins
        && !modules.windows
        && !modules.search
        && modules.tray
        && modules.clock
        && modules.widgets
}

/// The profile is active only for the standard bottom Dock and its exact top companion panel.
pub(crate) fn enabled() -> bool {
    opted_in()
        && crate::dock()
        && !crate::mac_dock()
        && style() == Style::Dock
        && panels::active(second::current_edge()).into_iter().any(matches_panel)
}

/// Whether this window is the configured status panel, as opposed to an apps-only dock.
pub(crate) fn is_panel(hwnd: HWND) -> bool {
    enabled() && second::extra_of(hwnd).is_some_and(matches_panel)
}

thread_local! {
    static PANEL_SCOPE: Cell<bool> = const { Cell::new(false) };
}

pub(crate) struct PanelScope(bool);

impl PanelScope {
    pub(crate) fn enter(hwnd: HWND) -> Option<Self> {
        if !is_panel(hwnd) {
            return None;
        }
        Some(Self(PANEL_SCOPE.replace(true)))
    }
}

impl Drop for PanelScope {
    fn drop(&mut self) {
        PANEL_SCOPE.set(self.0);
    }
}

pub(crate) fn in_panel() -> bool {
    PANEL_SCOPE.get()
}

/// Main and secondary floating docks become apps-only while the custom panel owns status access.
pub(crate) fn app_only_dock() -> bool {
    enabled() && !in_panel()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_requested_top_panel_shape_activates_the_profile() {
        let top = panels::Panel {
            enabled: true,
            edge: workarea::Edge::Top,
            modules: panels::PanelModules { start: true, pins: false, windows: false, search: false, tray: true, clock: true, widgets: true },
        };
        assert!(matches_panel(top));
        assert!(!matches_panel(panels::Panel { edge: workarea::Edge::Bottom, ..top }));
        assert!(!matches_panel(panels::Panel { enabled: false, ..top }));
        assert!(!matches_panel(panels::Panel { modules: panels::PanelModules { search: true, ..top.modules }, ..top }));
    }
}