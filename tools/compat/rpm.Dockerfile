ARG image=fedora:45
FROM ${image} AS clean
RUN dnf -q makecache

FROM clean AS desktop
ARG image
# EPEL has xdotool and Weston, except Weston on 8 and xdotool on 10.
# Version 10 also dropped the X server.
RUN set -e; \
    case "$image" in \
        almalinux:8) tools="xorg-x11-server-Xvfb xorg-x11-xauth xdotool" ;; \
        almalinux:10) tools="weston" ;; \
        *) tools="xorg-x11-server-Xvfb xorg-x11-xauth xdotool weston" ;; \
    esac; \
    case "$image" in almalinux:*) dnf install -y epel-release ;; esac; \
    dnf install -y --setopt=install_weak_deps=False $tools \
        binutils cpio rpm-build dejavu-sans-mono-fonts hicolor-icon-theme \
        libX11 libX11-xcb libXcursor libXi libXrandr libxkbcommon-x11 \
        libwayland-client libwayland-egl libglvnd-egl libglvnd-gles \
        vulkan-loader mesa-dri-drivers mesa-vulkan-drivers
