#!/bin/sh
# Turns Ubuntu's desktop into Orchard. Runs inside the new layer, as root.
set -eu
export DEBIAN_FRONTEND=noninteractive LC_ALL=C.UTF-8 HOME=/root

apt-get update -qq
# Where a package brings its own copy of a setting made here, ours stays. Mozilla's
# Firefox has a lower number than the stand-in Ubuntu ships, hence the downgrade.
apt-get install -y -qq --no-install-recommends --allow-downgrades -o Dpkg::Options::=--force-confold $(sed 's/#.*//' /tmp/packages.txt)

# One person. The password is set at start-up, by boot/initrd/after.
useradd -m -u 1000 -s /bin/bash -G sudo,audio,video,plugdev,netdev,render,bluetooth orchard

echo "LANG=en_US.UTF-8" > /etc/default/locale
[ -e /usr/lib/locale/en_US.utf8 ] || locale-gen en_US.UTF-8 > /dev/null
ln -sf /usr/share/zoneinfo/Etc/UTC /etc/localtime
# Windows keeps local time in the hardware clock. Leave it that way.
printf '0.0 0 0.0\n0\nLOCAL\n' > /etc/adjtime

# Orchard takes the place of Ubuntu's login screen and desktop.
systemctl -q enable orchard-desktop orchard-clock
systemctl -q mask cups-browsed.service gdm3.service gdm.service getty@tty1.service plymouth-quit.service snapd.recovery-chooser-trigger.service
# Indexing files isn't worth it when they're gone by tomorrow.
systemctl -q --global mask localsearch-3.service thunar.service
systemctl -q mask update-notifier-download.service update-notifier-download.timer update-notifier-motd.timer apt-news.service motd-news.timer
# Jobs for an installed PC that only slow a live one down.
for job in kdump-tools apport sssd openvpn sysstat ua-reboot-cmds ubuntu-advantage grub2-common grub-initrd-fallback \
	secureboot-db anacron cron rsyslog dmesg ssl-cert e2scrub_reap NetworkManager-wait-online networkd-dispatcher \
	apt-daily.timer apt-daily-upgrade.timer cloud-init-main cloud-init-local cloud-init-network cloud-config cloud-final; do
	systemctl -q disable "$job" 2> /dev/null || true
done
mkdir -p /etc/cloud /etc/systemd/journald.conf.d /etc/systemd/system.conf.d
touch /etc/cloud/cloud-init.disabled
printf '[Journal]\nStorage=volatile\nRuntimeMaxUse=32M\n' > /etc/systemd/journald.conf.d/orchard.conf
printf '[Manager]\nDefaultTimeoutStopSec=12s\n' > /etc/systemd/system.conf.d/orchard.conf
# Sessions live in memory. Squeezing what's idle makes room for bigger apps.
printf '[zram0]\nzram-size = ram\ncompression-algorithm = zstd\n' > /etc/systemd/zram-generator.conf
# Browser-based apps, AppImages above all, need this to start.
echo "kernel.apparmor_restrict_unprivileged_userns = 0" > /etc/sysctl.d/90-orchard.conf

# Tidy the app list: hide what System Settings covers and what nobody opens.
mkdir -p /usr/local/share/applications
for file in /usr/share/applications/*.desktop; do
	name=$(basename "$file")
	case $name in
		org.gnome.Nautilus.*|org.gnome.Ptyxis.*|org.gnome.TextEditor.*|org.gnome.Calculator.*|org.gnome.Loupe.*|org.gnome.Papers.desktop) continue ;;
		org.gnome.clocks.*|org.gnome.Characters.*|org.gnome.DiskUtility.*|org.gnome.Logs.*|org.gnome.baobab.*|org.gnome.font-viewer.*) continue ;;
		net.nokyan.Resources.*|mpv.*|xfce4-screenshooter.*|orchard-open.*|blueman-manager.*|nm-connection-editor.*) continue ;;
		firefox.desktop|org.pulseaudio.pavucontrol.*|xfce-display-settings.*|xfce-mouse-settings.*) continue ;;
	esac
	grep -qi '^NoDisplay=true' "$file" && continue
	printf '[Desktop Entry]\nType=Application\nName=%s\nExec=true\nNoDisplay=true\n' "$name" > "/usr/local/share/applications/$name"
done

# Firefox comes straight from Mozilla, newer than the one Ubuntu froze into its
# image, so that one steps aside.
printf '[Desktop Entry]\nType=Application\nName=Firefox\nExec=true\nNoDisplay=true\n' > /usr/local/share/applications/firefox_firefox.desktop
mkdir -p /etc/firefox/policies
cat > /etc/firefox/policies/policies.json <<'JSON'
{ "policies": { "OverrideFirstRunPage": "", "OverridePostUpdatePage": "", "DontCheckDefaultBrowser": true, "DisableTelemetry": true, "DisableFirefoxStudies": true, "UserMessaging": { "SkipOnboarding": true, "WhatsNew": false }, "OfferToSaveLogins": false } }
JSON

# Which app opens what.
{
	echo "[Default Applications]"
	grep '^MimeType=' /usr/share/applications/orchard-open.desktop | cut -d= -f2 | tr ';' '\n' | grep . | sed 's/$/=orchard-open.desktop/'
	echo "inode/directory=org.gnome.Nautilus.desktop"
	echo "application/pdf=org.gnome.Papers.desktop"
	for t in text/html x-scheme-handler/http x-scheme-handler/https; do echo "$t=firefox.desktop"; done
	for t in text/plain application/json text/x-log; do echo "$t=org.gnome.TextEditor.desktop"; done
	for t in png jpeg gif webp bmp svg+xml; do echo "image/$t=org.gnome.Loupe.desktop"; done
	for t in video/mp4 video/x-matroska video/webm audio/mpeg audio/flac audio/ogg audio/x-wav; do echo "$t=mpv.desktop"; done
} > /etc/xdg/xfce-mimeapps.list
mkdir -p /etc/xdg/autostart-off
mv /etc/xdg/autostart/*.desktop /etc/xdg/autostart-off/
update-desktop-database -q
glib-compile-schemas /usr/share/glib-2.0/schemas

# A ready-made Windows folder, so the first .exe opens without a long wait.
chown -R orchard:orchard /home/orchard
su orchard <<'WINE'
cd
unset DISPLAY
# Tested apps have a home folder of their own. See orchard-open.
tested=$HOME/.local/share/tested-apps
mkdir -p Applications Downloads Desktop Documents .local/share/applications "$tested/.local/share/applications/wine" "$tested/.config"
cp /etc/skel/.bashrc /etc/skel/.profile "$tested/"
export WINEDEBUG=-all WINEDLLOVERRIDES=winemenubuilder.exe=d WINEPREFIX="$tested/.wine"
wineboot -i
wine regedit /S 'Z:\usr\share\orchard\wine.reg'
wineserver -w
# For typing "wine" or "winetricks" in Terminal.
ln -s .local/share/tested-apps/.wine .wine
WINE
test -e /home/orchard/.wine/drive_c/windows/syswow64/ntdll.dll

# These tell Ubuntu its caches are current, or it rebuilds them at every start.
ldconfig
systemd-hwdb update
journalctl --update-catalog
touch /etc/.updated /var/.updated

apt-get clean
rm -rf /var/lib/apt/lists/* /var/cache/apt/*.bin /var/log/*.log /var/log/apt /tmp/* /var/tmp/* /root/.cache
