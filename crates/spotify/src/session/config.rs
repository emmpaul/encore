//! The Client ID, stored in `config.toml` in the platform configuration directory.
//!
//! The file holds nothing secret: credentials go to the system keyring.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use encore_core::shared::Error;
use serde::{Deserialize, Serialize};

const FILE_NAME: &str = "config.toml";

#[derive(Debug, Default, Serialize, Deserialize)]
struct Contents {
    client_id: Option<String>,
}

/// The configuration file, at a known path.
#[derive(Debug, Clone)]
pub(crate) struct ConfigFile {
    path: PathBuf,
}

impl ConfigFile {
    /// `config.toml` in `directory`.
    pub(crate) fn in_directory(directory: &Path) -> Self {
        Self {
            path: directory.join(FILE_NAME),
        }
    }

    /// `config.toml` in the platform configuration directory for Encore
    /// (`~/.config/encore/` on Linux), or `None` when the platform reports no home directory.
    pub(crate) fn in_default_directory() -> Option<Self> {
        ProjectDirs::from("", "", "encore").map(|dirs| Self::in_directory(dirs.config_dir()))
    }

    #[cfg(test)]
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// The stored Client ID; `None` when the file or the entry does not exist.
    pub(crate) fn load_client_id(&self) -> Result<Option<String>, Error> {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(Error::Other),
        };
        let contents: Contents = toml::from_str(&text).map_err(|_| Error::Other)?;
        Ok(contents.client_id)
    }

    /// Stores `client_id`, creating the directory if needed. The file is written beside
    /// its final name and then renamed, so a failed write leaves the previous file intact.
    pub(crate) fn save_client_id(&self, client_id: &str) -> Result<(), Error> {
        let contents = Contents {
            client_id: Some(client_id.to_owned()),
        };
        let text = toml::to_string(&contents).map_err(|_| Error::Other)?;
        if let Some(directory) = self.path.parent() {
            std::fs::create_dir_all(directory).map_err(|_| Error::Other)?;
        }
        let partial = self.path.with_extension("toml.partial");
        std::fs::write(&partial, text).map_err(|_| Error::Other)?;
        std::fs::rename(&partial, &self.path).map_err(|_| Error::Other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use encore_core::shared::Error;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A fresh directory under the system temporary directory, removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let name = format!(
                "encore-spotify-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let path = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn missing_file_means_no_client_id() {
        let dir = TempDir::new();
        let file = ConfigFile::in_directory(&dir.0);

        assert_eq!(file.load_client_id(), Ok(None));
    }

    #[test]
    fn missing_directory_means_no_client_id() {
        let dir = TempDir::new();
        let file = ConfigFile::in_directory(&dir.0.join("not-created"));

        assert_eq!(file.load_client_id(), Ok(None));
    }

    #[test]
    fn save_then_load_gives_the_client_id_back() {
        let dir = TempDir::new();
        let file = ConfigFile::in_directory(&dir.0);

        file.save_client_id("abc123").unwrap();

        assert_eq!(file.load_client_id(), Ok(Some("abc123".to_owned())));
        assert!(dir.0.join("config.toml").is_file());
    }

    #[test]
    fn save_creates_the_directory() {
        let dir = TempDir::new();
        let nested = dir.0.join("encore");
        let file = ConfigFile::in_directory(&nested);

        file.save_client_id("abc123").unwrap();

        assert_eq!(
            ConfigFile::in_directory(&nested).load_client_id(),
            Ok(Some("abc123".to_owned()))
        );
    }

    #[test]
    fn save_replaces_the_previous_client_id() {
        let dir = TempDir::new();
        let file = ConfigFile::in_directory(&dir.0);

        file.save_client_id("first").unwrap();
        file.save_client_id("second").unwrap();

        assert_eq!(file.load_client_id(), Ok(Some("second".to_owned())));
    }

    #[test]
    fn file_holds_the_client_id_and_no_token() {
        let dir = TempDir::new();
        let file = ConfigFile::in_directory(&dir.0);

        file.save_client_id("abc123").unwrap();

        let content = std::fs::read_to_string(dir.0.join("config.toml")).unwrap();
        let table: toml::Table = content.parse().unwrap();
        let keys: Vec<&str> = table.keys().map(String::as_str).collect();
        assert_eq!(keys, ["client_id"]);
        assert!(!content.to_lowercase().contains("token"), "{content}");
    }

    #[test]
    fn unreadable_content_is_an_error() {
        let dir = TempDir::new();
        std::fs::write(dir.0.join("config.toml"), "client_id = [not toml").unwrap();

        let file = ConfigFile::in_directory(&dir.0);

        assert_eq!(file.load_client_id(), Err(Error::Other));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn default_location_is_the_encore_config_directory() {
        let file = ConfigFile::in_default_directory().unwrap();

        assert!(
            file.path().ends_with("encore/config.toml"),
            "{}",
            file.path().display()
        );
    }
}
