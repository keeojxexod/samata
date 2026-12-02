//! Reminders are worked out by the UI (it knows repeats, settings and
//! names) and handed here as a list of times. A background thread shows each
//! one as a system notification when its time comes. It keeps running while
//! the window is minimized, when the web view is suspended.

use crate::db::{Db, Result};
use rusqlite::params;
use serde::Deserialize;
use std::collections::HashSet;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_notification::NotificationExt;

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    /// Stable id, so a reminder fires once even if the list is resent.
    pub key: String,
    /// When to show it (ms since the epoch).
    pub at: i64,
    pub title: String,
    pub body: String,
}

#[derive(Default)]
pub struct Reminders {
    pending: Mutex<Vec<Reminder>>,
    fired: Mutex<HashSet<String>>,
}

/// Reminders more than this late (the computer was asleep / app was closed)
/// are not fired individually; on startup they trigger one summary notification.
pub const GRACE_MS: i64 = 5 * 60 * 1000;
const FIRED_RETENTION_MS: i64 = 30 * 24 * 60 * 60 * 1000;

impl Reminders {
    pub fn load_fired(&self, keys: Vec<String>) {
        let mut fired = self.fired.lock().unwrap_or_else(|p| p.into_inner());
        fired.extend(keys);
    }

    pub fn set(&self, list: Vec<Reminder>) {
        *self.pending.lock().unwrap_or_else(|p| p.into_inner()) = list;
    }

    /// Replaces the pending list; if `check_missed` is true, any un-fired
    /// reminder older than `GRACE_MS` at `now` is marked fired and returned once.
    pub fn apply_list(&self, list: Vec<Reminder>, now: i64, check_missed: bool) -> Vec<String> {
        let mut missed = Vec::new();
        if check_missed {
            let mut fired = self.fired.lock().unwrap_or_else(|p| p.into_inner());
            for r in &list {
                if r.at <= now && now - r.at >= GRACE_MS && !fired.contains(&r.key) {
                    fired.insert(r.key.clone());
                    missed.push(r.key.clone());
                }
            }
        }
        *self.pending.lock().unwrap_or_else(|p| p.into_inner()) = list;
        missed
    }

    /// Reminders due at `now`, each returned only once.
    pub fn take_due(&self, now: i64) -> Vec<Reminder> {
        let pending = self.pending.lock().unwrap_or_else(|p| p.into_inner());
        let mut fired = self.fired.lock().unwrap_or_else(|p| p.into_inner());
        let due: Vec<Reminder> = pending
            .iter()
            .filter(|r| r.at <= now && now - r.at < GRACE_MS && !fired.contains(&r.key))
            .cloned()
            .collect();
        for r in &due {
            fired.insert(r.key.clone());
        }
        due
    }
}

impl Db {
    /// Loads previously fired reminder keys (skipping old entries past retention).
    pub fn fired_reminder_keys(&self, now: i64) -> Result<Vec<String>> {
        let conn = self.conn();
        let cutoff = now - FIRED_RETENTION_MS;
        let _ = conn.execute("DELETE FROM fired_reminders WHERE fired_at < ?1", [cutoff]);
        let mut stmt = conn.prepare("SELECT key FROM fired_reminders")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Persists fired reminder keys so restarting the app does not re-notify them.
    pub fn mark_reminders_fired(&self, keys: &[String], now: i64) -> Result<()> {
        if keys.is_empty() {
            return Ok(());
        }
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO fired_reminders (key, fired_at) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET fired_at = excluded.fired_at",
            )?;
            for key in keys {
                stmt.execute(params![key, now])?;
            }
        }
        tx.commit()?;
        Ok(())
    }
}

pub fn send_notification<R: Runtime>(app: &AppHandle<R>, title: &str, body: &str) {
    #[cfg(windows)]
    {
        static REGISTER: std::sync::Once = std::sync::Once::new();
        let app_id = app.config().identifier.clone();
        let product = app.config().product_name.clone().unwrap_or_else(|| "Samata".to_string());
        REGISTER.call_once(|| {
            let icon_path = app.path().app_data_dir().ok().and_then(|dir| {
                let _ = std::fs::create_dir_all(&dir);
                let p = dir.join("toast-icon.png");
                if !p.exists() {
                    let _ = std::fs::write(&p, include_bytes!("../icons/128x128.png"));
                }
                p.exists().then_some(p)
            });
            let key_path = format!(r"Software\Classes\AppUserModelId\{app_id}");
            if let Ok((key, _)) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).create_subkey(&key_path) {
                let _ = key.set_value("DisplayName", &product);
                if let Some(p) = icon_path {
                    let _ = key.set_value("IconUri", &p.to_string_lossy().as_ref());
                }
            }
        });
        if notify_rust::Notification::new()
            .app_id(&app_id)
            .summary(title)
            .body(body)
            .show()
            .is_ok()
        {
            return;
        }
    }
    let _ = app.notification().builder().title(title).body(body).show();
}

pub fn start<R: Runtime>(app: AppHandle<R>) {
    if let Ok(keys) = app.state::<Db>().fired_reminder_keys(crate::db::now()) {
        app.state::<Reminders>().load_fired(keys);
    }
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(15));
        let now = crate::db::now();
        let due = app.state::<Reminders>().take_due(now);
        if due.is_empty() {
            continue;
        }
        let keys: Vec<String> = due.iter().map(|r| r.key.clone()).collect();
        let _ = app.state::<Db>().mark_reminders_fired(&keys, now);
        for r in due {
            send_notification(&app, &r.title, &r.body);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(key: &str, at: i64) -> Reminder {
        Reminder { key: key.into(), at, title: String::new(), body: String::new() }
    }

    #[test]
    fn fires_once_and_skips_stale() {
        let rem = Reminders::default();
        rem.set(vec![r("a", 1_000), r("b", 5_000), r("old", -GRACE_MS)]);
        assert!(rem.take_due(500).is_empty());
        let keys: Vec<String> = rem.take_due(1_000).into_iter().map(|r| r.key).collect();
        assert_eq!(keys, vec!["a"]);
        assert!(rem.take_due(2_000).is_empty(), "never twice");
        // Resending the list doesn't re-fire what already fired.
        rem.set(vec![r("a", 1_000), r("b", 5_000)]);
        let keys: Vec<String> = rem.take_due(6_000).into_iter().map(|r| r.key).collect();
        assert_eq!(keys, vec!["b"]);
    }

    #[test]
    fn startup_missed_marks_fired_once_and_persists_in_db() {
        let dir = std::env::temp_dir().join(format!("samata-rem-test-{}", crate::db::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::open(&dir).unwrap();
        let now = 1_000_000_000_000_i64;
        let missed1 = r("m1", now - GRACE_MS - 60_000);
        let missed2 = r("m2", now - GRACE_MS - 120_000);
        let soon = r("s1", now + 30_000);

        let rem = Reminders::default();
        let missed = rem.apply_list(vec![missed1.clone(), missed2.clone(), soon.clone()], now, true);
        assert_eq!(missed, vec!["m1", "m2"]);
        db.mark_reminders_fired(&missed, now).unwrap();

        // Subsequent startup reload ignores already-persisted keys.
        let rem2 = Reminders::default();
        rem2.load_fired(db.fired_reminder_keys(now + 10_000).unwrap());
        let missed_again = rem2.apply_list(vec![missed1, missed2, soon], now + 10_000, true);
        assert!(missed_again.is_empty());
    }
}
