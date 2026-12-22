#!/bin/sh
# Ubuntu's own desktop, signed straight in and otherwise as Canonical ships it.
# Runs inside the new layer, as root.
set -eu
useradd -m -u 1000 -s /bin/bash -c Ubuntu -G sudo,audio,video,plugdev,netdev,adm ubuntu
sed -i -e 's/^#* *AutomaticLoginEnable *=.*/AutomaticLoginEnable=true/' -e 's/^#* *AutomaticLogin *=.*/AutomaticLogin=ubuntu/' /etc/gdm3/custom.conf
grep -q '^AutomaticLogin=ubuntu' /etc/gdm3/custom.conf
# When the start-up splash closes, it flips back to the first screen. If you're
# signed in on the second one by then, the sign-in manager finds the first one empty
# and puts a sign-in screen there, right over your desktop. So close it beforehand.
mkdir -p /etc/systemd/system/gdm.service.d
cat > /etc/systemd/system/gdm.service.d/splash-first.conf <<'UNIT'
[Service]
ExecStartPre=-/usr/bin/plymouth quit --retain-splash
ExecStartPre=-/usr/bin/plymouth --wait
UNIT
# The questions Ubuntu asks a brand new user.
install -d -o ubuntu -g ubuntu /home/ubuntu/.config
echo yes > /home/ubuntu/.config/gnome-initial-setup-done
chown ubuntu:ubuntu /home/ubuntu/.config/gnome-initial-setup-done
# The account has a password now, and a screen that locks itself would ask for it.
cat > /usr/share/glib-2.0/schemas/99_sandbox.gschema.override <<'SCHEMA'
[org.gnome.desktop.screensaver:ubuntu]
lock-enabled=false
[org.gnome.desktop.screensaver]
lock-enabled=false
SCHEMA
glib-compile-schemas /usr/share/glib-2.0/schemas
# These tell Ubuntu its caches are current, or it rebuilds them at every start.
ldconfig
systemd-hwdb update
journalctl --update-catalog
touch /etc/.updated /var/.updated
rm -rf /tmp/*
