# Licensing

English | [繁體中文](licensing.zh-TW.md)

aconsole is licensed under the [GNU General Public License version 3](../LICENSE) only (`GPL-3.0-only`) and comes with no warranty. Third-party libraries and fonts keep their own licenses.

## Read the licenses offline

**Settings → About** shows the aconsole version and a license summary. **View license** opens the full GPL text, and **Third-party licenses** covers components and fonts. There, each package version and embedded font has its own read-only tab in alphabetical order. Run `aconsole --font-license` to print the license of the built-in font.

The tabs list the licenses that upstream declares. Where a choice is offered, the included text may cover only the license aconsole uses.

## Third-party components

- **Built-in font**: JetBrains Mono NL uses the [SIL Open Font License 1.1](../assets/jetbrains-mono/OFL.txt). For its version and digests, see the [font notes](../assets/jetbrains-mono/README.md).
- **Modified `wgpu-hal`**: used under MIT. The changes correct the height of OpenGL ES texture allocations and spell out the lifetime of the EGL lock. See the [source notes](../vendor/README.md).
- **Modified `sctk-adwaita`**: used under MIT. The Wayland decoration buffers stay on a memory pool that is not remapped while the compositor still reads them. See the [source notes](../vendor/README.md).
- **`self_cell`**: used under Apache-2.0.

The build reads the packages that Cargo resolves for the target platform offline, including build dependencies, and compiles their license notices into the executable. When you update a package or font, check the upstream copyright notice and license text, along with the fallback license sources and font list in `build_licenses.rs`.

## Distributing executables

The portable archives, the Windows installer, and the RPM include `LICENSE`. The Debian package has a `copyright` file that refers to the copy of the GPL that Debian installs. When you distribute an executable, section 6 of the GPL requires you to provide the complete corresponding source for that version, including this project's build scripts and the source in `vendor/`.
