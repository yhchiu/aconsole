#!/bin/bash
set -eu
exec >/dev/ttyS1 2>&1
trap 'grep -Eo "line [0-9]+" /tmp/runner.log || true; echo "$3 samples"' ERR
mount -o ro /dev/sr0 /mnt >/dev/null 2>&1
mkdir -p /opt/lab /usr/share/X11 /usr/share/fonts
cp -r /mnt/. /opt/lab/
cd /opt/lab
chmod 755 Xvfb xkbcomp xdotool xclip aconsole
ln -sf "$PWD/xkbcomp" /usr/bin/xkbcomp
cp -r xkb /usr/share/X11/
cp -r fonts /usr/share/fonts/lab
export LD_LIBRARY_PATH="$PWD/libs" PATH="$PWD:$PATH" DISPLAY=:81 XDG_RUNTIME_DIR=/run/lab
export VK_ICD_FILENAMES="$PWD/vulkan.json" XDG_CONFIG_HOME="$PWD" HOME="$PWD"
mkdir -m 700 "$XDG_RUNTIME_DIR"
Xvfb :81 -nolisten tcp -screen 0 1600x1200x24 >/tmp/x.log 2>&1 &
python3 -u linux.py "$@" 2>/tmp/runner.log
echo "$3 ok"
