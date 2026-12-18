//! Reads the old Kotlin app's library (`data.db`, also the Android app's backup file) so nothing the
//! user saved is lost: songs with likes and play time, playlists, history, lyrics, followed artists
//! and saved albums. Export builds a separate Room backup from the same fields.

use crate::library::SavedCard;
use crate::lyrics::Lyrics;
use crate::models::{SongRow, Track};
use rusqlite::{params, Connection, OpenFlags, Row, Transaction};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;

/// Last schema of the Kotlin apps; a newer one could mean something this code does not know.
const SCHEMA_VERSION: i64 = 30;
const ROOM_SCHEMA: &str = include_str!("../../../app/schemas/com.k4music.android.DatabaseInitializer/30.json");

#[derive(Debug, Default)]
pub struct Legacy {
    pub songs: Vec<SongRow>,
    /// Original ID, name and song IDs in playlist order.
    pub playlists: Vec<(i64, String, Vec<String>)>,
    /// song id, time, played ms — oldest first
    pub history: Vec<(String, i64, i64)>,
    pub lyrics: HashMap<String, Lyrics>,
    pub saved: Vec<SavedCard>,
}

pub fn is_sqlite(bytes: &[u8]) -> bool {
    bytes.starts_with(b"SQLite format 3\0")
}

fn rows<T>(db: &Connection, sql: &str, f: impl FnMut(&Row) -> rusqlite::Result<T>) -> rusqlite::Result<Vec<T>> {
    db.prepare(sql)?.query_map([], f)?.collect()
}

pub fn read(file: &Path, now_ms: i64) -> Result<Legacy, String> {
    read_inner(file, now_ms, false).map_err(|e| format!("Could not read the old library: {e}"))
}

pub fn read_for_restore(file: &Path, now_ms: i64) -> Result<Legacy, String> {
    read_inner(file, now_ms, true).map_err(|e| format!("Could not validate the SQLite backup: {e}"))
}

