#!/bin/sh
# Rules of the DOCKER-USER chain for the media stack (ADR 0033 D2). Idempotent: flushes the chain and writes it again.
# C (concurrent connections) and R (new connections per minute) per source address on 1935 come from
# /etc/scvc/docker-user.env (root only), sized as docs/deploy/media.md, "Firewall".
set -eu

env_file=/etc/scvc/docker-user.env
[ -r "$env_file" ] || { echo "scvc-docker-user: $env_file not found" >&2; exit 1; }
. "$env_file"

case "${C:-}" in ''|*[!0-9]*) echo "scvc-docker-user: C must be a positive integer" >&2; exit 1 ;; esac
case "${R:-}" in ''|*[!0-9]*) echo "scvc-docker-user: R must be a positive integer" >&2; exit 1 ;; esac
[ "$C" -gt 0 ] && [ "$R" -gt 0 ] || { echo "scvc-docker-user: C and R must be above 0" >&2; exit 1; }

iptables -N DOCKER-USER 2>/dev/null || true
iptables -F DOCKER-USER
iptables -A DOCKER-USER -p tcp -m conntrack --ctorigdstport 9996:9997 ! -i tailscale0 -j DROP
iptables -A DOCKER-USER -p tcp -m conntrack --ctorigdstport 1935 --ctstate NEW -m connlimit --connlimit-above "$C" --connlimit-mask 32 -j DROP
iptables -A DOCKER-USER -p tcp -m conntrack --ctorigdstport 1935 --ctstate NEW -m hashlimit --hashlimit-name scvc-rtmp --hashlimit-mode srcip --hashlimit-above "$R/minute" --hashlimit-burst "$R" -j DROP
iptables -A DOCKER-USER -j RETURN
