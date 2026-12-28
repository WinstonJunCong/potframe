//! potframe-send: copy one file between two PCs with Iroh, using a ticket.
//!
//! Behaviour: openspec/changes/add-potframe-send/specs/file-transfer/spec.md

use std::error::Error;
use std::process;
use std::time::Duration;

use iroh::{Endpoint, endpoint::presets, protocol::Router};
use iroh_blobs::{ALPN, BlobsProtocol, store::mem::MemStore, ticket::BlobTicket};

// `Box<dyn Error>` means "any kind of error". Iroh has many error types; with
// this, `?` converts every one of them. If main returns Err, Rust prints
// "Error: ..." and exits with status 1 (Python: an uncaught exception).
//
// `#[tokio::main]` lets main be `async`, as in potframe-render.
#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Slice patterns again: match the command word and the exact argument count.
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["send", file] => send(file).await,
        ["receive", ticket, dest] => receive(ticket, dest).await,
        _ => {
            eprintln!(
                "usage: potframe-send send <file>\n       potframe-send receive <ticket> <dest>"
            );
            process::exit(2);
        }
    }
}

async fn send(file: &str) -> Result<(), Box<dyn Error>> {
    let path = std::path::absolute(file)?;
    if !path.is_file() {
        return Err(format!("{file} is not a file").into());
    }

    // An Endpoint is this PC's network identity: a key pair plus a UDP socket.
    let endpoint = Endpoint::bind(presets::N0).await?;
    // Right after bind our address has no relay yet, so the ticket would only work on this
    // network. Wait a moment for one (Iroh's first network check alone can take 5 s); without
    // internet none comes and the ticket stays LAN-only.
    if tokio::time::timeout(Duration::from_secs(8), endpoint.online())
        .await
        .is_err()
    {
        eprintln!("No relay reached yet, so this ticket may only work on this network.");
    }
    // shortcut: the whole file is held in RAM, switch to FsStore before sending real scene files.
    let store = MemStore::new();
    // Hashing the file with BLAKE3 happens here (like potframe-hash). The "tag"
    // names the stored blob by its hash.
    let tag = store.blobs().add_path(path).await?;

    // The ticket = who to call (our address, including direct IPs) + what to ask for (the hash).
    let ticket = BlobTicket::new(endpoint.addr(), tag.hash, tag.format);

    // The Router answers incoming connections that speak the blobs protocol.
    let router = Router::builder(endpoint)
        .accept(ALPN, BlobsProtocol::new(&store, None))
        .spawn();

    eprintln!(
        "Serving {file}. On the other PC run:\n  potframe-send receive <ticket> <dest>\nCtrl-C to stop."
    );
    println!("{ticket}");

    tokio::signal::ctrl_c().await?;
    router.shutdown().await?;
    Ok(())
}

async fn receive(ticket: &str, dest: &str) -> Result<(), Box<dyn Error>> {
    // Parse first: a bad ticket fails at once, before touching the network.
    // The type annotation tells `parse` what to produce.
    let ticket: BlobTicket = ticket.parse()?;
    let dest = std::path::absolute(dest)?;

    let endpoint = Endpoint::bind(presets::N0).await?;
    let store = MemStore::new();

    eprintln!("Connecting...");
    // Use the ticket's full address, not just its id: the direct IPs in it let
    // us connect with no lookup service. shortcut: no timeout, a vanished
    // sender makes this wait until Ctrl-C; add one when the farm must report failures.
    let connection = endpoint.connect(ticket.addr().clone(), ALPN).await?;
    // Streams the blob in, checking every piece against the BLAKE3 hash.
    store
        .remote()
        .fetch(connection, ticket.hash_and_format())
        .await?;
    // Only now, with verified data, is the destination file written.
    store.blobs().export(ticket.hash(), dest).await?;
    endpoint.close().await;

    println!("{}", ticket.hash());
    Ok(())
}
