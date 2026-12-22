ARG suite=trixie
FROM debian:${suite}-slim AS clean
ARG suite
RUN if [ "$suite" = buster ]; then \
        echo 'deb [check-valid-until=no] http://archive.debian.org/debian buster main' >/etc/apt/sources.list; \
    elif [ "$suite" = bullseye ]; then \
        echo "deb http://deb.debian.org/debian bullseye main" >/etc/apt/sources.list; \
    fi && apt-get -o Acquire::Retries=3 update

FROM clean AS desktop
RUN DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        binutils xvfb xauth xdotool weston fonts-dejavu-core \
        libx11-xcb1 libxkbcommon-x11-0 libxcursor1 libxi6 libxrandr2 \
        libwayland-client0 libwayland-egl1 libegl1 libgles2 libgl1-mesa-dri \
        libvulkan1 mesa-vulkan-drivers
