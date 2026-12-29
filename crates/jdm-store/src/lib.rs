//! JDM persistent store: SQLite via rusqlite (bundled SQLite, no system DLL).
//! One crash-safe database file instead of scattered state files.

use jdm_core::{Category, DownloadId, DownloadItem, DownloadStatus};
use rusqlite::{params, Connection};
use std::path::Path;

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        let conn = Connection::open(path)?;
        let store = Self { conn };
        store.migrate()?;
        Ok(store)
    }

    pub fn open_in_memory() -> rusqlite::Result<Self> {
        let conn = Connection::open_in_memory()?;
        let store = Self { conn };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> rusqlite::Result<()> {
        self.conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS categories(
               id INTEGER PRIMARY KEY, name TEXT UNIQUE NOT NULL,
               folder TEXT NOT NULL, extensions TEXT NOT NULL DEFAULT '');
             CREATE TABLE IF NOT EXISTS downloads(
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               url TEXT NOT NULL, file_name TEXT NOT NULL, folder TEXT NOT NULL,
               category TEXT NOT NULL DEFAULT 'General',
               size INTEGER, downloaded INTEGER NOT NULL DEFAULT 0,
               status TEXT NOT NULL DEFAULT 'Queued',
               connections INTEGER NOT NULL DEFAULT 8,
               resumable INTEGER NOT NULL DEFAULT 0,
               description TEXT NOT NULL DEFAULT '',
               last_try_unix INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )?;
        for cat in Category::defaults() {
            self.conn.execute(
                "INSERT OR IGNORE INTO categories(id,name,folder,extensions) VALUES(?1,?2,?3,?4)",
                params![cat.id, cat.name, cat.folder, cat.extensions.join(",")],
            )?;
        }
        Ok(())
    }

    pub fn insert_download(&self, item: &DownloadItem) -> rusqlite::Result<DownloadId> {
        self.conn.execute(
            "INSERT INTO downloads(url,file_name,folder,category,size,downloaded,status,connections,resumable,description,last_try_unix)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![
                item.url, item.file_name, item.folder, item.category,
                item.size.map(|s| s as i64), item.downloaded as i64,
                item.status.as_str(), item.connections as i64,
                item.resumable as i64, item.description, item.last_try_unix
            ],
        )?;
        Ok(DownloadId(self.conn.last_insert_rowid()))
    }

    pub fn update_progress(
        &self,
        id: DownloadId,
        downloaded: u64,
        status: DownloadStatus,
    ) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE downloads SET downloaded=?1, status=?2 WHERE id=?3",
            params![downloaded as i64, status.as_str(), id.0],
        )?;
        Ok(())
    }

    pub fn update_probe(
        &self,
        id: DownloadId,
        size: Option<u64>,
        resumable: bool,
    ) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE downloads SET size=?1, resumable=?2 WHERE id=?3",
            params![size.map(|s| s as i64), resumable as i64, id.0],
        )?;
        Ok(())
    }

    pub fn delete_download(&self, id: DownloadId) -> rusqlite::Result<bool> {
        Ok(self
            .conn
            .execute("DELETE FROM downloads WHERE id=?1", params![id.0])?
            > 0)
    }

    pub fn list_downloads(&self) -> rusqlite::Result<Vec<DownloadItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,url,file_name,folder,category,size,downloaded,status,connections,resumable,description,last_try_unix
             FROM downloads ORDER BY id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(DownloadItem {
                id: DownloadId(r.get(0)?),
                url: r.get(1)?,
                file_name: r.get(2)?,
                folder: r.get(3)?,
                category: r.get(4)?,
                size: r.get::<_, Option<i64>>(5)?.map(|s| s as u64),
                downloaded: r.get::<_, i64>(6)? as u64,
                status: DownloadStatus::from_str_lossy(&r.get::<_, String>(7)?),
                connections: r.get::<_, i64>(8)? as u32,
                resumable: r.get::<_, i64>(9)? != 0,
                description: r.get(10)?,
                last_try_unix: r.get(11)?,
            })
        })?;
        rows.collect()
    }

    pub fn list_categories(&self) -> rusqlite::Result<Vec<Category>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id,name,folder,extensions FROM categories ORDER BY id")?;
        let rows = stmt.query_map([], |r| {
            let ext: String = r.get(3)?;
            Ok(Category {
                id: r.get(0)?,
                name: r.get(1)?,
                folder: r.get(2)?,
                extensions: if ext.is_empty() {
                    Vec::new()
                } else {
                    ext.split(',').map(|s| s.to_string()).collect()
                },
            })
        })?;
        rows.collect()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> rusqlite::Result<Option<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT value FROM settings WHERE key=?1")?;
        let mut rows = stmt.query(params![key])?;
        match rows.next()? {
            Some(row) => Ok(Some(row.get(0)?)),
            None => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crud_roundtrip() {
        let store = Store::open_in_memory().unwrap();
        let mut item = DownloadItem::new("http://h/movie.mp4", "movie.mp4", "Downloads/Video");
        item.size = Some(1000);
        let id = store.insert_download(&item).unwrap();
        assert!(id.0 > 0);
        store
            .update_progress(id, 500, DownloadStatus::Downloading)
            .unwrap();
        store.update_probe(id, Some(1000), true).unwrap();
        let list = store.list_downloads().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].downloaded, 500);
        assert_eq!(list[0].status, DownloadStatus::Downloading);
        assert_eq!(list[0].category, "Video");
        assert!(list[0].resumable);
        assert!(store.delete_download(id).unwrap());
        assert!(store.list_downloads().unwrap().is_empty());
        assert!(!store.delete_download(id).unwrap());
    }

    #[test]
    fn categories_seeded_and_settings() {
        let store = Store::open_in_memory().unwrap();
        let cats = store.list_categories().unwrap();
        assert_eq!(cats.len(), 6);
        assert_eq!(cats[0].name, "General");
        assert!(cats
            .iter()
            .any(|c| c.name == "Video" && c.extensions.contains(&"mp4".to_string())));
        assert_eq!(store.get_setting("connections").unwrap(), None);
        store.set_setting("connections", "8").unwrap();
        store.set_setting("connections", "16").unwrap();
        assert_eq!(
            store.get_setting("connections").unwrap().as_deref(),
            Some("16")
        );
    }

    #[test]
    fn file_store_persists() {
        let dir = std::env::temp_dir().join(format!("jdm-store-test-{}", std::process::id()));
        let path = dir.join("jdm.db");
        let _ = std::fs::remove_dir_all(&dir);
        {
            let store = Store::open(&path).unwrap();
            store
                .insert_download(&DownloadItem::new("http://h/a.zip", "a.zip", "."))
                .unwrap();
        }
        let store = Store::open(&path).unwrap();
        assert_eq!(store.list_downloads().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
