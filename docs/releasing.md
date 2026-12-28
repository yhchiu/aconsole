# Releasing

English | [繁體中文](releasing.zh-TW.md)

Pushing a tag such as `v1.2.3` publishes that version to [GitHub Releases](https://github.com/yhchiu/aconsole/releases). GitHub Actions builds and tests the files first, and publishes only when every job passes.

| File | Contents |
|---|---|
| `aconsole-VERSION-windows-x86_64-setup.exe` | Per-user installer for Windows |
| `aconsole-VERSION-windows-x86_64.zip` | Portable copy for Windows |
| `aconsole-VERSION-linux-amd64.deb` | Debian package |
| `aconsole-VERSION-linux-x86_64.rpm` | RPM for Fedora, RHEL, and compatible systems |
| `aconsole-VERSION-linux-x86_64.tar.gz` | Portable copy for Linux |
| `SHA256SUMS` | Checksums of the five files |

GitHub adds the source code of the tag, which includes the build scripts and the `vendor/` sources that the [license](licensing.md#distributing-executables) requires. The files are not code-signed, and the release notes say so.

## Publish a version

1. Complete the checks that [AGENTS.md](../AGENTS.md) requires before a stable release.
2. Set `version` in `Cargo.toml` and update the lockfile. This is the only place to change the version. The About page, `--version`, the Windows version resource, all packages, and the file names follow it. Only stable `X.Y.Z` versions are accepted.

   ~~~sh
   cargo update --workspace --offline
   sh tools/build.sh check
   ~~~

3. Optionally, [build the packages](building.md#linux-packages) and [test them](testing.md#packages) on your own machine.

   ~~~sh
   sh tools/build.sh package-linux
   sh tools/build.sh package-windows
   sh tools/check-release.sh
   ~~~

4. Commit the change, push it, and wait until the workflow passes on that commit.
5. Tag the same commit. `tools/version.sh` prints the version only if the tag matches it.

   ~~~sh
   tag=v1.2.3
   sh tools/version.sh "$tag" && git tag -a "$tag" -m "aconsole $tag" && git push origin "$tag"
   ~~~

6. When the workflow finishes, check the release page and the generated notes.

## What the workflow does

[release.yml](../.github/workflows/release.yml) runs on every push and pull request. Without a matching tag, it stops after testing and keeps the files as the `downloads` artifact of that run.

| Job | Purpose |
|---|---|
| `version` | Stops before the build if a `v*` tag does not match `Cargo.toml` |
| `checks` | Formatting, Clippy, tests, and desktop tests from [build.yml](../.github/workflows/build.yml) |
| `package` | Builds each platform once and makes the portable copy and the installable packages from the same executable |
| `debian`, `rpm`, `windows` | Install, upgrade, start, and remove the files from `package` |
| `publish` | Verifies the checksums and creates the release. Runs only for a pushed `v*` tag |

## If something fails

- **Before `publish`**: nothing is public yet. For a temporary problem, rerun the failed jobs. If the code needs a fix, release it under a new patch version rather than moving the tag.
- **In `publish`**: the job never replaces an existing release or draft. If an upload was interrupted, look at the release page first, then decide whether to delete the incomplete draft and rerun the job.

## Repository settings

- The workflow needs no secrets. Only `publish` asks for `contents: write`, and it uses the token that GitHub provides for the run.
- Anyone who can push a `v*` tag can publish. Add a tag ruleset for `v*` to limit who can create, move, or delete these tags.
