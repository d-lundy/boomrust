#!/bin/sh
# Starts a virtual desktop and uses boomrust on it: scripts/desktop-linux.sh x11|sway|gnome|kde
# Nothing of it shows on a real screen. Pictures of it are in target/shots afterwards. GNOME and KDE
# get a user session of systemd, as on a real desktop. This changes settings of the user who runs it,
# so it is only for computers that nobody works on. With BOOMRUST_PROGRAM=<file>, that program is used
# instead of one built here.
set -eu
cd "$(dirname "$0")/.."
desktop=$1
id=io.github.d-lundy.boomrust
use="cargo test --locked --test capture_screen"
# Built before, so that it does not count as waiting.
$use --no-run

export BOOMRUST_SHOTS="$PWD/target/shots/$desktop"
rm -rf "$BOOMRUST_SHOTS"
mkdir -p "$BOOMRUST_SHOTS"
work=$(mktemp -d)
unset WAYLAND_DISPLAY DISPLAY
# BOOMRUST_SOAK=<number> makes that many captures more and prints the memory.
# It takes about 330 seconds, and twice as long on a slow computer.
limit=$((700 + ${BOOMRUST_SOAK:-0} * 4))

# Shows what the desktop said, and ends it.
finish() {
	result=$?
	if [ -n "${shell-}" ]; then kill "$shell" 2>/dev/null || true; fi
	if [ $result != 0 ] && [ -f "$work/log" ]; then
		echo "== The desktop said:"
		tail -60 "$work/log"
		journalctl --user --no-pager -n 60 2>/dev/null || true
		cp "$work/log" "$BOOMRUST_SHOTS/desktop.txt"
	fi
	if [ -n "${BOOMRUST_SMALL_DISK-}" ]; then sudo umount -l "$BOOMRUST_SMALL_DISK" || true; fi
	# The portal can still have a folder of its own in there.
	rm -rf "$work" 2>/dev/null || true
	exit $result
}
trap finish EXIT

# Waits until a command works.
wait_for() {
	for _ in $(seq 150); do
		if "$@" >/dev/null 2>&1; then return; fi
		sleep 0.2
	done
	echo "waited in vain for: $*" >&2
	exit 1
}

# The part of systemd and D-Bus that starts when someone logs in.
start_session() {
	sudo loginctl enable-linger "$(id -un)"
	XDG_RUNTIME_DIR=/run/user/$(id -u)
	export XDG_RUNTIME_DIR DBUS_SESSION_BUS_ADDRESS="unix:path=$XDG_RUNTIME_DIR/bus"
	wait_for systemctl --user is-active dbus.socket
	systemctl --user start pipewire wireplumber pipewire-pulse
	export BOOMRUST_RECORD=1
	# The portals of the desktops start only while systemd knows of a graphical session.
	mkdir -p "$XDG_RUNTIME_DIR/systemd/user"
	cat >"$XDG_RUNTIME_DIR/systemd/user/virtual-desktop.target" <<-END
		[Unit]
		BindsTo=graphical-session.target
		After=graphical-session.target
	END
	systemctl --user daemon-reload
}

# Runs the test like a program that a desktop has started.
use_in_session() {
	dbus-update-activation-environment --systemd WAYLAND_DISPLAY DISPLAY XAUTHORITY \
		XDG_CURRENT_DESKTOP XDG_SESSION_TYPE
	# They may have started before the desktop was there.
	systemctl --user stop "*xdg-desktop-portal*" || true
	systemctl --user restart virtual-desktop.target
	systemctl --user restart xdg-desktop-portal
	# What the user says when the desktop asks. The test itself has no name.
	for name in "$id" ""; do
		gdbus call --session --dest org.freedesktop.impl.portal.PermissionStore \
			--object-path /org/freedesktop/impl/portal/PermissionStore \
			--method org.freedesktop.impl.portal.PermissionStore.SetPermission \
			screenshot true screenshot "$name" "['yes']"
	done
	# D-Bus or systemd may have started a store that is still closed, and would ask for a password.
	systemctl --user stop gnome-keyring-daemon.socket gnome-keyring-daemon.service || true
	pkill -u "$(id -u)" -f gnome-keyring-daemon || true
	sleep 1
	# shellcheck disable=SC1091 # It is made below.
	. "$work/keys"
	gdbus call --session --dest org.freedesktop.secrets --object-path /org/freedesktop/secrets \
		--method org.freedesktop.Secret.Service.ReadAlias default || true
	# shellcheck disable=SC2086 # These are several words.
	timeout $limit systemd-run --user --pipe --wait --collect --quiet --same-dir \
		-E PATH -E HOME -E WAYLAND_DISPLAY -E DISPLAY -E XAUTHORITY -E BOOMRUST_SHOTS \
		${BOOMRUST_PROGRAM:+-E BOOMRUST_PROGRAM} -E BOOMRUST_KEY_STORE ${CI:+-E CI} -E BOOMRUST_RECORD ${BOOMRUST_SOAK:+-E BOOMRUST_SOAK} \
		${KDE_SESSION_VERSION:+-E KDE_SESSION_VERSION -E NODEVICE_SELECT} -E XDG_CURRENT_DESKTOP -E XDG_SESSION_TYPE -E CARGO_INCREMENTAL \
		-E CARGO_PROFILE_DEV_DEBUG $use
}

