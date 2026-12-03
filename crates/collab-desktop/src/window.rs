//! Window rules that do not need a window: which controls to draw, and which resize edge a point is on.
//!
//! The desktop app uses a chromeless window (the shared rules prefer it): it draws its own title bar, controls and resize edges. The
//! logic lives here as plain functions so it is tested without opening anything.

/// The controls the title bar draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Controls {
    pub minimize: bool,
    pub maximize: bool,
    pub close: bool,
}

/// Under a tiling window manager only close is shown: the manager owns size and place (the shared rule).
pub fn controls_for(tiling: bool) -> Controls {
    Controls { minimize: !tiling, maximize: !tiling, close: true }
}

/// Whether the session runs under a tiling window manager, read from environment variables (pass `std::env::var(..).ok()` through
/// `get`). GPUI does not report this on X11, so it comes from the variables the managers set.
pub fn tiling_detected(get: impl Fn(&str) -> Option<String>) -> bool {
    const TILING: [&str; 11] = ["hyprland", "sway", "i3", "bspwm", "niri", "river", "awesome", "dwm", "qtile", "xmonad", "herbstluftwm"];
    let desktop = get("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
    TILING.iter().any(|t| desktop.split(':').any(|d| d == *t))
        || ["HYPRLAND_INSTANCE_SIGNATURE", "SWAYSOCK", "I3SOCK", "NIRI_SOCKET"].iter().any(|v| get(v).is_some())
}

/// A window edge or corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Which edge or corner the point `(x, y)` is on in a window `width` by `height`, with edges `edge` thick and corners `corner` square.
/// `None` for a point inside, or when the window is maximized (no edges then).
pub fn edge_at(x: f32, y: f32, width: f32, height: f32, edge: f32, corner: f32, maximized: bool) -> Option<Edge> {
    if maximized || x < 0.0 || y < 0.0 || x > width || y > height {
        return None;
    }
    let (l, r, t, b) = (x < edge, x > width - edge, y < edge, y > height - edge);
    let (cl, cr, ct, cb) = (x < corner, x > width - corner, y < corner, y > height - corner);
    match (cl && ct, cr && ct, cl && cb, cr && cb) {
        (true, ..) if l || t => Some(Edge::TopLeft),
        (_, true, ..) if r || t => Some(Edge::TopRight),
        (_, _, true, _) if l || b => Some(Edge::BottomLeft),
        (.., true) if r || b => Some(Edge::BottomRight),
        _ if t => Some(Edge::Top),
        _ if b => Some(Edge::Bottom),
        _ if l => Some(Edge::Left),
        _ if r => Some(Edge::Right),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |k| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
    }

    #[test]
    fn a_tiling_manager_leaves_only_close() {
        assert_eq!(controls_for(true), Controls { minimize: false, maximize: false, close: true });
        assert_eq!(controls_for(false), Controls { minimize: true, maximize: true, close: true });
    }

    #[test]
    fn tiling_is_read_from_the_desktop_name_or_the_manager_variables() {
        assert!(tiling_detected(env(&[("XDG_CURRENT_DESKTOP", "Hyprland")])));
        assert!(tiling_detected(env(&[("XDG_CURRENT_DESKTOP", "ubuntu:SWAY")])));
        assert!(tiling_detected(env(&[("SWAYSOCK", "/run/x")])));
        assert!(tiling_detected(env(&[("HYPRLAND_INSTANCE_SIGNATURE", "abc")])));
        assert!(!tiling_detected(env(&[("XDG_CURRENT_DESKTOP", "KDE")])));
        assert!(!tiling_detected(env(&[])));
    }

    #[test]
    fn edges_and_corners_are_found_and_the_inside_is_not_an_edge() {
        let at = |x, y| edge_at(x, y, 400.0, 300.0, 6.0, 12.0, false);
        assert_eq!(at(200.0, 2.0), Some(Edge::Top));
        assert_eq!(at(200.0, 298.0), Some(Edge::Bottom));
        assert_eq!(at(2.0, 150.0), Some(Edge::Left));
        assert_eq!(at(398.0, 150.0), Some(Edge::Right));
        assert_eq!(at(3.0, 3.0), Some(Edge::TopLeft));
        assert_eq!(at(397.0, 3.0), Some(Edge::TopRight));
        assert_eq!(at(3.0, 297.0), Some(Edge::BottomLeft));
        assert_eq!(at(397.0, 297.0), Some(Edge::BottomRight));
        assert_eq!(at(10.0, 2.0), Some(Edge::TopLeft), "inside the corner square, on the top edge");
        assert_eq!(at(20.0, 2.0), Some(Edge::Top));
        assert_eq!(at(200.0, 150.0), None);
        assert_eq!(at(8.0, 8.0), None, "inside the corner square but off both edges");
    }

    #[test]
    fn a_maximized_window_and_points_outside_have_no_edges() {
        assert_eq!(edge_at(1.0, 1.0, 400.0, 300.0, 6.0, 12.0, true), None);
        assert_eq!(edge_at(-1.0, 5.0, 400.0, 300.0, 6.0, 12.0, false), None);
        assert_eq!(edge_at(401.0, 5.0, 400.0, 300.0, 6.0, 12.0, false), None);
    }
}
