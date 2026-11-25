//! One durable user preference under the admitted application's profile root.
//! A fixed empty directory encodes opt-out. No WebView2 storage is opened.

use std::{fs, io, path::Path};

const DISABLED: &str = "zeus-password-autosave-disabled-v1";

pub(super) fn requested(directory: &Path) -> io::Result<bool> {
    if !crate::erasure::metadata_is_direct_directory(&fs::symlink_metadata(directory)?) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "password autosave profile is not an owned directory",
        ));
    }
    match fs::symlink_metadata(directory.join(DISABLED)) {
        Ok(metadata) if crate::erasure::metadata_is_direct_directory(&metadata) => Ok(false),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "password autosave preference is not an owned directory",
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(error),
    }
}

pub(super) fn set(directory: &Path, enabled: bool) -> io::Result<bool> {
    if requested(directory)? != enabled {
        let marker = directory.join(DISABLED);
        if enabled {
            fs::remove_dir(marker)?;
        } else {
            fs::create_dir(marker)?;
        }
    }
    let actual = requested(directory)?;
    if actual != enabled {
        return Err(io::Error::other("password autosave preference changed"));
    }
    Ok(actual)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_autosave_toggle_is_durable_and_scoped_to_one_profile() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        assert!(requested(a.path()).unwrap());
        assert!(!set(a.path(), false).unwrap());
        assert!(!set(a.path(), false).unwrap());
        assert!(!requested(a.path()).unwrap());
        assert!(requested(b.path()).unwrap());
        assert!(set(a.path(), true).unwrap());
        assert!(requested(a.path()).unwrap());
    }

    #[test]
    fn invalid_password_preference_is_rejected_without_overwriting_it() {
        let profile = tempfile::tempdir().unwrap();
        let marker = profile.path().join(DISABLED);
        fs::write(&marker, b"invalid").unwrap();
        assert_eq!(
            requested(profile.path()).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert!(set(profile.path(), true).is_err());
        assert!(set(profile.path(), false).is_err());
        assert_eq!(fs::read(marker).unwrap(), b"invalid");
        assert!(requested(&profile.path().join("missing-profile")).is_err());
    }
}
