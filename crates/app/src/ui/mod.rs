//! The desktop user interface: the root component and the components it renders.

pub(crate) mod about;
mod actions;
pub(crate) mod add_dialog;
pub(crate) mod add_plan;
mod app;
mod background;
pub(crate) mod check_row;
pub(crate) mod components;
pub(crate) mod confirm_delete;
mod constants;
pub(crate) mod download_list;
pub(crate) mod extension_helper;
mod filters;
pub(crate) mod header;
pub(crate) mod history;
mod hooks;
pub(crate) mod page_links;
pub(crate) mod pair_dialog;
pub(crate) mod phone;
pub(crate) mod quit_confirm;
pub(crate) mod refresh_dialog;
pub(crate) mod remote_panel;
pub(crate) mod scheduler_dialog;
pub(crate) mod settings_dialog;
mod settings_state;
mod shell;
pub(crate) mod sidebar;
pub(crate) mod status_bar;
#[cfg(test)]
pub(crate) mod test_support;
mod types;
pub(crate) mod update_banner;
pub(crate) mod video_choice;

pub use app::App;
pub use types::{StatusFilter, View};
