# MirrorPlay Testing Guide

This guide provides detailed testing procedures for MirrorPlay.

## Local Testing Setup

### Prerequisites

1. Same video file on all test machines
2. MPV installed
3. Rust toolchain (1.70+)
4. At least 2 terminal windows (or 3 for full test)

### Basic Functional Test

#### Step 1: Start Server

```bash
cd server
RUST_LOG=info cargo run --release
```

**Expected Output**:
```
INFO mirrorplay_server: MirrorPlay server starting on 0.0.0.0:8080
```

#### Step 2: Start Admin Client

```bash
cd client
RUST_LOG=info cargo run --release -- \
  --server ws://localhost:8080/ws \
  --room test-room \
  --file ~/Videos/test-video.mp4 \
  --admin \
  --mpv-socket /tmp/mpv-admin.sock
```

**Expected Output**:
```
INFO mirrorplay_client: MirrorPlay Client starting
INFO mirrorplay_client:   Client ID: hostname-12345
INFO mirrorplay_client:   Room: test-room
INFO mirrorplay_client:   Mode: ADMIN
INFO mirrorplay_client: Computing file hash...
INFO mirrorplay_client: File hash: abc123...
INFO mirrorplay_client: Starting MPV...
INFO mirrorplay_client: Connected to server
INFO mirrorplay_client: Welcomed to room (admin present: false)
```

MPV window should open with the video loaded.

#### Step 3: Start Normal Client

```bash
cd client
RUST_LOG=info cargo run --release -- \
  --server ws://localhost:8080/ws \
  --room test-room \
  --file ~/Videos/test-video.mp4 \
  --mpv-socket /tmp/mpv-client.sock
```

**Expected Output**:
```
INFO mirrorplay_client: MirrorPlay Client starting
INFO mirrorplay_client:   Mode: Client
INFO mirrorplay_client: Computing file hash...
INFO mirrorplay_client: File hash: abc123...
INFO mirrorplay_client: Connected to server
INFO mirrorplay_client: Admin announced file: test-video.mp4 (hash: abc123...)
INFO mirrorplay_client: ✓ File hash verified - files match!
```

Second MPV window opens.

#### Step 4: Test Synchronization

In the **admin MPV window**, test these controls:

1. **Press Space (Play/Pause)**
   - Both windows should play/pause simultaneously
   - Check client logs for: `Play command (delay: Xms)`

2. **Press Right Arrow (Seek forward)**
   - Both windows should seek together
   - Check logs for: `Seek command to X.XXs`

3. **Press [ (Slow down) or ] (Speed up)**
   - Both windows should change playback rate
   - Check logs for: `Set rate command to X.X`

### Hash Verification Test

Test that clients reject commands when files don't match.

1. **Start server and admin** as above

2. **Start client with DIFFERENT video file**:
   ```bash
   cargo run --release -- \
     --server ws://localhost:8080/ws \
     --room test-room \
     --file ~/Videos/different-video.mp4 \
     --mpv-socket /tmp/mpv-client2.sock
   ```

**Expected Output**:
```
ERROR mirrorplay_client: ✗ File hash mismatch!
ERROR mirrorplay_client:   Expected: abc123...
ERROR mirrorplay_client:   Got:      def456...
```

3. **Press Space in admin window**

Client should log:
```
WARN mirrorplay_client: Ignoring play command - file not verified
```

### Time Sync Test

Verify time synchronization is working:

1. Start server, admin, and client as above

2. Watch client logs for time sync updates (every 5 seconds):
   ```
   INFO mirrorplay_client::timesync: Time sync update: offset=-15ms, rtt=25ms (sample #1)
   INFO mirrorplay_client::timesync: Time sync update: offset=-12ms, rtt=23ms (sample #2)
   ```

3. **Good sync**: offset stable ±50ms, RTT <100ms on local network

4. **Check delay calculation**: When admin sends command, client should log:
   ```
   INFO mirrorplay_client: Play command (delay: 5ms)
   ```
   Small delay = good sync

## Manual MPV Control Test

Test sending commands directly via IPC:

### Setup

1. Start admin client with known socket path
2. Use `socat` or `echo` to send JSON commands

### Test Commands

**Play**:
```bash
echo '{"command": ["set", "pause", false]}' | socat - /tmp/mpv-admin.sock
```

**Pause**:
```bash
echo '{"command": ["set", "pause", true]}' | socat - /tmp/mpv-admin.sock
```

**Seek to 10 seconds**:
```bash
echo '{"command": ["seek", 10, "absolute"]}' | socat - /tmp/mpv-admin.sock
```

**Get current position**:
```bash
echo '{"command": ["get_property", "time-pos"]}' | socat - /tmp/mpv-admin.sock
```

**Set speed to 1.5x**:
```bash
echo '{"command": ["set", "speed", 1.5]}' | socat - /tmp/mpv-admin.sock
```

### Expected Behavior

All clients in the room should execute the command synchronously.

## Network Test

Test over actual network (not localhost):

### Server on VPS/Remote Machine

1. **On server machine**:
   ```bash
   cd server
   cargo run --release
   ```

