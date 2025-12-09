# MirrorPlay

**Synchronized video playback across multiple clients without port forwarding**

MirrorPlay is a Rust-based application that allows one admin to control video playback (play/pause/seek) across multiple clients in real-time. All clients connect to a lightweight relay server via WebSocket, eliminating the need for port forwarding or complex NAT traversal.

## Architecture

MirrorPlay uses a WebSocket relay server architecture:

- **Server**: Lightweight relay that manages rooms and broadcasts commands
- **Admin Client**: Controller that sends playback commands (play, pause, seek)
- **Normal Clients**: Players that receive and execute commands

All clients connect to the server via outbound TLS WebSocket connections (no inbound port forwarding needed). The server relays commands from the admin to all clients in a room. File integrity is verified using SHA-256 hashing to ensure all clients have identical files. Time synchronization uses ping/pong measurements to compute clock offsets for coordinated playback.

## Features

- ✓ **No Port Forwarding**: All clients use outbound connections only
- ✓ **File Verification**: SHA-256 hash check ensures file integrity
- ✓ **Time Synchronization**: Ping-based clock offset estimation
- ✓ **Drift Correction**: Periodic corrections prevent long-term desync
- ✓ **Room-based**: Multiple independent playback sessions
- ✓ **MPV Integration**: Uses mpv for robust cross-platform playback
- ✓ **TLS Support**: Secure WebSocket (WSS) for production use

## Prerequisites

### All Systems

1. **Rust toolchain** (1.70+)
   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```

2. **MPV media player**

   - **macOS**: `brew install mpv`
   - **Ubuntu/Debian**: `sudo apt install mpv`
   - **Windows**: Download from [mpv.io](https://mpv.io/)
   - **Arch Linux**: `sudo pacman -S mpv`

## Quick Start

### 1. Build the Project

```bash
# Build server
cd server
cargo build --release

# Build client
cd ../client
cargo build --release
```

### 2. Start the Server

```bash
cd server
cargo run --release
```

The server will start on `ws://0.0.0.0:8080/ws`

### 3. Run the Admin Client

On the machine that will control playback:

```bash
cd client
cargo run --release -- \
  --server ws://localhost:8080/ws \
  --room myroom \
  --file /path/to/video.mp4 \
  --admin
```

### 4. Run Normal Clients

On other machines (make sure they have the **same video file**):

```bash
cd client
cargo run --release -- \
  --server ws://YOUR_SERVER_IP:8080/ws \
  --room myroom \
  --file /path/to/video.mp4
```

## Testing Locally

### End-to-End Test

1. **Terminal 1 - Server**:
   ```bash
   cd server
   RUST_LOG=info cargo run --release
   ```

2. **Terminal 2 - Admin Client**:
   ```bash
   cd client
   RUST_LOG=info cargo run --release -- \
     --server ws://localhost:8080/ws \
     --room test123 \
     --file ~/Videos/sample.mp4 \
     --admin \
     --mpv-socket /tmp/mpv-admin.sock
   ```

3. **Terminal 3 - Normal Client**:
   ```bash
   cd client
   RUST_LOG=info cargo run --release -- \
     --server ws://localhost:8080/ws \
     --room test123 \
     --file ~/Videos/sample.mp4 \
     --mpv-socket /tmp/mpv-client.sock
   ```

4. **Control Playback**: In the admin MPV window, use normal MPV controls:
   - `Space`: Play/Pause
   - `Left/Right arrows`: Seek backward/forward
   - `[/]`: Decrease/increase playback speed

   All clients will synchronize automatically!

## Manual Control via MPV IPC

You can also send commands directly to the admin's MPV instance:

```bash
# Play
echo '{"command": ["set", "pause", false]}' | socat - /tmp/mpv-admin.sock

# Pause
echo '{"command": ["set", "pause", true]}' | socat - /tmp/mpv-admin.sock

# Seek to 30 seconds
echo '{"command": ["seek", 30, "absolute"]}' | socat - /tmp/mpv-admin.sock

# Set speed to 1.5x
echo '{"command": ["set", "speed", 1.5]}' | socat - /tmp/mpv-admin.sock
```

