use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom},
    path::{Component, Path, PathBuf},
};

#[derive(Debug, thiserror::Error)]
pub enum WebExtError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Zip(#[from] zip::result::ZipError),
    #[error("{0}")]
    Invalid(&'static str),
}
use WebExtError::Invalid;
type Result<T> = std::result::Result<T, WebExtError>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub manifest_version: u32,
    pub permissions: Vec<String>,
    pub enabled: bool,
    pub path: String,
}

#[derive(Deserialize)]
struct Manifest {
    manifest_version: u32,
    name: String,
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    permissions: Vec<String>,
}

pub struct ExtensionManager {
    root: PathBuf,
    entries: Vec<ExtensionInfo>,
}

fn check_node(path: &Path) -> Result<fs::Metadata> {
    let meta = path.symlink_metadata()?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(Invalid("reparse point"));
        }
    }
    if !meta.is_file() && !meta.is_dir() {
        return Err(Invalid("link or special file"));
    }
    Ok(meta)
}

fn source(path: &Path) -> Result<PathBuf> {
    for part in path.ancestors().filter(|p| !p.as_os_str().is_empty()) {
        if part.components().next_back() == Some(Component::ParentDir) {
            return Err(Invalid("parent traversal"));
        }
        check_node(part)?;
    }
    Ok(path.canonicalize()?)
}

fn extension_id(path: &Path) -> String {
    Sha256::digest(path.as_os_str().as_encoded_bytes())[..16]
        .iter()
        .flat_map(|b| [b >> 4, b & 15])
        .map(|n| char::from(b'a' + n))
        .collect()
}

impl ExtensionManager {
    pub fn open(root: PathBuf) -> Result<Self> {
        fs::create_dir_all(&root)?;
        check_node(&root)?;
        let root = root.canonicalize()?;
        let installed = root.join("installed");
        fs::create_dir_all(&installed)?;
        check_node(&installed)?;
        let registry = root.join("registry.json");
        let entries: Vec<ExtensionInfo> = if registry.try_exists()? {
            check_node(&registry)?;
            serde_json::from_reader(File::open(registry)?)?
        } else {
            Vec::new()
        };
        for entry in &entries {
            if entry.id.len() != 32 || !entry.id.bytes().all(|b| (b'a'..=b'p').contains(&b)) {
                return Err(Invalid("invalid registry id"));
            }
            let dir = installed.join(&entry.id);
            if !check_node(&dir)?.is_dir() || dir.to_str() != Some(&entry.path) {
                return Err(Invalid("invalid registry path"));
            }
        }
        Ok(Self { root, entries })
    }

    pub fn list(&self) -> Vec<ExtensionInfo> {
        self.entries.clone()
    }