# A sound server with a speaker that nobody hears, and a tone that it plays.
cat >"$work/sound" <<-END
	pipewire &
	sleep 1
	wireplumber &
	pipewire-pulse &
	for _ in 1 2 3 4 5 6 7 8 9 10; do
		if pactl load-module module-null-sink; then break; fi
		sleep 1
	done
	pactl info
	gst-launch-1.0 -q audiotestsrc volume=0.5 ! audioconvert ! pulsesink &
	sleep 1
END

# The store for passwords, open as after a login with a password.
cat >"$work/keys" <<-END
	printf test | gnome-keyring-daemon --unlock --components=secrets
	export BOOMRUST_KEY_STORE=1
END

case $desktop in
x11)
	export XDG_RUNTIME_DIR="$work/run" BOOMRUST_RECORD=1 BOOMRUST_SOUND=1 BOOMRUST_SMALL_DISK="$work/small"
	mkdir -m 700 "$XDG_RUNTIME_DIR"
	mkdir "$BOOMRUST_SMALL_DISK"
	sudo mount -t tmpfs -o "size=64m,uid=$(id -u)" tmpfs "$BOOMRUST_SMALL_DISK"
	timeout $limit xvfb-run -a -s "-screen 0 1280x800x24" \
		dbus-run-session -- sh -c "openbox & . $work/sound; . $work/keys; exec $use"
	;;
sway)
	export XDG_RUNTIME_DIR="$work/run" XDG_CURRENT_DESKTOP=sway
	export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman
	# The user of such a desktop sets the shortcut in its settings, as here.
	export BOOMRUST_SHORTCUT="$work/shortcut"
	mkdir -m 700 "$XDG_RUNTIME_DIR"
	cat >"$work/config" <<-END
		output HEADLESS-1 resolution 1280x800 position 0 0
		default_border none
		focus_follows_mouse no
		for_window [app_id="$id"] floating enable
		bindsym Ctrl+Shift+x exec sh $BOOMRUST_SHORTCUT
		exec echo "\$WAYLAND_DISPLAY \$DISPLAY" >$work/display
	END
	sway --version
	sway -c "$work/config" >"$work/log" 2>&1 &
	shell=$!
	wait_for test -s "$work/display"
	read -r WAYLAND_DISPLAY DISPLAY <"$work/display"
	export WAYLAND_DISPLAY DISPLAY
	# Sway has no question of its own. This names the display that may be recorded.
	export XDG_CONFIG_HOME="$work/config-home"
	mkdir -p "$XDG_CONFIG_HOME/xdg-desktop-portal" "$XDG_CONFIG_HOME/xdg-desktop-portal-wlr"
	cat >"$XDG_CONFIG_HOME/xdg-desktop-portal/sway-portals.conf" <<-END
		[preferred]
		org.freedesktop.impl.portal.ScreenCast=wlr
	END
	cat >"$XDG_CONFIG_HOME/xdg-desktop-portal-wlr/config" <<-END
		[screencast]
		chooser_type=none
		output_name=HEADLESS-1
	END
	# Version 0.7 of its portal takes only pictures that are in the memory of a graphics card.
	if dpkg --compare-versions "$(dpkg-query -W -f '${Version}' xdg-desktop-portal-wlr)" gt 0.7.9; then
		export BOOMRUST_RECORD=1
	else
		echo "::warning::Recording on this Sway was not tested. It needs a graphics card."
	fi
	timeout $limit dbus-run-session -- sh -c ". $work/sound; . $work/keys; exec $use"
	;;