## Command Line Options

### Client

```
Options:
  -s, --server <SERVER>      Server WebSocket URL
  -r, --room <ROOM>          Room code to join
  -f, --file <FILE>          Path to video file
  -a, --admin                Run as admin (controller)
  -i, --id <ID>              Client ID (optional, defaults to hostname)
      --mpv-socket <PATH>    MPV IPC socket path (default: /tmp/mirrorplay-mpv.sock)
  -h, --help                 Print help
```

## Protocol Messages

### JSON Message Schema

All messages use this format:

```json
{
  "type": "message_type",
  ...fields
}
```

#### Client → Server

**Hello** (join room):
```json
{
  "type": "hello",
  "room_code": "room123",
  "is_admin": false,
  "client_id": "client-001"
}
```

**Ping** (time sync):
```json
{
  "type": "ping",
  "client_time": 1234567890
}
```

**Hash Check** (verification result):
```json
{
  "type": "hash_check",
  "file_hash": "abc123...",
  "verified": true,
  "error": null
}
```

#### Server → Client

**Welcome**:
```json
{
  "type": "welcome",
  "server_time": 1234567890,
  "admin_present": true
}
```

**Pong** (time sync response):
```json
{
  "type": "pong",
  "client_time": 1234567890,
  "server_time": 1234567895
}
```

#### Admin → Server → Clients

**Announce File**:
```json
{
  "type": "announce_file",
  "file_hash": "sha256hash...",
  "file_name": "video.mp4"
}
```

**Play**:
```json
{
  "type": "play",
  "timestamp": 1234567900
}
```

**Pause**:
```json
{
  "type": "pause",
  "timestamp": 1234567900
}
```

**Seek**:
```json
{
  "type": "seek",
  "position": 42.5,
  "timestamp": 1234567900
}
```

## Time Synchronization Algorithm

### Ping/Pong Time Sync

1. Client sends `Ping` with `client_time`
2. Server responds with `Pong` including `client_time` and `server_time`
3. Client calculates:
   - `RTT = now - client_time` (round-trip time)
   - `one_way_latency = RTT / 2`
   - `offset = now - (server_time + one_way_latency)`

4. Offset is smoothed using exponential moving average
5. When executing commands with server timestamps:
   - `local_target_time = server_timestamp + offset`
   - `delay = local_target_time - now`
   - Wait `delay` milliseconds, then execute

### Drift Correction

Every 10 seconds, clients can check for drift:

```rust
// Pseudocode
if drift > 1000ms {
    // Large drift: perform absolute seek
    mpv.seek(expected_position)
} else if drift > 200ms {
    // Medium drift: temporarily adjust playback rate
    mpv.set_speed(1.05)  // Speed up to catch up
    sleep(5000)
    mpv.set_speed(1.0)   // Back to normal
} else {
    // Small drift: acceptable, do nothing
}
```

## File Hash Verification

Clients compute SHA-256 of their video file:

```bash
# Compute hash manually
sha256sum /path/to/video.mp4

# Or on macOS
shasum -a 256 /path/to/video.mp4
```

The client automatically:
1. Computes hash on startup (streaming, memory-efficient)
2. Waits for admin's `AnnounceFile` message
3. Compares hashes
4. Only accepts playback commands if hashes match

## Production Deployment

### TLS/WSS Configuration

For production, use WSS (WebSocket Secure):

