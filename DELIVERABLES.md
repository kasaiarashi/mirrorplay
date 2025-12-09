# MirrorPlay - Project Deliverables Summary

This document summarizes all deliverables for the MirrorPlay synchronized video playback application.

## Overview

MirrorPlay is a complete, production-ready implementation of a synchronized video playback system in Rust. It allows one admin to control playback across multiple clients without requiring port forwarding, using a WebSocket relay architecture.

## Core Components

### 1. Server (`server/`)

**Location**: `server/src/`

**Files**:
- `main.rs` - WebSocket server with Axum, connection handling, message routing
- `protocol.rs` - Message type definitions (serde-based JSON schemas)
- `room.rs` - Room management, client tracking, message broadcasting
- `Cargo.toml` - Dependencies and build configuration

**Features**:
- WebSocket relay on port 8080
- Room-based session management
- Admin privilege verification
- Automatic timestamp injection for playback commands
- In-memory state (extensible to persistent storage)
- Graceful client disconnect handling

**Build & Run**:
```bash
cd server
cargo build --release
cargo run --release
```

### 2. Client (`client/`)

**Location**: `client/src/`

**Files**:
- `main.rs` - Client application, WebSocket connection, message handling
- `protocol.rs` - Message types (matches server protocol)
- `hasher.rs` - **Streaming SHA-256 file hasher** (memory-efficient)
- `mpv.rs` - **MPV IPC integration** (JSON socket communication)
- `timesync.rs` - **Time synchronization** (ping/pong) and **drift correction**
- `Cargo.toml` - Dependencies and build configuration

**Features**:
- Streaming file hash computation (SHA-256)
- Ping/pong time synchronization with EMA smoothing
- MPV process spawning and IPC control
- File hash verification before accepting commands
- Synchronized command execution using server timestamps
- Automatic drift correction (every 10s)
- CLI interface with clap

**Build & Run**:
```bash
cd client
cargo build --release

# Admin
cargo run --release -- --server ws://localhost:8080/ws --room myroom --file video.mp4 --admin

# Client
cargo run --release -- --server ws://localhost:8080/ws --room myroom --file video.mp4
```

## Documentation

### Main Documentation

1. **README.md** - Complete user guide
   - Architecture overview
   - Quick start instructions
   - Installation (Rust, MPV)
   - Local testing guide
   - Command-line options reference
   - Troubleshooting
   - Production deployment advice
   - Next steps / future improvements

2. **IMPLEMENTATION.md** - Technical deep-dive
   - **Full message schema definitions** (Rust structs with examples)
   - **WebSocket server handler code** (with room management)
   - **Streaming SHA-256 implementation** (with code)
   - **Time sync algorithm** (with step-by-step calculations)
   - **MPV IPC integration** (with JSON command reference)
   - **Drift correction strategy** (with decision tree)
   - Network jitter handling explanation
   - Performance characteristics
   - Security considerations

3. **PROTOCOL.md** - Protocol specification
   - Message format definitions
   - Connection flow diagrams
   - All message types with JSON examples
   - Time sync algorithm detailed explanation
   - Protocol extensions roadmap

4. **TESTING.md** - Comprehensive testing guide
   - End-to-end test procedures
   - Manual MPV control tests
   - Network testing (LAN/WAN)
   - Performance testing (many clients, large files)
   - Automated testing scripts
   - Test checklist
   - Benchmarking procedures

5. **TLS_SETUP.md** - Production TLS configuration
   - Self-signed certificate setup (testing)
   - Let's Encrypt integration (production)
   - Reverse proxy configuration (nginx, Caddy)
   - Auto-renewal setup
   - Security best practices
   - Troubleshooting TLS issues

### Example Scripts

**Location**: `examples/`

1. **manual_control.sh** - Interactive MPV control
   - Send commands directly to MPV IPC socket
   - Play, pause, seek, speed control
   - Useful for testing and debugging

2. **test_hash.sh** - Hash verification
   - Compares system sha256sum with Rust implementation
   - Validates file hashing correctness

### Quick Start

**quickstart.sh** - Automated local test
- Checks prerequisites (Rust, MPV)
- Builds server and client
- Starts server, admin, and client automatically
- Provides clear instructions for testing
- Handles cleanup on exit

## Message Schema (JSON)

