# wgpu-hal 27.0.4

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
