//! The download queue: priority order, preemption, pause and resume, and job start-up.

use std::collections::HashSet;
use std::sync::Arc;

use fetchstorm_core::bandwidth::Throttle;
use fetchstorm_core::engine::{lock_store, spawn_job, DownloadPlan, RunningJob};
use fetchstorm_core::model::{Download, Engine as EngineKind, Priority, Status, QUEUE_PAUSE_NOTE};
use tokio_util::sync::CancellationToken;

use super::types::{ActiveJob, Services, StartedJob};

impl Services {
    /// Starts queued downloads, highest priority first, until the limit is reached.
    ///
    /// When every slot is busy and a queued download has a strictly higher priority
    /// than a running one, the queue pauses the lowest running one (the newest first)
    /// and starts the higher one. A row the queue paused goes back in the queue as
    /// soon as a slot is free.
    pub async fn start_queued(&self) -> Result<Vec<StartedJob>, String> {
        let limit = self.max_parallel();
        let mut started = Vec::new();
        // A row that failed to start is still Queued in `rows`, so remember it.
        let mut attempted = HashSet::new();
        loop {
            let busy = self.jobs.borrow().len() + self.starting.borrow().len();
            let rows = self.waiting_as_queued(self.list()?);
            let is_busy = |id: i64| {
                attempted.contains(&id)
                    || self.jobs.borrow().contains_key(&id)
                    || self.starting.borrow().contains(&id)
            };
            if busy >= limit {
                let running: HashSet<i64> = self.jobs.borrow().keys().copied().collect();
                let Some(victim) = pick_preemption(&rows, &running, is_busy) else {
                    return Ok(started);
                };
                self.preempt_job(victim).await?;
                continue;
            }
            let next = pick_next(&rows, limit - busy, is_busy);
            let Some(row) = next.into_iter().next() else {
                return Ok(started);
            };
            attempted.insert(row.id);
            self.queue_paused.borrow_mut().remove(&row.id);
            self.starting.borrow_mut().insert(row.id);
            let result = self.start_job(&row).await;
            self.starting.borrow_mut().remove(&row.id);
            match result {
                Ok(job) => started.push(job),
                // A download that cannot start must not block the ones behind it.
                Err(message) => self.mark_failed(row.id, &message),
            }
        }
    }

    /// A row the queue paused waits like a queued row, so a free slot goes to the best
    /// of both by priority. A row paused by hand is not in the set, and stays out.
    fn waiting_as_queued(&self, mut rows: Vec<Download>) -> Vec<Download> {
        let paused = self.queue_paused.borrow();
        for row in rows
            .iter_mut()
            .filter(|row| row.status == Status::Paused && paused.contains(&row.id))
        {
            row.status = Status::Queued;
        }
        rows
    }

    /// Stops a running job for the queue. The row stays paused, with a note, until a slot frees.
    async fn preempt_job(&self, id: i64) -> Result<(), String> {
        self.queue_paused.borrow_mut().insert(id);
        self.stop_job(id).await;
        lock_store(&self.store)
            .update_status(id, Status::Paused, Some(QUEUE_PAUSE_NOTE))
            .map_err(|e| e.to_string())
    }

    /// Cancels the running job of a row and waits until it saved its state.
    pub(super) async fn stop_job(&self, id: i64) {
        let job = self.jobs.borrow_mut().remove(&id);
        self.bandwidth.unregister(id);
        if let Some(job) = job {
            job.cancel.cancel();
            // The job saves its segments while it stops, so wait for it.
            drop(job.task.await);
        }
    }

