//! What in the data directories must be backed up and what can be rebuilt.
//!
//! Every file or directory the server keeps under `db_dir` or `media_path`
//! is listed here. A backup takes everything except the `Derivable` entries,
//! so an unlisted new file is backed up rather than silently lost; the tests
//! below fail until a new database is listed, and until any table added to the
//! search index is declared derivable. See docs/backup.md.

/// Where an entry lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataRoot {
    /// `db_dir`.
    Db,
    /// `media_path`.
    Media,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataClass {
    /// Cannot be recreated from anything else: back it up.
    Backup,
    /// Rebuilt from backed-up data: leave it out of backups.
    Derivable,
}

#[derive(Debug, Clone, Copy)]
pub struct DataEntry {
    pub root: DataRoot,
    /// File or directory name inside its root. A database's `-wal` and `-shm`
    /// files belong to it.
    pub name: &'static str,
    pub class: DataClass,
    pub contents: &'static str,
}

const fn entry(
    root: DataRoot,
    name: &'static str,
    class: DataClass,
    contents: &'static str,
) -> DataEntry {
    DataEntry {
        root,
        name,
        class,
        contents,
    }
}

use DataClass::{Backup, Derivable};
use DataRoot::{Db, Media};

pub const DATA_ENTRIES: &[DataEntry] = &[
    entry(
        Db,
        "user.db",
        Backup,
        "accounts, roles, devices, playlists, likes, settings, listening history, impressions, notifications, push registrations",
    ),
    entry(
        Db,
        "server.db",
        Backup,
        "bug reports and their attachments, report integrations, catalog events, job schedules and history, what's new batches",
    ),
    entry(
        Db,
        "catalog.db",
        Backup,
        "imported catalog metadata (its import source is not kept) plus local state: downloaded audio, availability, MusicBrainz ids, lyrics, embeddings, related artists, genres",
    ),
    entry(
        Db,
        "enrichment.db",
        Backup,
        "metadata fetched from MusicBrainz, Last.fm and others; rebuilding it takes weeks of rate-limited requests",
    ),
    entry(
        Db,
        "ingestion.db",
        Backup,
        "ingestion jobs, files and review queue",
    ),
    entry(
        Db,
        "ingestion_uploads",
        Backup,
        "files uploaded for ingestion",
    ),
    entry(
        Db,
        "download_queue.db",
        Backup,
        "users' download requests, their state and audit log",
    ),
    entry(
        Db,
        "cron_downloader.db",
        Backup,
        "the album worker's download history",
    ),
    entry(
        Db,
        "vapid_private_key.pem",
        Backup,
        "Web Push signing key; a new one invalidates every push subscription",
    ),
    entry(
        Db,
        "search.db",
        Derivable,
        "full-text index rebuilt from catalog.db, popularity recomputed from user.db",
    ),
    entry(
        Media,
        "audio",
        Backup,
        "downloaded and ingested audio, the only copy",
    ),
    entry(
        Media,
        "images",
        Backup,
        "catalog images, some of unknown origin",
    ),
];

/// Tables of search.db. All of them must be derivable: anything that is not
/// belongs in another database.
pub const SEARCH_DB_TABLES: &[&str] = &[
    "item_availability",
    "item_popularity",
    "proxy_available_rows",
    "search_index_mutations",
    "search_metadata",
];

/// The entry for `name` under `root`, if listed.
pub fn classify(root: DataRoot, name: &str) -> Option<&'static DataEntry> {
    DATA_ENTRIES
        .iter()
        .find(|entry| entry.root == root && entry.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppConfig, CliConfig, PushSettings};
    use crate::server::RequestsLoggingLevel;
    use std::path::{Path, PathBuf};
    use tempfile::TempDir;

    fn file_name(path: &Path) -> String {
        path.file_name().unwrap().to_string_lossy().into_owned()
    }

    #[test]
    fn every_database_and_directory_the_server_keeps_is_classified() {
        let db_dir = TempDir::new().unwrap();
        let cli = CliConfig {
            db_dir: Some(db_dir.path().to_path_buf()),
            media_path: Some(PathBuf::from("/media")),
            port: 3001,
            metrics_port: 9091,
            logging_level: RequestsLoggingLevel::Path,
            content_cache_age_sec: 60,
            frontend_dir_path: None,
            downloader_url: None,
            downloader_timeout_sec: 60,
            event_retention_days: 30,
            prune_interval_hours: 24,
        };
        let config = AppConfig::resolve(&cli, None).unwrap();
        let in_db_dir = [
            config.catalog_db_path(),
            config.user_db_path(),
            config.server_db_path(),
            config.download_queue_db_path(),
            config.search_db_path(),
            config.enrichment_db_path(),
            config.ingestion_db_path(),
            config.ingestion_temp_dir(),
            PushSettings::with_defaults(&config.db_dir).vapid_private_key_file,
            // Opened in server/bootstrap.rs for the album worker.
            config.db_dir.join("cron_downloader.db"),
        ];
        for path in in_db_dir {
            assert_eq!(path.parent(), Some(config.db_dir.as_path()));
            assert!(
                classify(DataRoot::Db, &file_name(&path)).is_some(),
                "{} is not classified in backup::classification",
                path.display()
            );
        }
        for name in ["audio", "images"] {
            assert!(classify(DataRoot::Media, name).is_some());
        }
        assert_eq!(
            classify(DataRoot::Db, "search.db").map(|entry| entry.class),
            Some(DataClass::Derivable)
        );
    }

    #[test]
    fn search_db_holds_only_derivable_tables() {
        let temp_dir = TempDir::new().unwrap();
        let path = temp_dir.path().join("search.db");
        let vault = crate::search::Fts5LevenshteinSearchVault::new_lazy(
            &path,
            &crate::backup::DbRegistry::new(),
        )
        .unwrap();
        drop(vault);
        let conn = rusqlite::Connection::open(&path).unwrap();
        // Full-text tables and their shadow tables are the index itself.
        let tables: Vec<String> = conn
            .prepare(
                "SELECT name FROM sqlite_master WHERE type = 'table'
                 AND name NOT LIKE 'sqlite_%' AND name NOT LIKE 'search_index%'",
            )
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        for table in &tables {
            assert!(
                SEARCH_DB_TABLES.contains(&table.as_str()),
                "search.db table {table} is not declared derivable: move non-derivable data \
                 to another database, or add it to SEARCH_DB_TABLES"
            );
        }
    }
}