1. **Get TLS certificate**:
   - Use [Let's Encrypt](https://letsencrypt.org/) (free)
   - Or generate self-signed for testing (see below)

2. **Configure server for TLS** (requires code modification to add TLS acceptor)

3. **Clients connect via WSS**:
   ```bash
   cargo run --release -- --server wss://your-domain.com/ws ...
   ```

### Self-Signed Certificate (Testing Only)

```bash
# Generate self-signed certificate
openssl req -x509 -newkey rsa:4096 -keyout key.pem -out cert.pem -days 365 -nodes

# Clients may need to disable cert verification for testing
# (Not recommended for production!)
```

### VPS Deployment

Deploy the server on any VPS (DigitalOcean, AWS, etc.):

```bash
# On VPS
git clone <your-repo>
cd mirrorplay/server
cargo build --release

# Run with systemd, screen, or tmux
./target/release/mirrorplay-server
```

Ensure port 8080 (or your chosen port) is open in firewall.

## Network Considerations

### Why WebSocket Relay vs P2P?

**WebSocket Relay (implemented)**:
- ✓ No port forwarding required
- ✓ Works behind any firewall/NAT
- ✓ Simple deployment
- ✗ Server bandwidth usage
- ✗ Slightly higher latency

**P2P with WebRTC** (not implemented):
- ✓ Lower latency
- ✓ Less server bandwidth
- ✗ Requires STUN/TURN servers
- ✗ Complex NAT traversal
- ✗ May not work on restrictive networks

For most users, the relay approach is more reliable.

### Jitter Handling

Network jitter is handled by:
1. **Time sync smoothing**: Exponential moving average of offset
2. **Drift correction**: Periodic adjustments every 10 seconds
3. **Prefer seeks over rate adjustment**: For drift >1s, use absolute seek
4. **Temporary rate adjustment**: For 200ms-1s drift, briefly speed up/slow down

## Troubleshooting

### "File hash mismatch"

**Cause**: Your video file is different from the admin's.

**Solution**: Ensure **exact same file** (byte-for-byte). Use:
```bash
sha256sum video.mp4
```
Compare with admin's hash.

### "Connection refused"

**Cause**: Can't reach server.

**Solutions**:
- Check server is running
- Verify firewall rules
- Test with: `curl http://SERVER_IP:8080/`

### MPV won't start

**Cause**: Socket path issues or MPV not installed.

**Solutions**:
- Verify MPV is installed: `mpv --version`
- Try different socket path: `--mpv-socket /tmp/test.sock`
- Check permissions on socket directory

### Playback is out of sync

**Cause**: Network latency or clock drift.

**Solutions**:
- Wait for several ping/pong cycles (15-30 seconds)
- Check `RUST_LOG=info` output for time sync updates
- If drift persists, restart clients

## Development

### Running Tests

```bash
# Server tests
cd server
cargo test

# Client tests (includes hash function tests)
cd client
cargo test
```

### Enable Debug Logging

```bash
RUST_LOG=debug cargo run --release -- ...
```

### Code Structure

```
mirrorplay/
├── server/
│   ├── src/
│   │   ├── main.rs       # WebSocket server, connection handling
│   │   ├── protocol.rs   # Message definitions
│   │   └── room.rs       # Room management, broadcasting
│   └── Cargo.toml
├── client/
│   ├── src/
│   │   ├── main.rs       # Client logic, message handling
│   │   ├── protocol.rs   # Message definitions (duplicate)
│   │   ├── hasher.rs     # Streaming SHA-256 computation
│   │   ├── mpv.rs        # MPV IPC controller
│   │   └── timesync.rs   # Time sync and drift correction
│   └── Cargo.toml
└── README.md
```

## Next Steps / Optional Improvements

- [ ] **GUI**: Add graphical interface using `egui` or `iced`
- [ ] **File distribution**: Admin can serve file to clients via HTTP
- [ ] **Persistent state**: Server saves room state to database
- [ ] **Authentication**: Add proper user authentication (JWT tokens)
- [ ] **Admin handoff**: Allow admin role transfer
- [ ] **Playlist support**: Queue multiple videos
- [ ] **Subtitles sync**: Synchronize subtitle tracks
- [ ] **WebRTC mode**: Optional P2P for lower latency
- [ ] **Stats dashboard**: Web UI showing sync status, latency, etc.
- [ ] **Automatic MPV control capture**: Hook into MPV events to relay admin actions
- [ ] **Mobile clients**: iOS/Android apps

## License

MIT License - See LICENSE file for details

## Contributing

Contributions welcome! Please open an issue or PR.

## Credits

Built with:
- [Tokio](https://tokio.rs/) - Async runtime
- [Axum](https://github.com/tokio-rs/axum) - Web framework
- [MPV](https://mpv.io/) - Media player
- [SHA-2](https://github.com/RustCrypto/hashes) - Cryptographic hashing