    /// Starts the job of one row and registers it, or returns why it could not start.
    async fn start_job(&self, row: &Download) -> Result<StartedJob, String> {
        let cancel = CancellationToken::new();
        let throttle = self.bandwidth.register(row.id, row.priority);
        let started = match row.engine {
            EngineKind::Http => self.spawn_http(row, cancel.clone(), throttle).await,
            EngineKind::Video => self.spawn_video(row, cancel.clone(), throttle).await,
            EngineKind::Torrent => self.spawn_torrent(row, cancel.clone(), throttle).await,
        };
        let job = match started {
            Ok(job) => job,
            Err(message) => {
                self.bandwidth.unregister(row.id);
                return Err(message);
            }
        };
        self.jobs.borrow_mut().insert(
            row.id,
            ActiveJob {
                cancel,
                task: job.task,
            },
        );
        Ok(StartedJob {
            id: row.id,
            events: job.events,
        })
    }

    /// Starts the HTTP job of a row from its saved segments.
    async fn spawn_http(
        &self,
        row: &Download,
        cancel: CancellationToken,
        throttle: Arc<Throttle>,
    ) -> Result<RunningJob, String> {
        let (store, saved) = (Arc::clone(&self.store), row.clone());
        let plan = self
            .run_blocking(move || {
                let state = lock_store(&store).resume_state(saved.id)?;
                DownloadPlan::from_saved(&saved, state)
            })
            .await?;
        spawn_job(
            &self.handle,
            &self.engine,
            Arc::clone(&self.store),
            row.id,
            plan,
            cancel,
            throttle,
        )
        .await
        .map_err(|e| e.to_string())
    }

    /// Marks a row as failed with the reason, so the queue moves on.
    fn mark_failed(&self, id: i64, message: &str) {
        // If even this write fails there is nothing more to do for the row.
        drop(lock_store(&self.store).update_status(id, Status::Failed, Some(message)));
    }

    /// Stops the job but keeps the part file and the saved segments.
    pub async fn pause(&self, id: i64) -> Result<(), String> {
        // A pause by hand takes the row out of the scheduler's hands.
        self.scheduler_paused.borrow_mut().remove(&id);
        self.queue_paused.borrow_mut().remove(&id);
        self.stop_job(id).await;
        lock_store(&self.store).pause(id).map_err(|e| e.to_string())
    }

    /// Puts a row back in the queue. Resume and retry both continue from the saved segments.
    pub fn resume(&self, id: i64) -> Result<(), String> {
        self.scheduler_paused.borrow_mut().remove(&id);
        self.queue_paused.borrow_mut().remove(&id);
        lock_store(&self.store)
            .requeue(id)
            .map_err(|e| e.to_string())
    }

    /// Saves the priority. A running job feels it at once, and the queue may swap it
    /// with a waiting one when the caller gives the queue another turn.
    pub fn save_priority(&self, id: i64, priority: Priority) -> Result<(), String> {
        lock_store(&self.store)
            .set_priority(id, priority)
            .map_err(|e| e.to_string())?;
        self.bandwidth.set_priority(id, priority);
        Ok(())
    }