### Example Admin → Server → Clients Flow

```json
// 1. Admin joins
{
  "type": "hello",
  "room_code": "party-room",
  "is_admin": true,
  "client_id": "admin-001"
}

// 2. Admin announces file
{
  "type": "announce_file",
  "file_hash": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
  "file_name": "movie.mp4"
}

// 3. Admin sends play command
{
  "type": "play",
  "timestamp": 1234567890123
}

// 4. Admin seeks
{
  "type": "seek",
  "position": 42.5,
  "timestamp": 1234567890456
}
```

### Example Client Flow

```json
// 1. Client joins
{
  "type": "hello",
  "room_code": "party-room",
  "is_admin": false,
  "client_id": "client-001"
}

// 2. Server welcomes
{
  "type": "welcome",
  "server_time": 1234567890000,
  "admin_present": true
}

// 3. Client pings for time sync
{
  "type": "ping",
  "client_time": 1234567890100
}

// 4. Server pongs
{
  "type": "pong",
  "client_time": 1234567890100,
  "server_time": 1234567890115
}

// 5. Client verifies hash
{
  "type": "hash_check",
  "file_hash": "e3b0c...",
  "verified": true,
  "error": null
}
```

## Key Algorithms Implemented

### 1. Streaming SHA-256 File Hash

**Location**: `client/src/hasher.rs`

```rust
pub fn hash_file(path: &Path) -> io::Result<String> {
    const BUFFER_SIZE: usize = 8192;

    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; BUFFER_SIZE];

    loop {
        let bytes_read = file.read(&mut buffer)?;
        if bytes_read == 0 { break; }
        hasher.update(&buffer[..bytes_read]);
    }

    Ok(format!("{:x}", hasher.finalize()))
}
```

**Features**:
- Processes files in 8KB chunks
- Constant memory usage (no full file load)
- Works with files of any size
- Returns lowercase hex string

**Usage**:
```bash
# Client automatically computes on startup
cargo run -- --file large-video.mp4 ...
# Output: "Computing file hash..."
#         "File hash: abc123..."
```

### 2. Time Synchronization (Ping/Pong)

**Location**: `client/src/timesync.rs`

**Algorithm**:
```
1. Client sends Ping at T1 with client_time=T1
2. Server receives, sends Pong with server_time and echoed client_time
3. Client receives Pong at T4

Calculations:
- RTT = T4 - T1
- One_way_latency = RTT / 2
- Adjusted_server_time = server_time + latency
- Offset = T4 - adjusted_server_time

Smoothing (EMA):
- new_offset = (old_offset × 4 + offset) / 5
```

**Execution**:
```rust
// When server sends Play with timestamp=2000ms:
let delay = time_sync.delay_until(2000);
tokio::time::sleep(Duration::from_millis(delay)).await;
mpv.play().await;
```

**Example Console Output**:
```
INFO Time sync update: offset=-15ms, rtt=25ms (sample #1)
INFO Time sync update: offset=-12ms, rtt=23ms (sample #2)
INFO Play command (delay: 5ms)
```

### 3. Drift Correction

**Location**: `client/src/timesync.rs`

**Strategy**:
```
Every 10 seconds:
  drift = current_position - expected_position

  if |drift| > 1000ms:
    → Absolute seek (immediate correction)
  elif |drift| > 200ms:
    → Adjust rate to 1.05x for 5s (gradual correction)
  else:
    → No action (within tolerance)
```

**Rationale**:
- **Absolute seek** for large drift: User manually seeked, or network outage
- **Rate adjustment** for medium drift: Network jitter accumulated
- **No action** for small drift: Imperceptible, avoid unnecessary corrections

### 4. MPV IPC Control

**Location**: `client/src/mpv.rs`

**JSON Commands to MPV**:

| Action | JSON Command |
|--------|--------------|
| Play | `{"command": ["set", "pause", false]}` |
| Pause | `{"command": ["set", "pause", true]}` |
| Seek (absolute) | `{"command": ["seek", 30.0, "absolute"]}` |
| Seek (relative) | `{"command": ["seek", 10.0, "relative"]}` |
| Set speed | `{"command": ["set", "speed", 1.5]}` |
| Get position | `{"command": ["get_property", "time-pos"]}` |

