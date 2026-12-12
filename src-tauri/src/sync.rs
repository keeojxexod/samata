//! Hybrid Logical Clock (HLC), outbox bookkeeping, and unified delta sync.
//!
//! Stamps have the fixed lexicographical format `<ms:013>-<cnt:04x>-<node>`,
//! so plain string comparisons in SQLite and Rust order events across devices
//! even when system clocks drift.
//!
//! Sync transports share one logical delta-batch format (`SyncTransport`),
//! starting with `FolderTransport` (a local, network, or cloud-synced folder).

use crate::databases::Change;
use crate::db::{fail, new_id, now, Db, Result};
use notify::{EventKind, RecursiveMode, Watcher};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, Runtime};

const SYNC_PROTOCOL: u32 = 1;
const SNAPSHOT_FILE: &str = "snapshot.json";
static SYNC_LOCK: Mutex<()> = Mutex::new(());
static WATCHER: Mutex<Option<WatcherGuard>> = Mutex::new(None);

struct WatcherGuard {
    folder: PathBuf,
    stop: Arc<AtomicBool>,
    _watcher: notify::RecommendedWatcher,
}

impl Drop for WatcherGuard {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    pub mode: String,
    pub folder: Option<String>,
    pub webdav_url: Option<String>,
    pub webdav_username: Option<String>,
    pub webdav_has_password: bool,
    pub device_id: String,
    pub last_sync: Option<i64>,
    pub pending: usize,
    pub pulled: usize,
    pub pushed: usize,
}

/// Merges two binary Yjs document states/updates into a single merged binary state.
pub fn merge_yjs_updates(u1: &[u8], u2: &[u8]) -> Result<Vec<u8>> {
    if u1.is_empty() {
        return Ok(u2.to_vec());
    }
    if u2.is_empty() {
        return Ok(u1.to_vec());
    }
    use yrs::{Doc, Transact, ReadTxn, StateVector, Update};
    use yrs::updates::decoder::Decode;
    let doc = Doc::new();
    let mut txn = doc.transact_mut();
    let up1 = Update::decode_v1(u1).map_err(|e| crate::db::Error(format!("Yjs decode error: {e}")))?;
    let up2 = Update::decode_v1(u2).map_err(|e| crate::db::Error(format!("Yjs decode error: {e}")))?;
    txn.apply_update(up1).map_err(|e| crate::db::Error(format!("Yjs apply error: {e}")))?;
    txn.apply_update(up2).map_err(|e| crate::db::Error(format!("Yjs apply error: {e}")))?;
    drop(txn);
    let res = doc.transact().encode_state_as_update_v1(&StateVector::default());
    Ok(res)
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeltaBatch {
    protocol: u32,
    device_id: String,
    seq: u64,
    created_at: i64,
    changes: Vec<Change>,
}

/// Pluggable transport for exchanging per-device delta batches and snapshots.
pub trait SyncTransport {
    fn list_peers(&self, my_device: &str) -> Result<Vec<String>>;
    fn read_snapshot(&self, peer: &str) -> Result<Option<Vec<u8>>>;
    fn write_snapshot(&self, my_device: &str, bytes: &[u8]) -> Result<()>;
    fn has_snapshot(&self, my_device: &str) -> Result<bool>;
    fn max_seq(&self, device: &str) -> Result<u64>;
    fn list_batches(&self, peer: &str) -> Result<Vec<String>>;
    fn read_batch(&self, peer: &str, name: &str) -> Result<Vec<u8>>;
    fn write_batch(&self, my_device: &str, name: &str, bytes: &[u8]) -> Result<()>;
    fn delete_batches_before(&self, my_device: &str, seq_lt: u64) -> Result<()>;
}

/// Exchanging delta batches and snapshots through a shared folder
/// (`<root>/deltas/<device>/<seq>.json` and `<root>/deltas/<device>/snapshot.json`).
pub struct FolderTransport {
    pub root: PathBuf,
}

fn parse_batch_seq(name: &str) -> Option<u64> {
    let stem = name.strip_suffix(".json")?;
    if stem.is_empty() || !stem.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    stem.parse::<u64>().ok()
}

fn write_atomic(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{name}.tmp"));
    let target = dir.join(name);
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, &target)?;
    Ok(())
}

impl FolderTransport {
    fn deltas_dir(&self) -> PathBuf {
        self.root.join("deltas")
    }

    fn peer_dir(&self, device: &str) -> PathBuf {
        self.deltas_dir().join(device)
    }
}

impl SyncTransport for FolderTransport {
    fn list_peers(&self, my_device: &str) -> Result<Vec<String>> {
        let dir = self.deltas_dir();
        if !dir.is_dir() {
            return Ok(Vec::new());
        }
        let mut peers = Vec::new();
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.is_empty() && !name.starts_with('.') && name != my_device {
                peers.push(name);
            }
        }
        peers.sort();
        Ok(peers)
    }

    fn read_snapshot(&self, peer: &str) -> Result<Option<Vec<u8>>> {
        let path = self.peer_dir(peer).join(SNAPSHOT_FILE);
        if !path.is_file() {
            return Ok(None);
        }
        Ok(Some(std::fs::read(path)?))
    }

    fn write_snapshot(&self, my_device: &str, bytes: &[u8]) -> Result<()> {
        write_atomic(&self.peer_dir(my_device), SNAPSHOT_FILE, bytes)
    }

    fn has_snapshot(&self, my_device: &str) -> Result<bool> {
        Ok(self.peer_dir(my_device).join(SNAPSHOT_FILE).is_file())
    }

    fn max_seq(&self, device: &str) -> Result<u64> {
        let mut max_s = self
            .list_batches(device)?
            .into_iter()
            .filter_map(|n| parse_batch_seq(&n))
            .max()
            .unwrap_or(0);
        if let Some(bytes) = self.read_snapshot(device)? {
            if let Ok(snap) = serde_json::from_slice::<DeltaBatch>(&bytes) {
                max_s = max_s.max(snap.seq);
            }
        }
        Ok(max_s)
    }

    fn list_batches(&self, peer: &str) -> Result<Vec<String>> {
        let dir = self.peer_dir(peer);
        if !dir.is_dir() {
            return Ok(Vec::new());
        }
        let mut names = Vec::new();
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if parse_batch_seq(&name).is_some() {
                names.push(name);
            }
        }
        names.sort();
        Ok(names)
    }

    fn read_batch(&self, peer: &str, name: &str) -> Result<Vec<u8>> {
        Ok(std::fs::read(self.peer_dir(peer).join(name))?)
    }

    fn write_batch(&self, my_device: &str, name: &str, bytes: &[u8]) -> Result<()> {
        write_atomic(&self.peer_dir(my_device), name, bytes)
    }

    fn delete_batches_before(&self, my_device: &str, seq_lt: u64) -> Result<()> {
        let dir = self.peer_dir(my_device);
        for name in self.list_batches(my_device)? {
            if parse_batch_seq(&name).is_some_and(|s| s < seq_lt) {
                let _ = std::fs::remove_file(dir.join(name));
            }
        }
        Ok(())
    }
}

/// Exchanging delta batches and snapshots over WebDAV
/// (`<base>/deltas/<device>/<seq>.json` and `<base>/deltas/<device>/snapshot.json`).
pub struct WebDavTransport {
    pub base_url: String,
    pub username: String,
    pub password: String,
    client: reqwest::blocking::Client,
}

impl WebDavTransport {
    pub fn new(base_url: String, username: String, password: String) -> Result<Self> {
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(|e| crate::db::Error(e.to_string()))?;
        let trimmed = base_url.trim_end_matches('/');
        let base_url = if trimmed.ends_with("/samata") {
            trimmed.to_string()
        } else {
            format!("{trimmed}/samata")
        };
        Ok(Self {
            base_url,
            username,
            password,
            client,
        })
    }