    /// Pauses every queued or running download. Tries all rows and reports the first failure.
    pub async fn pause_all(&self) -> Result<(), String> {
        let mut first_error = None;
        for row in self.list()? {
            // A row the queue paused is paused for good by this, like any other.
            let queue_paused = self.queue_paused.borrow().contains(&row.id);
            if queue_paused || matches!(row.status, Status::Queued | Status::Downloading) {
                if let Err(message) = self.pause(row.id).await {
                    first_error.get_or_insert(message);
                }
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    /// Puts every paused download back in the queue. Tries all rows and reports the first failure.
    pub fn resume_all(&self) -> Result<(), String> {
        let mut first_error = None;
        for row in self.list()? {
            if row.status == Status::Paused {
                if let Err(message) = self.resume(row.id) {
                    first_error.get_or_insert(message);
                }
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    /// Forgets a job that has ended by itself.
    pub fn release_job(&self, id: i64) {
        self.jobs.borrow_mut().remove(&id);
        self.bandwidth.unregister(id);
    }
}

/// Queued rows to start now, in the order the store lists them (priority, then age).
fn pick_next(rows: &[Download], free_slots: usize, is_busy: impl Fn(i64) -> bool) -> Vec<Download> {
    rows.iter()
        .filter(|row| row.status == Status::Queued && !is_busy(row.id))
        .take(free_slots)
        .cloned()
        .collect()
}

/// The running row to pause so that the best waiting row can start, if there is one.
///
/// The waiting row must have a strictly higher priority than the victim. The victim
/// is the running row with the lowest priority, and the newest of those.
fn pick_preemption(
    rows: &[Download],
    running: &HashSet<i64>,
    is_busy: impl Fn(i64) -> bool,
) -> Option<i64> {
    let waiting = pick_next(rows, 1, is_busy).into_iter().next()?;
    rows.iter()
        .filter(|row| running.contains(&row.id) && row.status == Status::Downloading)
        .filter(|row| row.priority > waiting.priority)
        .max_by_key(|row| (row.priority, row.created_at, row.id))
        .map(|row| row.id)
}

/// A row the queue still has work for.
pub(super) fn is_unfinished(status: Status) -> bool {
    matches!(status, Status::Queued | Status::Downloading)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use fetchstorm_core::store::Store;

    use super::super::test_support::*;
    use super::*;

    fn queued_row_in(services: &Services, name: &str, priority: Priority) -> i64 {
        queued_row(&lock_store(&services.store), name, priority, 1)
    }

    fn note_of(services: &Services, id: i64) -> Option<String> {
        services
            .list()
            .expect("list")
            .into_iter()
            .find(|d| d.id == id)
            .expect("row")
            .error
    }

    fn row_at(id: i64, priority: Priority, created_at: i64, status: Status) -> Download {
        Download {
            id,
            url: format!("http://example.com/{id}"),
            file_name: format!("f{id}"),
            save_dir: PathBuf::from("/tmp"),
            total_bytes: None,
            downloaded_bytes: 0,
            status,
            priority,
            engine: EngineKind::Http,
            video: None,
            torrent: None,
            created_at,
            checksum: None,
            checksum_verified: false,
            active_secs: 0,
            error: None,
        }
    }

    #[test]
    fn the_queue_starts_by_priority_then_age_up_to_the_limit() {
        let store = Store::open_in_memory().expect("store");
        queued_row(&store, "low", Priority::Low, 1);
        queued_row(&store, "normal-new", Priority::Normal, 4);
        queued_row(&store, "high", Priority::High, 5);
        queued_row(&store, "normal-old", Priority::Normal, 2);
        let rows = store.list().expect("list");

        let names = |slots: usize| -> Vec<String> {
            pick_next(&rows, slots, |_| false)
                .into_iter()
                .map(|d| d.file_name)
                .collect()
        };

        assert_eq!(names(3), ["high", "normal-old", "normal-new"]);
        assert_eq!(names(1), ["high"]);
        assert!(names(0).is_empty());
    }

    #[test]
    fn the_queue_skips_busy_and_non_queued_rows() {
        let store = Store::open_in_memory().expect("store");
        let paused = queued_row(&store, "paused", Priority::High, 1);
        let busy = queued_row(&store, "busy", Priority::High, 2);
        queued_row(&store, "ready", Priority::Low, 3);
        store.pause(paused).expect("pause");
        let rows = store.list().expect("list");

        let next = pick_next(&rows, 5, |id| id == busy);

        assert_eq!(next.len(), 1);
        assert_eq!(next[0].file_name, "ready");
    }

    #[tokio::test]
    async fn pause_and_resume_move_a_row_between_paused_and_queued() {
        let store = Store::open_in_memory().expect("store");
        let id = queued_row(&store, "a", Priority::Normal, 1);
        let services = services_with(store);

        services.pause(id).await.expect("pause");
        assert_eq!(services.list().expect("list")[0].status, Status::Paused);

        services.resume(id).expect("resume");
        assert_eq!(services.list().expect("list")[0].status, Status::Queued);
    }

    #[tokio::test]
    async fn pause_all_and_resume_all_move_every_row() {
        let store = Store::open_in_memory().expect("store");
        queued_row(&store, "a", Priority::Normal, 1);
        queued_row(&store, "b", Priority::Normal, 2);
        let services = services_with(store);

        services.pause_all().await.expect("pause all");
        assert!(services
            .list()
            .expect("list")
            .iter()
            .all(|d| d.status == Status::Paused));

        services.resume_all().expect("resume all");
        assert!(services
            .list()
            .expect("list")
            .iter()
            .all(|d| d.status == Status::Queued));
    }

    #[test]
    fn only_a_strictly_higher_priority_row_preempts() {
        let rows = [
            row_at(1, Priority::High, 1, Status::Queued),
            row_at(2, Priority::Normal, 2, Status::Downloading),
        ];
        let running = HashSet::from([2]);
        assert_eq!(pick_preemption(&rows, &running, |_| false), Some(2));

        // Equal priority never preempts, or two rows would swap forever.
        let equal = [
            row_at(1, Priority::Normal, 1, Status::Queued),
            row_at(2, Priority::Normal, 2, Status::Downloading),
        ];
        assert_eq!(pick_preemption(&equal, &running, |_| false), None);

        let lower = [
            row_at(1, Priority::Low, 1, Status::Queued),
            row_at(2, Priority::Normal, 2, Status::Downloading),
        ];
        assert_eq!(pick_preemption(&lower, &running, |_| false), None);
    }

    #[test]
    fn the_victim_is_the_lowest_priority_and_then_the_newest() {
        let rows = [
            row_at(1, Priority::High, 9, Status::Queued),
            row_at(2, Priority::Normal, 1, Status::Downloading),
            row_at(3, Priority::Low, 2, Status::Downloading),
            row_at(4, Priority::Low, 5, Status::Downloading),
            row_at(5, Priority::Low, 3, Status::Downloading),
        ];
        let running = HashSet::from([2, 3, 4, 5]);

        assert_eq!(pick_preemption(&rows, &running, |_| false), Some(4));
    }

    #[test]
    fn rows_that_do_not_run_or_cannot_wait_are_never_involved() {
        let rows = [
            row_at(1, Priority::High, 1, Status::Paused),
            row_at(2, Priority::Low, 2, Status::Downloading),
        ];
        let running = HashSet::from([2]);
        // A row paused by hand is not waiting, so it cannot take a slot.
        assert_eq!(pick_preemption(&rows, &running, |_| false), None);

        let queued = [
            row_at(1, Priority::High, 1, Status::Queued),
            row_at(2, Priority::Low, 2, Status::Downloading),
        ];
        // A row that already failed to start in this round is skipped.
        assert_eq!(pick_preemption(&queued, &running, |id| id == 1), None);
        // A row that no job runs is not a victim, even if the store says Downloading.
        assert_eq!(pick_preemption(&queued, &HashSet::new(), |_| false), None);
    }

    #[tokio::test]
    async fn a_higher_priority_row_pauses_the_lowest_running_one_and_it_returns_when_a_slot_frees()
    {
        let dir = tempfile::tempdir().expect("temp dir");
        let base = slow_server();
        let services = services_with(Store::open_in_memory().expect("store"));
        services.save_max_parallel(1).expect("limit");
        let low = add_slow(&services, &base, "low.bin", dir.path()).await;
        services
            .save_priority(low, Priority::Low)
            .expect("priority");
        assert_eq!(services.start_queued().await.expect("start").len(), 1);
        assert_eq!(status_of(&services, low), Status::Downloading);

        let high = add_slow(&services, &base, "high.bin", dir.path()).await;
        services
            .save_priority(high, Priority::High)
            .expect("priority");
        let started = services.start_queued().await.expect("start");

        assert_eq!(started.iter().map(|job| job.id).collect::<Vec<_>>(), [high]);
        assert_eq!(status_of(&services, low), Status::Paused);
        assert_eq!(note_of(&services, low).as_deref(), Some(QUEUE_PAUSE_NOTE));
        assert_eq!(status_of(&services, high), Status::Downloading);

        // The high row ends, so the slot frees and the queue takes the paused row back.
        services.pause(high).await.expect("pause");
        let started = services.start_queued().await.expect("start");
        assert_eq!(started.iter().map(|job| job.id).collect::<Vec<_>>(), [low]);
        assert_eq!(status_of(&services, low), Status::Downloading);
        assert_eq!(note_of(&services, low), None);
    }

    #[tokio::test]
    async fn a_row_paused_by_hand_is_never_started_by_the_queue() {
        let dir = tempfile::tempdir().expect("temp dir");
        let base = slow_server();
        let services = services_with(Store::open_in_memory().expect("store"));
        services.save_max_parallel(1).expect("limit");
        let manual = add_slow(&services, &base, "manual.bin", dir.path()).await;
        services.pause(manual).await.expect("pause");
        let other = add_slow(&services, &base, "other.bin", dir.path()).await;

        let started = services.start_queued().await.expect("start");

        assert_eq!(
            started.iter().map(|job| job.id).collect::<Vec<_>>(),
            [other]
        );
        // Even a higher priority and a free slot later do not wake it.
        services
            .save_priority(manual, Priority::High)
            .expect("priority");
        services.pause(other).await.expect("pause");
        assert!(services.start_queued().await.expect("start").is_empty());
        assert_eq!(status_of(&services, manual), Status::Paused);
    }

    #[tokio::test]
    async fn pausing_a_row_the_queue_paused_makes_the_pause_final() {
        let dir = tempfile::tempdir().expect("temp dir");
        let base = slow_server();
        let services = services_with(Store::open_in_memory().expect("store"));
        services.save_max_parallel(1).expect("limit");
        let low = add_slow(&services, &base, "low.bin", dir.path()).await;
        services
            .save_priority(low, Priority::Low)
            .expect("priority");
        services.start_queued().await.expect("start");
        let high = add_slow(&services, &base, "high.bin", dir.path()).await;
        services
            .save_priority(high, Priority::High)
            .expect("priority");
        services.start_queued().await.expect("start");
        assert_eq!(note_of(&services, low).as_deref(), Some(QUEUE_PAUSE_NOTE));

        services.pause_all().await.expect("pause all");
        assert!(!services.take_quit_request());
        assert_eq!(note_of(&services, low), None);
        assert!(services.start_queued().await.expect("start").is_empty());
        assert_eq!(status_of(&services, low), Status::Paused);
    }

    #[tokio::test]
    async fn equal_priorities_never_preempt() {
        let dir = tempfile::tempdir().expect("temp dir");
        let base = slow_server();
        let services = services_with(Store::open_in_memory().expect("store"));
        services.save_max_parallel(1).expect("limit");
        let first = add_slow(&services, &base, "first.bin", dir.path()).await;
        services.start_queued().await.expect("start");
        let second = add_slow(&services, &base, "second.bin", dir.path()).await;

        assert!(services.start_queued().await.expect("start").is_empty());

        assert_eq!(status_of(&services, first), Status::Downloading);
        assert_eq!(status_of(&services, second), Status::Queued);
    }

    #[tokio::test]
    async fn a_priority_change_reaches_the_bandwidth_allocator_at_once() {
        let services = services_with(Store::open_in_memory().expect("store"));
        let id = queued_row_in(&services, "a", Priority::Normal);
        let throttle = services.bandwidth.register(id, Priority::Normal);

        services.save_priority(id, Priority::Low).expect("priority");

        assert_eq!(throttle.priority(), Priority::Low);
    }
}