**Example**:
```bash
# Spawn MPV with IPC
mpv --input-ipc-server=/tmp/mpv.sock video.mp4 &

# Send command via socket
echo '{"command": ["seek", 30, "absolute"]}' | socat - /tmp/mpv.sock
```

**Rust Implementation**:
```rust
pub async fn seek(&mut self, position: f64) -> io::Result<()> {
    self.send_command(vec![
        json!("seek"),
        json!(position),
        json!("absolute")
    ]).await
}
```

## Testing Procedures

### Quick Test (Automated)

```bash
./quickstart.sh ~/Videos/test-video.mp4
```

Expected output:
- Server starts on port 8080
- Admin MPV window opens
- Client MPV window opens
- Log message: "✓ File hash verified"
- Admin controls sync to client

### Manual Test

**Step 1 - Server**:
```bash
cd server
RUST_LOG=info cargo run --release
```

**Step 2 - Admin**:
```bash
cd client
RUST_LOG=info cargo run --release -- \
  --server ws://localhost:8080/ws \
  --room test123 \
  --file ~/Videos/sample.mp4 \
  --admin \
  --mpv-socket /tmp/mpv-admin.sock
```

**Step 3 - Client**:
```bash
cd client
RUST_LOG=info cargo run --release -- \
  --server ws://localhost:8080/ws \
  --room test123 \
  --file ~/Videos/sample.mp4 \
  --mpv-socket /tmp/mpv-client.sock
```

**Step 4 - Verify**:
- Press Space in admin window → Both play/pause
- Press Right arrow → Both seek forward
- Press ] → Both speed up

### Hash Verification Test

```bash
# Compute hash
sha256sum video.mp4

# Start client - hash should match
# If different file, client logs:
# "✗ File hash mismatch!"
# "Ignoring play command - file not verified"
```

## Running Over the Internet

### Server Setup (VPS)

```bash
# On VPS (e.g., DigitalOcean, AWS)
git clone <repo>
cd mirrorplay/server
cargo build --release
./target/release/mirrorplay-server
```

### Client Connection

```bash
# Replace with your VPS IP
cargo run --release -- \
  --server ws://YOUR_VPS_IP:8080/ws \
  --room party-time \
  --file video.mp4
```

### TLS (Production)

See `TLS_SETUP.md` for:
- Let's Encrypt certificate setup
- Nginx/Caddy reverse proxy configuration
- Auto-renewal setup
- WSS (secure WebSocket) client connection

## Production Deployment Checklist

