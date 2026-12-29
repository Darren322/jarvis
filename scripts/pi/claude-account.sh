#!/bin/bash
# Makes the account `claude` on the 8 GB Pi and installs Claude Code in it.
# Run as root; running it again changes nothing that is already right.
#
# The account has no password, no admin rights and no other groups. It cannot
# open Darren's home directory. The firewall rules below keep it from Jarvis's
# own ports (the screen's connection carries the calendar and starts the
# microphone, and any local program can fake the page's address), from Immich
# (2283) and from the rest of the home network, the model servers included. The
# internet stays open.
#
# To undo: systemctl disable --now claude-account-firewall
#          rm /etc/systemd/system/claude-account-firewall.service /etc/claude-account.nft
#          nft delete table inet claude_account; deluser --remove-home claude
set -euo pipefail
[ "$(id -u)" -eq 0 ] || { echo "run as root" >&2; exit 1; }

id claude >/dev/null 2>&1 || adduser --disabled-password --gecos "Claude Code" claude
chmod 700 /home/claude

cat > /etc/claude-account.nft <<'RULES'
table inet claude_account {}
delete table inet claude_account
table inet claude_account {
  chain output {
    type filter hook output priority filter; policy accept;
    meta skuid != "claude" accept
    ip daddr 192.168.50.1 meta l4proto { tcp, udp } th dport 53 accept
    oifname "lo" tcp dport { 2283, 8765, 8766, 20241 } reject
    ip daddr 192.168.50.207 tcp dport { 2283, 8765, 8766, 20241 } reject
    oifname "lo" accept
    ip daddr { 10.0.0.0/8, 100.64.0.0/10, 169.254.0.0/16, 172.16.0.0/12, 192.168.0.0/16 } reject
    ip6 daddr { fc00::/7, fe80::/10 } reject
  }
}
RULES
cat > /etc/systemd/system/claude-account-firewall.service <<'UNIT'
[Unit]
Description=Keep the claude account from Jarvis and the home network
Before=network-pre.target
Wants=network-pre.target

[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=/usr/sbin/nft -f /etc/claude-account.nft

[Install]
WantedBy=multi-user.target
UNIT
systemctl daemon-reload
systemctl enable claude-account-firewall
systemctl restart claude-account-firewall

cd /home/claude
if [ ! -x .local/bin/claude ]; then
  sudo -u claude -H bash -c 'curl -fsSL https://claude.ai/install.sh -o ~/install.sh && bash ~/install.sh; code=$?; rm -f ~/install.sh; exit $code'
fi
[ -d jarvis ] || sudo -u claude -H git clone -q -b dev https://github.com/Darren322/jarvis jarvis
echo ACCOUNT-DONE
