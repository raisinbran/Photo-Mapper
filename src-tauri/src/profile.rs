use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Chooses the library folder. An isolated profile (PHOTO_MAPPER_PROFILE) must already exist and
/// resolve, after following symlinks, to a folder strictly inside the OS temporary directory.
/// A rejected request is an error: it never falls back to, creates or opens the normal library.
pub fn library_dir(
    requested: Option<&OsStr>,
    temp: &Path,
    default: impl FnOnce() -> Result<PathBuf, String>,
) -> Result<(PathBuf, bool), String> {
    let Some(requested) = requested else {
        return Ok((default()?, false));
    };
    let reject = |why: &str| Err(format!("PHOTO_MAPPER_PROFILE rejected: {why}"));
    let Ok(resolved) = Path::new(requested).canonicalize() else {
        return reject("it must be an existing folder");
    };
    if !resolved.is_dir() {
        return reject("it must be a folder");
    }
    let Ok(temp) = temp.canonicalize() else {
        return reject("the temporary directory cannot be resolved");
    };
    if !resolved.starts_with(&temp) || resolved == temp {
        return reject("it must be inside the temporary directory");
    }
    Ok((resolved, true))
}

/// A stable 16-byte WebKit data-store id for an isolated profile (macOS has no data directory
/// option): the first 16 bytes of the SHA-256 of the resolved profile path, so each profile gets
/// its own web storage and never shares the normal one.
#[cfg(any(target_os = "macos", test))]
pub fn webview_store_id(profile: &Path) -> [u8; 16] {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(profile.as_os_str().as_encoded_bytes());
    let mut id = [0u8; 16];
    id.copy_from_slice(&digest[..16]);
    id
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Scratch;

    fn never() -> Result<PathBuf, String> {
        panic!("a rejected profile must not touch the normal library")
    }

    #[test]
    fn no_request_uses_the_normal_library() {
        let temp = Scratch::new("temp-none");
        let (dir, isolated) =
            library_dir(None, temp.path(), || Ok(PathBuf::from("normal"))).unwrap();
        assert_eq!(dir, PathBuf::from("normal"));
        assert!(!isolated);
    }

    #[test]
    fn existing_folder_inside_temp_is_accepted() {
        let temp = Scratch::new("temp-ok");
        let profile = temp.path().join("profile");
        std::fs::create_dir(&profile).unwrap();
        let (dir, isolated) = library_dir(Some(profile.as_os_str()), temp.path(), never).unwrap();
        assert_eq!(dir, profile.canonicalize().unwrap());
        assert!(isolated);
    }

    #[test]
    fn missing_folder_is_rejected_and_not_created() {
        let temp = Scratch::new("temp-missing");
        let profile = temp.path().join("absent");
        assert!(library_dir(Some(profile.as_os_str()), temp.path(), never).is_err());
        assert!(!profile.exists());
    }

    #[test]
    fn temp_itself_and_outside_paths_are_rejected() {
        let temp = Scratch::new("temp-root");
        let outside = Scratch::new("outside");
        assert!(library_dir(Some(temp.path().as_os_str()), temp.path(), never).is_err());
        assert!(library_dir(Some(outside.path().as_os_str()), temp.path(), never).is_err());
        // A sibling of the scratch folder that cannot already exist, reached through `..`.
        let sibling = format!(
            "{}-escape",
            temp.path().file_name().unwrap().to_string_lossy()
        );
        let dotdot = temp.path().join("..").join(sibling);
        assert!(library_dir(Some(dotdot.as_os_str()), temp.path(), never).is_err());
        assert!(!dotdot.exists());
    }

    #[cfg(unix)]
    #[test]
    fn symlink_escaping_temp_is_rejected() {
        let temp = Scratch::new("temp-link");
        let outside = Scratch::new("link-target");
        let link = temp.path().join("profile");
        std::os::unix::fs::symlink(outside.path(), &link).unwrap();
        assert!(library_dir(Some(link.as_os_str()), temp.path(), never).is_err());
        assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
    }

    #[test]
    fn webview_store_id_is_stable_and_per_profile() {
        let a = webview_store_id(Path::new("/tmp/profile-a"));
        assert_eq!(a, webview_store_id(Path::new("/tmp/profile-a")));
        assert_ne!(a, webview_store_id(Path::new("/tmp/profile-b")));
    }
}