    fn url(&self, rel: &str) -> String {
        let rel = rel.trim_start_matches('/');
        if rel.is_empty() {
            self.base_url.clone()
        } else {
            format!("{}/{}", self.base_url, rel)
        }
    }

    fn req(&self, method: reqwest::Method, rel: &str) -> reqwest::blocking::RequestBuilder {
        let mut r = self.client.request(method, self.url(rel));
        if !self.username.is_empty() || !self.password.is_empty() {
            r = r.basic_auth(&self.username, Some(&self.password));
        }
        r
    }

    fn ensure_collection(&self, rel: &str) -> Result<()> {
        let mkcol_root = reqwest::Method::from_bytes(b"MKCOL").unwrap();
        let root_resp = self
            .req(mkcol_root, "")
            .send()
            .map_err(|e| crate::db::Error(e.to_string()))?;
        let root_status = root_resp.status().as_u16();
        if root_status != 201 && root_status != 405 && root_status != 200 && root_status != 204 {
            if root_status >= 400 && root_status != 409 {
                return fail(&format!("WebDAV MKCOL samata failed: HTTP {root_status}"));
            }
        }
        let mut acc = String::new();
        for seg in rel.split('/').filter(|s| !s.is_empty()) {
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(seg);
            let mkcol = reqwest::Method::from_bytes(b"MKCOL").unwrap();
            let resp = self
                .req(mkcol, &acc)
                .send()
                .map_err(|e| crate::db::Error(e.to_string()))?;
            let status = resp.status().as_u16();
            // 201 Created, 405 Method Not Allowed (already exists), 301/302/409
            if status != 201 && status != 405 && status != 200 && status != 204 {
                if status >= 400 && status != 409 {
                    return fail(&format!("WebDAV MKCOL {acc} failed: HTTP {status}"));
                }
            }
        }
        Ok(())
    }

    fn propfind_children(&self, rel: &str) -> Result<Vec<String>> {
        let propfind = reqwest::Method::from_bytes(b"PROPFIND").unwrap();
        let body = r#"<?xml version="1.0" encoding="utf-8"?><D:propfind xmlns:D="DAV:"><D:prop><D:resourcetype/></D:prop></D:propfind>"#;
        let resp = self
            .req(propfind, rel)
            .header("Depth", "1")
            .header("Content-Type", "application/xml; charset=utf-8")
            .body(body)
            .send()
            .map_err(|e| crate::db::Error(e.to_string()))?;
        let status = resp.status().as_u16();
        if status == 404 {
            return Ok(Vec::new());
        }
        if status >= 400 {
            return fail(&format!("WebDAV PROPFIND {rel} failed: HTTP {status}"));
        }
        let text = resp
            .text()
            .map_err(|e| crate::db::Error(e.to_string()))?;
        let mut out = Vec::new();
        let mut rest = text.as_str();
        while let Some(start) = rest.find("href>") {
            let after = &rest[start + 5..];
            if let Some(end) = after.find("</") {
                let href = after[..end].trim().trim_end_matches('/');
                if let Some(last) = href.rsplit('/').next() {
                    if !last.is_empty() {
                        out.push(last.to_string());
                    }
                }
                rest = &after[end + 2..];
            } else {
                break;
            }
        }
        // First href in PROPFIND Depth: 1 is usually the directory itself.
        let dir_name = rel.trim_end_matches('/').rsplit('/').next().unwrap_or("");
        if let Some(pos) = out.iter().position(|s| s == dir_name) {
            out.remove(pos);
        }
        Ok(out)
    }
}

impl SyncTransport for WebDavTransport {
    fn list_peers(&self, my_device: &str) -> Result<Vec<String>> {
        let mut peers: Vec<String> = self
            .propfind_children("deltas")?
            .into_iter()
            .filter(|name| name != my_device && !name.starts_with('.'))
            .collect();
        peers.sort();
        Ok(peers)
    }

    fn read_snapshot(&self, peer: &str) -> Result<Option<Vec<u8>>> {
        let resp = self
            .req(reqwest::Method::GET, &format!("deltas/{peer}/snapshot.json"))
            .send()
            .map_err(|e| crate::db::Error(e.to_string()))?;
        if resp.status().as_u16() == 404 {
            return Ok(None);
        }
        if !resp.status().is_success() {
            return fail(&format!("WebDAV GET snapshot failed: HTTP {}", resp.status()));
        }
        let bytes = resp
            .bytes()
            .map_err(|e| crate::db::Error(e.to_string()))?;
        Ok(Some(bytes.to_vec()))
    }

    fn write_snapshot(&self, my_device: &str, bytes: &[u8]) -> Result<()> {
        self.ensure_collection(&format!("deltas/{my_device}"))?;
        let resp = self
            .req(reqwest::Method::PUT, &format!("deltas/{my_device}/snapshot.json"))
            .body(bytes.to_vec())
            .send()
            .map_err(|e| crate::db::Error(e.to_string()))?;
        if !resp.status().is_success() {
            return fail(&format!("WebDAV PUT snapshot failed: HTTP {}", resp.status()));
        }
        Ok(())
    }

    fn has_snapshot(&self, my_device: &str) -> Result<bool> {
        let resp = self
            .req(reqwest::Method::HEAD, &format!("deltas/{my_device}/snapshot.json"))
            .send()
            .map_err(|e| crate::db::Error(e.to_string()))?;
        Ok(resp.status().is_success())
    }

    fn max_seq(&self, device: &str) -> Result<u64> {
        let children = self.propfind_children(&format!("deltas/{device}"))?;
        Ok(children
            .iter()
            .filter_map(|name| parse_batch_seq(name))
            .max()
            .unwrap_or(0))
    }

    fn list_batches(&self, peer: &str) -> Result<Vec<String>> {
        let mut items: Vec<(u64, String)> = self
            .propfind_children(&format!("deltas/{peer}"))?
            .into_iter()
            .filter_map(|name| parse_batch_seq(&name).map(|seq| (seq, name)))
            .collect();
        items.sort_by_key(|(seq, _)| *seq);
        Ok(items.into_iter().map(|(_, name)| name).collect())
    }

    fn read_batch(&self, peer: &str, name: &str) -> Result<Vec<u8>> {
        let resp = self
            .req(reqwest::Method::GET, &format!("deltas/{peer}/{name}"))
            .send()
            .map_err(|e| crate::db::Error(e.to_string()))?;
        if !resp.status().is_success() {
            return fail(&format!("WebDAV GET batch {name} failed: HTTP {}", resp.status()));
        }
        let bytes = resp
            .bytes()
            .map_err(|e| crate::db::Error(e.to_string()))?;
        Ok(bytes.to_vec())
    }

    fn write_batch(&self, my_device: &str, name: &str, bytes: &[u8]) -> Result<()> {
        self.ensure_collection(&format!("deltas/{my_device}"))?;
        let resp = self
            .req(reqwest::Method::PUT, &format!("deltas/{my_device}/{name}"))
            .body(bytes.to_vec())
            .send()
            .map_err(|e| crate::db::Error(e.to_string()))?;
        if !resp.status().is_success() {
            return fail(&format!("WebDAV PUT batch {name} failed: HTTP {}", resp.status()));
        }
        Ok(())
    }

    fn delete_batches_before(&self, my_device: &str, seq_lt: u64) -> Result<()> {
        for name in self.list_batches(my_device)? {
            if let Some(seq) = parse_batch_seq(&name) {
                if seq < seq_lt {
                    let _ = self
                        .req(reqwest::Method::DELETE, &format!("deltas/{my_device}/{name}"))
                        .send();
                }
            }
        }
        Ok(())
    }
}

