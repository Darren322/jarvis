#!/bin/bash
# Tries commits on the 8 GB Pi beside the live Jarvis, before they are installed.
# usage: try.sh <short hash> <questions.txt>   (the commits are in /tmp/jarvis-dev.bundle)
# It writes only to ~/jarvis-try and /tmp/jarvis-bench; the live program goes on.
set -euo pipefail
HASH=$1 QUESTIONS=$(realpath "$2") LIVE=$HOME/jarvis TRY=$HOME/jarvis-try
[ -d "$TRY" ] || git clone -q --shared --no-checkout "$LIVE" "$TRY"
cd "$TRY"
git fetch -q "$LIVE" HEAD
git fetch -q /tmp/jarvis-dev.bundle dev
[ "$(git rev-parse --short=${#HASH} FETCH_HEAD)" = "$HASH" ] || { echo "FAILED: the bundle does not hold $HASH"; exit 1; }
git checkout -q --detach FETCH_HEAD
nice -n 10 ~/.cargo/bin/cargo build --release --locked --offline 2>&1 | tail -1
# The live folder holds the settings and the voice that the program starts with.
cd "$LIVE"
timeout 300 python3 "$TRY/scripts/pi/bench_first_text.py" "$TRY/target/release/jarvis" --empty --tools "$QUESTIONS" 2>&1 || true
echo "TRIED $HASH"
