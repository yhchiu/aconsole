//! Collect notices offline from the exact Cargo packages resolved for this target.
use serde_json::Value;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

fn read(path: &Path) -> String {
    fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("Cannot read {}: {e}", path.display()))
        .replace("\r\n", "\n")
        .replace('\t', "    ")
}

fn notices(dir: &Path) -> Vec<String> {
    let mut paths = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            let name = path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .to_ascii_lowercase();
            ["license", "notice", "copyright", "copying", "unlicense"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
                && path.is_file()
        })
        .collect::<Vec<_>>();
    paths.sort();
    paths.iter().map(|path| read(path)).collect()
}

pub fn generate() {
    for file in [
        "assets/jetbrains-mono/OFL.txt",
        "Cargo.toml",
        "Cargo.lock",
        "build_licenses.rs",
        "vendor/wgpu-hal",
        "vendor/sctk-adwaita",
    ] {
        println!("cargo:rerun-if-changed={file}");
    }
    let output = Command::new(env::var_os("CARGO").unwrap())
        .args([
            "metadata",
            "--frozen",
            "--format-version=1",
            "--filter-platform",
        ])
        .arg(env::var_os("TARGET").unwrap())
        .output()
        .expect("run cargo metadata for third-party licenses");
    assert!(
        output.status.success(),
        "cargo metadata: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata: Value = serde_json::from_slice(&output.stdout).unwrap();
    let packages = metadata["packages"].as_array().unwrap();
    let directory = |p: &Value| {
        PathBuf::from(p["manifest_path"].as_str().unwrap())
            .parent()
            .unwrap()
            .to_owned()
    };
    let package_dir = |name: &str| directory(packages.iter().find(|p| p["name"] == name).unwrap());
    let mut entries = Vec::new();
    for package in packages {
        if package["id"] == metadata["resolve"]["root"] {
            continue;
        }
        let name = package["name"].as_str().unwrap();
        let version = package["version"].as_str().unwrap();
        let license = package["license"]
            .as_str()
            .unwrap_or_else(|| panic!("No license for {name}"));
        let mut texts = notices(&directory(package));
        // Some published crates omit the workspace's license file. Reuse the
        // same terms from another locked dependency instead of fetching them.
        if texts.is_empty() {
            let source = match license {
                "CC0-1.0" => package_dir("notify").join("LICENSE-CC0"),
                "BSL-1.0" => package_dir("error-code").join("LICENSE"),
                "Apache-2.0"
                | "MIT OR Apache-2.0"
                | "MIT/Apache-2.0"
                | "MIT OR Apache-2.0 OR Zlib"
                | "(MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0" => {
                    PathBuf::from("vendor/wgpu-hal/LICENSE.APACHE")
                }
                _ => panic!("Missing license text for {name} {version} ({license})"),
            };
            texts.push(read(&source));
        }
        entries.push((name, version, license, texts));
    }

    // Keep the font notices independently discoverable by typeface name.
    let fonts = package_dir("epaint_default_fonts").join("fonts");
    for (name, license, file, copyright) in [
        ("Hack", "MIT + Bitstream Vera", "Hack-Regular.txt", ""),
        (
            "Noto Emoji",
            "OFL-1.1",
            "OFL.txt",
            "Copyright 2013 Google Inc. All Rights Reserved.\n\n",
        ),
        (
            "Ubuntu Light",
            "Ubuntu-font-1.0",
            "UFL.txt",
            "Copyright 2011 Canonical Ltd.\n\n",
        ),
        (
            "emoji-icon-font",
            "MIT",
            "emoji-icon-font-mit-license.txt",
            "",
        ),
    ] {
        entries.push((
            name,
            "",
            license,
            vec![format!("{copyright}{}", read(&fonts.join(file)))],
        ));
    }
    entries.push((
        "JetBrains Mono NL",
        "2.304",
        "OFL-1.1",
        vec![read(Path::new("assets/jetbrains-mono/OFL.txt"))],
    ));
    entries.sort_by_cached_key(|(name, version, ..)| (name.to_ascii_lowercase(), *version));
    let mut code = String::from("&[\n");
    for (name, version, license, texts) in entries {
        writeln!(code, "Component {{ name: {name:?}, version: {version:?}, license: {license:?}, texts: &{texts:?} }},").unwrap();
    }
    code.push(']');
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("licenses.rs"),
        code,
    )
    .unwrap();
}
