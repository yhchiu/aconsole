# The Debian 10 desktop image already has Mesa, fonts and Xvfb.
FROM aconsole-test:buster AS guest
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends busybox-static cpio && \
    kernel=$(apt-cache depends linux-image-amd64 | awk '/Depends: linux-image-4/{print $2;exit}') && test -n "$kernel" && \
    apt-get download "$kernel" && dpkg-deb -x linux-image-*.deb /payload && cp /payload/boot/vmlinuz-* /kernel
# Include parent directories before their children for the kernel unpacker.
RUN cd / && { printf '%s\n' usr usr/share var var/cache; \
    find bin sbin lib lib64 usr/bin usr/sbin usr/lib usr/share/X11 usr/share/fonts \
         usr/share/glvnd usr/share/libdrm etc var/cache/fontconfig; \
    } | cpio -o --quiet -H newc | gzip -1 > /rootfs.gz
FROM debian:trixie-slim
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends qemu-system-x86 cpio
COPY --from=guest /kernel /rootfs.gz /
