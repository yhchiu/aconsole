# Vendored crates

## sctk-adwaita 0.10.1

winit 0.30.13 draws Wayland client-side decorations with this crate.
The [crates.io archive](https://crates.io/crates/sctk-adwaita/0.10.1) has SHA-256
`b6277f0217056f77f1d8f49f2950ac6c278c0d607c45f5ee99328d792ede24ec`.
The copy omits the nested lockfile, examples, CI files and `.cargo_vcs_info.json`.
The upstream MIT license is included.

`src/lib.rs` keeps decoration buffers on a pool that stays mapped while the
compositor reads them. The published crate creates that pool at 1 byte and lets
`SlotPool` double it after earlier decoration buffers are attached. Weston
releases before 14 keep pixman pointers into those buffers, and the remap can
crash the compositor in `pixman_image_composite32`. The patched frame opens a
new pool when the current one is too small and keeps the old pool alive. It
also leaves the pool size unchanged when the frame is hidden.

Remove this copy and the Cargo patch when the dependency keeps attached shm
buffers mapped for the compositor. Verify with `timeout 45 sh tools/wayland.sh`
and the Wayland steps in `tools/compat/desktop.sh` on a Weston pixman headless
output.

## wgpu-hal 27.0.4

The Cargo patch keeps `pixels` and `egui-wgpu` on their shared wgpu 27 backend.
The [crates.io archive](https://crates.io/crates/wgpu-hal/27.0.4) has SHA-256
`5b21cb61c57ee198bc4aff71aeadff4cbb80b927beb912506af9c780d64313ce`.
The copy omits the nested lockfile, original unnormalized manifest and
`.cargo_vcs_info.json`. Both upstream licenses are included. The final blank
line of the upstream README has been trimmed and CRLF line endings in
`src/auxil/dxgi/result.rs` normalized to LF.

- `src/gles/device.rs` backports [gfx-rs/wgpu#9302](https://github.com/gfx-rs/wgpu/pull/9302).
  The four allocation paths without texture storage use the requested height
  when allocating mip levels. A square allocation distorts rectangular
  terminal frames and breaks sampling of the settings font atlas.
- `src/gles/egl.rs` spells out the inferred guard lifetime to resolve the
  Rust lifetime syntax warning when building the local dependency.

Remove this copy and the Cargo patch when the shared backend includes the fix.
Regenerate the lockfile and run
`xvfb-run -a cargo test --locked --test legacy_gl -- --ignored`
with Mesa software rendering to verify the upgrade.

## Known warnings

Windows builds with DX12 enabled report `unused_assignments` for the final
`bind_cbv.register += 1` in [the DX12 device code](wgpu-hal/src/dx12/device.rs#L1333).
The code copies `bind_cbv` into `binding` for the special constants before
incrementing the register. Nothing reads the incremented value.

This file matches upstream `wgpu-hal` 27.0.4. We keep the warning visible
to avoid maintaining a local DX12 patch solely to silence it. When upgrading
`wgpu`, run `sh tools/build.sh windows` and check whether the warning remains.
