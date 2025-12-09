use crate::protocol::Message;
use axum::extract::ws::Message as WsMessage;
use futures_util::SinkExt;
use std::collections::HashMap;
use tokio::sync::mpsc;
use tracing::{info, warn};

/// Information about a connected client
#[derive(Debug, Clone)]
pub struct ClientInfo {
    pub client_id: String,
    pub is_admin: bool,
}

/// A room where clients synchronize playback
struct Room {
    clients: HashMap<String, mpsc::UnboundedSender<String>>,
    admin_id: Option<String>,
}

/// Manages all rooms and their clients
pub struct RoomManager {
    rooms: HashMap<String, Room>,
}

impl RoomManager {
    pub fn new() -> Self {
        Self {
            rooms: HashMap::new(),
        }
    }

    /// Add a client to a room, creating the room if needed
    /// Returns whether an admin is already present
    pub async fn add_client(&mut self, room_code: &str, client: ClientInfo) -> bool {
        let room = self.rooms.entry(room_code.to_string()).or_insert_with(|| Room {
            clients: HashMap::new(),
            admin_id: None,
        });

        // Create a channel for sending messages to this client
        let (tx, mut rx) = mpsc::unbounded_channel::<String>();
        room.clients.insert(client.client_id.clone(), tx);

        // Set admin if this client is admin and no admin exists
        let admin_present = room.admin_id.is_some();
        if client.is_admin && !admin_present {
            room.admin_id = Some(client.client_id.clone());
        }

        info!(
            "Client {} added to room {} (total: {})",
            client.client_id,
            room_code,
            room.clients.len()
        );

        // Note: In production, you'd spawn a task here to forward messages
        // from the rx channel to the actual WebSocket. For this implementation,
        // we're using a simpler broadcast approach in the main handler.

        admin_present || (client.is_admin && room.admin_id.is_some())
    }

    /// Remove a client from a room
    pub async fn remove_client(&mut self, room_code: &str, client_id: &str) {
        if let Some(room) = self.rooms.get_mut(room_code) {
            room.clients.remove(client_id);

            // Clear admin if this was the admin
            if room.admin_id.as_ref() == Some(&client_id.to_string()) {
                room.admin_id = None;
            }

            // Remove empty rooms
            if room.clients.is_empty() {
                self.rooms.remove(room_code);
                info!("Room {} removed (empty)", room_code);
            }
        }
    }

    /// Broadcast a message to all clients in a room except the sender
    pub async fn broadcast_to_room(
        &self,
        room_code: &str,
        message: &Message,
        exclude_client: Option<&str>,
    ) {
        if let Some(room) = self.rooms.get(room_code) {
            let json = match serde_json::to_string(message) {
                Ok(j) => j,
                Err(e) => {
                    warn!("Failed to serialize message: {}", e);
                    return;
                }
            };

            let mut send_count = 0;
            for (client_id, tx) in &room.clients {
                // Skip the sender if specified
                if let Some(exclude) = exclude_client {
                    if client_id == exclude {
                        continue;
                    }
                }

                // Try to send, ignore errors (client may have disconnected)
                if tx.send(json.clone()).is_ok() {
                    send_count += 1;
                }
            }

            info!(
                "Broadcasted {:?} to {} clients in room {}",
                message, send_count, room_code
            );
        }
    }
}

impl Default for RoomManager {
    fn default() -> Self {
        Self::new()
    }
}
