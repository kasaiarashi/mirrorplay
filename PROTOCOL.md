# MirrorPlay Protocol Specification

This document describes the WebSocket message protocol used by MirrorPlay.

## Transport

- **Protocol**: WebSocket (RFC 6455)
- **Encoding**: JSON (UTF-8)
- **Security**: WSS (WebSocket Secure) recommended for production

## Message Format

All messages follow this structure:

```json
{
  "type": "message_type",
  ...fields
}
```

The `type` field determines the message structure and handling.

## Connection Flow

```
Client                          Server                          Admin
  |                               |                               |
  |------ Hello ------------------>|                               |
  |<----- Welcome -----------------|                               |
  |                               |<------ Hello -----------------|
  |                               |------- Welcome -------------->|
  |                               |<------ AnnounceFile ----------|
  |<----- AnnounceFile ------------|                               |
  |------ HashCheck -------------->|                               |
  |                               |                               |
  |                               |<------ Play ------------------|
  |<----- Play -------------------|                               |
  |                               |                               |
```

## Message Types

### Connection Messages

#### Hello

**Direction**: Client → Server

**Purpose**: Join a room

```json
{
  "type": "hello",
  "room_code": "string",
  "is_admin": boolean,
  "client_id": "string"
}
```

**Fields**:
- `room_code`: Alphanumeric room identifier
- `is_admin`: `true` for admin/controller, `false` for normal client
- `client_id`: Unique client identifier (e.g., hostname-pid)

**Example**:
```json
{
  "type": "hello",
  "room_code": "party-room-123",
  "is_admin": false,
  "client_id": "alice-laptop-5432"
}
```

#### Welcome

**Direction**: Server → Client

**Purpose**: Acknowledge client connection

```json
{
  "type": "welcome",
  "server_time": number,
  "admin_present": boolean
}
```

**Fields**:
- `server_time`: Server monotonic time in milliseconds (epoch)
- `admin_present`: Whether an admin is currently in the room

**Example**:
```json
{
  "type": "welcome",
  "server_time": 1234567890123,
  "admin_present": true
}
```

### Time Synchronization Messages

#### Ping

**Direction**: Client → Server

**Purpose**: Measure round-trip time for clock sync

```json
{
  "type": "ping",
  "client_time": number
}
```

**Fields**:
- `client_time`: Client's local time in milliseconds (epoch) when ping sent

**Example**:
```json
{
  "type": "ping",
  "client_time": 1234567890100
}
```

#### Pong

**Direction**: Server → Client

**Purpose**: Response to ping with server time

```json
{
  "type": "pong",
  "client_time": number,
  "server_time": number
}
```

**Fields**:
- `client_time`: Echo of client's time from ping
- `server_time`: Server's current time in milliseconds

**Example**:
```json
{
  "type": "pong",
  "client_time": 1234567890100,
  "server_time": 1234567890125
}
```

**Time Sync Algorithm**:
1. Client sends `Ping` at time `T1` with `client_time = T1`
2. Server receives at `T2`, sends `Pong` at `T3` with `server_time = T3`
3. Client receives at `T4`
4. RTT = `T4 - T1`
5. One-way latency ≈ `RTT / 2`
6. Clock offset = `T4 - (T3 + latency)`

### File Verification Messages

#### AnnounceFile

**Direction**: Admin → Server → Clients

**Purpose**: Announce video file for verification

```json
{
  "type": "announce_file",
  "file_hash": "string",
  "file_name": "string"
}
```

**Fields**:
- `file_hash`: SHA-256 hash of video file (hex string)
- `file_name`: Human-readable filename

**Example**:
```json
{
  "type": "announce_file",
  "file_hash": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
  "file_name": "my-video.mp4"
}
```

#### HashCheck

**Direction**: Client → Server

**Purpose**: Report hash verification result

```json
{
  "type": "hash_check",
  "file_hash": "string",
  "verified": boolean,
  "error": "string" | null
}
```

**Fields**:
- `file_hash`: The hash being verified (from AnnounceFile)
- `verified`: `true` if hashes match, `false` otherwise
- `error`: Error message if verification failed, `null` if success

**Example (success)**:
```json
{
  "type": "hash_check",
  "file_hash": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
  "verified": true,
  "error": null
}
```

**Example (failure)**:
```json
{
  "type": "hash_check",
  "file_hash": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
  "verified": false,
  "error": "File hash mismatch"
}
```

### Playback Control Messages

All playback messages require admin privileges and include a server timestamp.

#### Play

**Direction**: Admin → Server → Clients

**Purpose**: Resume playback

```json
{
  "type": "play",
  "timestamp": number
}
```

**Fields**:
- `timestamp`: Server time when playback should start (milliseconds)

**Example**:
```json
{
  "type": "play",
  "timestamp": 1234567890200
}
```

**Client Handling**:
1. Calculate delay: `local_target_time = server_to_local(timestamp)`
2. Wait: `sleep(local_target_time - now())`
3. Execute: `mpv.play()`

#### Pause

**Direction**: Admin → Server → Clients

**Purpose**: Pause playback

```json
{
  "type": "pause",
  "timestamp": number
}
```

**Fields**:
- `timestamp`: Server time when playback should pause

**Example**:
```json
{
  "type": "pause",
  "timestamp": 1234567890300
}
```

#### Seek

**Direction**: Admin → Server → Clients

**Purpose**: Seek to specific position

```json
{
  "type": "seek",
  "position": number,
  "timestamp": number
}
```

**Fields**:
- `position`: Target position in seconds (floating point)
- `timestamp`: Server time when seek should occur

**Example**:
```json
{
  "type": "seek",
  "position": 42.5,
  "timestamp": 1234567890400
}
```

