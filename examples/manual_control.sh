#!/bin/bash

# MirrorPlay Manual Control Script
# Send commands directly to MPV via IPC socket

SOCKET="${1:-/tmp/mirrorplay-mpv.sock}"

if [ ! -S "$SOCKET" ]; then
    echo "Error: MPV socket not found at $SOCKET"
    echo "Usage: $0 [socket-path]"
    exit 1
fi

echo "MirrorPlay Manual Control"
echo "Socket: $SOCKET"
echo ""
echo "Commands:"
echo "  1) Play"
echo "  2) Pause"
echo "  3) Toggle Play/Pause"
echo "  4) Seek to position"
echo "  5) Seek forward 10s"
echo "  6) Seek backward 10s"
echo "  7) Set speed"
echo "  8) Get position"
echo "  9) Get duration"
echo "  0) Quit"
echo ""

send_command() {
    echo "$1" | socat - "$SOCKET" 2>/dev/null
}

while true; do
    read -p "Command: " cmd

    case $cmd in
        1)
            echo "Sending: Play"
            send_command '{"command": ["set", "pause", false]}'
            ;;
        2)
            echo "Sending: Pause"
            send_command '{"command": ["set", "pause", true]}'
            ;;
        3)
            echo "Sending: Toggle"
            send_command '{"command": ["cycle", "pause"]}'
            ;;
        4)
            read -p "Position (seconds): " pos
            echo "Sending: Seek to $pos"
            send_command "{\"command\": [\"seek\", $pos, \"absolute\"]}"
            ;;
        5)
            echo "Sending: Seek +10s"
            send_command '{"command": ["seek", 10, "relative"]}'
            ;;
        6)
            echo "Sending: Seek -10s"
            send_command '{"command": ["seek", -10, "relative"]}'
            ;;
        7)
            read -p "Speed (e.g., 1.5): " speed
            echo "Sending: Set speed to $speed"
            send_command "{\"command\": [\"set\", \"speed\", $speed]}"
            ;;
        8)
            echo "Sending: Get position"
            response=$(send_command '{"command": ["get_property", "time-pos"]}')
            echo "Response: $response"
            ;;
        9)
            echo "Sending: Get duration"
            response=$(send_command '{"command": ["get_property", "duration"]}')
            echo "Response: $response"
            ;;
        0)
            echo "Goodbye!"
            exit 0
            ;;
        *)
            echo "Invalid command"
            ;;
    esac
    echo ""
done
