//! Small shared controls: a switch, a segmented choice and a settings row.

use dioxus::prelude::*;

/// A titled group of rows with one line of help.
#[component]
pub fn Card(title: &'static str, help: Option<&'static str>, children: Element) -> Element {
    rsx! {
        section { class: "card",
            h3 { class: "card-title", "{title}" }
            if let Some(help) = help {
                p { class: "card-help", "{help}" }
            }
            div { class: "card-rows", {children} }
        }
    }
}

/// A label and one line of help on the left, the control on the right.
/// The ids `{id}-label` and `{id}-help` let the control name itself.
#[component]
pub fn SettingRow(
    id: &'static str,
    title: &'static str,
    help: Option<&'static str>,
    children: Element,
) -> Element {
    rsx! {
        div { class: "setting-row",
            div { class: "setting-text",
                p { id: "{id}-label", class: "setting-title", "{title}" }
                if let Some(help) = help {
                    p { id: "{id}-help", class: "setting-help", "{help}" }
                }
            }
            div { class: "setting-control", {children} }
        }
    }
}

/// An on or off button. The row `id` is the one given to `SettingRow`.
#[component]
pub fn Switch(
    id: &'static str,
    checked: bool,
    disabled: bool,
    on_toggle: EventHandler<bool>,
) -> Element {
    rsx! {
        button {
            class: "switch",
            r#type: "button",
            role: "switch",
            "aria-checked": "{checked}",
            "aria-labelledby": "{id}-label",
            "aria-describedby": "{id}-help",
            disabled,
            onclick: move |_| on_toggle.call(!checked),
            span { class: "switch-knob" }
        }
    }
}

/// A switch with its row, for the common case.
#[component]
pub fn ToggleRow(
    id: &'static str,
    title: &'static str,
    help: &'static str,
    checked: bool,
    disabled: bool,
    on_toggle: EventHandler<bool>,
) -> Element {
    rsx! {
        SettingRow { id, title, help,
            Switch { id, checked, disabled, on_toggle }
        }
    }
}

/// A small choice as joined buttons. Real radio inputs give the arrow keys for free.
#[component]
pub fn Segmented(
    name: &'static str,
    label: &'static str,
    options: Vec<(&'static str, &'static str)>,
    selected: String,
    disabled: bool,
    on_change: EventHandler<String>,
) -> Element {
    rsx! {
        div { class: "segmented", role: "radiogroup", "aria-label": "{label}",
            for (value, text) in options {
                label { class: "segment", key: "{value}",
                    input {
                        r#type: "radio",
                        name,
                        value,
                        checked: selected == value,
                        disabled,
                        onchange: move |_| on_change.call(value.to_owned()),
                    }
                    span { "{text}" }
                }
            }
        }
    }
}
