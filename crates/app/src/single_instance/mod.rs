//! One app per user: a lock file in the app data folder and a local socket to the first app.
//!
//! The lock is an OS advisory lock, so a crash frees it. A second launch tells the first
//! one to show its window and exits.

mod constants;
mod types;

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;
use std::sync::Mutex;

use fetchstorm_core::paths;
use interprocess::local_socket::{prelude::*, ListenerOptions, Name, Stream};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use constants::{CONNECT_ATTEMPTS, CONNECT_RETRY, LOCK_FILE, MAX_MESSAGE_BYTES, SHOW_MESSAGE};
pub use types::{Decision, InstanceGuard, LockState, Startup};

/// Show requests from second launches. The window takes the receiver once.
static SHOW_REQUESTS: Mutex<Option<UnboundedReceiver<()>>> = Mutex::new(None);

/// Maps what the lock attempt found to what the launch does.
pub fn decide(state: LockState) -> Decision {
    match state {
        LockState::Acquired => Decision::RunAsFirst,
        LockState::Held => Decision::ForwardAndExit,
        LockState::Unavailable => Decision::RunUnguarded,
    }
}

/// Returns `true` when a message from a second launch asks to show the window.
fn is_show_message(message: &str) -> bool {
    message.trim() == SHOW_MESSAGE
}

/// Runs the check. Call it first in `main`.
pub fn start() -> Startup {
    let Some(dir) = paths::app_data_dir() else {
        return Startup::Run(None);
    };
    let (state, lock) = try_lock(&dir);
    match decide(state) {
        Decision::RunAsFirst => {
            listen(&dir);
            Startup::Run(lock.map(|file| InstanceGuard { _lock: file }))
        }
        Decision::ForwardAndExit => {
            if !forward_show(&dir) {
                eprintln!("fetchstorm: another FetchStorm is running but did not answer");
            }
            Startup::Exit
        }
        Decision::RunUnguarded => Startup::Run(None),
    }
}

/// Takes the lock on the lock file in `dir`.
fn try_lock(dir: &Path) -> (LockState, Option<File>) {
    let opened = fs::create_dir_all(dir).and_then(|()| {
        OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join(LOCK_FILE))
    });
    let Ok(file) = opened else {
        return (LockState::Unavailable, None);
    };
    match fs4::FileExt::try_lock(&file) {
        Ok(()) => (LockState::Acquired, Some(file)),
        Err(fs4::TryLockError::WouldBlock) => (LockState::Held, None),
        Err(fs4::TryLockError::Error(_)) => (LockState::Unavailable, None),
    }
}

/// The name of the per-user socket, or `None` when this system has no usable name.
#[cfg(unix)]
fn socket_name(dir: &Path) -> io::Result<Name<'static>> {
    use interprocess::local_socket::GenericFilePath;
    dir.join(constants::SOCKET_FILE)
        .to_fs_name::<GenericFilePath>()
}

/// The pipe name holds the user name, so each account has its own pipe.
#[cfg(windows)]
fn socket_name(_dir: &Path) -> io::Result<Name<'static>> {
    use interprocess::local_socket::GenericNamespaced;
    let user = std::env::var("USERNAME").unwrap_or_default();
    format!("{}{user}", constants::PIPE_PREFIX).to_ns_name::<GenericNamespaced>()
}

/// Starts the thread that answers second launches. A failure only means a second launch
/// cannot show this window, so it is logged and the app runs on.
fn listen(dir: &Path) {
    let listener = socket_name(dir).and_then(|name| {
        // The lock is ours, so an old socket file is stale and may be replaced.
        ListenerOptions::new()
            .name(name)
            .try_overwrite(true)
            .create_sync()
    });
    let listener = match listener {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("fetchstorm: cannot listen for a second launch: {error}");
            return;
        }
    };
    let (sender, receiver) = unbounded_channel();
    *SHOW_REQUESTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(receiver);
    std::thread::spawn(move || accept_loop(&listener, &sender));
}

/// Hands every connection to its own thread, so a client that stays silent blocks no one.
fn accept_loop(listener: &interprocess::local_socket::Listener, sender: &UnboundedSender<()>) {
    for connection in listener.incoming().filter_map(Result::ok) {
        let sender = sender.clone();
        std::thread::spawn(move || read_message(connection, &sender));
    }
}

/// Reads one line and asks the window to show when it says so.
fn read_message(connection: Stream, sender: &UnboundedSender<()>) {
    let mut line = String::new();
    let read = BufReader::new(connection.take(MAX_MESSAGE_BYTES)).read_line(&mut line);
    if read.is_ok() && is_show_message(&line) {
        // The window may be gone already. Then nobody needs the request.
        sender.send(()).ok();
    }
}

/// Takes the receiver of show requests. `None` when it was taken already or no socket runs.
pub fn take_show_requests() -> Option<UnboundedReceiver<()>> {
    SHOW_REQUESTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()
}

/// Tells the first app to show its window. It retries a while, since the first app may
/// still be opening its socket. Returns `true` when the message went out.
fn forward_show(dir: &Path) -> bool {
    for _ in 0..CONNECT_ATTEMPTS {
        if let Ok(mut stream) = socket_name(dir).and_then(Stream::connect) {
            return writeln!(stream, "{SHOW_MESSAGE}").is_ok();
        }
        std::thread::sleep(CONNECT_RETRY);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lock_state_decides_the_launch() {
        assert_eq!(decide(LockState::Acquired), Decision::RunAsFirst);
        assert_eq!(decide(LockState::Held), Decision::ForwardAndExit);
        assert_eq!(decide(LockState::Unavailable), Decision::RunUnguarded);
    }

    #[test]
    fn only_the_show_message_shows_the_window() {
        assert!(is_show_message("show\n"));
        assert!(!is_show_message("quit\n"));
        assert!(!is_show_message(""));
    }

    #[test]
    fn a_second_lock_on_the_same_file_is_held_until_the_first_ends() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (first, guard) = try_lock(dir.path());
        assert_eq!(first, LockState::Acquired);
        assert_eq!(try_lock(dir.path()).0, LockState::Held);

        // Closing the file frees the lock, as a crash does.
        drop(guard);
        assert_eq!(try_lock(dir.path()).0, LockState::Acquired);
    }

    #[test]
    fn an_unusable_folder_does_not_block_the_start() {
        let dir = tempfile::tempdir().expect("temp dir");
        let file = dir.path().join("a-file");
        fs::write(&file, b"x").expect("write");
        // A folder cannot be made below a file.
        assert_eq!(try_lock(&file.join("sub")).0, LockState::Unavailable);
    }
}