    fn save(&mut self, entries: Vec<ExtensionInfo>) -> Result<()> {
        let tmp = self.root.join("registry.json.tmp");
        let file = File::create_new(&tmp)?;
        let result: Result<()> = (|| {
            serde_json::to_writer(&file, &entries)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp, self.root.join("registry.json"))?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result?;
        self.entries = entries;
        Ok(())
    }

    pub fn install_unpacked(&mut self, source_dir: &Path) -> Result<ExtensionInfo> {
        let dir = source(source_dir)?;
        if self.root.join("installed").starts_with(&dir) {
            return Err(Invalid("recursive installation"));
        }
        self.install(&dir, |dest| copy_tree(&dir, dest))
    }

    /// Parses the CRX3 envelope only. This does not authenticate its publisher.
    pub fn install_crx_or_zip(&mut self, archive_path: &Path) -> Result<ExtensionInfo> {
        let path = source(archive_path)?;
        self.install(&path, |dest| extract(&path, dest))
    }

    fn install(&mut self, path: &Path, populate: impl FnOnce(&Path) -> Result<()>) -> Result<ExtensionInfo> {
        let id = extension_id(path);
        let installed = self.root.join("installed");
        check_node(&installed)?;
        let dest = installed.join(&id);
        if self.entries.iter().any(|e| e.id == id) {
            return Err(Invalid("already installed"));
        }
        fs::create_dir(&dest)?;
        let result = (|| {
            populate(&dest)?;
            let m: Manifest = serde_json::from_reader(File::open(dest.join("manifest.json"))?)?;
            if !matches!(m.manifest_version, 2 | 3) || m.name.trim().is_empty() || m.version.trim().is_empty() {
                return Err(Invalid("invalid extension manifest"));
            }
            let info = ExtensionInfo {
                id,
                name: m.name,
                version: m.version,
                description: m.description,
                manifest_version: m.manifest_version,
                permissions: m.permissions,
                enabled: true,
                path: dest.to_str().ok_or(Invalid("non-Unicode install path"))?.into(),
            };
            let mut entries = self.list();
            entries.push(info.clone());
            self.save(entries)?;
            Ok(info)
        })();
        if result.is_err() {
            fs::remove_dir_all(dest)?;
        }
        result
    }

    fn index(&self, id: &str) -> Result<usize> {
        self.entries.iter().position(|e| e.id == id).ok_or(Invalid("unknown extension"))
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> Result<ExtensionInfo> {
        let i = self.index(id)?;
        let mut entries = self.list();
        entries[i].enabled = enabled;
        self.save(entries)?;
        Ok(self.entries[i].clone())
    }

    pub fn remove(&mut self, id: &str) -> Result<()> {
        let mut entries = self.list();
        entries.remove(self.index(id)?);
        let installed = self.root.join("installed");
        check_node(&installed)?;
        let dir = installed.join(id);
        check_node(&dir)?;
        let pending = self.root.join(format!(".removing-{id}"));
        fs::rename(&dir, &pending)?;
        if let Err(err) = self.save(entries) {
            fs::rename(pending, dir)?;
            return Err(err);
        }
        fs::remove_dir_all(pending)?;
        Ok(())
    }
}

fn copy_tree(src: &Path, dest: &Path) -> Result<()> {
    for item in fs::read_dir(src)? {
        let item = item?;
        let path = item.path();
        let target = dest.join(item.file_name());
        if check_node(&path)?.is_dir() {
            fs::create_dir(&target)?;
            copy_tree(&path, &target)?;
        } else {
            fs::copy(path, target)?;
        }
    }
    Ok(())
}

fn extract(path: &Path, dest: &Path) -> Result<()> {
    let mut file = File::open(path)?;
    let mut magic = [0; 4];
    file.read_exact(&mut magic)?;
    let offset = if &magic == b"Cr24" {
        let mut word = [0; 4];
        file.read_exact(&mut word)?;
        if u32::from_le_bytes(word) != 3 {
            return Err(Invalid("unsupported CRX version"));
        }
        file.read_exact(&mut word)?;
        let start = 12 + u64::from(u32::from_le_bytes(word));
        file.seek(SeekFrom::Start(start))?;
        file.read_exact(&mut magic)?;
        start
    } else {
        0
    };
    if &magic != b"PK\x03\x04" {
        return Err(Invalid("missing ZIP payload"));
    }
    let mut zip = zip::ZipArchive::new(file)?;
    if zip.offset() != offset || zip.len() > 2000 {
        return Err(Invalid("invalid archive offset or entry count"));
    }
    let mut remaining = 64 * 1024 * 1024_u64;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let name = std::str::from_utf8(entry.name_raw()).map_err(|_| Invalid("invalid filename"))?;
        let relative = name.strip_suffix('/').unwrap_or(name);
        if entry.is_symlink() || name.contains(['\\', ':', '\0'])
            || relative.split('/').any(|s| s.is_empty() || s.ends_with(['.', ' ']))
        {
            return Err(Invalid("unsafe archive path"));
        }
        let target = dest.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(target)?;
            continue;
        }
        if entry.size() > remaining {
            return Err(Invalid("extension exceeds 64 MiB"));
        }
        fs::create_dir_all(target.parent().ok_or(Invalid("missing parent"))?)?;
        let mut output = File::create_new(target)?;
        let written = io::copy(&mut entry.by_ref().take(remaining + 1), &mut output)?;
        remaining = remaining.checked_sub(written).ok_or(Invalid("extension exceeds 64 MiB"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
