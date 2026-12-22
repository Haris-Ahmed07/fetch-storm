//! The root component: owns the window state and wires the sidebar, the list and
//! the dialogs to the services.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use dioxus::desktop::use_window;
use dioxus::prelude::*;
use fetchstorm_core::bridge::PairRequest;
use fetchstorm_core::category::Category;
use fetchstorm_core::engine::ProgressEvent;
use fetchstorm_core::model::{Download, HistoryEntry, Priority};
use fetchstorm_core::schedule::Schedule;
use fetchstorm_core::tools;
use fetchstorm_core::update::Release;

use super::about::AboutDialog;
use super::actions::{
    copy_sha256, delete_download, open_release_page, pause_download, show_in_folder,
};
use super::add_dialog::AddDialog;
use super::add_plan::plan_drop;
use super::background::{
    check_for_update, drive_queue, run_bridge, run_remote, run_scheduler, use_service_task,
};
use super::confirm_delete::ConfirmDelete;
use super::constants::{CLIPBOARD_POPUP_ADD, CLIPBOARD_POPUP_IGNORE, PAIR_SAVE_WAIT, YT_DLP};
use super::download_list::{DownloadList, RowActions};
use super::extension_helper::ExtensionHelper;
use super::filters::{name_matches, view_title};
use super::header::Header;
use super::history::HistoryView;
use super::hooks::{use_settings_state, use_shell_commands, use_window_lifecycle};
use super::pair_dialog::PairDialog;
use super::quit_confirm::QuitConfirm;
use super::refresh_dialog::RefreshDialog;
use super::scheduler_dialog::SchedulerDialog;
use super::settings_dialog::{SettingsDialog, SettingsValues};
use super::settings_state::SettingsState;
use super::shell::{apply_theme, clipboard_question};
use super::sidebar::Sidebar;
use super::status_bar::StatusBar;
use super::types::{AddState, ListState, StatusFilter, View};
use super::update_banner::UpdateBanner;
use crate::clipboard;
use crate::notify;
use crate::services::{dev_tool_dirs, extension_dir, extension_xpi_path, Services};
use crate::single_instance;
use crate::tray::{self, ShellCommand};

/// Shown instead of the window when the store cannot open.
fn fatal_error(message: &str) -> Element {
    rsx! {
        div { class: "app",
            div { class: "banner banner-fatal", role: "alert",
                "Cannot open the download list: {message}"
            }
        }
    }
}

