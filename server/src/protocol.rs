use serde::{Deserialize, Serialize};

/// Message types sent between clients and server
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Message {
    /// Client joins a room
    Hello {
        room_code: String,
        is_admin: bool,
        client_id: String,
    },

    /// Server acknowledges client join
    Welcome {
        server_time: u64,
        admin_present: bool,
    },

    /// Admin announces file hash for verification
    AnnounceFile {
        file_hash: String,
        file_name: String,
    },

    /// Client reports hash verification result
    HashCheck {
        file_hash: String,
        verified: bool,
        error: Option<String>,
    },

    /// Play command from admin
    Play {
        timestamp: u64, // Server monotonic time when this should execute
    },

    /// Pause command from admin
    Pause {
        timestamp: u64,
    },

    /// Seek command from admin
    Seek {
        position: f64, // Position in seconds
        timestamp: u64,
    },

    /// Set playback rate
    SetRate {
        rate: f64,
        timestamp: u64,
    },

    /// Ping for time sync
    Ping {
        client_time: u64,
    },

    /// Pong response for time sync
    Pong {
        client_time: u64,
        server_time: u64,
    },

    /// Time sync update from client
    TimeSync {
        offset: i64, // Client-server clock offset in milliseconds
        rtt: u64,    // Round-trip time
    },

    /// Admin announces presence
    AnnounceAdmin {
        current_position: f64,
        is_playing: bool,
        file_hash: String,
        file_name: String,
    },

    /// Client requests current state
    RequestState,

    /// Error message
    Error {
        message: String,
    },

    /// Status update from client
    Status {
        position: f64,
        is_playing: bool,
    },
}

impl Message {
    /// Check if this message requires admin privileges
    pub fn requires_admin(&self) -> bool {
        matches!(
            self,
            Message::Play { .. }
                | Message::Pause { .. }
                | Message::Seek { .. }
                | Message::SetRate { .. }
                | Message::AnnounceAdmin { .. }
                | Message::AnnounceFile { .. }
        )
    }

    /// Get server timestamp from message if present
    pub fn get_timestamp(&self) -> Option<u64> {
        match self {
            Message::Play { timestamp }
            | Message::Pause { timestamp }
            | Message::Seek { timestamp, .. }
            | Message::SetRate { timestamp, .. } => Some(*timestamp),
            _ => None,
        }
    }
}
