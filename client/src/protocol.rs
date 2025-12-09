// Same protocol as server - in production, this would be a shared crate
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Message {
    Hello {
        room_code: String,
        is_admin: bool,
        client_id: String,
    },
    Welcome {
        server_time: u64,
        admin_present: bool,
    },
    AnnounceFile {
        file_hash: String,
        file_name: String,
    },
    HashCheck {
        file_hash: String,
        verified: bool,
        error: Option<String>,
    },
    Play {
        timestamp: u64,
    },
    Pause {
        timestamp: u64,
    },
    Seek {
        position: f64,
        timestamp: u64,
    },
    SetRate {
        rate: f64,
        timestamp: u64,
    },
    Ping {
        client_time: u64,
    },
    Pong {
        client_time: u64,
        server_time: u64,
    },
    TimeSync {
        offset: i64,
        rtt: u64,
    },
    AnnounceAdmin {
        current_position: f64,
        is_playing: bool,
        file_hash: String,
        file_name: String,
    },
    RequestState,
    Error {
        message: String,
    },
    Status {
        position: f64,
        is_playing: bool,
    },
}