2. **Note server's IP**: e.g., `192.168.1.100` or public IP

3. **On client machines**, use server IP:
   ```bash
   cargo run --release -- \
     --server ws://192.168.1.100:8080/ws \
     --room network-test \
     --file /path/to/video.mp4
   ```

4. **Test sync** as before

**Expected**: Higher RTT (20-100ms LAN, 50-200ms WAN), but sync should still work.

## Performance Test

### Many Clients

Test server with multiple clients:

1. Start server
2. Start admin
3. Start 5-10 normal clients (use different socket paths)

```bash
for i in {1..10}; do
  cargo run --release -- \
    --server ws://localhost:8080/ws \
    --room perf-test \
    --file ~/Videos/test.mp4 \
    --mpv-socket /tmp/mpv-client-$i.sock &
done
```

**Monitor**:
- Server CPU/memory usage
- Sync quality on all clients
- Logs for errors

### Large Files

Test with large video files (>1GB):

1. Use a 4K video or long movie
2. Verify hash computation completes in reasonable time
3. Test seeking to various positions
4. Monitor sync accuracy

## Automated Testing

### Unit Tests

```bash
# Test hash function
cd client
cargo test hasher

# Test protocol serialization
cd ../server
cargo test protocol
```

### Integration Test Script

Create `test.sh`:

```bash
#!/bin/bash
set -e

echo "Starting server..."
cd server
cargo build --release
./target/release/mirrorplay-server &
SERVER_PID=$!
sleep 2

echo "Starting admin..."
cd ../client
cargo build --release
./target/release/mirrorplay-client \
  --server ws://localhost:8080/ws \
  --room auto-test \
  --file /path/to/test-video.mp4 \
  --admin \
  --mpv-socket /tmp/test-admin.sock &
ADMIN_PID=$!
sleep 3

echo "Starting client..."
./target/release/mirrorplay-client \
  --server ws://localhost:8080/ws \
  --room auto-test \
  --file /path/to/test-video.mp4 \
  --mpv-socket /tmp/test-client.sock &
CLIENT_PID=$!

echo "Running for 30 seconds..."
sleep 30

echo "Cleanup..."
kill $SERVER_PID $ADMIN_PID $CLIENT_PID
rm -f /tmp/test-*.sock

echo "Test complete!"
```

## Troubleshooting Tests

### Test Fails: "Connection refused"

**Check**:
```bash
# Is server running?
ps aux | grep mirrorplay-server

# Is port accessible?
curl http://localhost:8080/
# or
nc -zv localhost 8080
```

### Test Fails: MPV won't start

**Check**:
```bash
# MPV installed?
which mpv
mpv --version

# Socket path writable?
touch /tmp/test.sock && rm /tmp/test.sock

# Try manual MPV with IPC:
mpv --input-ipc-server=/tmp/manual.sock --idle
```

### Test Fails: Files out of sync

**Verify**:
```bash
# Check time sync in logs
grep "Time sync update" client.log

# Check RTT
# Should be <100ms for LAN, <300ms for WAN

# Check admin is sending commands
# Server logs should show broadcasts
```

### Test Fails: Hash mismatch (but files are same)

**Possible causes**:
- Different file versions
- Corrupted download
- Different encoding

**Verify**:
```bash
# Compute hash manually
sha256sum video.mp4

# Copy exact file to both machines
scp video.mp4 remote:/same/path/
```

## Test Checklist

Before release, verify:

- [ ] Server starts without errors
- [ ] Admin can join room
- [ ] Client can join room
- [ ] File hash verification works
- [ ] Play/pause synchronizes
- [ ] Seek synchronizes
- [ ] Playback rate synchronizes
- [ ] Time sync converges (<50ms offset after 30s)
- [ ] Hash mismatch is detected and commands rejected
- [ ] Multiple clients in same room sync
- [ ] Different rooms are isolated
- [ ] Server handles client disconnect gracefully
- [ ] Client handles server disconnect gracefully
- [ ] Works over LAN
- [ ] Works over WAN
- [ ] Logs are informative
- [ ] No memory leaks (run for 1+ hour)
- [ ] No crashes under normal operation

## Benchmarking

### Sync Accuracy

Measure actual sync accuracy:

1. Record both screens simultaneously (phone camera)
2. Play in sync mode for 60 seconds
3. Compare frame-by-frame
4. **Target**: <100ms drift over 60s

### Latency

Measure command latency:

1. Admin presses pause, note timestamp
2. Client executes pause, note timestamp
3. Calculate difference
4. **Target**: <200ms on LAN, <500ms on WAN

### Resource Usage

```bash
# Monitor server
top -p $(pgrep mirrorplay-server)

# Monitor client
top -p $(pgrep mirrorplay-client)
```

**Expected (idle)**:
- Server: <5MB RAM, <1% CPU
- Client: <50MB RAM, <5% CPU (MPV uses more)

## Reporting Issues

When reporting bugs, include:

1. Full command used to start server/client
2. Complete logs with `RUST_LOG=debug`
3. Operating system and versions
4. MPV version
5. Network configuration (LAN/WAN, firewall, etc.)
6. Steps to reproduce
7. Expected vs actual behavior
