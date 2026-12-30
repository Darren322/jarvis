#!/bin/bash
# Installs SearXNG, which asks search engines for Jarvis (web-search 01), on the
# 8 GB Pi. Run as root. Running it again takes the settings below and keeps the key.
#
# It listens on this Pi alone. Jarvis uses it once this is in his .env:
#   JARVIS_SEARCH_URL=http://127.0.0.1:8899
# What is searched for goes to the engines named below, from Darren's own address.
# On 2026-12-30 only `google cse` gave good results from there: DuckDuckGo wanted a
# captcha, and Brave, Startpage, Qwant and Google itself refused. When searches stop
# working, look at `unresponsive_engines` first, then try a newer image:
#   curl -s 'http://127.0.0.1:8899/search?format=json&q=test' | head -c 600
#
# To undo: docker rm -f searxng; take JARVIS_SEARCH_URL out of .env;
#          then remove ~darrenrasp/searxng and the image.
set -euo pipefail
[ "$(id -u)" -eq 0 ] || { echo "run as root" >&2; exit 1; }
IMAGE=searxng/searxng@sha256:b36af7984b87191b595bc5301418ed6432c047668a4547ab531a7439b816fac3
DIR=${SEARXNG_DIR:-/home/darrenrasp/searxng}

docker pull -q "$IMAGE"
install -d -m 755 "$DIR"
# The key stays on this Pi, in a file of its own that the settings are made with.
[ -s "$DIR/key" ] || ( umask 077; head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n' > "$DIR/key" )
cat > "$DIR/settings.yml" <<YAML
use_default_settings:
  engines:
    keep_only: [google cse, duckduckgo]
server:
  limiter: false
  image_proxy: false
search:
  safe_search: 1
  autocomplete: ""
  formats: [html, json]
outgoing:
  request_timeout: 4.0
YAML
docker rm -f searxng > /dev/null 2>&1 || true
SEARXNG_SECRET=$(cat "$DIR/key")
export SEARXNG_SECRET
# As for OpenCloud: the first to end when memory runs out, and one core at most.
# Nothing is logged, as a log would keep what was searched for.
docker run -d --name searxng --restart unless-stopped --log-driver none \
  --cpus 1 --cpu-shares 128 --oom-score-adj 950 \
  -p 127.0.0.1:8899:8080 -e SEARXNG_SECRET \
  --mount "type=bind,src=$DIR/settings.yml,dst=/etc/searxng/settings.yml,readonly" \
  "$IMAGE" > /dev/null
for _ in $(seq 60); do
  curl -sf -o /dev/null http://127.0.0.1:8899/healthz && { echo SEARXNG-DONE; exit 0; }
  sleep 1
done
echo "SearXNG did not answer" >&2
exit 1