#[derive(Deserialize)]
struct RoomSchema {
    database: RoomDatabase,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RoomDatabase {
    version: i64,
    entities: Vec<RoomTable>,
    views: Vec<RoomView>,
    setup_queries: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RoomTable {
    table_name: String,
    create_sql: String,
    indices: Vec<RoomIndex>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RoomIndex {
    create_sql: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RoomView {
    view_name: String,
    create_sql: String,
}

pub fn write_backup(file: &Path, snapshot: &Legacy) -> Result<(), String> {
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut sidecar = file.as_os_str().to_os_string();
        sidecar.push(suffix);
        if Path::new(&sidecar).try_exists().map_err(|e| format!("Could not check SQLite destination: {e}"))? {
            return Err("Choose a new SQLite backup file. The selected database has an SQLite journal.".into());
        }
    }
    crate::paths::atomic_build(file, |temp| {
        build_backup(temp, snapshot).map_err(std::io::Error::other)?;
        if temp.metadata()?.len() > crate::system::MAX_BACKUP_BYTES {
            return Err(std::io::Error::other("The backup is too large (max 64 MiB)"));
        }
        Ok(())
    }).map_err(|e| format!("Could not save SQLite backup: {e}"))
}

fn build_backup(file: &Path, snapshot: &Legacy) -> Result<(), String> {
    let schema: RoomSchema = serde_json::from_str(ROOM_SCHEMA).map_err(|e| e.to_string())?;
    let schema = schema.database;
    if schema.version != SCHEMA_VERSION {
        return Err("The bundled Room schema version is incompatible".into());
    }
    let sql_error = |e: rusqlite::Error| e.to_string();
    let mut connection = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(sql_error)?;
    connection.pragma_update(None, "foreign_keys", true).map_err(sql_error)?;
    let db = connection.transaction().map_err(sql_error)?;
    for table in schema.entities {
        db.execute_batch(&table.create_sql.replace("${TABLE_NAME}", &table.table_name)).map_err(sql_error)?;
        for index in table.indices {
            db.execute_batch(&index.create_sql.replace("${TABLE_NAME}", &table.table_name)).map_err(sql_error)?;
        }
    }
    for view in schema.views {
        db.execute_batch(&view.create_sql.replace("${VIEW_NAME}", &view.view_name)).map_err(sql_error)?;
    }
    for sql in schema.setup_queries {
        db.execute_batch(&sql).map_err(sql_error)?;
    }
    db.pragma_update(None, "user_version", schema.version).map_err(sql_error)?;
    insert_library(&db, snapshot).map_err(sql_error)?;
    db.commit().map_err(sql_error)
}

fn insert_library(db: &Transaction<'_>, snapshot: &Legacy) -> rusqlite::Result<()> {
    for card in &snapshot.saved {
        match card.kind.as_str() {
            "artist" => db.prepare_cached("INSERT INTO Artist(id, name, thumbnailUrl, bookmarkedAt) VALUES (?, ?, ?, ?)")?
                .execute(params![card.id, card.title, card.thumbnail_url, card.saved_at_ms])?,
            "album" => db.prepare_cached("INSERT INTO Album(id, title, authorsText, thumbnailUrl, bookmarkedAt) VALUES (?, ?, ?, ?, ?)")?
                .execute(params![card.id, card.title, card.subtitle, card.thumbnail_url, card.saved_at_ms])?,
            _ => continue,
        };
    }
    for song in &snapshot.songs {
        let track = &song.track;
        let duration = track.duration_text.clone().or_else(|| track.duration_ms_value().map(crate::models::format_duration));
        db.prepare_cached("INSERT INTO Song(id, title, artistsText, durationText, thumbnailUrl, likedAt, totalPlayTimeMs, explicit)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?)")?
            .execute(params![track.id, track.title, track.artists, duration, track.thumbnail_url, song.liked_at_ms, song.total_play_time_ms, track.explicit])?;
        for (position, id) in track.artist_ids.iter().enumerate().filter(|(_, id)| !id.is_empty()) {
            let name = track.artist_names.get(position).filter(|name| !name.is_empty());
            db.prepare_cached("INSERT INTO Artist(id, name) VALUES (?, ?) ON CONFLICT(id) DO UPDATE
                SET name = excluded.name WHERE (name IS NULL OR name = '') AND excluded.name IS NOT NULL")?
                .execute(params![id, name])?;
            db.prepare_cached("INSERT INTO SongArtistMap(songId, artistId) VALUES (?, ?) ON CONFLICT(songId, artistId) DO NOTHING")?
                .execute(params![track.id, id])?;
        }
        if let Some(id) = track.album_id.as_deref().filter(|id| !id.is_empty()) {
            db.prepare_cached("INSERT INTO Album(id, title) VALUES (?, ?) ON CONFLICT(id) DO UPDATE
                SET title = excluded.title WHERE (title IS NULL OR title = '') AND excluded.title IS NOT NULL")?
                .execute(params![id, track.album])?;
            db.prepare_cached("INSERT INTO SongAlbumMap(songId, albumId, position) VALUES (?, ?, 0)")?
                .execute(params![track.id, id])?;
        }
    }
    for (id, name, songs) in &snapshot.playlists {
        db.prepare_cached("INSERT INTO Playlist(id, name) VALUES (?, ?)")?.execute(params![id, name])?;
        for (position, song) in songs.iter().enumerate() {
            db.prepare_cached("INSERT INTO SongPlaylistMap(songId, playlistId, position) VALUES (?, ?, ?)
                ON CONFLICT(songId, playlistId) DO NOTHING")?.execute(params![song, id, position])?;
        }
    }
    for (song, time, played) in &snapshot.history {
        db.prepare_cached("INSERT INTO Event(songId, timestamp, playTime) VALUES (?, ?, ?)")?.execute(params![song, time, played])?;
    }
    for (id, lyrics) in &snapshot.lyrics {
        db.prepare_cached("INSERT INTO Song(id, title, totalPlayTimeMs) VALUES (?1, ?1, 0) ON CONFLICT(id) DO NOTHING")?
            .execute([id])?;
        let plain = Some(lyrics.plain.as_str()).filter(|text| !text.is_empty());
        let synced = Some(lyrics.synced.as_str()).filter(|text| !text.is_empty());
        db.prepare_cached("INSERT INTO Lyrics(songId, fixed, synced) VALUES (?, ?, ?)")?.execute(params![id, plain, synced])?;
    }
    Ok(())
}

fn read_inner(file: &Path, now_ms: i64, validate: bool) -> Result<Legacy, String> {
    let e = |e: rusqlite::Error| e.to_string();
    let mut connection = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(e)?;
    connection.busy_timeout(std::time::Duration::from_secs(5)).map_err(e)?;
    connection.execute_batch("PRAGMA trusted_schema=OFF").map_err(e)?;
    // Every read sees one committed snapshot, including when the source uses WAL.
    let db = connection.transaction().map_err(e)?;
    let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(e)?;
    if version != SCHEMA_VERSION {
        return Err(format!("made by an incompatible version (schema {version})"));
    }
    if validate {
        let integrity: String = db.query_row("PRAGMA integrity_check(1)", [], |r| r.get(0)).map_err(e)?;
        if integrity != "ok" {
            return Err("the database is damaged".into());
        }
        let broken = db.prepare("PRAGMA foreign_key_check").and_then(|mut q| q.exists([])).map_err(e)?;
        if broken {
            return Err("the database has broken library relationships".into());
        }
    }
    let mut artists: HashMap<String, (Vec<String>, Vec<String>)> = HashMap::new();
    for (song, id, name) in rows(&db, "SELECT m.songId, a.id, a.name FROM SongArtistMap m JOIN Artist a ON a.id = m.artistId ORDER BY m.rowid",
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?))).map_err(e)? {
        let entry = artists.entry(song).or_default();
        entry.0.push(id);
        entry.1.push(name.unwrap_or_default());
    }
    struct AlbumMetadata {
        id: String,
        title: Option<String>,
        cover: Option<String>,
    }
    let albums: HashMap<String, AlbumMetadata> = rows(&db,
        "SELECT m.songId, a.id, a.title, NULLIF(TRIM(a.thumbnailUrl), '')
         FROM SongAlbumMap m JOIN Album a ON a.id = m.albumId ORDER BY m.rowid",
        |r| Ok((r.get(0)?, AlbumMetadata { id: r.get(1)?, title: r.get(2)?, cover: r.get(3)? })))
        .map_err(e)?.into_iter().collect();
    let mut songs = rows(&db, "SELECT id, title, artistsText, durationText, NULLIF(TRIM(thumbnailUrl), ''), likedAt, totalPlayTimeMs, explicit FROM Song ORDER BY rowid", |r| {
        let mut t = Track::new(r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default());
        t.artists = r.get(2)?;
        t.duration_text = r.get(3)?;
        t.thumbnail_url = r.get(4)?;
        t.explicit = r.get::<_, Option<bool>>(7)?.unwrap_or(false);
        Ok(SongRow { track: t, liked_at_ms: r.get(5)?, total_play_time_ms: r.get::<_, Option<i64>>(6)?.unwrap_or(0), added_at_ms: 0 })
    }).map_err(e)?;
    let count = songs.len() as i64;
    for (i, song) in songs.iter_mut().enumerate() {
        // The old table has no "added" time, only an order: keep that order.
        song.added_at_ms = now_ms - count + i as i64;
        let t = &mut song.track;
        if let Some((ids, names)) = artists.remove(&t.id) {
            t.artist_ids = ids;
            t.artist_names = names;
        }
        if let Some(album) = albums.get(&t.id) {
            t.album_id = Some(album.id.clone());
            t.album = album.title.clone();
            if t.thumbnail_url.is_none() {
                t.thumbnail_url.clone_from(&album.cover);
            }
        }
    }
    let mut members: HashMap<i64, Vec<String>> = HashMap::new();
    for (id, song) in rows(&db, "SELECT playlistId, songId FROM SongPlaylistMap ORDER BY playlistId, position, rowid",
        |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)? {
        members.entry(id).or_default().push(song);
    }
    let playlists = rows(&db, "SELECT id, name FROM Playlist ORDER BY id", |r| {
        let id = r.get(0)?;
        Ok((id, r.get(1)?, members.remove(&id).unwrap_or_default()))
    }).map_err(e)?;
    let history = rows(&db, "SELECT songId, timestamp, playTime FROM Event ORDER BY timestamp, id", |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(e)?;
    let lyrics = rows(&db, "SELECT songId, fixed, synced FROM Lyrics", |r| {
        Ok((r.get(0)?, Lyrics { plain: r.get::<_, Option<String>>(1)?.unwrap_or_default(), synced: r.get::<_, Option<String>>(2)?.unwrap_or_default() }))
    }).map_err(e)?.into_iter().collect();
    let mut saved = Vec::new();
    for (kind, sql) in [
        ("artist", "SELECT id, name, NULL, thumbnailUrl, bookmarkedAt FROM Artist WHERE bookmarkedAt IS NOT NULL"),
        ("album", "SELECT id, title, authorsText, thumbnailUrl, bookmarkedAt FROM Album WHERE bookmarkedAt IS NOT NULL"),
    ] {
        saved.extend(rows(&db, sql, |r| Ok(SavedCard {
            kind: kind.to_string(),
            id: r.get(0)?,
            title: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
            subtitle: r.get(2)?,
            thumbnail_url: r.get(3)?,
            saved_at_ms: r.get(4)?,
        })).map_err(e)?);
    }
    Ok(Legacy { songs, playlists, history, lyrics, saved })
}

/// The old `downloads.properties` (Java properties: `id=file name`, `\` escapes).
pub fn read_downloads(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for line in text.lines().map(str::trim_start).filter(|l| !l.starts_with(['#', '!'])) {
        let (mut key, mut value, mut in_value) = (String::new(), String::new(), false);
        let mut chars = line.chars();
        while let Some(c) = chars.next() {
            let (c, escaped) = match c {
                '\\' => match chars.next() {
                    Some('u') => {
                        let hex: String = chars.by_ref().take(4).collect();
                        (u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32).unwrap_or('\u{fffd}'), true)
                    }
                    Some(n) => (n, true),
                    None => break,
                },
                c => (c, false),
            };
            if !in_value && !escaped && (c == '=' || c == ':') { in_value = true } else if in_value { value.push(c) } else { key.push(c) }
        }
        if in_value && !key.is_empty() && !value.is_empty() {
            out.insert(key, value);
        }
    }
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// The columns of the real schema 30 this reader uses.
    pub fn sample(file: &Path, version: i64) {
        let db = Connection::open(file).unwrap();
        db.execute_batch(&format!("PRAGMA user_version={version};
            CREATE TABLE Song(id TEXT PRIMARY KEY, title TEXT, artistsText TEXT, durationText TEXT, thumbnailUrl TEXT, likedAt INTEGER, totalPlayTimeMs INTEGER, explicit INTEGER);
            CREATE TABLE Artist(id TEXT, name TEXT, thumbnailUrl TEXT, bookmarkedAt INTEGER); CREATE TABLE SongArtistMap(songId TEXT, artistId TEXT);
            CREATE TABLE Album(id TEXT, title TEXT, authorsText TEXT, thumbnailUrl TEXT, bookmarkedAt INTEGER); CREATE TABLE SongAlbumMap(songId TEXT, albumId TEXT);
            CREATE TABLE Playlist(id INTEGER, name TEXT); CREATE TABLE SongPlaylistMap(songId TEXT, playlistId INTEGER, position INTEGER);
            CREATE TABLE Event(id INTEGER, songId TEXT, timestamp INTEGER, playTime INTEGER); CREATE TABLE Lyrics(songId TEXT, fixed TEXT, synced TEXT);
            INSERT INTO Song VALUES('aaaaaaaaaaa','One','A & B','3:05',NULL,77,5000,1),('bbbbbbbbbbb','Two',NULL,NULL,NULL,NULL,0,0);
            INSERT INTO Artist VALUES('UCa','A','t',9),('UCb','B',NULL,NULL); INSERT INTO SongArtistMap VALUES('aaaaaaaaaaa','UCa'),('aaaaaaaaaaa','UCb');
            INSERT INTO Album VALUES('MPREb_x','Alb','A','https://lh3.googleusercontent.com/album',NULL); INSERT INTO SongAlbumMap VALUES('aaaaaaaaaaa','MPREb_x');
            INSERT INTO Playlist VALUES(4,'Mix'); INSERT INTO SongPlaylistMap VALUES('aaaaaaaaaaa',4,1),('bbbbbbbbbbb',4,0);
            INSERT INTO Event VALUES(1,'aaaaaaaaaaa',100,20000); INSERT INTO Lyrics VALUES('aaaaaaaaaaa','la',NULL);")).unwrap();
    }

    #[test]
    fn reads_everything_the_user_saved() {
        let dir = std::env::temp_dir().join(format!("k4-legacy-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("data.db");
        sample(&file, 30);
        let l = read(&file, 1_000_000).unwrap();
        assert_eq!(l.songs.len(), 2);
        let one = &l.songs[0];
        assert_eq!((one.liked_at_ms, one.total_play_time_ms, one.track.explicit), (Some(77), 5000, true));
        assert_eq!(one.track.artist_ids, vec!["UCa", "UCb"]);
        assert_eq!(one.track.album.as_deref(), Some("Alb"));
        assert_eq!(one.track.thumbnail_url.as_deref(), Some("https://lh3.googleusercontent.com/album"));
        assert_eq!(one.track.duration_ms_value(), Some(185_000));
        assert!(one.added_at_ms < l.songs[1].added_at_ms);
        assert_eq!(l.playlists, vec![(4, "Mix".to_string(), vec!["bbbbbbbbbbb".to_string(), "aaaaaaaaaaa".to_string()])]);
        assert_eq!(l.history, vec![("aaaaaaaaaaa".to_string(), 100, 20000)]);
        assert_eq!(l.lyrics["aaaaaaaaaaa"].plain, "la");
        assert_eq!((l.saved.len(), l.saved[0].id.as_str()), (1, "UCa"));
        let other = dir.join("new.db");
        sample(&other, 31);
        assert!(read(&other, 0).unwrap_err().contains("schema 31"));
        std::fs::write(dir.join("junk.db"), b"nope").unwrap();
        assert!(read(&dir.join("junk.db"), 0).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn room_export_round_trips_and_failed_export_keeps_previous_backup() {
        let dir = std::env::temp_dir().join(format!("k4-room-export-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("fixture.db");
        let target = dir.join("export.db");
        sample(&source, SCHEMA_VERSION);
        let mut original = read(&source, 10_000).unwrap();
        original.lyrics.insert("lyrics-only".into(), Lyrics { plain: "Saved offline".into(), synced: String::new() });
        write_backup(&target, &original).unwrap();
        let got = read_for_restore(&target, 10_001).unwrap();
        assert_eq!(got.songs[..2], original.songs);
        assert_eq!(got.songs[2].track.id, "lyrics-only");
        assert_eq!(got.playlists, original.playlists);
        assert_eq!(got.history, original.history);
        assert_eq!(got.lyrics, original.lyrics);
        assert_eq!(got.saved, original.saved);
        let previous = std::fs::read(&target).unwrap();
        original.playlists[0].2.push("missing".into());
        assert!(write_backup(&target, &original).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), previous);
        let sidecar = dir.join("export.db-wal");
        std::fs::write(&sidecar, b"active journal").unwrap();
        assert!(write_backup(&target, &original).unwrap_err().contains("journal"));
        assert_eq!(std::fs::read(&sidecar).unwrap(), b"active journal");
        assert_eq!(std::fs::read(&target).unwrap(), previous);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
        let _ = std::fs::remove_file(source);
        let _ = std::fs::remove_file(target);
        let _ = std::fs::remove_file(sidecar);
        let _ = std::fs::remove_dir(dir);
    }

    #[test]
    fn java_properties_escapes() {
        let m = read_downloads("#K4 Audio downloads\n#Tue\ngD4EtH2Plik=gD4EtH2Plik.m4a\nsaavn\\:id\\:abc=x\\u0041.m4a\nbroken\n");
        assert_eq!(m["gD4EtH2Plik"], "gD4EtH2Plik.m4a");
        assert_eq!(m["saavn:id:abc"], "xA.m4a");
        assert_eq!(m.len(), 2);
    }
}
