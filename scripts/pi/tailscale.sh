#!/bin/bash
# Installs Tailscale on the 8 GB Pi, so that Darren's own devices reach Immich
# (port 2283) from outside the house. Beside Jarvis, not part of him. Run as
# root; running it again changes nothing that is already right. It prints a link:
# Darren opens it and signs in once.
#
# The Pi keeps its own name server (`--accept-dns=false`), and offers neither the
# home network nor a way out to the internet to the other devices.
#
# To undo: tailscale logout; apt-get purge tailscale
#          rm /etc/apt/sources.list.d/tailscale.list /usr/share/keyrings/tailscale-archive-keyring.gpg
set -euo pipefail
[ "$(id -u)" -eq 0 ] || { echo "run as root" >&2; exit 1; }
KEY=/usr/share/keyrings/tailscale-archive-keyring.gpg
LIST=/etc/apt/sources.list.d/tailscale.list
FROM=https://pkgs.tailscale.com/stable/debian/trixie

if ! command -v tailscale >/dev/null; then
  curl -fsSL "$FROM.noarmor.gpg" -o "$KEY"
  curl -fsSL "$FROM.tailscale-keyring.list" -o "$LIST"
  chmod 644 "$KEY" "$LIST"
  apt-get update -qq
  DEBIAN_FRONTEND=noninteractive apt-get install -y -qq tailscale
fi
systemctl enable --now tailscaled
tailscale version | head -1
# Without a sign-in it prints the link and gives up waiting; the link stays good.
tailscale up --hostname=jarvis --accept-dns=false --timeout=15s || true
tailscale status || true
