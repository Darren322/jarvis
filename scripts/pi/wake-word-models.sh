#!/usr/bin/env bash
# Downloads openWakeWord's "hey jarvis" models into the folder that
# JARVIS_WAKE_WORD_DIR is to name. Safe to run again: a file that is already
# right is left alone. A file takes its name only once its sha256 matches.
#
#   scripts/pi/wake-word-models.sh DIR
#
# The models are CC BY-NC-SA 4.0: not for anything sold, and never in this repo.
set -euo pipefail

dir=${1:?usage: wake-word-models.sh DIR}
release=https://github.com/dscripka/openWakeWord/releases/download/v0.5.1

# Linux has sha256sum, a Mac has shasum.
sha256_of() {
    if command -v sha256sum >/dev/null; then
        sha256sum -- "$1"
    else
        shasum -a 256 -- "$1"
    fi | cut -d ' ' -f 1
}

mkdir -p -- "$dir"
part=""
trap '[[ -z "$part" ]] || rm -f -- "$part"' EXIT
trap 'exit 1' HUP INT TERM

while read -r expected name; do
    file=$dir/$name
    if [[ -f "$file" && "$(sha256_of "$file")" == "$expected" ]]; then
        echo "$name: already there"
        continue
    fi
    part=$(mktemp "$dir/.$name.XXXXXX")
    curl -fsSL --retry 3 --max-time 300 -o "$part" "$release/$name" </dev/null
    actual=$(sha256_of "$part")
    if [[ "$actual" != "$expected" ]]; then
        echo "error: $name has sha256 $actual, not $expected" >&2
        exit 1
    fi
    # mktemp's file is private to its owner; another user may run Jarvis.
    chmod 644 "$part"
    mv -f -- "$part" "$file"
    part=""
    echo "$name: downloaded"
done <<'MODELS'
70d164290c1d095d1d4ee149bc5e00543250a7316b59f31d056cff7bd3075c1f embedding_model.onnx
94a13cfe60075b132f6a472e7e462e8123ee70861bc3fb58434a73712ee0d2cb hey_jarvis_v0.1.onnx
ba2b0e0f8b7b875369a2c89cb13360ff53bac436f2895cced9f479fa65eb176f melspectrogram.onnx
MODELS
