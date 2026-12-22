//! The address, QR code and PIN of the phone remote, shown in the settings dialog.

use dioxus::prelude::*;
use qrcode::render::svg;
use qrcode::QrCode;

use crate::services::RemoteInfo;

/// Smallest side of the QR picture in pixels.
const QR_SIZE: u32 = 168;
/// A QR code must be dark on light to scan, so these do not follow the theme.
const QR_DARK: &str = "#000000";
const QR_LIGHT: &str = "#ffffff";

/// The QR code of a link as SVG text. `None` when the text is too long for a code.
fn qr_svg(text: &str) -> Option<String> {
    let code = QrCode::new(text.as_bytes()).ok()?;
    Some(
        code.render::<svg::Color>()
            .min_dimensions(QR_SIZE, QR_SIZE)
            .dark_color(svg::Color(QR_DARK))
            .light_color(svg::Color(QR_LIGHT))
            .quiet_zone(true)
            .build(),
    )
}

/// Renders the address, QR code and PIN of the running phone remote.
#[component]
pub fn RemotePanel(info: RemoteInfo, on_new_pin: EventHandler<()>, busy: bool) -> Element {
    let qr = info.url.as_deref().and_then(qr_svg);
    rsx! {
        div { class: "remote-panel",
            div { class: "remote-details",
                p { class: "remote-label", "Address" }
                if let Some(url) = &info.url {
                    p { class: "remote-value", "{url}" }
                } else {
                    p { class: "remote-value",
                        "No local network found. Port {info.port} is open on this computer."
                    }
                }
                p { class: "remote-label", "PIN" }
                p { class: "remote-pin", aria_label: "PIN {info.pin}", "{info.pin}" }
                button {
                    class: "btn",
                    r#type: "button",
                    disabled: busy,
                    onclick: move |_| on_new_pin.call(()),
                    "New PIN"
                }
                p { class: "card-note",
                    "A new PIN signs out every phone that is connected."
                }
            }
            if let Some(svg) = qr {
                div {
                    class: "remote-qr",
                    role: "img",
                    aria_label: "QR code of the phone address",
                    dangerous_inner_html: "{svg}",
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_becomes_an_svg_qr_code() {
        let svg = qr_svg("http://192.168.1.20:51736").expect("qr");
        assert!(svg.contains("<svg"));
        assert!(svg.contains("</svg>"));
    }

    #[test]
    fn text_too_long_for_a_code_gives_none() {
        assert!(qr_svg(&"a".repeat(10_000)).is_none());
    }
}
