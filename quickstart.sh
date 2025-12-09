#!/bin/bash

# MirrorPlay Quick Start Script
# Sets up and runs a local test with server, admin, and client

set -e

echo "╔════════════════════════════════════════╗"
echo "║   MirrorPlay Quick Start               ║"
echo "╚════════════════════════════════════════╝"
echo ""

# Check prerequisites
echo "Checking prerequisites..."

if ! command -v cargo &> /dev/null; then
    echo "❌ Rust/Cargo not found. Please install from https://rustup.rs/"
    exit 1
fi
echo "✓ Rust/Cargo found"

if ! command -v mpv &> /dev/null; then
    echo "❌ MPV not found. Please install:"
    echo "  macOS:   brew install mpv"
    echo "  Ubuntu:  sudo apt install mpv"
    echo "  Windows: Download from https://mpv.io/"
    exit 1
fi
echo "✓ MPV found"

# Get video file
echo ""
if [ -z "$1" ]; then
    echo "Usage: $0 <path-to-video-file>"
    echo ""
    echo "Please provide a video file to test with."
    echo "Example: $0 ~/Videos/sample.mp4"
    exit 1
fi

VIDEO_FILE="$1"
if [ ! -f "$VIDEO_FILE" ]; then
    echo "❌ Video file not found: $VIDEO_FILE"
    exit 1
fi
echo "✓ Video file: $VIDEO_FILE"

ROOM_CODE="quickstart-$(date +%s)"
echo "✓ Room code: $ROOM_CODE"

# Build projects
echo ""
echo "Building server..."
cd server
cargo build --release --quiet
echo "✓ Server built"

echo "Building client..."
cd ../client
cargo build --release --quiet
echo "✓ Client built"
cd ..

# Create log directory
mkdir -p logs

# Cleanup function
cleanup() {
    echo ""
    echo "Cleaning up..."
    [ -n "$SERVER_PID" ] && kill $SERVER_PID 2>/dev/null
    [ -n "$ADMIN_PID" ] && kill $ADMIN_PID 2>/dev/null
    [ -n "$CLIENT_PID" ] && kill $CLIENT_PID 2>/dev/null
    rm -f /tmp/mpv-admin.sock /tmp/mpv-client.sock
    echo "Done!"
}
trap cleanup EXIT INT TERM

# Start server
echo ""
echo "Starting server..."
RUST_LOG=info ./server/target/release/mirrorplay-server > logs/server.log 2>&1 &
SERVER_PID=$!
sleep 2

if ! kill -0 $SERVER_PID 2>/dev/null; then
    echo "❌ Server failed to start. Check logs/server.log"
    exit 1
fi
echo "✓ Server running (PID: $SERVER_PID)"
echo "  Logs: logs/server.log"

# Start admin client
echo ""
echo "Starting admin client..."
RUST_LOG=info ./client/target/release/mirrorplay-client \
    --server ws://localhost:8080/ws \
    --room "$ROOM_CODE" \
    --file "$VIDEO_FILE" \
    --admin \
    --mpv-socket /tmp/mpv-admin.sock \
    > logs/admin.log 2>&1 &
ADMIN_PID=$!
sleep 3

if ! kill -0 $ADMIN_PID 2>/dev/null; then
    echo "❌ Admin client failed to start. Check logs/admin.log"
    exit 1
fi
echo "✓ Admin client running (PID: $ADMIN_PID)"
echo "  Logs: logs/admin.log"

# Start normal client
echo ""
echo "Starting normal client..."
RUST_LOG=info ./client/target/release/mirrorplay-client \
    --server ws://localhost:8080/ws \
    --room "$ROOM_CODE" \
    --file "$VIDEO_FILE" \
    --mpv-socket /tmp/mpv-client.sock \
    > logs/client.log 2>&1 &
CLIENT_PID=$!
sleep 2

if ! kill -0 $CLIENT_PID 2>/dev/null; then
    echo "❌ Client failed to start. Check logs/client.log"
    exit 1
fi
echo "✓ Normal client running (PID: $CLIENT_PID)"
echo "  Logs: logs/client.log"

echo ""
echo "╔════════════════════════════════════════╗"
echo "║   Setup Complete!                      ║"
echo "╚════════════════════════════════════════╝"
echo ""
echo "Two MPV windows should be open."
echo ""
echo "🎮 Control playback from the ADMIN window:"
echo "   Space       - Play/Pause (will sync to client)"
echo "   Left/Right  - Seek backward/forward"
echo "   [/]         - Decrease/increase speed"
echo "   q           - Quit MPV"
echo ""
echo "👀 Watch the CLIENT window sync automatically!"
echo ""
echo "📊 Monitor sync status:"
echo "   tail -f logs/client.log | grep 'Time sync'"
echo ""
echo "🛑 Press Ctrl+C to stop all processes"
echo ""

# Wait for user interrupt
wait
