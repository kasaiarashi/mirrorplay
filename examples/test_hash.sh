#!/bin/bash

# Test file hash computation
# Compares Rust implementation with system sha256sum

if [ -z "$1" ]; then
    echo "Usage: $0 <video-file>"
    exit 1
fi

FILE="$1"

if [ ! -f "$FILE" ]; then
    echo "Error: File not found: $FILE"
    exit 1
fi

echo "Computing SHA-256 hash of: $FILE"
echo ""

echo "1. Using system sha256sum:"
if command -v sha256sum &> /dev/null; then
    SYSTEM_HASH=$(sha256sum "$FILE" | awk '{print $1}')
    echo "$SYSTEM_HASH"
elif command -v shasum &> /dev/null; then
    SYSTEM_HASH=$(shasum -a 256 "$FILE" | awk '{print $1}')
    echo "$SYSTEM_HASH"
else
    echo "Error: sha256sum or shasum not found"
    exit 1
fi

echo ""
echo "2. Using MirrorPlay client (Rust):"

cd "$(dirname "$0")/../client" || exit 1

# Create temp test that just computes hash
cat > /tmp/test_hash.rs << 'EOF'
mod hasher {
    include!("src/hasher.rs");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        eprintln!("Usage: {} <file>", args[0]);
        std::process::exit(1);
    }

    match hasher::hash_file(&args[1]) {
        Ok(hash) => println!("{}", hash),
        Err(e) => {
            eprintln!("Error: {}", e);
            std::process::exit(1);
        }
    }
}
EOF

rustc --edition 2021 --extern sha2 /tmp/test_hash.rs -o /tmp/test_hash -L target/debug/deps 2>/dev/null || {
    echo "Building hash test..."
    cargo build --quiet
    rustc --edition 2021 /tmp/test_hash.rs -o /tmp/test_hash \
        --extern sha2=$(find target/debug/deps -name 'libsha2-*.rlib' | head -1) \
        -L target/debug/deps
}

RUST_HASH=$(/tmp/test_hash "$FILE")
echo "$RUST_HASH"

echo ""
echo "3. Comparison:"
if [ "$SYSTEM_HASH" = "$RUST_HASH" ]; then
    echo "✓ Hashes match!"
    echo ""
    echo "Hash: $SYSTEM_HASH"
else
    echo "✗ Hashes DO NOT match!"
    echo "System:  $SYSTEM_HASH"
    echo "Rust:    $RUST_HASH"
    exit 1
fi

rm -f /tmp/test_hash /tmp/test_hash.rs
