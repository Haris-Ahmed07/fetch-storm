//! SVG icon path data and the component that draws it.

use dioxus::prelude::*;

pub const RESUME: &str = "M7 4l13 8-13 8z";
pub const PAUSE: &str = "M8 5v14M16 5v14";
pub const STOP: &str = "M6 6h12v12H6z";
pub const DELETE: &str = "M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3";
pub const RETRY: &str = "M20 12a8 8 0 1 1-2.3-5.7M20 4v5h-5";
pub const FOLDER: &str = "M3 6h6l2 2h10v11H3z";
pub const CLOCK: &str = "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18zM12 7v5l3 2";
pub const PLUG: &str = "M9 3v5M15 3v5M6 8h12v4a6 6 0 0 1-12 0zM12 18v3";
pub const INFO: &str = "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18zM12 11v6M12 7.5v.5";
pub const MORE: &str = "M5 12h1M11.5 12h1M18 12h1";
pub const DOWNLOAD: &str = "M12 4v11M7 11l5 5 5-5M5 20h14";
pub const SLIDERS: &str = "M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4";
pub const BOLT: &str = "M13 2L4 14h7l-1 8 9-12h-7z";
pub const SEARCH: &str = "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM20 20l-4-4";
pub const CHECK: &str = "M5 12l5 5 9-10";
pub const ALERT: &str = "M12 4l9 16H3zM12 10v4M12 17v.5";
pub const LIST: &str = "M4 6h16M4 12h16M4 18h16";
pub const VIDEO: &str = "M4 5h16v14H4zM10 9l5 3-5 3z";
pub const ARCHIVE: &str = "M4 5h16v4H4zM5 9v10h14V9M10 13h4";
pub const DOCUMENT: &str = "M6 3h8l4 4v14H6zM14 3v4h4M9 12h6M9 16h6";
pub const MUSIC: &str =
    "M9 18V6l10-2v12M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0zM19 16a3 3 0 1 1-6 0 3 3 0 0 1 6 0z";
pub const TORRENT: &str = "M5 4v8a7 7 0 0 0 14 0V4M5 8h4M15 8h4";
pub const APP: &str = "M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z";
pub const LINK: &str = "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1";
pub const COPY: &str = "M9 9h11v11H9zM5 15V4h11";
pub const HISTORY: &str = "M3 12a9 9 0 1 0 3-6.7M3 4v5h5M12 7v5l3 2";
pub const FILE: &str = "M6 3h8l4 4v14H6zM14 3v4h4";
pub const GLOBE: &str = "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18zM3 12h18M12 3c2.5 2.5 3.5 5.5 3.5 9s-1 6.5-3.5 9c-2.5-2.5-3.5-5.5-3.5-9s1-6.5 3.5-9z";
pub const PHONE: &str = "M7 3h10v18H7zM11 18h2";
pub const USER: &str = "M12 4a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM4 21v-1a6 6 0 0 1 6-6h4a6 6 0 0 1 6 6v1";
pub const MAIL: &str = "M3 5h18v14H3zM3 7l9 6 9-6";
pub const SCALE: &str = "M12 3v18M5 21h14M5 7h14M5 7l-3 8a3 3 0 0 0 6 0zM19 7l-3 8a3 3 0 0 0 6 0z";
pub const BOX: &str = "M12 3l8 4.5v9L12 21l-8-4.5v-9zM4 7.5l8 4.5 8-4.5M12 12v9";
pub const GITHUB: &str = "M15 22v-4a4.8 4.8 0 0 0-1-3.5c3 0 6-2 6-5.5.08-1.25-.27-2.48-1-3.5.28-1.15.28-2.35 0-3.5 0 0-1 0-3 1.5-2.64-.5-5.36-.5-8 0C6 2 5 2 5 2c-.3 1.15-.3 2.35 0 3.5A5.4 5.4 0 0 0 4 9c0 3.5 3 5.5 6 5.5-.39.49-.68 1.05-.85 1.65-.17.6-.22 1.23-.15 1.85v4M9 18c-4.51 2-5-2-7-2";
pub const EXTERNAL: &str = "M14 4h6v6M20 4l-9 9M18 14v6H4V6h6";

/// Renders an SVG icon from its path data.
#[component]
pub fn Icon(path: &'static str, size: u32) -> Element {
    rsx! {
        svg {
            width: "{size}",
            height: "{size}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            "aria-hidden": "true",
            path { d: "{path}" }
        }
    }
}
