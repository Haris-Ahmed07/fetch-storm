//! The scheduled start and stop of the queue, and the quit-when-finished action.

use fetchstorm_core::engine::lock_store;
use fetchstorm_core::model::Status;
use fetchstorm_core::schedule::{FinishAction, Schedule};

use super::queue::is_unfinished;
use super::types::Services;

impl Services {
    /// The saved schedule. A failed read falls back to the default.
    pub fn schedule(&self) -> Schedule {
        lock_store(&self.store).schedule().unwrap_or_default()
    }

    /// Saves the schedule.
    pub fn save_schedule(&self, schedule: &Schedule) -> Result<(), String> {
        lock_store(&self.store)
            .set_schedule(schedule)
            .map_err(|e| e.to_string())
    }

    /// The scheduled start. Rows the scheduler paused go back in the queue, and
    /// the queue loop then starts them with the rows that were already queued.
    pub fn start_scheduled_run(&self) -> Result<(), String> {
        let ids: Vec<i64> = self.scheduler_paused.borrow_mut().drain().collect();
        let mut first_error = None;
        for row in self.list()? {
            if row.status == Status::Paused && ids.contains(&row.id) {
                if let Err(message) = self.resume(row.id) {
                    first_error.get_or_insert(message);
                }
            }
        }
        self.finish_armed
            .set(self.schedule().on_finish == FinishAction::Quit);
        first_error.map_or(Ok(()), Err)
    }

    /// The scheduled stop. Queued rows are paused too, or the queue would fill
    /// the free slots again at once. Rows paused by hand stay as they are.
    pub async fn stop_scheduled_run(&self) -> Result<(), String> {
        self.finish_armed.set(false);
        let mut first_error = None;
        for row in self.list()? {
            if !matches!(row.status, Status::Queued | Status::Downloading) {
                continue;
            }
            match self.pause(row.id).await {
                Ok(()) => {
                    self.scheduler_paused.borrow_mut().insert(row.id);
                }
                Err(message) => {
                    first_error.get_or_insert(message);
                }
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    /// True once, when a scheduled run has emptied the queue and the schedule says to quit.
    pub fn take_quit_request(&self) -> bool {
        if !self.finish_armed.get() {
            return false;
        }
        // A row the queue paused still has work to do, so the queue is not empty.
        let waiting = self.queue_paused.borrow().clone();
        let busy = self.list().map_or(true, |rows| {
            rows.iter()
                .any(|d| is_unfinished(d.status) || waiting.contains(&d.id))
        });
        if busy {
            return false;
        }
        self.finish_armed.set(false);
        true
    }
}

#[cfg(test)]
mod tests {
    use fetchstorm_core::model::Priority;
    use fetchstorm_core::store::Store;

    use super::super::test_support::{queued_row, services_with, status_of};
    use super::*;

    #[tokio::test]
    async fn the_scheduler_stop_pauses_rows_and_start_resumes_only_those() {
        let store = Store::open_in_memory().expect("store");
        let auto = queued_row(&store, "auto", Priority::Normal, 1);
        let manual = queued_row(&store, "manual", Priority::Normal, 2);
        let services = services_with(store);
        services.pause(manual).await.expect("manual pause");

        services.stop_scheduled_run().await.expect("stop");
        assert_eq!(status_of(&services, auto), Status::Paused);
        assert_eq!(status_of(&services, manual), Status::Paused);

        services.start_scheduled_run().expect("start");
        assert_eq!(status_of(&services, auto), Status::Queued);
        assert_eq!(status_of(&services, manual), Status::Paused);
    }

    #[tokio::test]
    async fn a_manual_pause_after_a_scheduler_stop_stays_paused() {
        let store = Store::open_in_memory().expect("store");
        let id = queued_row(&store, "a", Priority::Normal, 1);
        let services = services_with(store);

        services.stop_scheduled_run().await.expect("stop");
        services.resume(id).expect("resume by hand");
        services.pause(id).await.expect("pause by hand");
        services.start_scheduled_run().expect("start");
        assert_eq!(status_of(&services, id), Status::Paused);
    }

    #[tokio::test]
    async fn the_schedule_is_saved() {
        let services = services_with(Store::open_in_memory().expect("store"));
        assert_eq!(services.schedule(), Schedule::default());
        let schedule = Schedule {
            start_enabled: true,
            on_finish: FinishAction::Quit,
            ..Schedule::default()
        };
        services.save_schedule(&schedule).expect("save");
        assert_eq!(services.schedule(), schedule);
    }

    #[tokio::test]
    async fn quit_is_asked_once_after_a_scheduled_run_empties_the_queue() {
        let store = Store::open_in_memory().expect("store");
        let id = queued_row(&store, "a", Priority::Normal, 1);
        let services = services_with(store);
        services
            .save_schedule(&Schedule {
                on_finish: FinishAction::Quit,
                ..Schedule::default()
            })
            .expect("save");

        // Not armed yet, so a finished queue does not quit the app.
        assert!(!services.take_quit_request());
        services.start_scheduled_run().expect("start");
        assert!(!services.take_quit_request(), "a row is still queued");

        services.pause(id).await.expect("pause");
        assert!(services.take_quit_request());
        assert!(!services.take_quit_request(), "only once");
    }

    #[tokio::test]
    async fn do_nothing_never_asks_to_quit() {
        let services = services_with(Store::open_in_memory().expect("store"));
        services.start_scheduled_run().expect("start");
        assert!(!services.take_quit_request());
    }
}
