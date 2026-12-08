use crate::data::*;
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;

pub struct Db(pub Connection);
impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let mut c = Connection::open(path)?;
        c.busy_timeout(std::time::Duration::from_secs(4))?;
        c.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF;",
        )?;
        let version: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        ensure!(
            version <= 1,
            "La biblioteca requiere una versión más reciente"
        );
        if version == 0 {
            let tx = c.transaction()?;
            tx.execute_batch(include_str!("../migrations/001_library.sql"))?;
            tx.pragma_update(None, "user_version", 1)?;
            tx.commit()?;
        }
        Ok(Self(c))
    }
    pub fn settings(&self) -> Result<Settings> {
        let s: Option<String> = self
            .0
            .query_row(
                "SELECT value FROM settings WHERE key='preferences'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        Ok(match s {
            Some(s) => serde_json::from_str(&s)?,
            None => Settings::default(),
        })
    }
    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO settings VALUES ('preferences',?1)",
            [serde_json::to_string(s)?],
        )?;
        Ok(())
    }
    pub fn save(&self, card: &Card) -> Result<()> {
        save(&self.0, card)
    }
    pub fn card(&self, id: &str) -> Result<Option<Card>> {
        self.0
            .query_row("SELECT data FROM videos WHERE id=?", [id], |r| {
                r.get::<_, String>(0)
            })
            .optional()?
            .map(|s| Ok(serde_json::from_str(&s)?))
            .transpose()
    }
    pub fn progress(&self, id: &str) -> Result<f64> {
        Ok(self.0.query_row("SELECT CASE WHEN duration>0 AND position>=duration-2 THEN 0 ELSE position END FROM history WHERE video_id=?",[id],|r|r.get(0)).optional()?.unwrap_or(0.))
    }
    pub fn record(&self, card: &Card, pos: f64, duration: f64) -> Result<()> {
        let tx = self.0.unchecked_transaction()?;
        save(&tx, card)?;
        tx.execute(
            "INSERT OR REPLACE INTO history VALUES (?,?,?,unixepoch())",
            params![card.id, pos, duration],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn history(&self, partial: bool) -> Result<Vec<History>> {
        let mut stmt=self.0.prepare("SELECT data,position,duration FROM history JOIN videos ON videos.id=video_id WHERE NOT ? OR (position>2 AND position<duration-2) ORDER BY watched DESC")?;
        stmt.query_map([partial], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, f64>(1)?,
                r.get::<_, f64>(2)?,
            ))
        })?
        .map(|r| {
            let (s, pos, duration) = r?;
            Ok(History {
                card: serde_json::from_str(&s)?,
                pos,
                duration,
            })
        })
        .collect()
    }
    pub fn clear_history(&self, id: Option<&str>) -> Result<()> {
        self.0
            .execute("DELETE FROM history WHERE ?1 IS NULL OR video_id=?1", [id])?;
        Ok(())
    }
    pub fn search(&self, q: &str) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO searches VALUES (?,unixepoch())",
            [q],
        )?;
        Ok(())
    }
    pub fn searches(&self, q: &str) -> Result<Vec<String>> {
        Ok(self.0.prepare("SELECT query FROM searches WHERE instr(lower(query),lower(?))=1 ORDER BY searched DESC LIMIT 8")?.query_map([q],|r|r.get(0))?.collect::<rusqlite::Result<_>>()?)
    }
    pub fn subscribed(&self, id: &str) -> Result<bool> {
        Ok(self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM subscriptions WHERE channel_id=?)",
            [id],
            |r| r.get(0),
        )?)
    }
    pub fn subscribe(&self, c: &Channel, on: bool) -> Result<()> {
        ensure!(valid_id(&c.id), "Canal no válido");
        if on {
            let tx = self.0.unchecked_transaction()?;
            subscribe(&tx, &c.id, &c.name, &c.avatar)?;
            tx.commit()?;
        } else {
            self.0
                .execute("DELETE FROM subscriptions WHERE channel_id=?", [&c.id])?;
        }
        Ok(())
    }
    pub fn channels(&self) -> Result<Vec<(String, String)>> {
        Ok(self
            .0
            .prepare(
                "SELECT id,name FROM channels JOIN subscriptions ON id=channel_id ORDER BY name",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn lists(&self) -> Result<Vec<List>> {
        Ok(self.0.prepare("SELECT p.id,p.name,coalesce(system,''),count(i.video_id),remote_id FROM playlists p LEFT JOIN playlist_items i ON i.playlist_id=p.id GROUP BY p.id ORDER BY p.id")?
            .query_map([],|r|Ok(List{id:r.get(0)?,name:r.get(1)?,system:r.get(2)?,count:r.get(3)?,remote:r.get(4)?}))?.collect::<rusqlite::Result<_>>()?)
    }
    pub fn create_list(&self, name: &str, remote: Option<&str>) -> Result<i64> {
        ensure!(!name.trim().is_empty(), "Ingresá un nombre");
        self.0.execute(
            "INSERT INTO playlists(name,remote_id) VALUES (?,?)",
            params![name.trim(), remote],
        )?;
        Ok(self.0.last_insert_rowid())
    }
    pub fn list(&self, id: i64) -> Result<Vec<Card>> {
        self.0.prepare("SELECT data FROM playlist_items JOIN videos ON videos.id=video_id WHERE playlist_id=? ORDER BY position")?
            .query_map([id],|r|r.get::<_,String>(0))?.map(|r|Ok(serde_json::from_str(&r?)?)).collect()
    }
    pub fn contains(&self, id: i64, video: &str) -> Result<bool> {
        Ok(self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM playlist_items WHERE playlist_id=? AND video_id=?)",
            params![id, video],
            |r| r.get(0),
        )?)
    }
    pub fn in_list(&self, id: i64, card: &Card, on: bool) -> Result<()> {
        let tx = self.0.unchecked_transaction()?;
        save(&tx, card)?;
        if on {
            tx.execute("INSERT OR IGNORE INTO playlist_items SELECT ?1,?2,coalesce(max(position),0)+1 FROM playlist_items WHERE playlist_id=?1",params![id,card.id])?;
        } else {
            tx.execute(
                "DELETE FROM playlist_items WHERE playlist_id=? AND video_id=?",
                params![id, card.id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn export(&self, path: &Path) -> Result<()> {
        ensure!(
            !path.exists(),
            "El destino ya existe; elegí un archivo nuevo"
        );
        self.0.backup("main", path, None)?;
        Ok(())
    }
    pub fn restore(&mut self, path: &Path) -> Result<()> {
        let src = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        ensure!(
            src.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))? == "ok",
            "Copia dañada"
        );
        ensure!(
            src.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? == 1,
            "Versión de copia incompatible"
        );
        // Copiamos filas a nuestro esquema; nunca se importan disparadores ni SQL externo.
        self.0.execute(
            "ATTACH DATABASE ? AS imported",
            [path.to_str().context("Ruta no válida")?],
        )?;
        let copy = (|| -> Result<()> {
            let tx = self.0.transaction()?;
            for table in [
                "playlist_items",
                "history",
                "downloads",
                "subscriptions",
                "playlists",
                "videos",
                "channels",
                "comments_cache",
                "searches",
                "settings",
            ] {
                tx.execute(&format!("DELETE FROM main.{table}"), [])?;
            }
            for table in [
                "channels",
                "videos",
                "playlists",
                "subscriptions",
                "history",
                "playlist_items",
                "downloads",
                "comments_cache",
                "searches",
                "settings",
            ] {
                let kind: String = tx.query_row(
                    "SELECT type FROM imported.sqlite_schema WHERE name=?",
                    [table],
                    |r| r.get(0),
                )?;
                ensure!(kind == "table", "La copia no contiene la tabla {table}");
                tx.execute(
                    &format!("INSERT INTO main.{table} SELECT * FROM imported.{table}"),
                    [],
                )?;
            }
            tx.execute(
                "UPDATE downloads SET state='paused' WHERE state IN ('running','queued')",
                [],
            )?;
            tx.commit()?;
            Ok(())
        })();
        self.0.execute_batch("DETACH DATABASE imported")?;
        copy
    }
    pub fn import_channels(&mut self, path: &Path) -> Result<usize> {
        let bytes = std::fs::read(path)?;
        let bytes = if bytes.starts_with(b"PK\x03\x04") {
            use std::io::Read;
            let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
            let name = zip
                .file_names()
                .find(|n| n.ends_with("subscriptions.csv") || n.ends_with("suscripciones.csv"))
                .context("El ZIP no contiene el CSV de suscripciones")?
                .to_owned();
            let mut b = Vec::new();
            zip.by_name(&name)?.take(16 << 20).read_to_end(&mut b)?;
            b
        } else {
            bytes
        };
        let rows = import_rows(&bytes)?;
        ensure!(
            !rows.is_empty(),
            "No se encontraron suscripciones de FreeTube, NewPipe ni Takeout"
        );
        let tx = self.0.transaction()?;
        for (id, name) in &rows {
            subscribe(&tx, id, name, "")?;
        }
        tx.commit()?;
        Ok(rows.len())
    }
}
fn save(c: &Connection, v: &Card) -> Result<()> {
    c.execute(
        "INSERT INTO videos VALUES (?,?) ON CONFLICT(id) DO UPDATE SET data=excluded.data",
        params![v.id, serde_json::to_string(v)?],
    )?;
    Ok(())
}
fn subscribe(c: &Connection, id: &str, name: &str, avatar: &str) -> Result<()> {
    c.execute("INSERT INTO channels VALUES (?,?,?) ON CONFLICT(id) DO UPDATE SET name=excluded.name,avatar=CASE WHEN excluded.avatar='' THEN channels.avatar ELSE excluded.avatar END",params![id,name,avatar])?;
    c.execute(
        "INSERT OR IGNORE INTO subscriptions(channel_id) VALUES (?)",
        [id],
    )?;
    Ok(())
}
fn import_rows(b: &[u8]) -> Result<Vec<(String, String)>> {
    use serde_json::Value;
    let mut rows = std::collections::BTreeMap::new();
    let mut add = |id: &str, n: &str| {
        let id = id.trim_end_matches('/').rsplit('/').next().unwrap_or(id);
        if id.starts_with("UC") && id.len() == 24 && valid_id(id) {
            rows.insert(id.to_string(), n.to_string());
        }
    };
    let text = std::str::from_utf8(b)?
        .trim_start_matches('\u{feff}')
        .trim();
    if text.starts_with(['[', '{']) {
        fn visit(v: &Value, add: &mut impl FnMut(&str, &str)) {
            match v {
                Value::Array(a) => a.iter().for_each(|v| visit(v, add)),
                Value::Object(m) => {
                    if let Some(id) = ["channelId", "url", "id"]
                        .iter()
                        .find_map(|k| m.get(*k).and_then(Value::as_str))
                    {
                        add(
                            id,
                            m.get("name")
                                .or(m.get("title"))
                                .and_then(Value::as_str)
                                .unwrap_or(id),
                        );
                    }
                    for v in m.values() {
                        if v.is_array() || v.is_object() {
                            visit(v, add);
                        }
                    }
                }
                _ => {}
            }
        }
        for v in serde_json::Deserializer::from_str(text).into_iter::<Value>() {
            visit(&v?, &mut add);
        }
    } else {
        for r in csv::Reader::from_reader(text.as_bytes()).records() {
            let r = r?;
            add(r.get(0).unwrap_or(""), r.get(2).unwrap_or(""));
        }
    }
    Ok(rows.into_iter().collect())
}
