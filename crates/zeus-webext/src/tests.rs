use super::*;
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

const MV3: &str = r#"{"manifest_version":3,"name":"Test","version":"1","permissions":["tabs"]}"#;

fn archive(files: &[(&str, &str)]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for &(name, data) in files {
        writer.start_file(name, SimpleFileOptions::default()).unwrap();
        writer.write_all(data.as_bytes()).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

#[test]
fn unpacked_lifecycle() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("profile");
    let src = temp.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("manifest.json"), MV3).unwrap();
    let mut manager = ExtensionManager::open(root.clone()).unwrap();
    let info = manager.install_unpacked(&src).unwrap();
    assert!(info.enabled);
    assert_eq!(info.permissions, ["tabs"]);
    assert_eq!(info.id.len(), 32);
    assert_eq!(fs::read_to_string(Path::new(&info.path).join("manifest.json")).unwrap(), MV3);
    let mut manager = ExtensionManager::open(root.clone()).unwrap();
    assert_eq!(manager.list(), std::slice::from_ref(&info));
    manager.set_enabled(&info.id, false).unwrap();
    let mut manager = ExtensionManager::open(root.clone()).unwrap();
    assert!(!manager.list()[0].enabled);
    manager.remove(&info.id).unwrap();
    assert!(!Path::new(&info.path).exists());
    assert!(ExtensionManager::open(root).unwrap().list().is_empty());
    assert!(src.exists());
}

#[test]
fn zip_and_crx3() {
    let temp = tempfile::tempdir().unwrap();
    let mut manager = ExtensionManager::open(temp.path().join("profile")).unwrap();
    let zip = archive(&[("manifest.json", &MV3.replace(":3", ":2")), ("js/main.js", "ok")]);
    let mut crx = b"Cr24\x03\0\0\0\x04\0\0\0head".to_vec();
    crx.extend_from_slice(&zip);
    for (name, bytes) in [("ext.zip", zip), ("ext.crx", crx)] {
        let path = temp.path().join(name);
        fs::write(&path, bytes).unwrap();
        let info = manager.install_crx_or_zip(&path).unwrap();
        assert_eq!(info.manifest_version, 2);
        assert_eq!(fs::read_to_string(Path::new(&info.path).join("js/main.js")).unwrap(), "ok");
    }
    assert_eq!(manager.list().len(), 2);
}

#[test]
fn rejects_zip_slip() {
    let temp = tempfile::tempdir().unwrap();
    let mut manager = ExtensionManager::open(temp.path().join("profile")).unwrap();
    let path = temp.path().join("bad.zip");
    fs::write(&path, archive(&[("manifest.json", MV3), ("../evil.txt", "bad")])).unwrap();
    assert!(matches!(manager.install_crx_or_zip(&path), Err(Invalid("unsafe archive path"))));
    assert_eq!(fs::read_dir(manager.root.join("installed")).unwrap().count(), 0);
    assert!(manager.list().is_empty());
}

#[test]
fn rejects_missing_or_invalid_manifest() {
    let temp = tempfile::tempdir().unwrap();
    let mut manager = ExtensionManager::open(temp.path().join("profile")).unwrap();
    let path = temp.path().join("bad.zip");
    for (name, data) in [
        ("other", MV3.to_owned()),
        ("manifest.json", "{".into()),
        ("manifest.json", MV3.replace(":3", ":4")),
        ("manifest.json", MV3.replace("Test", " ")),
        ("manifest.json", MV3.replace('1', "")),
    ] {
        fs::write(&path, archive(&[(name, &data)])).unwrap();
        assert!(manager.install_crx_or_zip(&path).is_err());
        assert!(manager.list().is_empty());
    }
}
