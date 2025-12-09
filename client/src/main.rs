mod hasher;
mod mpv;
mod protocol;
mod timesync;

use clap::Parser;
use futures_util::{SinkExt, StreamExt};
use protocol::Message;
use std::path::PathBuf;
use std::sync::Arc;
use timesync::TimeSync;
use tokio::sync::Mutex;
use tokio_tungstenite::{connect_async, tungstenite::Message as WsMessage};
use tracing::{error, info, warn};

#[derive(Parser, Debug)]
#[command(name = "mirrorplay-client")]
#[command(about = "MirrorPlay synchronized video playback client", long_about = None)]
struct Args {
    /// Server WebSocket URL (e.g., ws://localhost:8080/ws or wss://example.com/ws)
    #[arg(short, long)]
    server: String,

    /// Room code to join
    #[arg(short, long)]
    room: String,

    /// Path to video file
    #[arg(short, long)]
    file: PathBuf,

    /// Run as admin (controller)
    #[arg(short, long, default_value = "false")]
    admin: bool,

    /// Client ID (defaults to hostname)
    #[arg(short, long)]
    id: Option<String>,

    /// MPV IPC socket path
    #[arg(long, default_value = "/tmp/mirrorplay-mpv.sock")]
    mpv_socket: PathBuf,
}

struct ClientState {
    time_sync: TimeSync,
    file_hash: Option<String>,
    verified_hash: Option<String>,
    is_admin: bool,
}

impl ClientState {
    fn new(is_admin: bool) -> Self {
        Self {
            time_sync: TimeSync::new(),
            file_hash: None,
            verified_hash: None,
            is_admin,
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize tracing
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let args = Args::parse();

    // Generate client ID
    let client_id = args.id.unwrap_or_else(|| {
        format!(
            "{}-{}",
            hostname::get()
                .unwrap_or_else(|_| "unknown".into())
                .to_string_lossy(),
            std::process::id()
        )
    });

    info!("MirrorPlay Client starting");
    info!("  Client ID: {}", client_id);
    info!("  Room: {}", args.room);
    info!("  Server: {}", args.server);
    info!("  Video: {}", args.file.display());
    info!("  Mode: {}", if args.admin { "ADMIN" } else { "Client" });

    // Compute file hash
    info!("Computing file hash...");
    let file_hash = hasher::hash_file(&args.file)?;
    let file_name = args
        .file
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    info!("File hash: {}", file_hash);

    // Initialize client state
    let state = Arc::new(Mutex::new(ClientState::new(args.admin)));
    state.lock().await.file_hash = Some(file_hash.clone());

    // Spawn MPV
    info!("Starting MPV...");
    let (mpv, _child) = mpv::MpvController::spawn(&args.mpv_socket, Some(&args.file)).await?;
    let mpv = Arc::new(Mutex::new(mpv));

    // Connect to server
    info!("Connecting to server...");
    let (ws_stream, _) = connect_async(&args.server).await?;
    info!("Connected to server");

    let (mut write, mut read) = ws_stream.split();

    // Send hello message
    let hello = Message::Hello {
        room_code: args.room.clone(),
        is_admin: args.admin,
        client_id: client_id.clone(),
    };
    let json = serde_json::to_string(&hello)?;
    write.send(WsMessage::Text(json)).await?;

    // Start ping task for time sync
    let write_clone = Arc::new(Mutex::new(write));
    let state_clone = state.clone();
    let write_for_ping = write_clone.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(tokio::time::Duration::from_secs(5));
        loop {
            interval.tick().await;
            let ping = Message::Ping {
                client_time: TimeSync::now(),
            };
            if let Ok(json) = serde_json::to_string(&ping) {
                let mut w = write_for_ping.lock().await;
                let _ = w.send(WsMessage::Text(json)).await;
            }
        }
    });

    // If admin, announce file
    if args.admin {
        tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;
        let announce = Message::AnnounceFile {
            file_hash: file_hash.clone(),
            file_name: file_name.clone(),
        };
        let json = serde_json::to_string(&announce)?;
        let mut w = write_clone.lock().await;
        w.send(WsMessage::Text(json)).await?;
    }