gnome)
	start_session
	export XDG_CURRENT_DESKTOP=GNOME XDG_SESSION_TYPE=wayland WAYLAND_DISPLAY="boomrust-$desktop"
	gsettings set org.gnome.desktop.interface enable-animations false
	gsettings set org.gnome.desktop.interface enable-hot-corners false
	gsettings set org.gnome.shell welcome-dialog-last-shown-version 999
	gsettings set org.gnome.desktop.session idle-delay 0
	gsettings set org.gnome.desktop.notifications show-banners false
	gnome-shell --version
	env -u WAYLAND_DISPLAY gnome-shell --headless --wayland --wayland-display "$WAYLAND_DISPLAY" \
		--virtual-monitor 1280x800 >"$work/log" 2>&1 &
	shell=$!
	wait_for grep -q "GNOME Shell started at" "$work/log"
	# It starts with the overview of all windows, a moment later.
	for _ in 1 2 3; do
		sleep 2
		gdbus call --session --dest org.gnome.Shell --object-path /org/gnome/Shell \
			--method org.freedesktop.DBus.Properties.Set org.gnome.Shell OverviewActive "<false>"
	done
	DISPLAY=$(sed -n 's/.*X11 display \(:[0-9]*\).*/\1/p' "$work/log" | head -1)
	XAUTHORITY=$(find "$XDG_RUNTIME_DIR" -maxdepth 1 -name ".mutter-Xwaylandauth.*" | head -1)
	export DISPLAY XAUTHORITY
	use_in_session
	;;
kde)
	start_session
	export XDG_CURRENT_DESKTOP=KDE XDG_SESSION_TYPE=wayland WAYLAND_DISPLAY="boomrust-$desktop"
	KDE_SESSION_VERSION=$(kwin_wayland --version | sed "s/[^0-9]*\([0-9]*\).*/\1/")
	export KDE_SESSION_VERSION
	# KWin finds .desktop files only with a menu, and Plasma's has another name.
	export XDG_MENU_PREFIX=plasma-
	kwin_wayland --version
	# KWin draws with OpenGL only if there is a graphics device, and else gives no pictures.
	if sudo modprobe vgem; then
		# It sets the rights itself first.
		sudo udevadm settle
		sudo chmod a+rw /dev/dri/card* /dev/dri/renderD* || ls -l /dev/dri
	fi
	# KWin gives pictures only to programs that ask for it in their .desktop file. An installed boomrust
	# has one, and the test needs one too.
	test=$($use --no-run 2>&1 | sed -n 's/.*(\(target.*\))$/\1/p')
	mkdir -p ~/.local/share/applications
	cat >~/.local/share/applications/boomrust-test.desktop <<-END
		[Desktop Entry]
		Type=Application
		Name=Test of boomrust
		Exec=$PWD/$test
		X-KDE-DBUS-Restricted-Interfaces=org.kde.KWin.ScreenShot2
	END
	# The .desktop file of an installed boomrust allows the first. The second is only for the hands
	# of the test.
	if [ -z "${BOOMRUST_PROGRAM-}" ]; then export KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1; fi
	cat >"$work/tell" <<-END
		#!/bin/sh
		echo "\$DISPLAY \$XAUTHORITY" >$work/display
		sleep 1000
	END
	chmod +x "$work/tell"
	env -u WAYLAND_DISPLAY KWIN_WAYLAND_NO_PERMISSION_CHECKS=1 QT_QUICK_BACKEND=software \
		XWAYLAND_NO_GLAMOR=1 \
		kwin_wayland --virtual --width 1280 --height 800 --no-lockscreen --xwayland \
		--socket "$WAYLAND_DISPLAY" "$work/tell" >"$work/log" 2>&1 &
	shell=$!
	wait_for test -s "$work/display"
	read -r DISPLAY XAUTHORITY <"$work/display"
	export DISPLAY XAUTHORITY
	# Mesa asks the desktop for the best graphics device, and crashes if the desktop has no real one.
	export NODEVICE_SELECT=1
	if ! gdbus introspect --session --dest org.kde.KWin --object-path /org/kde/KWin/ScreenShot2 |
		grep -q CaptureScreen || grep -q "QPainter compositing has been" "$work/log"; then
		echo "::warning::KDE was not tested. Without a graphics device, this KWin gives no pictures."
		exit 0
	fi
	use_in_session
	;;
*)
	echo "unknown desktop: $desktop" >&2
	exit 1
	;;
esac
