//! Built-in icons (hand-drawn 24×24 thin strokes, round caps)
//! and fonts. Everything ships inside the binary.

use anyhow::Result;
use gpui::{AssetSource, SharedString};
use std::borrow::Cow;

macro_rules! icon {
    ($body:expr) => {
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">"#,
            $body,
            "</svg>"
        )
    };
}

const ICONS: &[(&str, &str)] = &[
    ("icons/up.svg", icon!(r#"<path d="M12 20V5M5 11l7-7 7 7"/>"#)),
    ("icons/down.svg", icon!(r#"<path d="M12 4v15M5 13l7 7 7-7"/>"#)),
    ("icons/minus.svg", icon!(r#"<path d="M5 12h14"/>"#)),
    ("icons/square.svg", icon!(r#"<rect x="5.5" y="5.5" width="13" height="13" rx="1.5"/>"#)),
    ("icons/plus.svg", icon!(r#"<path d="M12 4v16M4 12h16"/>"#)),
    ("icons/check.svg", icon!(r#"<path d="M4 12.5l5 5L20 6.5"/>"#)),
    ("icons/x.svg", icon!(r#"<path d="M5 5l14 14M19 5L5 19"/>"#)),
    ("icons/panel-left.svg", icon!(r#"<rect x="3" y="4.5" width="18" height="15" rx="3.5"/><path d="M9.5 4.5v15"/>"#)),
    ("icons/panel-right.svg", icon!(r#"<rect x="3" y="4.5" width="18" height="15" rx="3.5"/><path d="M14.5 4.5v15"/>"#)),
    ("icons/folder.svg", icon!(r#"<path d="M3 5h7l2 2.5h9V19H3z"/>"#)),
    ("icons/gear.svg", icon!(r#"<path d="M12 8.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7z"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9L7 7M17 17l2.1 2.1M4.9 19.1L7 17M17 7l2.1-2.1"/>"#)),
    ("icons/branch.svg", icon!(r#"<path d="M6 3v18M18 9a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM18 9c0 6-12 3-12 9"/>"#)),
    ("icons/sun.svg", icon!(r#"<path d="M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 1.5v2.5M12 20v2.5M1.5 12H4M20 12h2.5M4.6 4.6l1.8 1.8M17.6 17.6l1.8 1.8M4.6 19.4l1.8-1.8M17.6 6.4l1.8-1.8"/>"#)),
    ("icons/moon.svg", icon!(r#"<path d="M20 14.5A8.5 8.5 0 0 1 9.5 4a8.5 8.5 0 1 0 10.5 10.5z"/>"#)),
    ("icons/undo.svg", icon!(r#"<path d="M9 5L4 10l5 5"/><path d="M4 10h10a6 6 0 0 1 0 12h-3"/>"#)),
    ("icons/box.svg", icon!(r#"<path d="M3 7h18v4H3zM5 11v9h14v-9M10 15h4"/>"#)),
    ("icons/user.svg", icon!(r#"<path d="M12 3a4.5 4.5 0 1 0 0 9 4.5 4.5 0 0 0 0-9zM3.5 21c1-4.5 4.5-6.5 8.5-6.5s7.5 2 8.5 6.5"/>"#)),
    ("icons/refresh.svg", icon!(r#"<path d="M20 5v5h-5"/><path d="M20 10a8 8 0 1 0 .5 5"/>"#)),
    ("icons/swap.svg", icon!(r#"<path d="M4 8h15M15 4l4 4-4 4M20 16H5M9 12l-4 4 4 4"/>"#)),
    ("icons/cloud.svg", icon!(r#"<path d="M7 18h10.5a4.5 4.5 0 0 0 .6-8.96A6 6 0 0 0 6.5 10.1 4 4 0 0 0 7 18z"/>"#)),
    ("icons/laptop.svg", icon!(r#"<path d="M4 5h16v11H4zM2 19h20"/>"#)),
    ("icons/pencil.svg", icon!(r#"<path d="M4 20h4L19.5 8.5l-4-4L4 16z"/>"#)),
    ("icons/link.svg", icon!(r#"<path d="M14 4h6v6M20 4l-9 9M18 14v6H4V6h6"/>"#)),
    ("icons/locate.svg", icon!(r#"<circle cx="12" cy="12" r="3.5"/><path d="M12 3v3.5M12 17.5V21M3 12h3.5M17.5 12H21"/>"#)),
    ("icons/arrow-right.svg", icon!(r#"<path d="M5 12h14M13 6l6 6-6 6"/>"#)),
    ("icons/copy.svg", icon!(r#"<rect x="9" y="9" width="11" height="11" rx="2.5"/><path d="M5 15V6.5A2.5 2.5 0 0 1 7.5 4H15"/>"#)),
    ("icons/lines.svg", icon!(r#"<path d="M4 7h16M4 12h16M4 17h10"/>"#)),
    ("icons/trash.svg", icon!(r#"<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/>"#)),
];

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match path {
            "logo-dark.png" => return Ok(Some(Cow::Borrowed(include_bytes!("../assets/logo-dark.png").as_slice()))),
            "logo-light.png" => return Ok(Some(Cow::Borrowed(include_bytes!("../assets/logo-light.png").as_slice()))),
            _ => {}
        }
        Ok(ICONS.iter().find(|(p, _)| *p == path).map(|(_, s)| Cow::Borrowed(s.as_bytes())))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ICONS.iter().filter(|(p, _)| p.starts_with(path)).map(|(p, _)| SharedString::from(*p)).collect())
    }
}

pub fn fonts() -> Vec<Cow<'static, [u8]>> {
    vec![
        Cow::Borrowed(include_bytes!("../assets/fonts/Geist-Regular.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/Geist-Medium.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/Geist-SemiBold.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/Geist-Bold.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/Geist-Black.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/GeistMono-Regular.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/GeistMono-Medium.ttf").as_slice()),
    ]
}

/// The app icon, for the Dock while running from a bare binary.
#[cfg(target_os = "macos")]
pub const ICON_PNG: &[u8] = include_bytes!("../assets/icon-1024.png");
