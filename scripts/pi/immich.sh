#!/bin/bash
# Installs Immich, the photo server, on the 8 GB Pi, beside Jarvis and apart from
# him. Run as root with the two files of the release beside it:
#   immich.sh docker-compose.yml example.env
# Running it again keeps the photos, the database and its password.
#
# A trial: the photos are on the USB disk (label `photos`, /mnt/photos/immich), the
# database and the settings on the Pi's own SSD (~darrenrasp/immich). With the disk
# gone Immich does not start: it looks for marker files there. Memory limits
# need `cgroup_enable=memory` in /boot/firmware/cmdline.txt and a restart, so for
# now the kernel is told to end Immich first when memory runs out, and Immich gets
# at most two of the four cores.
#
# To undo: cd /home/darrenrasp/immich && docker compose down -v
#          rm -r /home/darrenrasp/immich        (the photos stay on the disk)
#          apt-get purge docker.io docker-cli docker-compose && rm -r /var/lib/docker
set -euo pipefail
[ "$(id -u)" -eq 0 ] || { echo "run as root" >&2; exit 1; }
VERSION=v4.0.1
DIR=/home/darrenrasp/immich
PHOTOS=/mnt/photos/immich
mountpoint -q /mnt/photos || { echo "the photo disk is not mounted" >&2; exit 1; }
COMPOSE=$(realpath "$1"); EXAMPLE=$(realpath "$2")

if ! command -v docker >/dev/null; then
  apt-get update -qq
  DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends docker.io docker-cli docker-compose
fi
docker compose version

install -d -m 700 -o darrenrasp -g darrenrasp "$DIR"
install -d -m 700 "$PHOTOS"
install -m 600 "$COMPOSE" "$DIR/docker-compose.yml"
if [ ! -e "$DIR/.env" ]; then
  ( umask 077
    sed -e "s/^IMMICH_VERSION=.*/IMMICH_VERSION=$VERSION/" \
        -e "s/^DB_PASSWORD=.*/DB_PASSWORD=$(head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n')/" \
        -e "s|^UPLOAD_LOCATION=.*|UPLOAD_LOCATION=$PHOTOS|" \
        -e "s|^# TZ=.*|TZ=$(timedatectl show -p Timezone --value)|" "$EXAMPLE" > "$DIR/.env" )
fi
cat > "$DIR/docker-compose.override.yml" <<'YAML'
# Jarvis comes first on this Pi (scripts/pi/immich.sh).
services:
  immich-server:
    restart: unless-stopped
    cpus: 2
    cpu_shares: 256
    oom_score_adj: 900
  immich-machine-learning:
    restart: unless-stopped
    cpus: 2
    cpu_shares: 128
    oom_score_adj: 1000
    environment:
      MACHINE_LEARNING_WORKERS: "1"
      MACHINE_LEARNING_REQUEST_THREADS: "1"
      MACHINE_LEARNING_MODEL_TTL: "120"
  redis:
    restart: unless-stopped
    oom_score_adj: 800
  database:
    restart: unless-stopped
    cpu_shares: 256
    oom_score_adj: 800
YAML
cd "$DIR"
docker compose config -q
docker compose pull -q
docker compose up -d
docker compose ps
echo IMMICH-DONE
