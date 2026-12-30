#!/bin/bash
# Installs OpenCloud, Darren's own file cloud, on the 8 GB Pi, beside Jarvis and
# apart from him. Run as root, with the https address his devices will use:
#   opencloud.sh https://NAME.ts.net
# Running it again keeps the files, the settings and the password, and takes the
# new address.
#
# A trial: the files are in a folder of their own on the USB disk, not Jarvis's
# private files; settings, index and password (`admin-password`) are in
# ~darrenrasp/opencloud on the SSD. It listens on this Pi alone. `tailscale serve`
# gives it the address, for the devices in his Tailscale only:
#   tailscale serve --bg https+insecure://127.0.0.1:9200
# With the disk gone it does not start: Docker does not make the folder itself.
# Memory limits do not work on this Pi (scripts/pi/immich.sh), so the kernel is
# told to end it early when memory runs out, and it gets one of the four cores.
#
# To undo: tailscale serve reset; docker rm -f opencloud
#          docker image rm opencloudeu/opencloud:9.1.2
#          then remove ~darrenrasp/opencloud and, once looked at, $FILES
set -euo pipefail
[ "$(id -u)" -eq 0 ] || { echo "run as root" >&2; exit 1; }
URL=${1:?the https address}
IMAGE=opencloudeu/opencloud:9.1.2
DIR=/home/darrenrasp/opencloud
FILES=/mnt/photos/jarvis/opencloud-test
HOST=${URL#https://}
mountpoint -q /mnt/photos || { echo "the USB disk is not mounted" >&2; exit 1; }

docker pull -q "$IMAGE"
install -d -m 700 -o 1000 -g 1000 "$DIR" "$DIR/config" "$DIR/data" "$FILES"
VOLUMES=(--mount "type=bind,src=$DIR/config,dst=/etc/opencloud"
         --mount "type=bind,src=$DIR/data,dst=/var/lib/opencloud"
         --mount "type=bind,src=$FILES,dst=/files")
if [ ! -e "$DIR/config/opencloud.yaml" ]; then
  ( umask 077; head -c 12 /dev/urandom | od -An -tx1 | tr -d ' \n' > "$DIR/admin-password" )
  chown 1000:1000 "$DIR/admin-password"
  IDM_ADMIN_PASSWORD=$(cat "$DIR/admin-password")
  export IDM_ADMIN_PASSWORD
  # Named only, so that the password is not in the list of processes.
  docker run --rm "${VOLUMES[@]}" -e IDM_ADMIN_PASSWORD "$IMAGE" init --insecure true > /dev/null
fi
docker rm -f opencloud > /dev/null 2>&1 || true
# The address must work from inside too, as the login asks itself there, and a
# container cannot reach this Pi's own Tailscale address. So inside, the name is
# the container itself, on the port of https. The watch is what makes it notice
# files that Jarvis writes.
docker run -d --name opencloud --restart unless-stopped \
  --cpus 1 --cpu-shares 128 --oom-score-adj 950 \
  -p 127.0.0.1:9200:443 --add-host "$HOST:127.0.0.1" "${VOLUMES[@]}" \
  -e OC_URL="$URL" -e OC_INSECURE=true -e PROXY_HTTP_ADDR=0.0.0.0:443 \
  -e STORAGE_USERS_POSIX_ROOT=/files -e STORAGE_USERS_POSIX_WATCH_FS=true \
  -e STORAGE_USERS_ID_CACHE_STORE=nats-js-kv \
  ${OPENCLOUD_TEST_LOGIN:+-e PROXY_ENABLE_BASIC_AUTH=true} \
  "$IMAGE" server > /dev/null
for _ in $(seq 60); do
  curl -ksf -o /dev/null https://127.0.0.1:9200/status.php && { echo OPENCLOUD-DONE; exit 0; }
  sleep 1
done
docker logs --tail 30 opencloud >&2
echo "OpenCloud did not answer" >&2
exit 1
