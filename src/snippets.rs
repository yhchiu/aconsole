//! A small ordered catalog per configuration. Read bodies only on demand.
pub mod sequence;
use crate::{draft::writer_lock, lang::Lang, terminal::MIB};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

pub const BODY_LIMIT: usize = 8 * MIB;
pub const MAX_ITEMS: usize = 5000;
const INDEX_LIMIT: usize = 4 * MIB;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub name: String,
    pub category: String,
    pub special: bool,
    pub confirm: bool,
    pub id: u64,
    pub version: u64,
}

impl Entry {
    pub fn label(&self) -> String {
        if self.category.is_empty() {
            self.name.clone()
        } else {
            format!("{} / {}", self.category, self.name)
        }
    }
}

#[derive(Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    revision: u64,
    items: Vec<Entry>,
}

pub struct Library {
    dir: PathBuf,
    catalog: Catalog,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Changed,
    Invalid,
    Limit,
    File,
}
impl Error {
    pub fn message(&self, l: Lang) -> &'static str {
        match self {
            Self::Changed => l.tr(
                "Snippets changed. Reload and try again.",
                "片段已變更，請重新載入。",
            ),
            Self::Invalid => l.tr("Invalid snippet or catalog", "片段或索引格式錯誤"),
            Self::Limit => l.tr("Snippet or catalog too large", "片段或索引過大"),
            Self::File => l.tr("Cannot access snippets", "無法存取程式碼片段"),
        }
    }
}
impl From<io::Error> for Error {
    fn from(_: io::Error) -> Self {
        Self::File
    }
}

fn read(path: &Path, limit: usize) -> Result<String, Error> {
    let info = fs::symlink_metadata(path)?;
    if !info.is_file() {
        return Err(Error::Invalid);
    }
    let mut data = Vec::new();
    fs::File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut data)?;
    if data.len() > limit {
        return Err(Error::Limit);
    }
    String::from_utf8(data).map_err(|_| Error::Invalid)
}

impl Catalog {
    fn load(dir: &Path) -> Result<Self, Error> {
        let path = dir.join("index.toml");
        if !path.try_exists()? {
            return Ok(Self::default());
        }
        let doc = read(&path, INDEX_LIMIT)?;
        let result: Self = toml::from_str(&doc).map_err(|_| Error::Invalid)?;
        result.validate()?;
        Ok(result)
    }
    fn validate(&self) -> Result<(), Error> {
        if self.items.len() > MAX_ITEMS {
            return Err(Error::Limit);
        }
        let mut ids = HashSet::new();
        for item in &self.items {
            if item.id == 0
                || item.id > item.version
                || item.version > self.revision
                || !ids.insert(item.id)
                || item.name.trim().is_empty()
                || [&item.name, &item.category]
                    .iter()
                    .any(|s| s.len() > 256 || s.chars().any(char::is_control))
            {
                return Err(Error::Invalid);
            }
        }
        Ok(())
    }
}

fn body_path(dir: &Path, item: &Entry) -> PathBuf {
    dir.join(format!("{}-{}.txt", item.id, item.version))
}

pub fn directory(config: &Path) -> PathBuf {
    let mut dir = config.as_os_str().to_owned();
    dir.push(".snippets");
    PathBuf::from(dir)
}

