//! Starts the phone remote with a fake download list, so it can be tried with curl.
//!
//! Usage: `cargo run -p fetchstorm-core --example remote_check -- [port] [seconds]`
//!
//! The example prints the LAN address and the PIN, serves for the given time, then stops.

use std::error::Error;
use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use fetchstorm_core::remote::{
    lan_address, RemoteCommand, RemoteReply, RemoteRequest, RemoteRow, RemoteServer,
};
use tokio::sync::mpsc::channel;

/// Port used when none is given.
const DEFAULT_PORT: u16 = 51736;
/// Serving time used when none is given.
const DEFAULT_SECONDS: u64 = 30;
/// Capacity of the request channel.
const QUEUE: usize = 8;

/// Returns a one-row download list.
fn fake_rows() -> Vec<RemoteRow> {
    vec![RemoteRow {
        id: 1,
        name: "example.iso".to_owned(),
        status: "downloading",
        downloaded: 42,
        total: Some(100),
        speed: 7,
    }]
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let port = args.next().map_or(Ok(DEFAULT_PORT), |text| text.parse())?;
    let seconds = args
        .next()
        .map_or(Ok(DEFAULT_SECONDS), |text| text.parse())?;

    let (sender, mut receiver) = channel::<RemoteRequest>(QUEUE);
    tokio::spawn(async move {
        while let Some(request) = receiver.recv().await {
            println!("command: {:?}", request.command);
            let reply = match request.command {
                RemoteCommand::List => RemoteReply::Rows(fake_rows()),
                _ => RemoteReply::Done,
            };
            drop(request.reply.send(Ok(reply)));
        }
    });

    let server =
        RemoteServer::start(SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)), sender).await?;
    match lan_address() {
        Some(ip) => println!("address: http://{ip}:{}", server.port()),
        None => println!("no LAN address found, port {}", server.port()),
    }
    println!("pin: {}", server.pin());
    tokio::time::sleep(Duration::from_secs(seconds)).await;
    drop(server);
    println!("stopped");
    Ok(())
}
