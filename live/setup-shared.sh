#!/bin/sh
# What Orchard and Ubuntu both get: every update out since Canonical made the
# base, and the protections. Runs inside the shared layer, as root.
set -eu
export DEBIAN_FRONTEND=noninteractive LC_ALL=C.UTF-8 HOME=/root

# Ubuntu expects to find an install disc. There isn't one here.
grep -rl 'file:/*cdrom' /etc/apt | xargs -r rm
apt-get update -qq
# The kernel has to match the one Canonical signed, so it stays as it is.
dpkg-query -W -f '${db:Status-Status} ${Package}\n' 'linux-*' | sed -n 's/^installed //p' | xargs apt-mark hold > /dev/null
apt-get upgrade -y -qq -o Dpkg::Options::=--force-confold
systemctl -q enable sandbox-lock

# For the encrypted areas. See /usr/lib/tail/saved.
apt-get install -y -qq --no-install-recommends cryptsetup-bin exfatprogs
systemctl -q enable tail-shared

# Nothing outside gets to start a conversation with this PC.
sed -i 's/^ENABLED=.*/ENABLED=yes/' /etc/ufw/ufw.conf
grep -q '^DEFAULT_INPUT_POLICY="DROP"' /etc/default/ufw
systemctl -q enable ufw

# Fetching more updates in the background would fill memory with things that are
# gone tomorrow. In a session that keeps them, boot/initrd/after turns this back on.
systemctl -q mask apt-daily.timer apt-daily-upgrade.timer
# Ubuntu's usage reports would describe a PC that isn't really one.
systemctl -q --global mask ubuntu-insights-collect.service ubuntu-insights-collect.timer ubuntu-insights-upload.service ubuntu-insights-upload.timer

# For when something asks to be administrator. It guards against a program helping
# itself, not against people: it's in the README. See boot/initrd/after.
openssl passwd -6 sandbox > /usr/lib/sandbox/password
chmod 600 /usr/lib/sandbox/password

mkdir -p /etc/cloud
touch /etc/cloud/cloud-init.disabled
apt-get clean
rm -rf /var/lib/apt/lists/* /var/cache/apt/*.bin /var/log/*.log /var/log/apt /tmp/* /var/tmp/* /root/.cache