fn webdav_password_get(conn: &Connection) -> Option<String> {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    if let Ok(entry) = keyring::Entry::new("samata", "webdav_password") {
        if let Ok(pw) = entry.get_password() {
            if !pw.is_empty() {
                return Some(pw);
            }
        }
    }
    meta_get(conn, "webdav_password")
        .ok()
        .flatten()
        .filter(|s| !s.is_empty())
}

fn webdav_password_set(conn: &Connection, password: &str) -> Result<()> {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    if let Ok(entry) = keyring::Entry::new("samata", "webdav_password") {
        if entry.set_password(password).is_ok() {
            let _ = conn.execute("DELETE FROM sync_meta WHERE key = 'webdav_password'", []);
            return Ok(());
        }
    }
    meta_set(conn, "webdav_password", password)
}

fn webdav_password_clear(conn: &Connection) -> Result<()> {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    if let Ok(entry) = keyring::Entry::new("samata", "webdav_password") {
        let _ = entry.delete_credential();
    }
    conn.execute("DELETE FROM sync_meta WHERE key = 'webdav_password'", [])?;
    Ok(())
}

fn parse_hlc(s: &str) -> Option<(u64, u32)> {
    let mut parts = s.split('-');
    let ms = parts.next()?.parse::<u64>().ok()?;
    let cnt = u32::from_str_radix(parts.next()?, 16).ok()?;
    Some((ms, cnt))
}

fn meta_get(conn: &Connection, key: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row("SELECT value FROM sync_meta WHERE key = ?1", [key], |r| r.get(0))
        .optional()?)
}

fn meta_set(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO sync_meta (key, value) VALUES (?1, ?2)",
        params![key, value],
    )?;
    Ok(())
}

fn ensure_device_id(conn: &Connection) -> Result<String> {
    match meta_get(conn, "device")? {
        Some(v) if !v.is_empty() => Ok(v),
        _ => {
            let id = new_id();
            meta_set(conn, "device", &id)?;
            Ok(id)
        }
    }
}

fn device_node(conn: &Connection) -> Result<String> {
    let raw = ensure_device_id(conn)?;
    let hex: String = raw
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .take(8)
        .collect::<String>()
        .to_ascii_lowercase();
    if hex.is_empty() {
        Ok("00000000".to_string())
    } else {
        Ok(format!("{hex:0>8}"))
    }
}

fn read_clock(conn: &Connection) -> Result<(u64, u32)> {
    let stored = meta_get(conn, "clock")?;
    Ok(stored.as_deref().and_then(parse_hlc).unwrap_or((0, 0)))
}

fn write_clock(conn: &Connection, ms: u64, cnt: u32) -> Result<()> {
    meta_set(conn, "clock", &format!("{ms:013}-{cnt:04x}"))
}

/// Generates a new monotonically increasing HLC stamp for a local write.
pub fn tick(conn: &Connection) -> Result<String> {
    let (last_ms, last_cnt) = read_clock(conn)?;
    let phys = now().max(0) as u64;
    let (next_ms, next_cnt) = if phys > last_ms {
        (phys, 0)
    } else if last_cnt < 0xffff {
        (last_ms, last_cnt + 1)
    } else {
        (last_ms + 1, 0)
    };
    write_clock(conn, next_ms, next_cnt)?;
    let node = device_node(conn)?;
    Ok(format!("{next_ms:013}-{next_cnt:04x}-{node}"))
}

/// Records an entity change in the local outbox, keeping its latest stamp.
pub fn mark(conn: &Connection, entity: &str, id: &str, stamp: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO sync_outbox (entity, id, clock) VALUES (?1, ?2, ?3)
         ON CONFLICT (entity, id) DO UPDATE SET clock = max(clock, excluded.clock)",
        params![entity, id, stamp],
    )?;
    Ok(())
}

/// Records a permanent deletion tombstone so snapshots preserve deletions.
pub fn record_tombstone(conn: &Connection, entity: &str, id: &str, clock: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO sync_tombstones (entity, id, clock) VALUES (?1, ?2, ?3)
         ON CONFLICT (entity, id) DO UPDATE SET clock = max(clock, excluded.clock)",
        params![entity, id, clock],
    )?;
    Ok(())
}

/// Removes a tombstone if the entity was recreated or edited with a newer stamp.
pub fn clear_tombstone(conn: &Connection, id: &str) -> Result<()> {
    conn.execute("DELETE FROM sync_tombstones WHERE id = ?1", [id])?;
    Ok(())
}

fn read_peer_cursor(conn: &Connection, peer: &str) -> Result<u64> {
    let seq_key = format!("cursor_seq:{peer}");
    if let Some(v) = meta_get(conn, &seq_key)? {
        if let Ok(seq) = v.parse::<u64>() {
            return Ok(seq);
        }
    }
    let old_key = format!("cursor:{peer}");
    Ok(meta_get(conn, &old_key)?
        .as_deref()
        .and_then(parse_batch_seq)
        .unwrap_or(0))
}

fn write_peer_cursor(conn: &Connection, peer: &str, seq: u64) -> Result<()> {
    meta_set(conn, &format!("cursor_seq:{peer}"), &seq.to_string())
}

fn is_relevant_peer_event(paths: &[PathBuf], my_device: &str) -> bool {
    paths.iter().any(|path| {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.ends_with(".tmp") || name.starts_with('.') {
            return false;
        }
        let comps: Vec<&str> = path
            .components()
            .filter_map(|c| match c {
                Component::Normal(s) => s.to_str(),
                _ => None,
            })
            .collect();
        let Some(pos) = comps.iter().position(|&c| c == "deltas") else {
            return false;
        };
        if comps.get(pos + 1).copied() == Some(my_device) {
            return false;
        }
        name.ends_with(".json") || path.is_dir()
    })
}

/// Starts or replaces the OS filesystem watcher for the configured sync folder.
pub fn schedule_file_sync<R: Runtime>(app: &AppHandle<R>) {
    schedule_file_sync_mode(app, false);
}

pub fn schedule_file_sync_mode<R: Runtime>(app: &AppHandle<R>, full: bool) {
    let app_handle = app.clone();
    std::thread::spawn(move || {
        let db = app_handle.state::<Db>();
        let folder = {
            let conn = db.conn();
            meta_get(&conn, "sync_folder").ok().flatten().filter(|s| !s.is_empty())
        };
        let Some(folder) = folder else { return };
        let root = PathBuf::from(folder);
        if !root.is_dir() {
            return;
        }
        if matches!(db.sync_files_with_folder(&root, full), Ok(true)) {
            let _ = app_handle.emit("td-files-changed", ());
        }
    });
}

