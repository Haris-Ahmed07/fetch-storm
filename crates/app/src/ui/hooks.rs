//! Component hooks that keep `App` short: settings signals, the window lifecycle and
//! the tray and notification commands.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use dioxus::desktop::tao::event::Event as WryEvent;
use dioxus::desktop::{
    use_muda_event_handler, use_tray_menu_event_handler, use_wry_event_handler, DesktopContext,
    WindowCloseBehaviour, WindowEvent,
};
use dioxus::prelude::*;
use fetchstorm_core::model::Theme;
use fetchstorm_core::store::{DEFAULT_MAX_PARALLEL, DEFAULT_REMOTE_PORT};
use futures_util::StreamExt;

use super::settings_state::SettingsState;
use super::shell::bring_to_front;
use super::types::ListState;
use crate::services::{RemoteInfo, Services};
use crate::tray::{self, CloseDecision, ShellCommand};

/// Creates the signals that mirror the saved settings. A failed store start keeps the defaults.
pub(super) fn use_settings_state(
    services: &Result<Services, String>,
    default_dir: Signal<Option<PathBuf>>,
) -> SettingsState {
    let clipboard_watch = use_signal(|| {
        services
            .as_ref()
            .is_ok_and(Services::clipboard_watch_enabled)
    });
    let close_to_tray = use_signal(|| services.as_ref().is_ok_and(Services::close_to_tray_enabled));
    let notifications = use_signal(|| {
        services
            .as_ref()
            .map_or(true, Services::notifications_enabled)
    });
    let theme = use_signal(|| {
        services
            .as_ref()
            .map_or_else(|_| Theme::default(), Services::theme)
    });
    SettingsState {
        default_dir,
        max_parallel: use_signal(|| DEFAULT_MAX_PARALLEL),
        speed_limit: use_signal(|| None::<u64>),
        stop_sharing: use_signal(|| true),
        clipboard_watch,
        close_to_tray,
        notifications,
        update_check: use_signal(|| {
            services
                .as_ref()
                .map_or(true, Services::update_check_enabled)
        }),
        video_browser: use_signal(|| services.as_ref().ok().and_then(Services::cookie_browser)),
        sort_downloads: use_signal(|| {
            services
                .as_ref()
                .is_ok_and(Services::sort_downloads_enabled)
        }),
        theme,
        remote_enabled: use_signal(|| services.as_ref().is_ok_and(Services::remote_enabled)),
        remote_port: use_signal(|| {
            services
                .as_ref()
                .map_or(DEFAULT_REMOTE_PORT, Services::remote_port)
        }),
        remote_info: use_signal(|| None::<RemoteInfo>),
        remote_error: use_signal(|| None::<String>),
        error: use_signal(|| None::<String>),
        saving: use_signal(|| false),
        visible: use_signal(|| false),
    }
}

/// Keeps the close button, the focus flag and the shutdown in step with the window.
pub(super) fn use_window_lifecycle(
    services: Option<Services>,
    window: DesktopContext,
    close_to_tray: Signal<bool>,
    window_focused: Arc<AtomicBool>,
    tray_available: bool,
    shell: Coroutine<ShellCommand>,
) {
    use_effect({
        let window = window.clone();
        move || window.set_close_behavior(tray::close_behavior(close_to_tray(), tray_available))
    });

    // The process can exit without dropping the runtime, so stop video child
    // processes here when the window really closes. A close that only hides
    // the window to the tray keeps the jobs running.
    use_wry_event_handler({
        move |event, _| {
            if let WryEvent::WindowEvent {
                event: WindowEvent::Focused(focused),
                ..
            } = event
            {
                window_focused.store(*focused, Ordering::Relaxed);
            }
            let hides = tray::close_behavior(*close_to_tray.peek(), tray_available)
                == WindowCloseBehaviour::WindowHides;
            let closing = match event {
                WryEvent::LoopDestroyed
                | WryEvent::WindowEvent {
                    event: WindowEvent::Destroyed,
                    ..
                } => true,
                WryEvent::WindowEvent {
                    event: WindowEvent::CloseRequested,
                    ..
                } => {
                    let running = services.as_ref().map_or(0, Services::running_downloads);
                    match tray::close_decision(hides, running) {
                        CloseDecision::Hide => false,
                        CloseDecision::Quit => true,
                        CloseDecision::AskFirst => {
                            // The window hides for a moment. The shell shows it again
                            // with the confirm dialog.
                            window.set_close_behavior(WindowCloseBehaviour::WindowHides);
                            shell.send(ShellCommand::Quit);
                            false
                        }
                    }
                }
                _ => false,
            };
            if let (true, Some(services)) = (closing, &services) {
                services.shutdown();
                // The loop is gone, so end the process here. This frees the ports.
                if matches!(event, WryEvent::LoopDestroyed) {
                    std::process::exit(0);
                }
            }
        }
    });
}

/// Stops the jobs and closes the window for good, not to the tray.
fn quit_app(services: &Services, window: &DesktopContext) {
    services.shutdown();
    window.set_close_behavior(WindowCloseBehaviour::WindowCloses);
    window.close();
}

/// Handles the tray menu and the notification clicks, which arrive as commands.
pub(super) fn use_shell_commands(
    services: Option<Services>,
    window: DesktopContext,
    mut list: ListState,
    mut quit_confirm: Signal<Option<usize>>,
) -> Coroutine<ShellCommand> {
    let shell = use_coroutine(move |mut commands: UnboundedReceiver<ShellCommand>| {
        let services = services.clone();
        let window = window.clone();
        async move {
            while let Some(command) = commands.next().await {
                let Some(services) = &services else {
                    continue;
                };
                match command {
                    ShellCommand::Show => bring_to_front(&window),
                    ShellCommand::PauseAll => {
                        if let Err(message) = services.pause_all().await {
                            list.report(message);
                        }
                        list.live.write().clear();
                        list.reload_and_wake(services);
                    }
                    ShellCommand::ResumeAll => {
                        if let Err(message) = services.resume_all() {
                            list.report(message);
                        }
                        list.reload_and_wake(services);
                    }
                    ShellCommand::Quit => {
                        let running = services.running_downloads();
                        if running == 0 {
                            quit_app(services, &window);
                        } else {
                            quit_confirm.set(Some(running));
                            bring_to_front(&window);
                        }
                    }
                    ShellCommand::QuitNow => quit_app(services, &window),
                }
            }
        }
    });
    // On Linux the menu click arrives as a `muda` event, not a tray event, because both
    // share one global handler in dioxus. Listen to both. One click reaches only one of them.
    use_muda_event_handler(move |event| dispatch_menu_click(&shell, event.id().as_ref()));
    use_tray_menu_event_handler(move |event| dispatch_menu_click(&shell, event.id().as_ref()));
    shell
}

/// Sends the command of a tray menu item to the shell coroutine.
fn dispatch_menu_click(shell: &Coroutine<ShellCommand>, id: &str) {
    if let Some(command) = tray::command_for_menu_id(id) {
        shell.send(command);
    }
}