/// The application window.
#[component]
pub fn App() -> Element {
    let services = use_hook(Services::start);
    let downloads = use_signal(|| services.clone().and_then(|s| s.list()));
    let yt_dlp_found = use_hook(|| tools::locate_tool(YT_DLP, &dev_tool_dirs()).is_some());
    let filter = use_signal(|| StatusFilter::All);
    let category = use_signal(|| None::<Category>);
    let selected = use_signal(|| None::<i64>);
    let query = use_signal(String::new);
    let mut live = use_signal(HashMap::<i64, ProgressEvent>::new);
    let notice = use_signal(|| None::<String>);
    let queue_tick = use_signal(|| 0u32);
    let list = ListState {
        downloads,
        live,
        notice,
        queue_tick,
    };
    let add = AddState {
        visible: use_signal(|| false),
        links: use_signal(|| None::<String>),
        torrents: use_signal(Vec::<PathBuf>::new),
        generation: use_signal(|| 0u32),
        default_dir: use_signal(|| services.clone().ok().and_then(|s| s.default_download_dir())),
    };
    let mut show_about = use_signal(|| false);
    let mut show_scheduler = use_signal(|| false);
    let mut show_extension = use_signal(|| false);
    let mut schedule = use_signal(|| {
        services
            .as_ref()
            .map_or_else(|_| Schedule::default(), Services::schedule)
    });
    let mut scheduler_error = use_signal(|| None::<String>);
    let mut pending_update = use_signal(|| None::<Release>);
    let mut clipboard_offer = use_signal(|| None::<Vec<String>>);
    let settings = use_settings_state(&services, add.default_dir);
    let SettingsState {
        clipboard_watch,
        close_to_tray,
        notifications,
        theme,
        ..
    } = settings;
    let view = use_signal(|| View::Downloads);
    let mut history = use_signal(Vec::<HistoryEntry>::new);
    let window = use_window();
    let extension_folder = use_hook(|| extension_dir().display().to_string());
    let extension_xpi = use_hook(|| extension_xpi_path().display().to_string());
    // Good news, like "SHA-256 copied". It has its own banner, since `notice` is for errors.
    let mut info = use_signal(|| None::<String>);
    // The download whose link is being refreshed.
    let mut refresh_target = use_signal(|| None::<Download>);
    // The row waiting for a yes in the delete dialog.
    let mut delete_target = use_signal(|| None::<Download>);
    // The number of running downloads while the quit dialog waits for an answer.
    let mut quit_confirm = use_signal(|| None::<usize>);
    // The browser that waits for a yes in the pairing dialog.
    let mut pair_request = use_signal(|| None::<PairRequest>);
    let mut paired_browsers = use_signal(|| 0usize);

    // The tray icon lives as long as this hook value. `None` means no tray here.
    let tray_icon = use_hook(tray::create);
    let tray_available = tray_icon.is_some();
    let clipboard_enabled = use_hook(|| Arc::new(AtomicBool::new(false)));
    // The clipboard watch skips copies made while this window has focus.
    let window_focused = use_hook(|| Arc::new(AtomicBool::new(true)));

    use_effect({
        let clipboard_enabled = clipboard_enabled.clone();
        move || clipboard_enabled.store(clipboard_watch(), Ordering::Relaxed)
    });
    use_effect(move || apply_theme(theme()));
    // The history is read again when its view opens and when the list changes.
    use_effect({
        let services = services.clone().ok();
        move || {
            downloads.read();
            if view() != View::History {
                return;
            }
            let Some(services) = &services else {
                return;
            };
            match services.history() {
                Ok(entries) => history.set(entries),
                Err(message) => list.report(message),
            }
        }
    });
    let shell = use_shell_commands(services.clone().ok(), window.clone(), list, quit_confirm);
    // A second launch asks this window to show itself.
    use_future(move || async move {
        let Some(mut requests) = single_instance::take_show_requests() else {
            return;
        };
        while requests.recv().await.is_some() {
            shell.send(ShellCommand::Show);
        }
    });
    use_window_lifecycle(
        services.clone().ok(),
        window.clone(),
        close_to_tray,
        window_focused.clone(),
        tray_available,
        shell,
    );

    // A download that ended shows a notification. It runs on its own thread, so no job waits for it.
    let quit_check = services.clone().ok();
    let on_job_end = use_callback(move |download: Download| {
        // A scheduled run that emptied the queue may ask the app to quit.
        if quit_check.as_ref().is_some_and(Services::take_quit_request) {
            shell.send(ShellCommand::QuitNow);
            return;
        }
        if !notifications() {
            return;
        }
        let Some((title, body)) = notify::message_for(&download) else {
            return;
        };
        let reopen = shell.tx();
        notify::send(title, body, move || {
            // The window may be gone already. Then there is nothing to open.
            drop(reopen.unbounded_send(ShellCommand::Show));
        });
    });

    // Offers of links from the clipboard watcher. It stays on a thread of its own.
    use_future({
        let clipboard_enabled = clipboard_enabled.clone();
        let window_focused = window_focused.clone();
        let window = window.clone();
        move || {
            let mut offers =
                clipboard::spawn_watcher(clipboard_enabled.clone(), window_focused.clone());
            let window = window.clone();
            async move {
                while let Some(links) = offers.recv().await {
                    // A hidden window cannot show the popup. Show it without taking focus.
                    if !window.is_visible() {
                        window.set_visible(true);
                    }
                    clipboard_offer.set(Some(links));
                }
            }
        }
    });

    // Background tasks. Each one needs the services, so they skip a failed start.
    let live_services = services.clone().ok();
    use_service_task(&live_services, {
        let window = window.clone();
        move |services| run_bridge(services, window.clone(), add, list, pair_request)
    });
    use_service_task(&live_services, move |services| {
        run_remote(services, list, settings.remote_info, settings.remote_error)
    });
    use_service_task(&live_services, move |services| {
        run_scheduler(services, list)
    });
    use_service_task(&live_services, move |services| {
        check_for_update(services, pending_update)
    });

    // Runs at startup and whenever something may have freed a slot or added work.
    use_effect({
        let services = services.clone();
        move || {
            queue_tick();
            let Ok(services) = services.clone() else {
                return;
            };
            spawn(drive_queue(services, list, on_job_end));
        }
    });

    let (services, rows) = match (services, downloads()) {
        (Ok(services), Ok(rows)) => (services, rows),
        (Err(message), _) | (_, Err(message)) => return fatal_error(&message),
    };

    let on_save_settings = {
        let services = services.clone();
        move |values: SettingsValues| {
            spawn(settings.save(services.clone(), values, pending_update, queue_tick));
        }
    };

    let on_save_schedule = {
        let services = services.clone();
        move |values: Schedule| match services.save_schedule(&values) {
            Ok(()) => {
                schedule.set(values);
                show_scheduler.set(false);
            }
            Err(message) => scheduler_error.set(Some(message)),
        }
    };

    let on_download_update = move |()| {
        if let Some(release) = pending_update() {
            spawn(open_release_page(release, notice));
        }
    };

    let on_later_update = {
        let services = services.clone();
        move |()| {
            let Some(release) = pending_update() else {
                return;
            };
            if let Err(message) = services.dismiss_update(&release) {
                list.report(message);
            }
            pending_update.set(None);
        }
    };

    let on_delete = EventHandler::new({
        let services = services.clone();
        let rows = rows.clone();
        move |id: i64| {
            if let Some(download) = rows.iter().find(|d| d.id == id).cloned() {
                spawn(delete_download(services.clone(), download, selected, list));
            }
        }
    });

    let on_show_folder = {
        let rows = rows.clone();
        move |id: i64| {
            if let Some(download) = rows.iter().find(|d| d.id == id).cloned() {
                spawn(show_in_folder(download, list));
            }
        }
    };

    let on_pause = {
        let services = services.clone();
        move |id: i64| {
            spawn(pause_download(services.clone(), id, list));
        }
    };

    let on_copy_sha256 = {
        let services = services.clone();
        let rows = rows.clone();
        move |id: i64| {
            if let Some(download) = rows.iter().find(|d| d.id == id).cloned() {
                spawn(copy_sha256(services.clone(), download, notice, info));
            }
        }
    };

    let on_refresh_link = {
        let rows = rows.clone();
        move |id: i64| refresh_target.set(rows.iter().find(|d| d.id == id).cloned())
    };

    // Resume and retry do the same: back into the queue, continuing from saved segments.
    let on_resume = {
        let services = services.clone();
        move |id: i64| {
            if let Err(message) = services.resume(id) {
                list.report(message);
            }
            list.reload_and_wake(&services);
        }
    };

    let on_priority = {
        let services = services.clone();
        move |(id, priority): (i64, Priority)| {
            if let Err(message) = services.save_priority(id, priority) {
                list.report(message);
            }
            list.reload_and_wake(&services);
        }
    };

    // Both the header and the empty state open the dialog, so this handler is shared.
    let on_add_links = EventHandler::new({
        let services = services.clone();
        move |()| add.open_blank(&services)
    });

    let visible: Vec<Download> = rows
        .iter()
        .filter(|d| {
            filter().matches(d)
                && category().is_none_or(|c| c.matches(d))
                && name_matches(d, &query.read())
        })
        .cloned()
        .collect();
    let total_speed: u64 = live.read().values().map(|e| e.speed_bytes_per_sec).sum();

    rsx! {
        div {
            class: "app",
            // Without this the webview would open a dropped file by itself.
            ondragover: move |event| event.prevent_default(),
            ondrop: {
                let services = services.clone();
                move |event: Event<DragData>| {
                    event.prevent_default();
                    let transfer = event.data_transfer();
                    let files: Vec<PathBuf> =
                        transfer.files().iter().map(|file| file.path()).collect();
                    let Some(plan) = plan_drop(transfer.get_as_text().as_deref(), &files) else {
                        return;
                    };
                    add.open_with(&services, plan.links_text, plan.torrent_files);
                }
            },
            Sidebar {
                downloads: rows.clone(),
                filter,
                category,
                selected,
                view,
                on_settings: {
                    let services = services.clone();
                    move |()| settings.open(&services)
                },
                on_scheduler: {
                    let services = services.clone();
                    move |()| {
                        schedule.set(services.schedule());
                        scheduler_error.set(None);
                        show_scheduler.set(true);
                    }
                },
                on_extension: {
                    let services = services.clone();
                    move |()| {
                        paired_browsers.set(services.paired_browsers());
                        show_extension.set(true);
                    }
                },
                on_about: move |()| show_about.set(true),
            }
            div { class: "content",
                if let Some(message) = notice() {
                    div { class: "banner", role: "alert", "{message}" }
                }
                if let Some(message) = info() {
                    div { class: "banner banner-update", role: "status",
                        span { "{message}" }
                        span { class: "spacer" }
                        button {
                            class: "btn",
                            r#type: "button",
                            onclick: move |_| info.set(None),
                            "Dismiss"
                        }
                    }
                }
                if let Some(release) = pending_update() {
                    UpdateBanner {
                        version: release.version.to_string(),
                        on_download: on_download_update,
                        on_later: on_later_update,
                    }
                }
                if view() == View::History {
                    HistoryView {
                        entries: history(),
                        on_open_folder: EventHandler::new(on_show_folder),
                        on_remove: on_delete,
                    }
                } else {
                Header {
                    title: view_title(filter(), category()),
                    count: visible.len(),
                    query,
                    on_add: on_add_links,
                    on_pause_all: move |()| shell.send(ShellCommand::PauseAll),
                    on_resume_all: move |()| shell.send(ShellCommand::ResumeAll),
                }
                DownloadList {
                    has_any: !rows.is_empty(),
                    downloads: visible,
                    live,
                    selected,
                    actions: RowActions {
                        pause: EventHandler::new(on_pause),
                        resume: EventHandler::new(on_resume),
                        delete: EventHandler::new({
                            let rows = rows.clone();
                            move |id: i64| {
                                delete_target.set(rows.iter().find(|d| d.id == id).cloned());
                            }
                        }),
                        show_folder: EventHandler::new(on_show_folder),
                        priority: EventHandler::new(on_priority),
                        copy_sha256: EventHandler::new(on_copy_sha256),
                        refresh_link: EventHandler::new(on_refresh_link),
                    },
                    on_add: on_add_links,
                }
                }
                StatusBar {
                    downloads: rows,
                    total_speed,
                    yt_dlp_found,
                    clipboard_watch: clipboard_watch(),
                    scheduler: schedule().summary(),
                }
            }
            if let Some(links) = clipboard_offer() {
                div { class: "clip-popup", role: "status",
                    p { "{clipboard_question(links.len())}" }
                    button {
                        class: "btn btn-primary",
                        r#type: "button",
                        onclick: {
                            let services = services.clone();
                            move |_| {
                                add.open_with(&services, Some(links.join("\n")), Vec::new());
                                clipboard_offer.set(None);
                            }
                        },
                        "{CLIPBOARD_POPUP_ADD}"
                    }
                    button {
                        class: "btn",
                        r#type: "button",
                        onclick: move |_| clipboard_offer.set(None),
                        "{CLIPBOARD_POPUP_IGNORE}"
                    }
                }
            }
            if (add.visible)() {
                AddDialog {
                    key: "{(add.generation)()}",
                    services: services.clone(),
                    save_dir: (add.default_dir)(),
                    initial_links: (add.links)(),
                    initial_torrents: (add.torrents)(),
                    on_added: {
                        let services = services.clone();
                        move |()| list.reload_and_wake(&services)
                    },
                    on_close: {
                        let mut visible = add.visible;
                        move |()| visible.set(false)
                    },
                }
            }
            if let Some(download) = delete_target() {
                ConfirmDelete {
                    key: "{download.id}",
                    download,
                    on_confirm: move |id: i64| {
                        delete_target.set(None);
                        on_delete.call(id);
                    },
                    on_close: move |()| delete_target.set(None),
                }
            }
            if let Some(running) = quit_confirm() {
                QuitConfirm {
                    running,
                    on_confirm: move |()| {
                        quit_confirm.set(None);
                        shell.send(ShellCommand::QuitNow);
                    },
                    on_close: {
                        let window = window.clone();
                        move |()| {
                            quit_confirm.set(None);
                            // The close button was held back for the question. Let it work again.
                            window.set_close_behavior(tray::close_behavior(
                                close_to_tray(),
                                tray_available,
                            ));
                        }
                    },
                }
            }
            if let Some(request) = pair_request() {
                PairDialog {
                    on_allow: {
                        let services = services.clone();
                        let request = request.clone();
                        move |()| {
                            request.answer(true);
                            pair_request.set(None);
                            let services = services.clone();
                            spawn(async move {
                                // The bridge saves the token just after the answer.
                                tokio::time::sleep(PAIR_SAVE_WAIT).await;
                                paired_browsers.set(services.paired_browsers());
                            });
                        }
                    },
                    on_deny: move |()| {
                        request.answer(false);
                        pair_request.set(None);
                    },
                }
            }
            if let Some(download) = refresh_target() {
                RefreshDialog {
                    // A new row means a new dialog, so no typed link carries over.
                    key: "{download.id}",
                    services: services.clone(),
                    download,
                    on_done: {
                        let services = services.clone();
                        move |()| {
                            live.write().clear();
                            list.reload_and_wake(&services);
                        }
                    },
                    on_close: move |()| refresh_target.set(None),
                }
            }
            if (settings.visible)() {
                SettingsDialog {
                    current: (settings.default_dir)(),
                    current_limit: (settings.max_parallel)(),
                    current_speed_limit: (settings.speed_limit)(),
                    current_stop_sharing: (settings.stop_sharing)(),
                    current_clipboard_watch: clipboard_watch(),
                    current_close_to_tray: close_to_tray(),
                    current_notifications: notifications(),
                    current_update_check: (settings.update_check)(),
                    current_video_browser: (settings.video_browser)(),
                    current_sort_downloads: (settings.sort_downloads)(),
                    current_theme: theme(),
                    current_remote_enabled: (settings.remote_enabled)(),
                    current_remote_port: (settings.remote_port)(),
                    remote_info: (settings.remote_info)(),
                    remote_error: (settings.remote_error)(),
                    on_new_pin: {
                        let services = services.clone();
                        move |()| {
                            let mut remote_info = settings.remote_info;
                            let mut error = settings.error;
                            match services.regenerate_remote_pin() {
                                Ok(()) => remote_info.set(services.remote_info()),
                                Err(message) => error.set(Some(message)),
                            }
                        }
                    },
                    error: (settings.error)(),
                    busy: (settings.saving)(),
                    on_save: on_save_settings,
                    on_close: {
                        let mut visible = settings.visible;
                        move |()| visible.set(false)
                    },
                }
            }
            if show_scheduler() {
                SchedulerDialog {
                    current: schedule(),
                    error: scheduler_error(),
                    on_save: on_save_schedule,
                    on_close: move |()| show_scheduler.set(false),
                }
            }
            if show_extension() {
                ExtensionHelper {
                    folder_path: extension_folder.clone(),
                    xpi_path: extension_xpi.clone(),
                    paired: paired_browsers(),
                    on_forget: {
                        let services = services.clone();
                        move |()| match services.forget_paired_browsers() {
                            Ok(()) => paired_browsers.set(0),
                            Err(message) => list.report(message),
                        }
                    },
                    on_close: move |()| show_extension.set(false),
                }
            }
            if show_about() {
                AboutDialog { on_close: move |()| show_about.set(false) }
            }
        }
    }
}
