mod protocol;
mod room;

use axum::{
    extract::{
        ws::{Message as WsMessage, WebSocket, WebSocketUpgrade},
        State,
    },
    response::Response,
    routing::get,
    Router,
};
use futures_util::{SinkExt, StreamExt};
use protocol::Message;
use room::{RoomManager, ClientInfo};
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{error, info, warn};
use std::time::{SystemTime, UNIX_EPOCH};

type SharedRoomManager = Arc<RwLock<RoomManager>>;

#[tokio::main]
async fn main() {
    // Initialize tracing
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let room_manager = Arc::new(RwLock::new(RoomManager::new()));

    let app = Router::new()
        .route("/ws", get(ws_handler))
        .with_state(room_manager);

    let addr = "0.0.0.0:8080";
    info!("MirrorPlay server starting on {}", addr);

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("Failed to bind");

    axum::serve(listener, app)
        .await
        .expect("Server error");
}

/// WebSocket upgrade handler
async fn ws_handler(
    ws: WebSocketUpgrade,
    State(room_manager): State<SharedRoomManager>,
) -> Response {
    ws.on_upgrade(|socket| handle_socket(socket, room_manager))
}

/// Get current server monotonic time in milliseconds
fn get_server_time() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

/// Handle WebSocket connection
async fn handle_socket(socket: WebSocket, room_manager: SharedRoomManager) {
    let (mut sender, mut receiver) = socket.split();

    let mut client_info: Option<ClientInfo> = None;
    let mut room_code: Option<String> = None;

    // Handle incoming messages
    while let Some(msg) = receiver.next().await {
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
                info!("Client disconnected");
                break;
            }
            _ => continue,
        };

        let message: Message = match serde_json::from_str(&text) {
            Ok(msg) => msg,
            Err(e) => {
                error!("Failed to parse message: {}", e);
                let error_msg = Message::Error {
                    message: format!("Invalid message format: {}", e),
                };
                if let Ok(json) = serde_json::to_string(&error_msg) {
                    let _ = sender.send(WsMessage::Text(json)).await;
                }
                continue;
            }
        };

        match message {
            Message::Hello { room_code: code, is_admin, client_id } => {
                info!("Client {} joining room {} (admin: {})", client_id, code, is_admin);

                let info = ClientInfo {
                    client_id: client_id.clone(),
                    is_admin,
                };

                let admin_present = {
                    let mut rm = room_manager.write().await;
                    rm.add_client(&code, info.clone()).await
                };

                client_info = Some(info);
                room_code = Some(code.clone());

                // Send welcome message
                let welcome = Message::Welcome {
                    server_time: get_server_time(),
                    admin_present,
                };

                if let Ok(json) = serde_json::to_string(&welcome) {
                    let _ = sender.send(WsMessage::Text(json)).await;
                }
            }

            Message::Ping { client_time } => {
                // Respond with pong including server time
                let pong = Message::Pong {
                    client_time,
                    server_time: get_server_time(),
                };

                if let Ok(json) = serde_json::to_string(&pong) {
                    let _ = sender.send(WsMessage::Text(json)).await;
                }
            }

            other_message => {
                // Check if client is authenticated
                if let (Some(ref info), Some(ref code)) = (&client_info, &room_code) {
                    // Verify admin privileges if needed
                    if other_message.requires_admin() && !info.is_admin {
                        warn!("Non-admin client {} attempted admin action", info.client_id);
                        let error_msg = Message::Error {
                            message: "Admin privileges required".to_string(),
                        };
                        if let Ok(json) = serde_json::to_string(&error_msg) {
                            let _ = sender.send(WsMessage::Text(json)).await;
                        }
                        continue;
                    }

                    // Add server timestamp to playback commands
                    let message_to_broadcast = if other_message.get_timestamp().is_none() {
                        match other_message {
                            Message::Play { .. } => Message::Play {
                                timestamp: get_server_time(),
                            },
                            Message::Pause { .. } => Message::Pause {
                                timestamp: get_server_time(),
                            },
                            Message::Seek { position, .. } => Message::Seek {
                                position,
                                timestamp: get_server_time(),
                            },
                            Message::SetRate { rate, .. } => Message::SetRate {
                                rate,
                                timestamp: get_server_time(),
                            },
                            other => other,
                        }
                    } else {
                        other_message
                    };

                    // Broadcast to room (excluding sender for most messages)
                    let rm = room_manager.read().await;
                    rm.broadcast_to_room(code, &message_to_broadcast, Some(&info.client_id)).await;
                } else {
                    warn!("Received message from unauthenticated client");
                    let error_msg = Message::Error {
                        message: "Must send Hello first".to_string(),
                    };
                    if let Ok(json) = serde_json::to_string(&error_msg) {
                        let _ = sender.send(WsMessage::Text(json)).await;
                    }
                }
            }
        }
    }

    // Clean up on disconnect
    if let (Some(info), Some(code)) = (client_info, room_code) {
        let mut rm = room_manager.write().await;
        rm.remove_client(&code, &info.client_id).await;
        info!("Client {} left room {}", info.client_id, code);
    }
}
