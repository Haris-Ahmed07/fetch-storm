//! Long-running tasks that start with the window: the browser bridge, the phone
//! remote, the scheduler, the update check and the queue driver.

use std::future::Future;

use dioxus::desktop::DesktopContext;
use dioxus::prelude::*;
use fetchstorm_core::bridge::PairRequest;
use fetchstorm_core::model::Download;
use fetchstorm_core::schedule::ScheduleAction;
use fetchstorm_core::update::{self, Release};

use super::actions::pump_events;
use super::add_plan::links_text;
use super::constants::SCHEDULER_TICK;
use super::phone;
use super::shell::{bring_to_front, local_moment};
use super::types::{AddState, ListState};
use crate::services::{BridgeEvent, RemoteInfo, Services};

/// Runs `task` once for the lifetime of the component, when the services started.
pub(super) fn use_service_task<Fut: Future<Output = ()> + 'static>(
    services: &Option<Services>,
    task: impl Fn(Services) -> Fut + Clone + 'static,
) {
    use_future({
        let services = services.clone();
        move || {
            let services = services.clone();
            let task = task.clone();
            async move {
                if let Some(services) = services {
                    task(services).await;
                }
            }
        }
    });
}

/// Shows the links the browser extension posts to the local port in the add dialog.
pub(super) async fn run_bridge(
    services: Services,
    window: DesktopContext,
    add: AddState,
    list: ListState,
    mut pair_request: Signal<Option<PairRequest>>,
) {
    let mut events = services.start_bridge();
    while let Some(event) = events.recv().await {
        match event {
            BridgeEvent::Links(incoming) => {
                bring_to_front(&window);
                add.open_with(&services, Some(links_text(&incoming)), Vec::new());
            }
            BridgeEvent::Pair(request) => {
                bring_to_front(&window);
                pair_request.set(Some(request.clone()));
                // The dialog closes by itself when the browser gives up or time runs out.
                let expired = request.expired().clone();
                spawn(async move {
                    expired.cancelled().await;
                    if pair_request.peek().as_ref() == Some(&request) {
                        pair_request.set(None);
                    }
                });
            }
            BridgeEvent::Unavailable(message) => list.report(message),
        }
    }
}

/// Starts the phone remote when the user turned it on, then answers its requests.
/// They run one by one on the UI thread, like the buttons of the window.
pub(super) async fn run_remote(
    services: Services,
    list: ListState,
    mut remote_info: Signal<Option<RemoteInfo>>,
    mut remote_error: Signal<Option<String>>,
) {
    if services.remote_enabled() {
        if let Err(message) = services.apply_remote(true, services.remote_port()).await {
            // The banner tells the user now. The phone panel keeps the reason.
            list.report(message.clone());
            remote_error.set(Some(message));
        }
        remote_info.set(services.remote_info());
    }
    let Some(mut requests) = services.take_remote_requests() else {
        return;
    };
    while let Some(request) = requests.recv().await {
        spawn(phone::answer(
            request,
            services.clone(),
            list.live,
            list.downloads,
            list.queue_tick,
        ));
    }
}

/// Wakes up twice a minute and does what the schedule says is due.
pub(super) async fn run_scheduler(services: Services, mut list: ListState) {
    let mut ticker = tokio::time::interval(SCHEDULER_TICK);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    // Two ticks land in each minute, and each minute acts only once.
    let mut last_done = None::<(ScheduleAction, i64)>;
    loop {
        ticker.tick().await;
        let Some((moment, stamp)) = local_moment() else {
            continue;
        };
        let Some(action) = services.schedule().due_action(moment) else {
            continue;
        };
        if last_done == Some((action, stamp)) {
            continue;
        }
        last_done = Some((action, stamp));
        let result = match action {
            ScheduleAction::Start => services.start_scheduled_run(),
            ScheduleAction::Stop => {
                let stopped = services.stop_scheduled_run().await;
                list.live.write().clear();
                stopped
            }
        };
        if let Err(message) = result {
            list.report(message);
        }
        list.reload_and_wake(&services);
    }
}

/// Looks for a newer release. A saved result shows at once, so a restart keeps the banner.
pub(super) async fn check_for_update(
    services: Services,
    mut pending_update: Signal<Option<Release>>,
) {
    pending_update.set(services.pending_update());
    services.check_for_update(update::LATEST_RELEASE_URL).await;
    pending_update.set(services.pending_update());
}

/// Starts every queued download that fits and follows each job to its end.
pub(super) async fn drive_queue(
    services: Services,
    list: ListState,
    on_job_end: Callback<Download>,
) {
    match services.start_queued().await {
        Ok(jobs) => {
            list.reload(&services);
            for job in jobs {
                spawn(pump_events(job, services.clone(), list, on_job_end));
            }
        }
        Err(message) => list.report(message),
    }
}
