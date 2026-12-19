use crate::{
    auth::Grant,
    privacy::{Capture, classify},
};
use anyhow::{Result, ensure};
use image::{DynamicImage, ImageFormat, ImageReader};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, io::Cursor, sync::Arc, time::SystemTime};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
use zeroize::Zeroizing;

pub const MIB: usize = 1024 * 1024;
#[cfg(target_os = "macos")]
pub const MAX_RECORDING: usize = 96 * MIB;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Format {
    #[default]
    Png,
    Gif,
    Mp4,
    Ocr,
}
impl Format {
    pub fn label(self) -> &'static str {
        match self {
            Self::Png => "Image",
            Self::Gif => "GIF",
            Self::Mp4 => "Vidéo",
            Self::Ocr => "Texte",
        }
    }
}

pub const MAX_IMAGE: usize = 32 * MIB;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub enabled: bool,
    pub paused: bool,
    pub texts: bool,
    pub images: bool,
    pub days: u32,
    pub count: u32,
    pub disk_mb: u32,
    /// Legacy light/dark choice, used while `theme` is unset.
    pub dark: Option<bool>,
    /// Name of the chosen theme; none follows the system.
    pub theme: Option<String>,
    /// Themes created or imported by the user.
    pub themes: Vec<crate::theme::Theme>,
    pub thumbnails: bool,
    pub shortcut: usize,
    pub screen_mode: Format,
    pub direct_paste: bool,
    pub detect_markers: bool,
    pub recognize_secrets: bool,
    pub show_masked: bool,
    pub excluded_apps: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            paused: false,
            texts: true,
            images: true,
            days: 7,
            count: 500,
            disk_mb: 250,
            dark: None,
            theme: None,
            themes: Vec::new(),
            thumbnails: true,
            shortcut: 0,
            screen_mode: Format::Png,
            direct_paste: cfg!(target_os = "macos"),
            detect_markers: true,
            recognize_secrets: true,
            show_masked: true,
            excluded_apps: Vec::new(),
        }
    }
}