pub fn update_folder_watcher<R: Runtime>(app: &AppHandle<R>, folder: Option<&str>) {
    let target = folder
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_dir());

    let mut guard = WATCHER.lock().unwrap_or_else(|p| p.into_inner());
    if guard.as_ref().map(|g| &g.folder) == target.as_ref() {
        return;
    }
    *guard = None;

    let Some(root) = target else {
        return;
    };

    let my_device = {
        let db = app.state::<Db>();
        let conn = db.conn();
        ensure_device_id(&conn).unwrap_or_default()
    };

    let stop = Arc::new(AtomicBool::new(false));
    let stop_worker = Arc::clone(&stop);
    let (tx, rx) = mpsc::channel::<()>();
    let tx_cb = tx.clone();

    let mut watcher = match notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let Ok(ev) = res else {
            return;
        };
        if matches!(ev.kind, EventKind::Access(_)) {
            return;
        }
        if is_relevant_peer_event(&ev.paths, &my_device) {
            let _ = tx_cb.send(());
        }
    }) {
        Ok(w) => w,
        Err(_) => return,
    };

    if watcher.watch(&root, RecursiveMode::Recursive).is_err() {
        return;
    }

    let app_handle = app.clone();
    std::thread::Builder::new()
        .name("samata-sync-watcher".into())
        .spawn(move || {
            let debounce = Duration::from_millis(400);
            while rx.recv().is_ok() {
                if stop_worker.load(Ordering::Relaxed) {
                    break;
                }
                while rx.recv_timeout(debounce).is_ok() {
                    if stop_worker.load(Ordering::Relaxed) {
                        return;
                    }
                }
                if stop_worker.load(Ordering::Relaxed) {
                    break;
                }
                if let Ok(status) = app_handle.state::<Db>().sync_now_mode(false) {
                    if status.pulled > 0 {
                        let _ = app_handle.emit("td-sync-applied", ());
                    }
                }
            }
        })
        .ok();

    *guard = Some(WatcherGuard {
        folder: root,
        stop,
        _watcher: watcher,
    });
}

/// Whether this database has ever synced with another copy.
pub fn has_peer(conn: &Connection) -> Result<bool> {
    Ok(meta_get(conn, "peer")?.as_deref() == Some("1"))
}

/// Marks this database as having synced with another copy.
pub fn met_peer(conn: &Connection) -> Result<()> {
    conn.execute("INSERT OR IGNORE INTO sync_meta (key, value) VALUES ('peer', '1')", [])?;
    Ok(())
}

/// Advances the local HLC to be at least as recent as `clock` from a peer.
pub fn observe(conn: &Connection, clock: &str) -> Result<()> {
    let Some((rem_ms, rem_cnt)) = parse_hlc(clock) else {
        return Ok(());
    };
    let (last_ms, last_cnt) = read_clock(conn)?;
    let phys = now().max(0) as u64;
    let max_ms = phys.max(last_ms).max(rem_ms);
    let next_cnt = if max_ms > last_ms && max_ms > rem_ms {
        0
    } else if last_ms == rem_ms {
        last_cnt.max(rem_cnt)
    } else if rem_ms == max_ms {
        rem_cnt
    } else {
        last_cnt
    };
    write_clock(conn, max_ms, next_cnt)
}

impl Db {
    pub fn sync_status(&self) -> Result<SyncStatus> {
        let conn = self.conn();
        let folder = meta_get(&conn, "sync_folder")?.filter(|s| !s.is_empty());
        let webdav_url = meta_get(&conn, "webdav_url")?.filter(|s| !s.is_empty());
        let webdav_username = meta_get(&conn, "webdav_username")?.filter(|s| !s.is_empty());
        let webdav_has_password = webdav_password_get(&conn).is_some();
        let stored_mode = meta_get(&conn, "sync_mode")?.filter(|s| !s.is_empty());
        let mode = match stored_mode.as_deref() {
            Some("webdav") if webdav_url.is_some() => "webdav".to_string(),
            Some("folder") if folder.is_some() => "folder".to_string(),
            _ if webdav_url.is_some() => "webdav".to_string(),
            _ if folder.is_some() => "folder".to_string(),
            _ => "none".to_string(),
        };
        let device_id = ensure_device_id(&conn)?;
        let last_sync = meta_get(&conn, "last_sync")?.and_then(|s| s.parse::<i64>().ok());
        let pending: i64 = conn.query_row("SELECT count(*) FROM sync_outbox", [], |r| r.get(0))?;
        Ok(SyncStatus {
            mode,
            folder,
            webdav_url,
            webdav_username,
            webdav_has_password,
            device_id,
            last_sync,
            pending: pending.max(0) as usize,
            pulled: 0,
            pushed: 0,
        })
    }

    pub fn set_sync_folder(&self, folder: Option<&str>) -> Result<SyncStatus> {
        let cleaned = folder.map(str::trim).filter(|s| !s.is_empty());
        match cleaned {
            Some(dir) => {
                if !Path::new(dir).is_dir() {
                    return fail("Sync folder does not exist");
                }
                {
                    let conn = self.conn();
                    let prev = meta_get(&conn, "sync_folder")?;
                    let prev_mode = meta_get(&conn, "sync_mode")?;
                    if prev.as_deref() != Some(dir) || prev_mode.as_deref() != Some("folder") {
                        conn.execute(
                            "DELETE FROM sync_meta WHERE key LIKE 'cursor:%' OR key LIKE 'cursor_seq:%' OR key IN ('local_seq', 'seeded_all')",
                            [],
                        )?;
                    }
                    meta_set(&conn, "sync_folder", dir)?;
                    meta_set(&conn, "sync_mode", "folder")?;
                }
                self.sync_now_mode(true)
            }
            None => {
                {
                    let conn = self.conn();
                    conn.execute("DELETE FROM sync_meta WHERE key IN ('sync_folder', 'sync_mode')", [])?;
                }
                self.sync_status()
            }
        }
    }

    pub fn set_webdav_config(
        &self,
        url: Option<&str>,
        username: Option<&str>,
        password: Option<&str>,
    ) -> Result<SyncStatus> {
        let cleaned_url = url.map(str::trim).filter(|s| !s.is_empty());
        match cleaned_url {
            Some(u) => {
                {
                    let conn = self.conn();
                    let prev_url = meta_get(&conn, "webdav_url")?;
                    let prev_mode = meta_get(&conn, "sync_mode")?;
                    if prev_url.as_deref() != Some(u) || prev_mode.as_deref() != Some("webdav") {
                        conn.execute(
                            "DELETE FROM sync_meta WHERE key LIKE 'cursor:%' OR key LIKE 'cursor_seq:%' OR key IN ('local_seq', 'seeded_all')",
                            [],
                        )?;
                    }
                    meta_set(&conn, "webdav_url", u)?;
                    meta_set(&conn, "webdav_username", username.unwrap_or("").trim())?;
                    if let Some(pw) = password.filter(|s| !s.is_empty()) {
                        webdav_password_set(&conn, pw)?;
                    }
                    meta_set(&conn, "sync_mode", "webdav")?;
                }
                self.sync_now_mode(true)
            }
            None => {
                {
                    let conn = self.conn();
                    conn.execute(
                        "DELETE FROM sync_meta WHERE key IN ('webdav_url', 'webdav_username', 'sync_mode')",
                        [],
                    )?;
                    webdav_password_clear(&conn)?;
                }
                self.sync_status()
            }
        }
    }

    pub fn sync_now(&self) -> Result<SyncStatus> {
        self.sync_now_mode(false)
    }

    pub fn sync_now_mode(&self, full: bool) -> Result<SyncStatus> {
        let _guard = SYNC_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let st = self.sync_status()?;
        if st.mode == "webdav" {
            let Some(url) = st.webdav_url.clone() else {
                return Ok(st);
            };
            let username = st.webdav_username.clone().unwrap_or_default();
            let password = {
                let conn = self.conn();
                webdav_password_get(&conn).unwrap_or_default()
            };
            let transport = WebDavTransport::new(url, username, password)?;
            return self.sync_with_transport_mode(&transport, full);
        }
        if st.mode != "folder" {
            return Ok(st);
        }
        let Some(folder) = st.folder else {
            return Ok(st);
        };
        let root = PathBuf::from(&folder);
        if !root.is_dir() {
            return fail(&format!("Sync folder is not accessible: {folder}"));
        }
        let mut status = self.sync_with_transport_mode(&FolderTransport { root }, full)?;
        status.folder = Some(folder);
        Ok(status)
    }