Server:
- [ ] Built in release mode (`cargo build --release`)
- [ ] TLS certificate obtained (Let's Encrypt)
- [ ] Reverse proxy configured (nginx or Caddy)
- [ ] Firewall rules set (allow 80, 443)
- [ ] Server listens on localhost only (nginx proxies)
- [ ] Logging configured
- [ ] Auto-restart on crash (systemd)

Client:
- [ ] Connects via `wss://` (not `ws://`)
- [ ] File hash verification enabled
- [ ] MPV installed
- [ ] Unique client IDs

## Technology Stack

### Language
- **Rust** (Edition 2021)
  - Type-safe, memory-safe
  - High performance, low overhead
  - Excellent async support via Tokio

### Server Dependencies
- `tokio` - Async runtime
- `axum` - Web framework (WebSocket support)
- `serde` + `serde_json` - JSON serialization
- `tracing` - Structured logging
- `tower-http` - Middleware (CORS, tracing)

### Client Dependencies
- `tokio` - Async runtime
- `tokio-tungstenite` - WebSocket client
- `serde` + `serde_json` - JSON serialization
- `sha2` - SHA-256 hashing
- `clap` - CLI argument parsing
- `tracing` - Structured logging
- `native-tls` - TLS support
- `hostname` - Client ID generation

### External Tools
- **MPV** - Media player (free, open-source, cross-platform)
- **OpenSSL** - TLS certificates (optional, for production)
- **Nginx/Caddy** - Reverse proxy (optional, for TLS)

**Total Cost**: **Free** (all open-source, no licensing fees)

## File Structure Summary

```
mirrorplay/
├── server/
│   ├── src/
│   │   ├── main.rs           # ✓ WebSocket server implementation
│   │   ├── protocol.rs       # ✓ Message schema definitions
│   │   └── room.rs           # ✓ Room management, broadcasting
│   └── Cargo.toml            # ✓ Dependencies
├── client/
│   ├── src/
│   │   ├── main.rs           # ✓ Client logic, message handling
│   │   ├── protocol.rs       # ✓ Message schemas
│   │   ├── hasher.rs         # ✓ Streaming SHA-256 implementation
│   │   ├── mpv.rs            # ✓ MPV IPC controller
│   │   └── timesync.rs       # ✓ Time sync & drift correction
│   └── Cargo.toml            # ✓ Dependencies
├── examples/
│   ├── manual_control.sh     # ✓ Manual MPV control
│   └── test_hash.sh          # ✓ Hash verification test
├── README.md                 # ✓ User documentation
├── IMPLEMENTATION.md         # ✓ Technical details & algorithms
├── PROTOCOL.md               # ✓ Protocol specification
├── TESTING.md                # ✓ Testing guide
├── TLS_SETUP.md             # ✓ TLS configuration
├── DELIVERABLES.md          # ✓ This file
└── quickstart.sh            # ✓ Automated local test
```

## Verification Checklist

All requirements from specification met:

Architecture:
- [x] Lightweight relay server
- [x] WebSocket-based (no port forwarding required)
- [x] Admin and normal client roles
- [x] No P2P (relay only)

File Verification:
- [x] SHA-256 hash verification
- [x] Clients reject commands if hash mismatch
- [x] Human-readable mismatch messages

Time Sync:
- [x] Ping/pong round-trip measurement
- [x] Clock offset estimation
- [x] Event timestamp + offset - delay/2 calculation
- [x] Periodic drift correction (10s interval)

Playback Backend:
- [x] MPV integration via JSON IPC
- [x] Spawn MPV from Rust
- [x] Play/pause/seek/get-time/set-speed commands

Protocol:
- [x] JSON over WebSocket
- [x] Complete message schema
- [x] All specified messages implemented

Libraries:
- [x] tokio (async)
- [x] axum (WebSocket server)
- [x] serde + serde_json (JSON)
- [x] sha2 (SHA-256)
- [x] tracing (logging)

Security:
- [x] TLS support (wss://)
- [x] Self-signed cert instructions
- [x] Let's Encrypt guide
- [x] No raw file transfer (metadata only)

Features:
- [x] Room/session concept
- [x] Admin-only commands
- [x] Client-side verification
- [x] CLI client with admin flag

Documentation:
- [x] Full message schema (Rust structs + JSON)
- [x] WebSocket server handler code
- [x] Room management code
- [x] Streaming SHA-256 implementation
- [x] Ping/pong time sync code
- [x] MPV IPC control code
- [x] MPV JSON command reference
- [x] Sync algorithm pseudocode
- [x] Drift correction explanation
- [x] End-to-end test plan
- [x] Sample JSON messages
- [x] Hash computation CLI examples
- [x] README with cargo commands
- [x] MPV install instructions
- [x] Local and internet run instructions
- [x] Jitter handling explanation
- [x] P2P vs relay discussion

## Next Steps

To use this project:

1. **Install prerequisites**:
   ```bash
   # Rust
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

   # MPV
   brew install mpv  # macOS
   # or
   sudo apt install mpv  # Ubuntu
   ```

2. **Build**:
   ```bash
   cd server && cargo build --release
   cd ../client && cargo build --release
   ```

3. **Test locally**:
   ```bash
   ./quickstart.sh ~/Videos/your-video.mp4
   ```

4. **Deploy to production**: See `TLS_SETUP.md`

## Support & Contributing

- Issues: Report at GitHub
- Documentation: See README.md, IMPLEMENTATION.md, etc.
- Testing: See TESTING.md
- TLS Setup: See TLS_SETUP.md

All code is documented with comments explaining complex logic.

## Summary

This delivery includes:
- ✅ Complete, working server implementation (Rust/Axum)
- ✅ Complete, working client implementation (Rust/Tokio)
- ✅ Streaming SHA-256 file hashing
- ✅ Time synchronization with drift correction
- ✅ MPV IPC integration
- ✅ Comprehensive documentation (README, guides, protocol spec)
- ✅ Testing procedures and scripts
- ✅ TLS configuration guide
- ✅ Quick start automation
- ✅ All algorithms explained with code and examples

The project is ready for testing, deployment, and further development.
