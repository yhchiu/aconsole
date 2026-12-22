#!/bin/sh
# Run after debian.sh buster. TCG needs neither a host kernel change nor KVM.
set -eu
cd "$(dirname "$0")/../.."
dist="${CARGO_TARGET_DIR:-target}/dist"
(cd "$dist" && sha256sum -c --ignore-missing SHA256SUMS)
docker build -t aconsole-test:kernel419 - <tools/compat/kernel.Dockerfile
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
log="$work/log"
tar -xzf "$dist/aconsole-$(sh tools/version.sh)-linux-x86_64.tar.gz" -C "$work" aconsole
timeout 320 docker run --rm --network none \
    -v "$work/aconsole:/aconsole:ro" \
    -v "$PWD/tools/compat/guest-init.sh:/init:ro" \
    aconsole-test:kernel419 sh -ec '
        cd /
        printf "%s\n" init aconsole | cpio -o --quiet -H newc | gzip -1 >/extra.gz
        cat /rootfs.gz /extra.gz >/boot.gz
        exec qemu-system-x86_64 -accel tcg -cpu max -smp 2 -m 1550 \
            -display none -serial stdio -nodefaults -no-reboot -nic none \
            -kernel /kernel -initrd /boot.gz \
            -append "console=ttyS0 quiet loglevel=3 panic=-1 random.trust_cpu=on"
    ' >"$log" 2>&1 || { tail -30 "$log"; exit 1; }
tail -15 "$log"
grep -q '^LEGACY_KERNEL_OK' "$log"
