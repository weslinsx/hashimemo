#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalNote {
    pub path: String,
    pub id: Option<String>,
    pub hash: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteNote {
    pub name: String,
    pub id: Option<String>,
    pub hash: String,
    pub etag: Option<String>,
    pub size: u64,
    pub last_modified: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BaselineEntry {
    pub id: String,
    pub hash: String,
    pub etag: Option<String>,
    pub remote_name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tombstone {
    pub id: String,
    pub hash: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenameAction {
    pub id: String,
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConflictAction {
    pub id: String,
    pub original_name: String,
    pub conflict_name: String,
}

#[derive(Clone, Debug, Default)]
pub struct SyncPlan {
    pub uploads: Vec<String>,
    pub downloads: Vec<String>,
    pub conflicts: Vec<ConflictAction>,
    pub deletes: Vec<String>,
    pub renames: Vec<RenameAction>,
    pub resurrect: Vec<String>,
    pub media_deferred: Vec<String>,
    pub errors: Vec<String>,
    pub stop: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DavEntry {
    pub href: String,
    pub etag: Option<String>,
    pub size: Option<u64>,
    pub is_directory: bool,
    pub last_modified: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoteError {
    Unauthorized,
    Status(u16),
    Io(String),
}

pub trait RemoteStore {
    fn propfind(&mut self, path: &str, depth: u32) -> Result<Vec<DavEntry>, RemoteError>;
    fn head(&mut self, path: &str) -> Result<Option<DavEntry>, RemoteError>;
    fn get(&mut self, path: &str) -> Result<Vec<u8>, RemoteError>;
    fn put(&mut self, path: &str, bytes: &[u8]) -> Result<Option<String>, RemoteError>;
    fn delete(&mut self, path: &str) -> Result<(), RemoteError>;
    fn mkcol(&mut self, path: &str) -> Result<(), RemoteError>;

    fn stat(&mut self, path: &str) -> Result<Option<DavEntry>, RemoteError> {
        let entry = match self.propfind(path, 0) {
            Ok(entries) => entries.into_iter().next(),
            Err(RemoteError::Status(404)) => return Ok(None),
            Err(error) => return Err(error),
        };
        match entry {
            Some(entry) if !entry.is_directory && entry.etag.is_none() => {
                Ok(self.head(path)?.or(Some(entry)))
            }
            other => Ok(other),
        }
    }
}