    /// Synchronizes library files with `sync_root` in the background (push & pull
    /// by latest `updated_at`). Returns `true` if any local file was updated.
    pub fn sync_files_with_folder(&self, sync_root: &Path, full: bool) -> Result<bool> {
        #[derive(Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct SyncedFileMeta {
            id: String,
            name: String,
            stored: String,
            mime: String,
            size: i64,
            created_at: i64,
            updated_at: i64,
            deleted_at: Option<i64>,
        }

        let meta_dir = sync_root.join("files_meta");
        let files_sync_dir = sync_root.join("files");
        std::fs::create_dir_all(&meta_dir)?;
        std::fs::create_dir_all(&files_sync_dir)?;

        let mut changed = false;

        // 1. Pull newer files from sync_root/files_meta
        if let Ok(entries) = std::fs::read_dir(&meta_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue;
                }
                let Ok(raw) = std::fs::read_to_string(&path) else { continue };
                let Ok(remote) = serde_json::from_str::<SyncedFileMeta>(&raw) else { continue };
                if !crate::files::is_valid_stored(&remote.stored) {
                    continue;
                }
                let local_updated: Option<i64> = {
                    let conn = self.conn();
                    conn.query_row("SELECT updated_at FROM files WHERE id = ?1", [&remote.id], |r| r.get(0))
                        .optional()?
                };
                if local_updated.is_some_and(|t| t >= remote.updated_at) {
                    continue;
                }
                if remote.deleted_at.is_none() {
                    let src = files_sync_dir.join(&remote.stored);
                    if !src.is_file() {
                        continue;
                    }
                    let dst = self.files_dir.join(&remote.stored);
                    if let Some(parent) = dst.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let tmp = dst.with_extension("tmp");
                    if std::fs::copy(&src, &tmp).is_ok() {
                        let _ = std::fs::rename(&tmp, &dst);
                    }
                }
                let conn = self.conn();
                conn.execute(
                    "INSERT INTO files (id, name, stored, mime, size, created_at, updated_at, deleted_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                     ON CONFLICT(id) DO UPDATE SET
                       name = excluded.name,
                       stored = excluded.stored,
                       mime = excluded.mime,
                       size = excluded.size,
                       updated_at = excluded.updated_at,
                       deleted_at = excluded.deleted_at",
                    params![
                        remote.id,
                        remote.name,
                        remote.stored,
                        remote.mime,
                        remote.size,
                        remote.created_at,
                        remote.updated_at,
                        remote.deleted_at
                    ],
                )?;
                changed = true;
            }
        }

        // 2. Push local files that are newer or missing in sync_root
        let local_files = self.list_files()?;
        for f in local_files {
            if !crate::files::is_valid_stored(&f.stored) {
                continue;
            }
            let meta_path = meta_dir.join(format!("{}.json", f.id));
            let remote_updated = std::fs::read_to_string(&meta_path)
                .ok()
                .and_then(|s| serde_json::from_str::<SyncedFileMeta>(&s).ok())
                .map(|m| m.updated_at);
            let dst_file = files_sync_dir.join(&f.stored);
            let needs_push = full
                || remote_updated.is_none_or(|t| f.updated_at > t)
                || (f.deleted_at.is_none() && !dst_file.is_file());
            if !needs_push {
                continue;
            }
            if f.deleted_at.is_none() {
                let src = self.files_dir.join(&f.stored);
                if src.is_file() {
                    if let Some(parent) = dst_file.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let tmp = dst_file.with_extension("tmp");
                    if std::fs::copy(&src, &tmp).is_err() {
                        continue;
                    }
                    if std::fs::rename(&tmp, &dst_file).is_err() {
                        let _ = std::fs::remove_file(&tmp);
                        continue;
                    }
                }
            }
            let payload = SyncedFileMeta {
                id: f.id.clone(),
                name: f.name,
                stored: f.stored,
                mime: f.mime,
                size: f.size,
                created_at: f.created_at,
                updated_at: f.updated_at,
                deleted_at: f.deleted_at,
            };
            if let Ok(json) = serde_json::to_string(&payload) {
                let tmp_meta = meta_path.with_extension("tmp");
                if std::fs::write(&tmp_meta, json).is_ok() {
                    let _ = std::fs::rename(&tmp_meta, &meta_path);
                }
            }
        }

        Ok(changed)
    }

    pub fn sync_with_transport(&self, transport: &dyn SyncTransport) -> Result<SyncStatus> {
        self.sync_with_transport_mode(transport, false)
    }

    pub fn sync_with_transport_mode(&self, transport: &dyn SyncTransport, full: bool) -> Result<SyncStatus> {
        self.sync_seed_existing()?;

        let my_device = {
            let conn = self.conn();
            ensure_device_id(&conn)?
        };

        // 1. Pull newer snapshots and unread delta batches from all other devices.
        let mut pulled = 0usize;
        let peers = transport.list_peers(&my_device)?;
        for peer in peers {
            let mut cursor_seq = {
                let conn = self.conn();
                read_peer_cursor(&conn, &peer)?
            };

            if let Some(bytes) = transport.read_snapshot(&peer)? {
                let snap: DeltaBatch = serde_json::from_slice(&bytes)?;
                if snap.protocol > SYNC_PROTOCOL {
                    return fail("A newer version of Samata created these sync files. Please update Samata first.");
                }
                if snap.seq > cursor_seq {
                    let n = snap.changes.len();
                    self.sync_apply(snap.changes)?;
                    cursor_seq = snap.seq;
                    let conn = self.conn();
                    write_peer_cursor(&conn, &peer, cursor_seq)?;
                    pulled += n;
                }
            }

            let batches = transport.list_batches(&peer)?;
            for name in batches {
                let Some(seq) = parse_batch_seq(&name) else {
                    continue;
                };
                if seq <= cursor_seq {
                    continue;
                }
                let bytes = transport.read_batch(&peer, &name)?;
                let batch: DeltaBatch = serde_json::from_slice(&bytes)?;
                if batch.protocol > SYNC_PROTOCOL {
                    return fail("A newer version of Samata created these sync files. Please update Samata first.");
                }
                let n = batch.changes.len();
                self.sync_apply(batch.changes)?;
                cursor_seq = seq.max(batch.seq);
                {
                    let conn = self.conn();
                    write_peer_cursor(&conn, &peer, cursor_seq)?;
                }
                pulled += n;
            }
        }

        // 2. Push local state: full snapshot on explicit sync or missing snapshot,
        // otherwise a lightweight incremental delta batch.
        let need_snapshot = full || !transport.has_snapshot(&my_device)?;
        let remote_max = transport.max_seq(&my_device)?;
        let local_seq = {
            let conn = self.conn();
            meta_get(&conn, "local_seq")?
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0)
        };
        let base_seq = local_seq.max(remote_max);

        let mut pushed = 0usize;
        if need_snapshot {
            let (changes, max_clock) = self.sync_snapshot_batch()?;
            let next_seq = base_seq + 1;
            let count = changes.len();
            let batch = DeltaBatch {
                protocol: SYNC_PROTOCOL,
                device_id: my_device.clone(),
                seq: next_seq,
                created_at: now(),
                changes,
            };
            let bytes = serde_json::to_vec(&batch)?;
            transport.write_snapshot(&my_device, &bytes)?;
            transport.delete_batches_before(&my_device, next_seq)?;
            {
                let conn = self.conn();
                meta_set(&conn, "local_seq", &next_seq.to_string())?;
                met_peer(&conn)?;
            }
            if !max_clock.is_empty() {
                self.sync_sent(&max_clock)?;
            }
            pushed = count;
        } else {
            let (changes, max_clock) = self.sync_pending_batch()?;
            if !changes.is_empty() {
                let next_seq = base_seq + 1;
                let count = changes.len();
                let batch = DeltaBatch {
                    protocol: SYNC_PROTOCOL,
                    device_id: my_device.clone(),
                    seq: next_seq,
                    created_at: now(),
                    changes,
                };
                let bytes = serde_json::to_vec(&batch)?;
                let filename = format!("{next_seq:08}.json");
                transport.write_batch(&my_device, &filename, &bytes)?;
                {
                    let conn = self.conn();
                    meta_set(&conn, "local_seq", &next_seq.to_string())?;
                }
                self.sync_sent(&max_clock)?;
                pushed = count;
            }
        }

        let ts = now();
        let (folder, pending) = {
            let conn = self.conn();
            meta_set(&conn, "last_sync", &ts.to_string())?;
            let folder = meta_get(&conn, "sync_folder")?.filter(|s| !s.is_empty());
            let pending: i64 = conn.query_row("SELECT count(*) FROM sync_outbox", [], |r| r.get(0))?;
            (folder, pending.max(0) as usize)
        };

        let mut status = self.sync_status()?;
        status.last_sync = Some(ts);
        status.pulled = pulled;
        status.pushed = pushed;
        Ok(status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::databases::{DatabaseInput, NewRow, RowChange, SchemaItem};
    use crate::db::PagePatch;
    use serde_json::json;

    fn temp_dir(prefix: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("{prefix}-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn temp_db() -> (Db, PathBuf) {
        let dir = temp_dir("td-sync-test");
        (Db::open(&dir).expect("open db"), dir)
    }

    #[test]
    fn ticks_are_strictly_monotonic_and_persist() {
        let (db, dir) = temp_db();
        let mut prev = String::new();
        for _ in 0..10 {
            let cur = tick(&db.conn()).unwrap();
            assert!(cur > prev, "{cur} must be > {prev}");
            prev = cur;
        }
        drop(db);

        let db = Db::open(&dir).unwrap();
        let after_reopen = tick(&db.conn()).unwrap();
        assert!(after_reopen > prev, "{after_reopen} must be > {prev}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn observe_future_clock_makes_next_tick_win() {
        let (db, dir) = temp_db();
        let conn = db.conn();
        let future = format!("{:013}-0000-ffffffff", now() + 60_000);
        observe(&conn, &future).unwrap();
        let local_next = tick(&conn).unwrap();
        assert!(local_next > future, "{local_next} must beat {future}");
        drop(conn);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn outbox_coalesces_and_tracks_peer() {
        let (db, dir) = temp_db();
        let conn = db.conn();
        assert!(!has_peer(&conn).unwrap());

        let c1 = tick(&conn).unwrap();
        mark(&conn, "page", "p1", &c1).unwrap();
        let c2 = tick(&conn).unwrap();
        mark(&conn, "page", "p1", &c2).unwrap();

        let count: i64 = conn
            .query_row("SELECT count(*) FROM sync_outbox", [], |r| r.get(0))
            .unwrap();
        let stored: String = conn
            .query_row("SELECT clock FROM sync_outbox WHERE entity = 'page' AND id = 'p1'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
        assert_eq!(stored, c2);

        met_peer(&conn).unwrap();
        assert!(has_peer(&conn).unwrap());
        drop(conn);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn folder_sync_roundtrip_between_two_devices() {
        let (a, dir_a) = temp_db();
        let (b, dir_b) = temp_db();
        let sync_dir = temp_dir("td-sync-folder");

        // Pre-existing workspace created on A BEFORE enabling sync.
        let hub = a.create_page(None, None, "Project Hub", "icon:compass:blue").unwrap();
        let note = a.create_page(None, None, "Architecture", "").unwrap();
        let body = format!(
            r#"{{"type":"doc","content":[{{"type":"paragraph","content":[{{"type":"mention","attrs":{{"id":"{}"}}}},{{"type":"text","text":" folder transport"}}]}},{{"type":"taskList","content":[{{"type":"taskItem","attrs":{{"checked":false}},"content":[{{"type":"paragraph","content":[{{"type":"text","text":"Test two PCs"}}]}}]}}]}}]}}"#,
            hub.id
        );
        a.update_page(
            &note.id,
            PagePatch {
                content: Some(body),
                text: Some("Project Hub folder transport Test two PCs".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let db_created = a
            .create_database(
                None,
                "Tasks",
                "",
                DatabaseInput {
                    id: None,
                    description: String::new(),
                    properties: vec![
                        SchemaItem { id: "title".into(), name: "Name".into(), kind: "title".into(), config: json!({}), sort_key: "a0".into() },
                        SchemaItem { id: "done".into(), name: "Done".into(), kind: "checkbox".into(), config: json!({}), sort_key: "a1".into() },
                    ],
                    views: vec![SchemaItem { id: "v1".into(), name: "Table".into(), kind: "table".into(), config: json!({}), sort_key: "a0".into() }],
                    automations: vec![],
                    rows: vec![NewRow {
                        title: "Write docs".into(),
                        icon: String::new(),
                        sort_key: "a0".into(),
                        template: false,
                        from_template: String::new(),
                        cells: json!({"done": false}).as_object().cloned().unwrap(),
                    }],
                },
            )
            .unwrap();
        let row_id = db_created.rows[0].page.id.clone();

        // A connects to sync folder and pushes everything.
        let s_a = a.set_sync_folder(Some(sync_dir.to_str().unwrap())).unwrap();
        assert!(s_a.pushed >= 3);
        assert_eq!(s_a.pending, 0);

        // B connects to the same sync folder and receives A's workspace.
        let s_b = b.set_sync_folder(Some(sync_dir.to_str().unwrap())).unwrap();
        assert!(s_b.pulled >= 3);
        assert_eq!(b.get_page(&note.id).unwrap().meta.title, "Architecture");
        assert_eq!(b.search("transport", 10).unwrap().len(), 1);
        assert_eq!(b.backlinks(&hub.id).unwrap(), vec![note.id.clone()]);
        assert_eq!(b.list_todos().unwrap().len(), 1);
        assert_eq!(b.list_rows().unwrap().iter().find(|r| r.id == row_id).unwrap().cells["done"], json!(false));

        // Repeat sync on B should be an idempotent no-op (after B pushes its initial welcome page if any).
        let _ = a.sync_now().unwrap();
        let noop_b = b.sync_now().unwrap();
        assert_eq!(noop_b.pulled, 0);
        assert_eq!(noop_b.pushed, 0);

        // Offline concurrent edits on A and B.
        a.update_page(&note.id, PagePatch { favorite: Some(true), ..Default::default() }).unwrap();
        a.update_rows(vec![RowChange { id: row_id.clone(), cells: Some(json!({"done": true}).as_object().cloned().unwrap()), sort_key: None }]).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(3));
        b.update_page(&note.id, PagePatch { title: Some("Architecture Final".into()), ..Default::default() }).unwrap();

        b.sync_now().unwrap();
        a.sync_now().unwrap();
        b.sync_now().unwrap();

        for copy in [&a, &b] {
            let p = copy.get_page(&note.id).unwrap().meta;
            assert_eq!(p.title, "Architecture Final");
            assert!(p.favorite > 0);
            assert_eq!(copy.list_rows().unwrap().iter().find(|r| r.id == row_id).unwrap().cells["done"], json!(true));
        }

        // Trash + permanent delete propagates through the folder.
        a.trash_page(&note.id).unwrap();
        a.delete_page(&note.id).unwrap();
        a.sync_now().unwrap();
        b.sync_now().unwrap();
        assert!(b.get_page(&note.id).is_err());

        // Ignores .tmp files left behind by interrupted writes.
        let orphan_tmp = sync_dir.join("deltas").join(&s_a.device_id).join("99999999.json.tmp");
        std::fs::write(&orphan_tmp, b"{broken json").unwrap();
        assert!(b.sync_now().is_ok());

        drop(a);
        drop(b);
        let _ = std::fs::remove_dir_all(&dir_a);
        let _ = std::fs::remove_dir_all(&dir_b);
        let _ = std::fs::remove_dir_all(&sync_dir);
    }

    #[test]
    fn snapshot_compaction_and_third_device_onboarding() {
        let (a, dir_a) = temp_db();
        let (b, dir_b) = temp_db();
        let (c, dir_c) = temp_db();
        let sync_dir = temp_dir("td-sync-snap");

        let keep = a.create_page(None, None, "Living Page", "").unwrap();
        let gone = a.create_page(None, None, "Temp Page", "").unwrap();

        // A connects -> writes snapshot.json with all existing pages.
        let s_a1 = a.set_sync_folder(Some(sync_dir.to_str().unwrap())).unwrap();
        let dev_a_dir = sync_dir.join("deltas").join(&s_a1.device_id);
        assert!(dev_a_dir.join("snapshot.json").is_file());

        // B connects -> pulls snapshot.json.
        b.set_sync_folder(Some(sync_dir.to_str().unwrap())).unwrap();
        assert_eq!(b.get_page(&keep.id).unwrap().meta.title, "Living Page");
        assert_eq!(b.get_page(&gone.id).unwrap().meta.title, "Temp Page");

        // Incremental edits and permanent delete on A produce numbered delta batches.
        a.update_page(&keep.id, PagePatch { title: Some("Living v2".into()), ..Default::default() }).unwrap();
        a.trash_page(&gone.id).unwrap();
        a.delete_page(&gone.id).unwrap();
        a.sync_now().unwrap();
        assert!(
            std::fs::read_dir(&dev_a_dir)
                .unwrap()
                .filter_map(|e| e.ok())
                .any(|e| parse_batch_seq(&e.file_name().to_string_lossy()).is_some()),
            "background sync writes numbered delta batch"
        );

        // Explicit full sync on A compacts old numbered deltas into a fresh snapshot.json.
        let s_a_full = a.sync_now_mode(true).unwrap();
        assert!(s_a_full.pushed >= 2);
        assert!(dev_a_dir.join("snapshot.json").is_file());
        assert!(
            !std::fs::read_dir(&dev_a_dir)
                .unwrap()
                .filter_map(|e| e.ok())
                .any(|e| parse_batch_seq(&e.file_name().to_string_lossy()).is_some()),
            "manual sync deletes old numbered deltas"
        );

        // B pulls the compacted snapshot and receives the rename + deletion.
        b.sync_now().unwrap();
        assert_eq!(b.get_page(&keep.id).unwrap().meta.title, "Living v2");
        assert!(b.get_page(&gone.id).is_err());

        // Brand-new 3rd device C joins long after compaction -> gets full state + tombstones.
        c.set_sync_folder(Some(sync_dir.to_str().unwrap())).unwrap();
        assert_eq!(c.get_page(&keep.id).unwrap().meta.title, "Living v2");
        assert!(c.get_page(&gone.id).is_err());

        // Post-compaction edits continue flowing via deltas cleanly.
        a.update_page(&keep.id, PagePatch { title: Some("Living v3".into()), ..Default::default() }).unwrap();
        a.sync_now().unwrap();
        c.sync_now().unwrap();
        assert_eq!(c.get_page(&keep.id).unwrap().meta.title, "Living v3");

        drop(a);
        drop(b);
        drop(c);
        let _ = std::fs::remove_dir_all(&dir_a);
        let _ = std::fs::remove_dir_all(&dir_b);
        let _ = std::fs::remove_dir_all(&dir_c);
        let _ = std::fs::remove_dir_all(&sync_dir);
    }

    #[test]
    fn page_timestamps_and_order_preserved_across_snapshot_and_deltas() {
        let (a, dir_a) = temp_db();
        let (b, dir_b) = temp_db();
        let sync_dir = temp_dir("td-sync-time");

        let p1 = a.create_page(None, None, "Older Page", "").unwrap();
        {
            let conn = a.conn();
            conn.execute("UPDATE pages SET created_at = 1000000, updated_at = 1000500 WHERE id = ?1", [&p1.id]).unwrap();
        }
        let p2 = a.create_page(None, None, "Newer Page", "").unwrap();
        {
            let conn = a.conn();
            conn.execute("UPDATE pages SET created_at = 2000000, updated_at = 2000500 WHERE id = ?1", [&p2.id]).unwrap();
        }

        a.set_sync_folder(Some(sync_dir.to_str().unwrap())).unwrap();
        b.set_sync_folder(Some(sync_dir.to_str().unwrap())).unwrap();

        let b_p1 = b.get_page(&p1.id).unwrap().meta;
        let b_p2 = b.get_page(&p2.id).unwrap().meta;

        assert_eq!(b_p1.created_at, 1000000, "created_at must be preserved from device A");
        assert_eq!(b_p1.updated_at, 1000500, "updated_at must be preserved from device A");
        assert_eq!(b_p2.created_at, 2000000, "created_at must be preserved from device A");
        assert_eq!(b_p2.updated_at, 2000500, "updated_at must be preserved from device A");

        let mut list_b = vec![b_p1, b_p2];
        list_b.sort_by(|x, y| y.updated_at.cmp(&x.updated_at));
        assert_eq!(list_b[0].title, "Newer Page");
        assert_eq!(list_b[1].title, "Older Page");

        a.update_page(&p1.id, PagePatch { title: Some("Older Page Updated".into()), ..Default::default() }).unwrap();
        let p1_updated = a.get_page(&p1.id).unwrap().meta.updated_at;
        a.sync_now().unwrap();
        b.sync_now().unwrap();

        let b_p1_after = b.get_page(&p1.id).unwrap().meta;
        assert_eq!(b_p1_after.title, "Older Page Updated");
        assert_eq!(b_p1_after.updated_at, p1_updated, "Incremental updated_at must match exactly");

        drop(a);
        drop(b);
        let _ = std::fs::remove_dir_all(&dir_a);
        let _ = std::fs::remove_dir_all(&dir_b);
        let _ = std::fs::remove_dir_all(&sync_dir);
    }

    #[test]
    fn database_view_settings_preserved_across_sync() {
        let (a, dir_a) = temp_db();
        let (b, dir_b) = temp_db();
        let sync_dir = temp_dir("td-sync-view");

        let created_db = a.create_database(
            None,
            "Tasks DB",
            "icon:check:blue",
            DatabaseInput {
                id: None,
                description: "Tracking tasks".into(),
                properties: vec![],
                views: vec![SchemaItem {
                    id: "table".into(),
                    name: "All Tasks".into(),
                    kind: "table".into(),
                    config: json!({
                        "hidden": [],
                        "filters": [{ "id": "f1", "op": "is", "prop": "edited" }]
                    }),
                    sort_key: "a0".into(),
                }],
                automations: vec![],
                rows: vec![],
            },
        ).unwrap();
        let db_id = created_db.page.id;

        a.set_sync_folder(Some(sync_dir.to_str().unwrap())).unwrap();
        b.set_sync_folder(Some(sync_dir.to_str().unwrap())).unwrap();

        let dbs_b = b.list_databases().unwrap();
        let b_db = dbs_b.into_iter().find(|d| d.id == db_id).expect("db must exist on B");
        let view_table = b_db.views.iter().find(|v| v.id == "table").expect("table view should exist");
        assert_eq!(view_table.config["hidden"], json!([]), "hidden array must be preserved");
        assert_eq!(view_table.config["filters"][0]["prop"], "edited");

        assert!(b_db.properties.iter().any(|p| p.id == "created" && p.kind == "created"));
        assert!(b_db.properties.iter().any(|p| p.id == "edited" && p.kind == "edited"));

        a.save_view(&db_id, SchemaItem {
            id: "table".into(),
            name: "All Tasks".into(),
            kind: "table".into(),
            config: json!({
                "hidden": ["created"],
                "filters": []
            }),
            sort_key: "a0".into(),
        }).unwrap();
        a.sync_now().unwrap();
        b.sync_now().unwrap();

        let dbs_b_updated = b.list_databases().unwrap();
        let b_db_updated = dbs_b_updated.into_iter().find(|d| d.id == db_id).unwrap();
        let view_table_updated = b_db_updated.views.iter().find(|v| v.id == "table").unwrap();
        assert_eq!(view_table_updated.config["hidden"], json!(["created"]));

        drop(a);
        drop(b);
        let _ = std::fs::remove_dir_all(&dir_a);
        let _ = std::fs::remove_dir_all(&dir_b);
        let _ = std::fs::remove_dir_all(&sync_dir);
    }

    #[test]
    fn tags_sync_colors_rename_and_deletion_across_devices() {
        let (a, dir_a) = temp_db();
        let (b, dir_b) = temp_db();
        let sync_dir = temp_dir("td-sync-tags");

        let page_a = a.create_page(None, None, "Tag Test Page", "").unwrap();
        a.set_item_tags(crate::db::Table::Pages, &page_a.id, &["rust".into(), "sync".into()]).unwrap();
        a.set_tag_color("rust", "orange").unwrap();

        a.set_sync_folder(Some(sync_dir.to_str().unwrap())).unwrap();
        b.set_sync_folder(Some(sync_dir.to_str().unwrap())).unwrap();

        let tags_b = b.list_tags().unwrap();
        let rust_tag = tags_b.iter().find(|t| t.name == "rust").expect("rust tag must exist on B");
        assert_eq!(rust_tag.color, "orange", "tag color must sync to B");
        assert!(tags_b.iter().any(|t| t.name == "sync"));

        a.rename_tag("rust", Some("rust-lang")).unwrap();
        a.sync_now().unwrap();
        b.sync_now().unwrap();

        let tags_b2 = b.list_tags().unwrap();
        assert!(!tags_b2.iter().any(|t| t.name == "rust"), "old tag 'rust' must not appear in active tags");
        let renamed = tags_b2.iter().find(|t| t.name == "rust-lang").expect("renamed tag must exist");
        assert_eq!(renamed.color, "orange", "color must follow renamed tag");

        a.rename_tag("sync", None).unwrap();
        a.sync_now().unwrap();
        b.sync_now().unwrap();

        let tags_b3 = b.list_tags().unwrap();
        assert!(!tags_b3.iter().any(|t| t.name == "sync"), "'sync' tag must be deleted on B");

        let (c, dir_c) = temp_db();
        c.set_sync_folder(Some(sync_dir.to_str().unwrap())).unwrap();
        let tags_c = c.list_tags().unwrap();
        assert_eq!(tags_c.len(), 1);
        assert_eq!(tags_c[0].name, "rust-lang");
        assert_eq!(tags_c[0].color, "orange");

        drop(a);
        drop(b);
        drop(c);
        let _ = std::fs::remove_dir_all(&dir_a);
        let _ = std::fs::remove_dir_all(&dir_b);
        let _ = std::fs::remove_dir_all(&dir_c);
        let _ = std::fs::remove_dir_all(&sync_dir);
    }

    #[test]
    fn page_yjs_sync_and_concurrent_offline_edits_merge_cleanly() {
        use yrs::{Doc, Transact, ReadTxn, Text, GetString, StateVector};
        use yrs::updates::decoder::Decode;

        let (a, dir_a) = temp_db();
        let (b, dir_b) = temp_db();
        let sync_dir = temp_dir("td-sync-yjs");

        // 1. Device A creates a page and initial Yjs document state
        let page_a = a.create_page(None, None, "Collaborative Note", "").unwrap();
        let doc_a = Doc::new();
        let txt_a = doc_a.get_or_insert_text("default");
        {
            let mut txn = doc_a.transact_mut();
            txt_a.push(&mut txn, "Hello world");
        }
        let init_bytes = {
            let txn = doc_a.transact();
            txn.encode_state_as_update_v1(&StateVector::default())
        };
        a.save_page_yjs(&page_a.id, &init_bytes).unwrap();

        // 2. Both devices connect to sync folder and sync initial state
        a.set_sync_folder(Some(sync_dir.to_str().unwrap())).unwrap();
        b.set_sync_folder(Some(sync_dir.to_str().unwrap())).unwrap();

        let bytes_on_b = b.get_page_yjs(&page_a.id).expect("Device B must have Yjs state for page");
        assert!(!bytes_on_b.is_empty(), "Device B must have non-empty Yjs bytes");

        let doc_b = Doc::new();
        let txt_b = doc_b.get_or_insert_text("default");
        {
            let mut txn_b = doc_b.transact_mut();
            txn_b.apply_update(yrs::Update::decode_v1(&bytes_on_b).unwrap()).unwrap();
        }
        assert_eq!(txt_b.get_string(&doc_b.transact()), "Hello world");

        // 3. Offline concurrent edits:
        // Device A edits offline: appends " from Alice"
        {
            let mut txn_a = doc_a.transact_mut();
            txt_a.push(&mut txn_a, " from Alice");
        }
        let a_new_bytes = {
            let txn = doc_a.transact();
            txn.encode_state_as_update_v1(&StateVector::default())
        };
        a.save_page_yjs(&page_a.id, &a_new_bytes).unwrap();

        // Device B edits offline: appends " and Bob"
        {
            let mut txn_b = doc_b.transact_mut();
            txt_b.push(&mut txn_b, " and Bob");
        }
        let b_new_bytes = {
            let txn = doc_b.transact();
            txn.encode_state_as_update_v1(&StateVector::default())
        };
        b.save_page_yjs(&page_a.id, &b_new_bytes).unwrap();

        // 4. Both come online and sync deltas
        a.sync_now().unwrap();
        b.sync_now().unwrap();
        a.sync_now().unwrap();

        // 5. Verify both devices converged to the merged CRDT text
        let final_a_bytes = a.get_page_yjs(&page_a.id).unwrap();
        let final_b_bytes = b.get_page_yjs(&page_a.id).unwrap();

        let doc_a_final = Doc::new();
        let txt_a_final = doc_a_final.get_or_insert_text("default");
        {
            let mut txn = doc_a_final.transact_mut();
            txn.apply_update(yrs::Update::decode_v1(&final_a_bytes).unwrap()).unwrap();
        }
        let text_a = txt_a_final.get_string(&doc_a_final.transact());

        let doc_b_final = Doc::new();
        let txt_b_final = doc_b_final.get_or_insert_text("default");
        {
            let mut txn = doc_b_final.transact_mut();
            txn.apply_update(yrs::Update::decode_v1(&final_b_bytes).unwrap()).unwrap();
        }
        let text_b = txt_b_final.get_string(&doc_b_final.transact());

        eprintln!("Final text on A: {text_a}");
        eprintln!("Final text on B: {text_b}");

        assert!(text_a.contains("Hello world"));
        assert!(text_a.contains("from Alice"));
        assert!(text_a.contains("and Bob"));

        assert_eq!(text_a, text_b, "Both devices must converge to the exact same merged text");

        drop(a);
        drop(b);
        let _ = std::fs::remove_dir_all(&dir_a);
        let _ = std::fs::remove_dir_all(&dir_b);
        let _ = std::fs::remove_dir_all(&sync_dir);
    }
}