impl Library {
    pub fn open(config: &Path) -> Result<Self, Error> {
        let dir = directory(config);
        Ok(Self {
            catalog: Catalog::load(&dir)?,
            dir,
        })
    }
    pub fn items(&self) -> &[Entry] {
        &self.catalog.items
    }
    pub fn preview(&self, at: usize) -> Result<String, Error> {
        let item = self.items().get(at).ok_or(Error::Changed)?;
        let path = body_path(&self.dir, item);
        if !fs::symlink_metadata(&path)?.is_file() {
            return Err(Error::Invalid);
        }
        let mut data = Vec::new();
        fs::File::open(path)?.take(512).read_to_end(&mut data)?;
        Ok(String::from_utf8_lossy(&data)
            .chars()
            .map(|c| match c {
                '\r' | '\n' => '↵',
                '\t' => '→',
                c if c.is_control() => '�',
                _ => c,
            })
            .collect())
    }
    pub fn body(&self, at: usize) -> Result<String, Error> {
        let item = self.items().get(at).ok_or(Error::Changed)?;
        read(&body_path(&self.dir, item), BODY_LIMIT)
    }
    fn commit(&mut self, mut next: Catalog, body: Option<(usize, &str)>) -> Result<(), Error> {
        next.revision = next.revision.checked_add(1).ok_or(Error::Limit)?;
        next.validate()?;
        let index = toml::to_string(&next).map_err(|_| Error::Invalid)?;
        if index.len() > INDEX_LIMIT {
            return Err(Error::Limit);
        }
        fs::create_dir_all(&self.dir)?;
        let _lock = writer_lock(&self.dir)?;
        if Catalog::load(&self.dir)? != self.catalog {
            return Err(Error::Changed);
        }
        let mut file = tempfile::NamedTempFile::new_in(&self.dir)?;
        file.write_all(index.as_bytes())?;
        file.as_file().sync_all()?;
        // The old catalog keeps referring to the previous immutable version
        // until the replacement succeeds. Drop the new file on rollback.
        let staged = if let Some((at, text)) = body {
            let mut tmp = tempfile::NamedTempFile::new_in(&self.dir)?;
            tmp.write_all(text.as_bytes())?;
            tmp.as_file().sync_all()?;
            let path = body_path(&self.dir, &next.items[at]);
            tmp.persist(&path).map_err(|_| Error::File)?;
            Some(path)
        } else {
            None
        };
        if file.persist(self.dir.join("index.toml")).is_err() {
            if let Some(path) = staged {
                let _ = fs::remove_file(path);
            }
            return Err(Error::File);
        }
        let versions: HashSet<_> = next.items.iter().map(|e| (e.id, e.version)).collect();
        for old in self.items() {
            if !versions.contains(&(old.id, old.version)) {
                let _ = fs::remove_file(body_path(&self.dir, old));
            }
        }
        self.catalog = next;
        Ok(())
    }
    pub fn save(
        &mut self,
        at: Option<usize>,
        mut entry: Entry,
        text: &str,
    ) -> Result<usize, Error> {
        if text.len() > BODY_LIMIT {
            return Err(Error::Limit);
        }
        if text.is_empty() {
            return Err(Error::Invalid);
        }
        let mut next = self.catalog.clone();
        entry.version = next.revision.checked_add(1).ok_or(Error::Limit)?;
        let pos = if let Some(i) = at {
            let old = next.items.get_mut(i).ok_or(Error::Changed)?;
            entry.id = old.id;
            *old = entry;
            i
        } else {
            entry.id = entry.version;
            next.items.push(entry);
            next.items.len() - 1
        };
        self.commit(next, Some((pos, text)))?;
        Ok(pos)
    }
    pub fn delete(&mut self, i: usize) -> Result<(), Error> {
        if i >= self.items().len() {
            return Err(Error::Changed);
        }
        let mut next = self.catalog.clone();
        next.items.remove(i);
        self.commit(next, None)
    }
    pub fn swap(&mut self, i: usize, j: usize) -> Result<(), Error> {
        if i.max(j) >= self.items().len() {
            return Err(Error::Changed);
        }
        let mut next = self.catalog.clone();
        next.items.swap(i, j);
        self.commit(next, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example() -> Entry {
        Entry {
            name: "範例".into(),
            category: "example".into(),
            ..Default::default()
        }
    }
    #[test]
    fn lazy_reads_order_and_immutable_replacements() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = tmp.path().join("test.toml");
        let mut a = Library::open(&cfg).unwrap();
        assert!(!a.dir.exists());
        a.save(None, example(), "first").unwrap();
        let mut other = Library::open(&cfg).unwrap();
        let mut edit = example();
        edit.special = true;
        edit.confirm = true;
        a.save(Some(0), edit.clone(), "中文{Enter}").unwrap();
        assert_eq!(other.delete(0), Err(Error::Changed));
        assert!(other.body(0).is_err());
        a.save(None, example(), "second").unwrap();
        a.swap(0, 1).unwrap();
        let mut b = Library::open(&cfg).unwrap();
        assert_eq!(b.body(0).unwrap(), "second");
        assert!(b.items()[1].special && b.items()[1].confirm);
        assert_eq!(b.items()[1].id, 1);
        assert_eq!(b.body(1).unwrap(), "中文{Enter}");
        b.delete(1).unwrap();
        fs::remove_file(body_path(&b.dir, &b.items()[0])).unwrap();
        assert_eq!(Library::open(&cfg).unwrap().items().len(), 1);
        assert!(b.body(0).is_err());
        assert!(!cfg.exists());
    }
    #[test]
    fn reject_broken_or_excessive_data_without_replacing_the_catalog() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = tmp.path().join("test.toml");
        let mut a = Library::open(&cfg).unwrap();
        a.save(None, example(), "original").unwrap();
        assert_eq!(a.save(Some(0), Entry::default(), "no"), Err(Error::Invalid));
        assert_eq!(
            a.save(Some(0), example(), &"a".repeat(BODY_LIMIT + 1)),
            Err(Error::Limit)
        );
        assert_eq!(a.body(0).unwrap(), "original");
        fs::write(a.dir.join("index.toml"), "invalid").unwrap();
        assert!(a.delete(0).is_err());
        assert_eq!(a.body(0).unwrap(), "original");
    }
}
