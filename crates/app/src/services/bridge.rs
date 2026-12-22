//! Receives links from the browser extension and forwards them to the window.

use fetchstorm_core::bridge::{self, BridgeConfig};
use fetchstorm_core::engine::lock_store;
use tokio::sync::mpsc;

use super::constants::BRIDGE_CHANNEL_CAPACITY;
use super::types::{BridgeEvent, Services};

impl Services {
    /// Runs the browser bridge on the runtime. Links, pairing requests and a failure to
    /// start all arrive on the returned channel. The bridge ends when the app closes.
    pub fn start_bridge(&self) -> mpsc::Receiver<BridgeEvent> {
        let (links_tx, mut links_rx) = mpsc::channel(BRIDGE_CHANNEL_CAPACITY);
        let (pair_tx, mut pair_rx) = mpsc::channel(BRIDGE_CHANNEL_CAPACITY);
        let (events_tx, events) = mpsc::channel(BRIDGE_CHANNEL_CAPACITY);
        let cancel = self.bridge_cancel.clone();
        let failures = events_tx.clone();
        let pairs = events_tx.clone();
        let config = BridgeConfig {
            links: links_tx,
            pair_requests: pair_tx,
            store: self.store.clone(),
            // The phone remote keeps its port, so the bridge stays off it.
            skip_port: Some(self.remote_port()),
        };
        self.handle.spawn(async move {
            if let Err(error) = bridge::serve(config, cancel).await {
                // The window may be gone already, and then nobody needs the notice.
                drop(
                    failures
                        .send(BridgeEvent::Unavailable(format!(
                            "The browser extension cannot send links: {error}."
                        )))
                        .await,
                );
            }
        });
        self.handle.spawn(async move {
            while let Some(request) = pair_rx.recv().await {
                if pairs.send(BridgeEvent::Pair(request)).await.is_err() {
                    break;
                }
            }
        });
        self.handle.spawn(async move {
            while let Some(links) = links_rx.recv().await {
                if events_tx.send(BridgeEvent::Links(links)).await.is_err() {
                    break;
                }
            }
        });
        events
    }

    /// How many browsers are paired. A failed read counts as none.
    pub fn paired_browsers(&self) -> usize {
        lock_store(&self.store)
            .paired_tokens()
            .map_or(0, |tokens| tokens.len())
    }

    /// Forgets every paired browser. Each one has to pair again.
    pub fn forget_paired_browsers(&self) -> Result<(), String> {
        lock_store(&self.store)
            .clear_paired_tokens()
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use fetchstorm_core::store::Store;
    use std::time::Duration;

    use fetchstorm_core::bridge;

    use super::super::test_support::services_with;
    use super::*;

    #[tokio::test]
    async fn a_busy_bridge_range_is_reported_and_the_app_keeps_running() {
        // Holding every port makes the range busy, even if no other program uses it.
        let _held: Vec<_> = bridge::BRIDGE_PORTS
            .map(|port| std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)))
            .collect();
        let services = services_with(Store::open_in_memory().expect("store"));

        let mut events = services.start_bridge();

        let event = tokio::time::timeout(Duration::from_secs(5), events.recv())
            .await
            .expect("an answer")
            .expect("an event");
        let BridgeEvent::Unavailable(text) = event else {
            panic!("expected a notice");
        };
        assert!(text.contains("busy"), "{text}");
        // The services still work after the failure.
        assert!(services.list().expect("list").is_empty());
        services.shutdown();
    }

    #[tokio::test]
    async fn forgetting_removes_every_paired_browser() {
        let services = services_with(Store::open_in_memory().expect("store"));
        lock_store(&services.store)
            .add_paired_token("hash")
            .expect("add");
        assert_eq!(services.paired_browsers(), 1);

        services.forget_paired_browsers().expect("forget");

        assert_eq!(services.paired_browsers(), 0);
    }
}
