use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;

use crate::{OwnerData, Store, StoreError, TextWatch, from_json, to_json};

/// Store that keeps the JSON in a file. Saves replace it through a sibling
/// temporary file so a failed write leaves the saved records intact.
#[derive(Debug)]
pub struct FileStore {
    path: PathBuf,
    watch: TextWatch,
}

impl FileStore {
    /// Uses this path for records. The parent folder is created on save.
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            watch: TextWatch::default(),
        }
    }
}

impl Store for FileStore {
    fn load(&self) -> Result<Option<OwnerData>, StoreError> {
        self.read()?.as_deref().map(from_json).transpose()
    }

    fn save(&self, data: &OwnerData) -> Result<(), StoreError> {
        self.save_json(data, &to_json(data)?)
    }

    fn records_token(&self) -> Option<u64> {
        let text = self.read().ok()?;
        Some(self.watch.read(text.as_deref()))
    }

    fn saved_token(&self) -> Option<u64> {
        self.watch.saved()
    }

    fn save_json(&self, _data: &OwnerData, text: &str) -> Result<(), StoreError> {
        if let Some(parent) = self
            .path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
        {
            fs::create_dir_all(parent).map_err(backend_error)?;
        }
        let mut temporary = self.path.as_os_str().to_os_string();
        temporary.push(".tmp");
        let temporary = PathBuf::from(temporary);
        let saved = (|| {
            let mut file = fs::File::create(&temporary)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temporary, &self.path)
        })();
        if saved.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        saved.map_err(backend_error)?;
        self.watch.wrote(text);
        Ok(())
    }
}

impl FileStore {
    fn read(&self) -> Result<Option<String>, StoreError> {
        match fs::read_to_string(&self.path) {
            Ok(text) => Ok(Some(text)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(backend_error(error)),
        }
    }
}

fn backend_error(error: io::Error) -> StoreError {
    StoreError::Backend(error.to_string())
}
