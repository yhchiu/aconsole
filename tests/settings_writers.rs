use aconsole::{
    config::Config,
    draft::{Draft, SaveError},
};
use std::{
    fs,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

fn wait(path: &Path) {
    let end = Instant::now() + Duration::from_secs(10);
    while !path.exists() {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn competing_writers() {
    let file = Path::new("settings.toml");
    if let Ok(language) = std::env::var("ACONSOLE_TEST_WRITER") {
        let mut draft = Draft::open(file).unwrap();
        draft
            .edit(&["ui", "language"], Some(language.clone().into()))
            .unwrap();
        fs::write(&language, "").unwrap();
        wait(Path::new("go"));
        match draft.save() {
            Ok(_) => (),
            Err(SaveError::Changed) => std::process::exit(10),
            Err(e) => panic!("{e:?}"),
        }
        return;
    }

    for existing in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(file);
        if existing {
            fs::write(&path, "# initial").unwrap();
        }
        let mut children = ["en", "zh-TW"].map(|language| {
            Command::new(std::env::current_exe().unwrap())
                .current_dir(dir.path())
                .args(["--exact", "competing_writers"])
                .env("ACONSOLE_TEST_WRITER", language)
                .spawn()
                .unwrap()
        });
        for name in ["en", "zh-TW"] {
            wait(&dir.path().join(name));
        }
        fs::write(dir.path().join("go"), "").unwrap();
        let codes = children
            .each_mut()
            .map(|c| c.wait().unwrap().code().unwrap());
        let expected = match codes {
            [0, 10] => "en",
            [10, 0] => "zh-TW",
            _ => panic!("unexpected exit codes {codes:?}"),
        };
        assert_eq!(Config::load(&path).unwrap().ui.language, expected);
    }
}
