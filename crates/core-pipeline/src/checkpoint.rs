use std::path::Path;
use std::sync::Mutex;

use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};

const COMPLETED_TABLE: TableDefinition<&str, u64> = TableDefinition::new("completed_files");

/// Crash-safe ACID checkpoint store backed by pure-Rust `redb`.
/// Allows resuming million-file batch jobs without re-encoding completed items.
pub struct CheckpointStore {
    db: Database,
    write_lock: Mutex<()>,
}

impl CheckpointStore {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let db = Database::create(path)?;
        let write_txn = db.begin_write()?;
        {
            let _ = write_txn.open_table(COMPLETED_TABLE)?;
        }
        write_txn.commit()?;
        Ok(Self {
            db,
            write_lock: Mutex::new(()),
        })
    }

    pub fn is_completed(&self, key: &str) -> bool {
        let Ok(read_txn) = self.db.begin_read() else {
            return false;
        };
        let Ok(table) = read_txn.open_table(COMPLETED_TABLE) else {
            return false;
        };
        table.get(key).ok().flatten().is_some()
    }

    pub fn mark_completed(&self, key: &str, output_size: u64) -> anyhow::Result<()> {
        let _guard = self.write_lock.lock().unwrap();
        let write_txn = self.db.begin_write()?;
        {
            let mut table = write_txn.open_table(COMPLETED_TABLE)?;
            table.insert(key, output_size)?;
        }
        write_txn.commit()?;
        Ok(())
    }

    pub fn file_key(path: &Path, file_len: u64, mtime_secs: u64, preset_hash: &str) -> String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(path.to_string_lossy().as_bytes());
        hasher.update(&file_len.to_le_bytes());
        hasher.update(&mtime_secs.to_le_bytes());
        hasher.update(preset_hash.as_bytes());
        hasher.finalize().to_hex().to_string()
    }
}
