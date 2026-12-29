#!/bin/bash
# Gives this Pi a fixed address on the cable between the two Pis, so that they
# reach each other with no router (offline O7). Run as root on each:
#   cable.sh 10.55.0.1   on the 8 GB Pi
#   cable.sh 10.55.0.2   on the 16 GB Pi
# Wi-Fi is not touched, and the cable never becomes the way to the internet.
# While this profile is on, the network socket cannot be used with a router.
# To undo: nmcli connection delete pi-cable
set -euo pipefail
address="${1:?which address? 10.55.0.1 or 10.55.0.2}"
nmcli -g NAME connection show | grep -qx pi-cable \
  || nmcli connection add type ethernet con-name pi-cable ifname eth0 autoconnect no
nmcli connection modify pi-cable ipv4.method manual ipv4.addresses "$address/24" \
  ipv4.never-default yes ipv6.method link-local \
  connection.autoconnect yes connection.autoconnect-priority 10
nmcli --wait 20 connection up pi-cable