    // Handle incoming messages
    while let Some(msg) = read.next().await {
        let msg = match msg {
            Ok(msg) => msg,
            Err(e) => {
                error!("WebSocket error: {}", e);
                break;
            }
        };

        let text = match msg {
            WsMessage::Text(text) => text,
            WsMessage::Close(_) => {
                info!("Server closed connection");
                break;
            }
            _ => continue,
        };

        let message: Message = match serde_json::from_str(&text) {
            Ok(msg) => msg,
            Err(e) => {
                error!("Failed to parse message: {}", e);
                continue;
            }
        };

        // Handle message
        match message {
            Message::Welcome { server_time, admin_present } => {
                info!("Welcomed to room (admin present: {})", admin_present);
                // Initial time sync
                let mut s = state.lock().await;
                s.time_sync.process_pong(TimeSync::now(), server_time);
            }

            Message::Pong {
                client_time,
                server_time,
            } => {
                let mut s = state.lock().await;
                s.time_sync.process_pong(client_time, server_time);
            }

            Message::AnnounceFile {
                file_hash: announced_hash,
                file_name: announced_name,
            } => {
                info!("Admin announced file: {} (hash: {})", announced_name, announced_hash);

                if !args.admin {
                    let verified = announced_hash == file_hash;
                    if verified {
                        info!("✓ File hash verified - files match!");
                        state.lock().await.verified_hash = Some(announced_hash.clone());
                    } else {
                        error!("✗ File hash mismatch!");
                        error!("  Expected: {}", announced_hash);
                        error!("  Got:      {}", file_hash);
                    }

                    // Send verification result
                    let check = Message::HashCheck {
                        file_hash: announced_hash,
                        verified,
                        error: if verified {
                            None
                        } else {
                            Some("File hash mismatch".to_string())
                        },
                    };
                    let json = serde_json::to_string(&check)?;
                    let mut w = write_clone.lock().await;
                    w.send(WsMessage::Text(json)).await?;
                }
            }

            Message::Play { timestamp } => {
                let s = state.lock().await;

                // Only obey if hash is verified (or we're admin)
                if args.admin || s.verified_hash.is_some() {
                    let delay = s.time_sync.delay_until(timestamp);
                    info!("Play command (delay: {}ms)", delay);

                    // Wait until the target time
                    if delay > 0 {
                        tokio::time::sleep(tokio::time::Duration::from_millis(delay as u64)).await;
                    }

                    let mut mpv = mpv.lock().await;
                    if let Err(e) = mpv.play().await {
                        error!("MPV play error: {}", e);
                    }
                } else {
                    warn!("Ignoring play command - file not verified");
                }
            }

            Message::Pause { timestamp } => {
                let s = state.lock().await;

                if args.admin || s.verified_hash.is_some() {
                    let delay = s.time_sync.delay_until(timestamp);
                    info!("Pause command (delay: {}ms)", delay);

                    if delay > 0 {
                        tokio::time::sleep(tokio::time::Duration::from_millis(delay as u64)).await;
                    }

                    let mut mpv = mpv.lock().await;
                    if let Err(e) = mpv.pause().await {
                        error!("MPV pause error: {}", e);
                    }
                } else {
                    warn!("Ignoring pause command - file not verified");
                }
            }

            Message::Seek { position, timestamp } => {
                let s = state.lock().await;

                if args.admin || s.verified_hash.is_some() {
                    let delay = s.time_sync.delay_until(timestamp);
                    info!("Seek command to {:.2}s (delay: {}ms)", position, delay);

                    if delay > 0 {
                        tokio::time::sleep(tokio::time::Duration::from_millis(delay as u64)).await;
                    }

                    let mut mpv = mpv.lock().await;
                    if let Err(e) = mpv.seek(position).await {
                        error!("MPV seek error: {}", e);
                    }
                } else {
                    warn!("Ignoring seek command - file not verified");
                }
            }

            Message::SetRate { rate, timestamp } => {
                let s = state.lock().await;

                if args.admin || s.verified_hash.is_some() {
                    let delay = s.time_sync.delay_until(timestamp);
                    info!("Set rate command to {} (delay: {}ms)", rate, delay);

                    if delay > 0 {
                        tokio::time::sleep(tokio::time::Duration::from_millis(delay as u64)).await;
                    }

                    let mut mpv = mpv.lock().await;
                    if let Err(e) = mpv.set_speed(rate).await {
                        error!("MPV set speed error: {}", e);
                    }
                } else {
                    warn!("Ignoring rate command - file not verified");
                }
            }

            Message::Error { message: msg } => {
                error!("Server error: {}", msg);
            }

            _ => {
                // Ignore other messages
            }
        }
    }

    info!("Client shutting down");
    Ok(())
}