**Client Handling**:
1. Wait until timestamp
2. Seek to position: `mpv.seek(position, "absolute")`

#### SetRate

**Direction**: Admin → Server → Clients

**Purpose**: Change playback speed

```json
{
  "type": "set_rate",
  "rate": number,
  "timestamp": number
}
```

**Fields**:
- `rate`: Playback speed multiplier (1.0 = normal, 2.0 = 2x speed)
- `timestamp`: Server time when rate should change

**Example**:
```json
{
  "type": "set_rate",
  "rate": 1.5,
  "timestamp": 1234567890500
}
```

### State Messages

#### AnnounceAdmin

**Direction**: Admin → Server → Clients

**Purpose**: Announce admin's current playback state (for late joiners)

```json
{
  "type": "announce_admin",
  "current_position": number,
  "is_playing": boolean,
  "file_hash": "string",
  "file_name": "string"
}
```

**Fields**:
- `current_position`: Current playback position in seconds
- `is_playing`: Whether video is currently playing
- `file_hash`: SHA-256 hash of current file
- `file_name`: Filename

**Example**:
```json
{
  "type": "announce_admin",
  "current_position": 123.45,
  "is_playing": true,
  "file_hash": "abc123...",
  "file_name": "movie.mp4"
}
```

#### RequestState

**Direction**: Client → Server → Admin

**Purpose**: Request current playback state (e.g., after reconnect)

```json
{
  "type": "request_state"
}
```

**No fields**.

#### Status

**Direction**: Client → Server

**Purpose**: Report client's current playback status

```json
{
  "type": "status",
  "position": number,
  "is_playing": boolean
}
```

**Fields**:
- `position`: Current playback position in seconds
- `is_playing`: Whether video is currently playing

**Example**:
```json
{
  "type": "status",
  "position": 67.89,
  "is_playing": true
}
```

### Error Messages

#### Error

**Direction**: Server → Client

**Purpose**: Report error condition

```json
{
  "type": "error",
  "message": "string"
}
```

**Fields**:
- `message`: Human-readable error description

**Example**:
```json
{
  "type": "error",
  "message": "Admin privileges required"
}
```

**Common Errors**:
- `"Must send Hello first"`: Client sent message before joining room
- `"Admin privileges required"`: Non-admin tried to send control message
- `"Invalid message format"`: JSON parsing error

## Message Flow Examples

### Successful Sync Session

```
1. Client joins:
   Client → Server: Hello {room: "abc", is_admin: false, client_id: "alice"}
   Server → Client: Welcome {server_time: 1000, admin_present: true}

2. Time sync:
   Client → Server: Ping {client_time: 1000}
   Server → Client: Pong {client_time: 1000, server_time: 1015}

3. File verification:
   Server → Client: AnnounceFile {file_hash: "abc...", file_name: "video.mp4"}
   Client → Server: HashCheck {file_hash: "abc...", verified: true, error: null}

4. Playback:
   Server → Client: Play {timestamp: 2000}
   [Client waits until local time corresponding to server time 2000, then plays]

5. Seek:
   Server → Client: Seek {position: 30.0, timestamp: 3000}
   [Client seeks to 30s at the right time]
```

### Hash Mismatch

```
1. Client joins normally
2. File announced:
   Server → Client: AnnounceFile {file_hash: "abc...", file_name: "video.mp4"}
   Client → Server: HashCheck {file_hash: "abc...", verified: false, error: "File hash mismatch"}

3. Playback command ignored:
   Server → Client: Play {timestamp: 2000}
   [Client logs warning, does NOT play because hash not verified]
```

### Admin Privileges Error

```
1. Normal client tries to send play:
   Client → Server: Play {timestamp: 1000}
   Server → Client: Error {message: "Admin privileges required"}
```

## Implementation Notes

### Server Behavior

1. **Broadcast**: Server broadcasts admin messages to all clients in room
2. **Timestamp injection**: Server adds timestamps to control messages if not present
3. **Admin verification**: Server checks `is_admin` flag before relaying control messages
4. **Room isolation**: Messages only sent to clients in same room

### Client Behavior

1. **Must verify hash**: Clients MUST ignore control messages until hash verified
2. **Time sync**: Clients SHOULD send Ping every 5-10 seconds
3. **Synchronized execution**: Use timestamp to execute commands at precise time
4. **Grace period**: If delay is negative (command is in past), execute immediately

### Security Considerations

1. **Room codes**: Currently simple strings; production should use UUIDs or secure tokens
2. **Admin auth**: Currently just a boolean flag; production should use proper authentication
3. **TLS required**: Use WSS in production to encrypt all messages
4. **Rate limiting**: Server should rate-limit messages to prevent abuse
5. **File verification**: SHA-256 ensures file integrity but doesn't authenticate admin's file choice

## Protocol Extensions

Future versions may add:

- **Subtitle sync**: `LoadSubtitles`, `SetSubtitleTrack`
- **Audio sync**: `SetAudioTrack`
- **Playlist**: `AddToPlaylist`, `NextVideo`
- **Chapters**: `SeekChapter`
- **Filters**: `SetVideoFilter`, `SetAudioFilter`
- **Permissions**: More granular permission system
- **Encryption**: End-to-end encryption for messages
- **Compression**: Protocol-level compression for large messages

## Compatibility

- **Version**: Protocol version 1.0
- **Backward compatibility**: Future versions will maintain compatibility with v1 messages
- **Feature negotiation**: Clients/servers may negotiate capabilities in Hello/Welcome messages

## Testing

See `TESTING.md` for protocol testing procedures.

## Reference Implementation

See:
- `server/src/protocol.rs` - Rust message definitions
- `client/src/protocol.rs` - Client-side protocol handling
