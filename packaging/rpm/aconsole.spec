# Package the staged files from tools/package-linux.sh without building or changing them:
#   rpmbuild -bb --define "version X.Y.Z" --define "payload DIRECTORY" packaging/rpm/aconsole.spec
# Keep the executable byte for byte. No stripping, debug package or build-id links.
%global __os_install_post %{nil}
%global debug_package %{nil}
%define _build_id_links none
# RHEL 8 has to read the package, whatever the build host prefers.
%define _binary_payload w6.xzdio

Name: aconsole
Version: %{version}
Release: 1
Summary: Lightweight terminal emulator
License: GPL-3.0-only AND OFL-1.1
URL: https://github.com/yhchiu/aconsole
ExclusiveArch: x86_64

# rpmbuild finds the linked libraries. winit and wgpu load these at run time.
Requires: hicolor-icon-theme
Requires: libX11.so.6()(64bit)
Requires: libX11-xcb.so.1()(64bit)
Requires: libXcursor.so.1()(64bit)
Requires: libXi.so.6()(64bit)
Requires: libXrandr.so.2()(64bit)
Requires: libxkbcommon.so.0()(64bit)
Requires: libxkbcommon-x11.so.0()(64bit)
Requires: libwayland-client.so.0()(64bit)
Requires: libwayland-egl.so.1()(64bit)
Requires: libEGL.so.1()(64bit)
Requires: libGLESv2.so.2()(64bit)
Recommends: libvulkan.so.1()(64bit)
Recommends: mesa-dri-drivers
Recommends: mesa-vulkan-drivers
Recommends: (google-noto-sans-cjk-vf-fonts or google-noto-sans-cjk-fonts or google-noto-sans-cjk-ttc-fonts)

%description
aconsole keeps CPU and memory use low while many tabs stay open for a long
time. It supports X11 and Wayland, and its interface is available in English
and Traditional Chinese.

%install
cp -a "%{payload}/." "%{buildroot}/"

%files
%defattr(-,root,root,-)
/usr/bin/aconsole
/usr/share/applications/aconsole.desktop
/usr/share/icons/hicolor/scalable/apps/aconsole.svg
/usr/share/icons/hicolor/512x512/apps/aconsole.png
%dir /usr/share/doc/aconsole
%dir /usr/share/doc/aconsole/examples
%doc /usr/share/doc/aconsole/examples/aconsole.toml
%dir /usr/share/licenses/aconsole
%license /usr/share/licenses/aconsole/LICENSE
%license /usr/share/licenses/aconsole/OFL.txt
