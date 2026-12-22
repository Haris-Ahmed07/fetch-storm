//! Settings and lifecycle of the phone remote.

use std::net::{Ipv4Addr, SocketAddr};

use fetchstorm_core::engine::lock_store;
use fetchstorm_core::remote::{self, RemoteError, RemoteRequest, RemoteServer};
use fetchstorm_core::store::DEFAULT_REMOTE_PORT;
use tokio::sync::mpsc;

use super::types::{RemoteInfo, Services};

/// The text for a remote that cannot start. A busy port is common when several user
/// accounts share a computer, so it gets its own advice. The port never changes by itself,
/// because the phone's bookmark depends on it.
fn start_failure_message(error: &RemoteError) -> String {
    match error {
        RemoteError::PortBusy { port } => format!(
            "Port {port} is in use, maybe by FetchStorm in another user account. Pick another port in Settings."
        ),
        other => format!("The phone remote cannot start: {other}."),
    }
}

impl Services {
    /// Whether the phone remote is on. A failed read falls back to off.
    pub fn remote_enabled(&self) -> bool {
        lock_store(&self.store).remote_enabled().unwrap_or(false)
    }

    /// The saved port of the phone remote. A failed read falls back to the default.
    pub fn remote_port(&self) -> u16 {
        lock_store(&self.store)
            .remote_port()
            .unwrap_or(DEFAULT_REMOTE_PORT)
    }

    /// Saves whether the phone remote is on and which port it uses.
    pub fn save_remote(&self, enabled: bool, port: u16) -> Result<(), String> {
        let store = lock_store(&self.store);
        store.set_remote_port(port).map_err(|e| e.to_string())?;
        store.set_remote_enabled(enabled).map_err(|e| e.to_string())
    }

    /// The requests of the phone. The window takes the receiver once.
    pub fn take_remote_requests(&self) -> Option<mpsc::Receiver<RemoteRequest>> {
        self.remote_requests.borrow_mut().take()
    }

    /// Makes the phone remote match the settings. It starts, stops or moves to a
    /// new port only when something changed, so a running PIN stays valid.
    pub async fn apply_remote(&self, enabled: bool, port: u16) -> Result<(), String> {
        let running = self.remote.borrow().as_ref().map(RemoteServer::port);
        if running == enabled.then_some(port) {
            return Ok(());
        }
        // Take the old server first, so its port is free for the new one.
        let old = self.remote.borrow_mut().take();
        if let Some(server) = old {
            server.stop().await;
        }
        if !enabled {
            return Ok(());
        }
        let address = SocketAddr::from((Ipv4Addr::UNSPECIFIED, port));
        let sender = self.remote_sender.clone();
        let started = self
            .handle
            .spawn(RemoteServer::start(address, sender))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| start_failure_message(&e))?;
        *self.remote.borrow_mut() = Some(started);
        Ok(())
    }

    /// The address and PIN of the running phone remote.
    pub fn remote_info(&self) -> Option<RemoteInfo> {
        let remote = self.remote.borrow();
        let server = remote.as_ref()?;
        let port = server.port();
        Some(RemoteInfo {
            url: remote::lan_address().map(|ip| format!("http://{ip}:{port}")),
            port,
            pin: server.pin(),
        })
    }

    /// Makes a new PIN. Every phone has to log in again.
    pub fn regenerate_remote_pin(&self) -> Result<(), String> {
        let remote = self.remote.borrow();
        let server = remote.as_ref().ok_or("The phone remote is off.")?;
        server.new_pin().map(drop).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use fetchstorm_core::remote::RemoteError;

    use super::start_failure_message;

    #[test]
    fn a_busy_port_names_the_port_and_the_fix() {
        let text = start_failure_message(&RemoteError::PortBusy { port: 51736 });
        assert_eq!(
            text,
            "Port 51736 is in use, maybe by FetchStorm in another user account. Pick another port in Settings."
        );
    }
}
