use std::{
    fs,
    path::{Path, PathBuf},
};

use super::models::{DavEntry, RemoteError, RemoteStore};

pub const MAX_MEDIA_BYTES: u64 = 25 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum MediaError {
    InvalidName,
    NotFound,
    TooLarge(u64),
    Io(String),
    Remote(RemoteError),
}

pub fn ensure_media<R: RemoteStore>(
    remote: &mut R,
    notes_dir: &Path,
    name: &str,
) -> Result<PathBuf, MediaError> {
    let relative = sanitize(name)?;
    let target = notes_dir.join(&relative);
    let entry = remote
        .stat(name)
        .map_err(MediaError::Remote)?
        .ok_or(MediaError::NotFound)?;
    if entry.is_directory {
        return Err(MediaError::InvalidName);
    }
    if let Some(size) = entry.size {
        if size > MAX_MEDIA_BYTES {
            return Err(MediaError::TooLarge(size));
        }
    }
    if let Ok(local) = fs::metadata(&target) {
        if entry.size.map(|size| local.len() == size).unwrap_or(true) {
            return Ok(target);
        }
    }

    let bytes = remote.get(name).map_err(MediaError::Remote)?;
    if bytes.len() as u64 > MAX_MEDIA_BYTES {
        return Err(MediaError::TooLarge(bytes.len() as u64));
    }
    if let Some(size) = entry.size {
        if size != bytes.len() as u64 {
            return Err(MediaError::Io("tamanho divergente".into()));
        }
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|error| MediaError::Io(error.to_string()))?;
    }
    let tmp = target.with_file_name(format!(
        ".{}.tmp",
        target
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("media")
    ));
    fs::write(&tmp, &bytes).map_err(|error| MediaError::Io(error.to_string()))?;
    fs::rename(&tmp, &target).map_err(|error| MediaError::Io(error.to_string()))?;
    Ok(target)
}

fn sanitize(name: &str) -> Result<PathBuf, MediaError> {
    let trimmed = name.trim().trim_start_matches('/');
    if !trimmed.starts_with("media/") {
        return Err(MediaError::InvalidName);
    }
    let mut path = PathBuf::new();
    for segment in trimmed.split('/') {
        if segment.is_empty()
            || segment == "."
            || segment == ".."
            || segment.contains('\\')
            || segment.contains(':')
        {
            return Err(MediaError::InvalidName);
        }
        path.push(segment);
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, fs, path::PathBuf};

    use super::*;

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("hm-media-{}", uuid::Uuid::now_v7()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    struct FakeRemote {
        entry: Option<DavEntry>,
        bytes: Vec<u8>,
        get_calls: usize,
    }

    impl RemoteStore for FakeRemote {
        fn propfind(&mut self, _path: &str, _depth: u32) -> Result<Vec<DavEntry>, RemoteError> {
            Ok(self.entry.clone().into_iter().collect())
        }

        fn head(&mut self, _path: &str) -> Result<Option<DavEntry>, RemoteError> {
            Ok(self.entry.clone())
        }

        fn get(&mut self, _path: &str) -> Result<Vec<u8>, RemoteError> {
            self.get_calls += 1;
            Ok(self.bytes.clone())
        }

        fn put(&mut self, _path: &str, _bytes: &[u8]) -> Result<Option<String>, RemoteError> {
            Ok(None)
        }

        fn delete(&mut self, _path: &str) -> Result<(), RemoteError> {
            Ok(())
        }

        fn mkcol(&mut self, _path: &str) -> Result<(), RemoteError> {
            Ok(())
        }
    }

    fn remote(size: u64, bytes: &[u8]) -> FakeRemote {
        FakeRemote {
            entry: Some(DavEntry {
                href: "media/foto.png".into(),
                etag: Some("e1".into()),
                size: Some(size),
                is_directory: false,
                last_modified: Some("Fri, 04 Dec 2026 12:00:00 GMT".into()),
            }),
            bytes: bytes.to_vec(),
            get_calls: 0,
        }
    }

    #[test]
    fn downloads_once_then_uses_cache() {
        let dir = TestDir::new();
        let mut remote = remote(4, b"data");
        ensure_media(&mut remote, &dir.0, "media/foto.png").unwrap();
        assert_eq!(1, remote.get_calls);
        assert_eq!(b"data".to_vec(), fs::read(dir.0.join("media/foto.png")).unwrap());

        ensure_media(&mut remote, &dir.0, "media/foto.png").unwrap();
        assert_eq!(1, remote.get_calls);
    }

    #[test]
    fn refuses_over_limit_without_get() {
        let dir = TestDir::new();
        let mut remote = remote(MAX_MEDIA_BYTES + 1, b"x");
        assert_eq!(
            Err(MediaError::TooLarge(MAX_MEDIA_BYTES + 1)),
            ensure_media(&mut remote, &dir.0, "media/foto.png")
        );
        assert_eq!(0, remote.get_calls);
    }

    #[test]
    fn refuses_traversal_and_non_media() {
        let dir = TestDir::new();
        let mut remote = remote(4, b"data");
        assert_eq!(
            Err(MediaError::InvalidName),
            ensure_media(&mut remote, &dir.0, "media/../foto.png")
        );
        assert_eq!(
            Err(MediaError::InvalidName),
            ensure_media(&mut remote, &dir.0, "notas/foto.png")
        );
        assert_eq!(0, remote.get_calls);
    }

    #[test]
    fn missing_remote_keeps_local_file() {
        let dir = TestDir::new();
        fs::create_dir_all(dir.0.join("media")).unwrap();
        fs::write(dir.0.join("media/foto.png"), b"local").unwrap();
        let mut remote = FakeRemote {
            entry: None,
            bytes: Vec::new(),
            get_calls: 0,
        };
        assert_eq!(
            Err(MediaError::NotFound),
            ensure_media(&mut remote, &dir.0, "media/foto.png")
        );
        assert_eq!(b"local".to_vec(), fs::read(dir.0.join("media/foto.png")).unwrap());
        assert_eq!(0, remote.get_calls);
    }
}