impl Settings {
    pub fn recording(&self) -> bool {
        self.enabled && !self.paused && (self.texts || self.images)
    }
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

pub fn normalize(s: &str) -> String {
    s.nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

#[derive(Debug, PartialEq)]
pub enum Clip {
    Text(String),
    Image(Vec<u8>),
    #[cfg(target_os = "macos")]
    Motion {
        format: Format,
        bytes: Vec<u8>,
        thumb: Vec<u8>,
    },
}

pub fn png(img: &DynamicImage) -> Result<Vec<u8>> {
    let mut buffer = Cursor::new(Vec::new());
    img.write_to(&mut buffer, ImageFormat::Png)?;
    Ok(buffer.into_inner())
}

pub fn decode(bytes: &[u8]) -> Result<DynamicImage> {
    ensure!(bytes.len() <= MAX_IMAGE, "Image trop grande");
    let (w, h) = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()?
        .into_dimensions()?;
    ensure!(
        w <= 16384 && h <= 16384 && u64::from(w) * u64::from(h) <= 24_000_000,
        "Dimensions trop grandes"
    );
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(192 * MIB as u64);
    reader.limits(limits);
    Ok(reader.decode()?)
}

pub struct Entry {
    pub id: i64,
    pub date: i64,
    pub pinned: bool,
    pub title: String,
    pub search: String,
    pub source: String,
    pub secret: Option<String>,
    pub thumb: Option<Vec<u8>>,
    pub format: Format,
    pub size: usize,
}

fn media_format(v: u8) -> Format {
    match v {
        1 => Format::Gif,
        2 => Format::Mp4,
        _ => Format::Png,
    }
}
pub struct History(Connection);

impl History {
    pub fn memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    #[cfg(target_os = "macos")]
    pub fn encrypted(path: &std::path::Path, key: &[u8]) -> Result<Self> {
        ensure!(key.len() == 32, "Clé invalide");
        let db = Connection::open(path)?;
        let hex = key.iter().map(|b| format!("{b:02x}")).collect::<String>();
        db.pragma_update(None, "key", format!("x'{hex}'"))?;
        // Never persist anything if SQLite was built without SQLCipher.
        let _: String = db.query_row("PRAGMA cipher_version", [], |row| row.get(0))?;
        Self::init(db)
    }

    fn init(mut db: Connection) -> Result<Self> {
        db.execute_batch(
            "PRAGMA temp_store=MEMORY;
            PRAGMA secure_delete=ON;
            CREATE TABLE IF NOT EXISTS clips (
                id INTEGER PRIMARY KEY AUTOINCREMENT, digest BLOB UNIQUE NOT NULL,
                date INTEGER NOT NULL, pinned INTEGER DEFAULT 0, title TEXT NOT NULL,
                thumb BLOB, data BLOB NOT NULL
            );",
        )?;
        // Migrate old encrypted databases in place. No plaintext export.
        if db.pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0))? == 0 {
            let tx = db.transaction()?;
            tx.execute_batch(
                "ALTER TABLE clips ADD COLUMN secret TEXT;
                ALTER TABLE clips ADD COLUMN source TEXT NOT NULL DEFAULT 'Source inconnue';
                PRAGMA user_version=1;",
            )?;
            tx.commit()?;
        }
        if db.pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0))? == 1 {
            let tx = db.transaction()?;
            tx.execute_batch(
                "ALTER TABLE clips ADD COLUMN format INTEGER NOT NULL DEFAULT 0;
                              PRAGMA user_version=2;",
            )?;
            tx.commit()?;
        }
        Ok(Self(db))
    }

    #[cfg(test)]
    pub fn add(&mut self, clip: Clip, s: &Settings) -> Result<()> {
        self.capture(clip.into(), s)
    }

    pub fn capture(&mut self, capture: Capture, s: &Settings) -> Result<()> {
        if capture.source.excluded(s) {
            return Ok(());
        }
        let source = capture.source.label();
        let kind = match &capture.clip {
            Clip::Text(text) => classify(text, capture.marked, s),
            _ => None,
        };
        if kind.is_some() && !s.show_masked {
            return Ok(());
        }
        let (title, thumb, data, format) = match capture.clip {
            #[cfg(target_os = "macos")]
            Clip::Motion {
                format,
                bytes,
                thumb,
            } => {
                ensure!(
                    format != Format::Png && !bytes.is_empty() && bytes.len() <= MAX_RECORDING,
                    "Enregistrement invalide"
                );
                let title = format!(
                    "{} · {:.1} Mio",
                    format.label(),
                    bytes.len() as f32 / MIB as f32
                );
                (title, Some(thumb), bytes, format)
            }
            Clip::Text(t) => {
                ensure!(!t.is_empty() && t.len() <= MIB, "Taille du texte invalide");
                (
                    if kind.is_some() {
                        "***".into()
                    } else {
                        t.chars()
                            .take(180)
                            .collect::<String>()
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ")
                    },
                    None,
                    t.into_bytes(),
                    Format::Png,
                )
            }
            Clip::Image(bytes) => {
                let img = decode(&bytes)?;
                let data = png(&img)?;
                ensure!(data.len() <= MAX_IMAGE, "Image trop grande");
                (
                    format!("Image · {} × {}", img.width(), img.height()),
                    Some(png(&img.thumbnail(112, 84))?),
                    data,
                    Format::Png,
                )
            }
        };
        let hash = Sha256::new()
            .chain_update([thumb.is_some() as u8 + format as u8])
            .chain_update(&data)
            .finalize();
        let tx = self.0.transaction()?;
        tx.execute(
            "INSERT INTO clips(digest,date,title,thumb,data,secret,source,format) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
            ON CONFLICT(digest) DO UPDATE SET date=excluded.date, id=excluded.id,
            secret=coalesce(excluded.secret,clips.secret), source=excluded.source,
            title=CASE WHEN clips.secret IS NOT NULL THEN '***' ELSE excluded.title END",
            params![&hash[..], now(), title, thumb, data,kind,source,format as u8],
        )?;
        prune(&tx, s)?;
        tx.commit()?;
        Ok(())
    }

    // Existing protections are sticky: disabling detection cannot unlock earlier secrets.
    pub fn protect_existing(&mut self, s: &Settings) -> Result<()> {
        if !s.recognize_secrets {
            return Ok(());
        }
        let tx = self.0.transaction()?;
        let mut updates = Vec::new();
        {
            let mut query = tx.prepare(
                "SELECT id, CAST(data AS TEXT) FROM clips WHERE thumb IS NULL AND secret IS NULL",
            )?;
            let mut rows = query.query([])?;
            while let Some(row) = rows.next()? {
                if let Some(kind) = classify(row.get_ref(1)?.as_str()?, false, s) {
                    updates.push((row.get::<_, i64>(0)?, kind));
                }
            }
        }
        for (id, kind) in updates {
            tx.execute(
                "UPDATE clips SET secret=?1,title='***' WHERE id=?2",
                params![kind, id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn unlock(&self, grant: &Grant) -> Result<Zeroizing<String>> {
        ensure!(grant.valid(), "Authentification expirée");
        let text=self.0.query_row("SELECT CAST(data AS TEXT) FROM clips WHERE id=? AND secret IS NOT NULL AND thumb IS NULL",
            [grant.id()],|r|r.get::<_,String>(0))?;
        Ok(Zeroizing::new(text))
    }

    pub fn prune(&self, s: &Settings) -> Result<usize> {
        prune(&self.0, s)
    }
    pub fn list(&self) -> Result<Vec<Arc<Entry>>> {
        self.refresh(&[])
    }

    // IDs are immutable for the life of a copy. Only a pin can change in place.
    // Reuse existing previews instead of decrypting every text on every copy.
    pub fn refresh(&self, previous: &[Arc<Entry>]) -> Result<Vec<Arc<Entry>>> {
        let cached: HashMap<_, _> = previous.iter().map(|e| ((e.id, e.pinned), e)).collect();
        let mut order = self
            .0
            .prepare("SELECT id,pinned FROM clips ORDER BY pinned DESC,id DESC")?;
        let mut detail = self.0.prepare(
            "SELECT date,title,thumb,length(data),
            CASE WHEN thumb IS NULL AND secret IS NULL THEN CAST(data AS TEXT) ELSE title END,source,secret,format
            FROM clips WHERE id=?",
        )?;
        let rows = order.query_map([], |r| {
            let (id, pinned) = (r.get(0)?, r.get(1)?);
            if let Some(entry) = cached.get(&(id, pinned)) {
                return Ok(Arc::clone(entry));
            }
            detail.query_row([id], |row| {
                let text: String = row.get(4)?;
                let source: String = row.get(5)?;
                let secret: Option<String> = row.get(6)?;
                let search = normalize(&format!(
                    "{} {} {}",
                    text,
                    source,
                    secret.as_deref().unwrap_or_default()
                ));
                Ok(Arc::new(Entry {
                    id,
                    pinned,
                    date: row.get(0)?,
                    title: row.get(1)?,
                    thumb: row.get(2)?,
                    size: row.get(3)?,
                    format: media_format(row.get(7)?),
                    source,
                    secret,
                    search,
                }))
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get(&self, id: i64) -> Result<Clip> {
        let mut query = self
            .0
            .prepare("SELECT thumb,data,format FROM clips WHERE id=? AND secret IS NULL")?;
        let mut rows = query.query([id])?;
        let row = rows
            .next()?
            .ok_or_else(|| anyhow::anyhow!("Copie inaccessible"))?;
        let data: Vec<u8> = row.get(1)?;
        #[cfg(target_os = "macos")]
        {
            let format = media_format(row.get(2)?);
            if format != Format::Png {
                return Ok(Clip::Motion {
                    format,
                    bytes: data,
                    thumb: row.get(0)?,
                });
            }
        }
        Ok(if row.get_ref(0)? != rusqlite::types::ValueRef::Null {
            Clip::Image(data)
        } else {
            Clip::Text(String::from_utf8(data)?)
        })
    }
    pub fn pin(&self, id: i64) -> Result<()> {
        self.0
            .execute("UPDATE clips SET pinned=NOT pinned WHERE id=?", [id])?;
        Ok(())
    }
    pub fn remove(&self, id: Option<i64>) -> Result<()> {
        self.0
            .execute("DELETE FROM clips WHERE ?1 IS NULL OR id=?1", [id])?;
        Ok(())
    }
}

// Pinned items survive expiry, but still count toward hard storage limits.
fn prune(db: &Connection, s: &Settings) -> Result<usize> {
    let expired = db.execute(
        "DELETE FROM clips WHERE pinned=0 AND date<?",
        [now() - i64::from(s.days) * 86400],
    )?;
    let excess = db.execute(
        "DELETE FROM clips WHERE id IN (
        SELECT id FROM (SELECT id,
            row_number() OVER recent AS n,
            sum(length(data) + coalesce(length(thumb),0)) OVER recent AS bytes
            FROM clips WINDOW recent AS (ORDER BY pinned DESC,id DESC))
        WHERE n>?1 OR bytes>?2)",
        params![s.count, i64::from(s.disk_mb) * MIB as i64],
    )?;
    Ok(expired + excess)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "macos")]
    #[test]
    fn old_preferences_enable_paste_and_honor_opt_out() -> Result<()> {
        let mut settings: Settings = serde_json::from_str(r#"{"enabled":true,"days":14}"#)?;
        assert!(settings.direct_paste);
        assert!(settings.detect_markers && settings.recognize_secrets && settings.show_masked);
        assert!(settings.excluded_apps.is_empty());
        assert_eq!(settings.days, 14);
        settings.direct_paste = false;
        assert_eq!(
            serde_json::from_slice::<Settings>(&serde_json::to_vec(&settings)?)?,
            settings
        );
        Ok(())
    }

    #[test]
    fn text_dedup_pin_search_and_limits() -> Result<()> {
        let mut h = History::memory()?;
        let s = Settings {
            count: 2,
            ..Default::default()
        };
        for word in ["Été 🇫🇷", "second", "Été 🇫🇷"] {
            h.add(Clip::Text(word.into()), &s)?;
        }
        let rows = h.list()?;
        assert_eq!(rows.len(), 2);
        assert!(rows[0].search.contains("ete"));
        h.pin(rows[1].id)?;
        h.add(Clip::Text("dernier".into()), &s)?;
        let rows = h.list()?;
        assert_eq!(rows[0].title, "second");
        assert_eq!(rows[1].title, "dernier");
        h.0.execute("UPDATE clips SET date=0", [])?;
        assert_eq!(h.prune(&s)?, 1);
        h.remove(None)?;
        assert!(h.list()?.is_empty());
        Ok(())
    }
    #[test]
    fn masked_search_and_dedup_never_expose_value() -> Result<()> {
        let mut h = History::memory()?;
        let mut s = Settings::default();
        let mut c = Capture::from(Clip::Text("storePassword = exemple".into()));
        c.source.app = "Éditeur".into();
        h.capture(c, &s)?;
        let rows = h.list()?;
        let e = &rows[0];
        assert_eq!(e.title, "***");
        assert!(e.search.contains("jks") && e.search.contains("editeur"));
        assert!(!e.search.contains("exemple") && !e.search.contains("storepassword"));
        assert!(h.get(e.id).is_err());
        s.recognize_secrets = false;
        s.detect_markers = false;
        let mut c = Capture::from(Clip::Text("storePassword = exemple".into()));
        c.source.app = "Notes".into();
        h.capture(c, &s)?;
        let new = h.refresh(&rows)?;
        assert_eq!(new.len(), 1);
        assert_ne!(new[0].id, e.id);
        assert_eq!(new[0].source, "Notes");
        assert_eq!(new[0].title, "***");
        assert_eq!(new[0].secret, e.secret);
        assert!(!new[0].search.contains("exemple"));
        assert!(h.get(new[0].id).is_err());
        Ok(())
    }

    #[test]
    fn exclusions_and_hidden_secrets_skip_storage() -> Result<()> {
        let mut h = History::memory()?;
        let s = Settings {
            show_masked: false,
            excluded_apps: vec!["Notes".into()],
            ..Settings::default()
        };
        let mut c = Capture::from(Clip::Text("texte".into()));
        c.source.app = "Notes".into();
        h.capture(c, &s)?;
        h.add(Clip::Text("password: exemple".into()), &s)?;
        let mut marked = Capture::from(Clip::Text("test".into()));
        marked.marked = true;
        h.capture(marked, &s)?;
        assert!(h.list()?.is_empty());
        Ok(())
    }

    #[test]
    fn migrate_legacy_rows_and_protect_before_listing() -> Result<()> {
        let mut h = History::memory()?;
        h.add(
            Clip::Text("password: exemple".into()),
            &Settings {
                recognize_secrets: false,
                ..Default::default()
            },
        )?;
        let id = h.list()?[0].id;
        h.pin(id)?;
        h.0.execute_batch(
            "ALTER TABLE clips DROP COLUMN format; ALTER TABLE clips DROP COLUMN source;
            ALTER TABLE clips DROP COLUMN secret; PRAGMA user_version=0;",
        )?;
        let mut h = History::init(h.0)?;
        h.protect_existing(&Settings::default())?;
        let h = History::init(h.0)?;
        let e = h.list()?.pop().unwrap();
        assert!(e.pinned && e.id == id);
        assert_eq!(e.source, "Source inconnue");
        assert_eq!(e.title, "***");
        assert!(!e.search.contains("exemple"));
        assert!(h.get(id).is_err());
        Ok(())
    }

    #[test]
    fn image_roundtrip() -> Result<()> {
        let mut h = History::memory()?;
        let raw = DynamicImage::new_rgba8(500, 120);
        h.add(Clip::Image(png(&raw)?), &Settings::default())?;
        let entry = h.list()?.pop().unwrap();
        assert_eq!(decode(entry.thumb.as_ref().unwrap())?.width(), 112);
        assert_eq!(h.get(entry.id)?, Clip::Image(png(&raw)?));
        assert!(
            h.add(Clip::Image(vec![0; 64]), &Settings::default())
                .is_err()
        );
        Ok(())
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn encrypted_reopen() -> Result<()> {
        let p = std::env::temp_dir().join(format!("cybercopy-test-{}.db", std::process::id()));
        let mut h = History::encrypted(&p, &[17; 32])?;
        h.add(Clip::Text("secret-factice".into()), &Settings::default())?;
        drop(h);
        assert!(
            !std::fs::read(&p)?
                .windows(14)
                .any(|w| w == b"secret-factice")
        );
        assert!(History::encrypted(&p, &[2; 32]).is_err());
        assert_eq!(
            History::encrypted(&p, &[17; 32])?.list()?[0].title,
            "secret-factice"
        );
        std::fs::remove_file(p)?;
        Ok(())
    }
}
