//! Cross-cutting organisation: tags on every kind of item, backlinks between
//! pages and everything they mention, and to-dos rolled up from pages.

use crate::db::{fail, now, Db, Result, Table};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;

/// Tags are stored per item as a JSON array of names.
pub fn parse_tags(raw: &str) -> Vec<String> {
    serde_json::from_str(raw).unwrap_or_default()
}

/// "  #Final Exam " → "final-exam". Empty when nothing usable is left.
pub fn clean_tag(raw: &str) -> String {
    raw.trim()
        .trim_start_matches('#')
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
        .chars()
        .filter(|c| !c.is_control() && *c != '"' && *c != ',')
        .take(40)
        .collect::<String>()
        .to_lowercase()
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Tag {
    pub name: String,
    /// Palette key, or empty for the default.
    pub color: String,
}

/// An unchecked to-do item somewhere in a page.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Todo {
    pub page_id: String,
    /// Position among the page's to-do items, in document order.
    pub index: usize,
    /// Readable text, with links shown as the linked item's title.
    pub text: String,
    /// The raw content of the item, used to check it hasn't changed.
    pub key: String,
}

/// An inline task item (`taskItem`) from a page's task list, shown in the Tasks table.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct InlineTask {
    pub id: String,
    pub page_id: String,
    pub index: usize,
    pub text: String,
    pub status: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub reminder_at: Option<String>,
}

/// Result returned when an inline task is updated from the Tasks database.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInlineTask {
    pub updated_at: i64,
    pub page_updated_at: i64,
    pub text: String,
    pub status: String,
}

/// A block (task item, paragraph, heading…) carrying one or more inline reminders for a given date.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ReminderBlock {
    pub page_id: String,
    pub at: String,
    pub source_at: String,
    pub times: Vec<String>,
    pub text: String,
    pub kind: String,
    pub status: Option<String>,
    pub repeat: String,
    pub until: Option<String>,
    pub is_missed: bool,
}

/// A single expanded inline reminder occurrence in a date range, used for OS notifications.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ReminderOccurrence {
    pub key: String,
    pub page_id: String,
    pub at: String,
    pub text: String,
    pub repeat: String,
}

fn days_in_month(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        _ => 0,
    }
}

fn parse_ymd(s: &str) -> Option<(i32, u32, u32)> {
    let bytes = s.as_bytes();
    if bytes.len() < 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let y: i32 = s[0..4].parse().ok()?;
    let m: u32 = s[5..7].parse().ok()?;
    let d: u32 = s[8..10].parse().ok()?;
    let dim = days_in_month(y, m);
    if !(1..=12).contains(&m) || dim == 0 || !(1..=dim).contains(&d) {
        return None;
    }
    Some((y, m, d))
}

/// Howard Hinnant's civil-to-days conversion (days since 1970-01-01).
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = i64::from(y) - if m <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (i64::from(m) + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Inverse of `days_from_civil`.
fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (mp + if mp < 10 { 3 } else { -9 }) as u32;
    let y = (y + if m <= 2 { 1 } else { 0 }) as i32;
    (y, m, d)
}

fn format_ymd(y: i32, m: u32, d: u32) -> String {
    format!("{y:04}-{m:02}-{d:02}")
}

fn add_days_ymd(ymd: &str, delta: i64) -> Option<String> {
    let (y, m, d) = parse_ymd(ymd)?;
    let (ny, nm, nd) = civil_from_days(days_from_civil(y, m, d) + delta);
    Some(format_ymd(ny, nm, nd))
}

fn norm_repeat(raw: Option<&str>) -> &'static str {
    match raw {
        Some("daily") => "daily",
        Some("weekly") => "weekly",
        Some("monthly") => "monthly",
        _ => "none",
    }
}

struct InlineReminderChip<'a> {
    at: &'a str,
    repeat: &'static str,
    until: Option<&'a str>,
}

/// Expands a reminder's occurrence dates (`YYYY-MM-DD`) overlapping `[from, to]` inclusive.
fn expand_reminder_dates(at: &str, repeat: &str, until: Option<&str>, from: &str, to: &str) -> Vec<String> {
    let Some((sy, sm, sd)) = at.get(0..10).and_then(parse_ymd) else {
        return Vec::new();
    };
    let Some((fy, fm, fd)) = parse_ymd(from) else { return Vec::new() };
    let Some((ty, tm, td)) = parse_ymd(to) else { return Vec::new() };

    let start_date = format_ymd(sy, sm, sd);
    let cap_str = match until.filter(|u| parse_ymd(u).is_some()) {
        Some(u) if u < to => u,
        _ => to,
    };
    let Some((cy, cm, cd)) = parse_ymd(cap_str) else { return Vec::new() };
    let start_days = days_from_civil(sy, sm, sd);
    let from_days = days_from_civil(fy, fm, fd);
    let to_days = days_from_civil(ty, tm, td);
    let cap_days = days_from_civil(cy, cm, cd).min(to_days);

    if from_days > cap_days || start_days > cap_days {
        return Vec::new();
    }

    let repeat = norm_repeat(Some(repeat));
    if repeat == "none" {
        return if start_days >= from_days && start_days <= cap_days {
            vec![start_date]
        } else {
            Vec::new()
        };
    }

    let mut out = Vec::new();
    match repeat {
        "daily" => {
            let start_i = (from_days - start_days).max(0);
            for offset in 0..4000 {
                let d = start_days + start_i + offset;
                if d > cap_days {
                    break;
                }
                let (y, m, day) = civil_from_days(d);
                out.push(format_ymd(y, m, day));
            }
        }
        "weekly" => {
            let start_i = (from_days - start_days).max(0) / 7;
            for step in 0..1000 {
                let d = start_days + (start_i + step) * 7;
                if d > cap_days {
                    break;
                }
                if d >= from_days {
                    let (y, m, day) = civil_from_days(d);
                    out.push(format_ymd(y, m, day));
                }
            }
        }
        "monthly" => {
            let mut i = ((fy - sy) * 12 + (fm as i32 - sm as i32) - 1).max(0);
            for _ in 0..500 {
                let total_m = sy * 12 + (sm as i32 - 1) + i;
                let y = total_m.div_euclid(12);
                let m = (total_m.rem_euclid(12) + 1) as u32;
                let dim = days_in_month(y, m);
                let first_day_of_m = days_from_civil(y, m, 1);
                if first_day_of_m > cap_days {
                    break;
                }
                if sd <= dim {
                    let d = days_from_civil(y, m, sd);
                    if d > cap_days {
                        break;
                    }
                    if d >= from_days {
                        out.push(format_ymd(y, m, sd));
                    }
                }
                i += 1;
            }
        }
        _ => {}
    }
    out
}

const TAGGED: [Table; 4] = [Table::Pages, Table::Assignments, Table::Events, Table::Files];

/// Text of an inline run. `titles` names linked items; without it, links
/// are written as their ids (a stable key that survives renames).
pub(crate) fn inline_text(node: &Value, titles: Option<&HashMap<String, String>>, out: &mut String) {
    match node.get("type").and_then(Value::as_str) {
        Some("text") => out.push_str(node.get("text").and_then(Value::as_str).unwrap_or("")),
        Some("hardBreak") => out.push(' '),
        Some("inlineMath") => {
            out.push('$');
            out.push_str(node.pointer("/attrs/latex").and_then(Value::as_str).unwrap_or(""));
            out.push('$');
        }
        Some("mention") => {
            let id = node.pointer("/attrs/id").and_then(Value::as_str).unwrap_or("");
            match titles {
                Some(t) => out.push_str(t.get(id).map(String::as_str).unwrap_or("Untitled")),
                None => out.push_str(id),
            }
        }
        _ => {
            for child in node.get("content").and_then(Value::as_array).into_iter().flatten() {
                inline_text(child, titles, out);
            }
        }
    }
}

/// Readable text of a block, on one line.
pub(crate) fn block_text(node: Option<&Value>, titles: Option<&HashMap<String, String>>) -> String {
    let mut out = String::new();
    if let Some(node) = node {
        inline_text(node, titles, &mut out);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The first paragraph of a to-do item.
fn item_text(item: &Value, titles: Option<&HashMap<String, String>>) -> String {
    block_text(item.pointer("/content/0"), titles)
}

/// What Home and Flashcards need from a page body, worked out when it's
/// saved so they never parse every page (all JSON arrays).
pub(crate) struct Derived {
    /// Open to-dos as `[index, first paragraph]`.
    pub todos: String,
    /// Non-empty inline tasks as `[index, taskId, status, first paragraph]`.
    pub tasks: String,
    /// Flashcards as `[id, front, back]`.
    pub cards: String,
    /// Ids of the cards with something on the front (the ones that count).
    pub card_ids: String,
}

fn normalize_task_status(raw: &str, checked: bool) -> &'static str {
    match raw {
        "backlog" => "backlog",
        "todo" => "todo",
        "in_progress" => "in_progress",
        "waiting" => "waiting",
        "done" => "done",
        "canceled" => "canceled",
        _ => {
            if checked {
                "done"
            } else {
                "todo"
            }
        }
    }
}

pub(crate) fn derive(content: &str) -> Derived {
    let has_todos = content.contains("\"taskItem\"");
    let empty = || Derived { todos: "[]".into(), tasks: "[]".into(), cards: "[]".into(), card_ids: "[]".into() };
    if !has_todos {
        return empty();
    }
    let Ok(mut doc) = serde_json::from_str::<Value>(content) else { return empty() };
    let mut todos = Vec::new();
    let mut tasks = Vec::new();
    let mut index = 0usize;
    walk_todos(&mut doc, &mut |item| {
        let checked = item.pointer("/attrs/checked").and_then(Value::as_bool).unwrap_or(false);
        let raw_status = item.pointer("/attrs/status").and_then(Value::as_str).unwrap_or("");
        let status = normalize_task_status(raw_status, checked);
        let task_id = item.pointer("/attrs/id").and_then(Value::as_str).unwrap_or("");
        let created_at = item.pointer("/attrs/createdAt").and_then(Value::as_i64).unwrap_or(0);
        let updated_at = item.pointer("/attrs/updatedAt").and_then(Value::as_i64).unwrap_or(0);
        let first = item.pointer("/content/0").cloned().unwrap_or(Value::Null);
        let has_text = !block_text(Some(&first), None).is_empty();
        if !checked && !matches!(status, "done" | "canceled") {
            todos.push(Value::Array(vec![index.into(), first.clone()]));
        }
        if has_text {
            tasks.push(Value::Array(vec![
                index.into(),
                Value::String(task_id.to_string()),
                Value::String(status.to_string()),
                created_at.into(),
                updated_at.into(),
                first,
            ]));
        }
        index += 1;
    });
    Derived {
        todos: Value::Array(todos).to_string(),
        tasks: Value::Array(tasks).to_string(),
        card_ids: "[]".into(),
        cards: "[]".into(),
    }
}

/// Visits every to-do item in document order (an item before its nested ones).
fn walk_todos(node: &mut Value, f: &mut dyn FnMut(&mut Value)) {
    if node.get("type").and_then(Value::as_str) == Some("taskItem") {
        f(node);
    }
    if let Some(children) = node.get_mut("content").and_then(Value::as_array_mut) {
        for child in children {
            walk_todos(child, f);
        }
    }
}

fn earliest_reminder_at(node: &Value) -> Option<String> {
    let mut best: Option<String> = None;
    if let Some(children) = node.get("content").and_then(Value::as_array) {
        for child in children {
            if child.get("type").and_then(Value::as_str) == Some("reminder") {
                if let Some(at) = child.pointer("/attrs/at").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                    if best.as_ref().map_or(true, |b| at < b.as_str()) {
                        best = Some(at.to_string());
                    }
                }
            }
        }
    }
    best
}

impl Db {
    pub fn list_tags(&self) -> Result<Vec<Tag>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT name, color FROM tags WHERE deleted = 0 ORDER BY name")?;
        let rows = stmt.query_map([], |r| Ok(Tag { name: r.get(0)?, color: r.get(1)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// All pairs of (source_page_id, target_page_id) across live pages.
    pub fn list_page_links(&self) -> Result<Vec<(String, String)>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT p.id, l.target
             FROM page_links l
             JOIN pages p ON p.rid = l.page_rid
             JOIN pages t ON t.id = l.target
             WHERE p.deleted_at IS NULL AND t.deleted_at IS NULL AND p.id != l.target",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let mut pairs: Vec<(String, String)> = rows.collect::<rusqlite::Result<_>>()?;

        let mut rel_stmt = conn.prepare(
            "SELECT db_id, id FROM db_properties WHERE type = 'relation' AND deleted = 0",
        )?;
        let rel_rows = rel_stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut active_relations: HashMap<String, std::collections::HashSet<String>> = HashMap::new();
        for r in rel_rows.flatten() {
            active_relations.entry(r.0).or_default().insert(r.1);
        }

        let mut db_stmt = conn.prepare(
            "SELECT r.page_id, p.parent_id, r.cells
             FROM db_rows r
             JOIN pages p ON p.id = r.page_id
             WHERE p.deleted_at IS NULL",
        )?;
        let db_rows = db_stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        let mut live_stmt = conn.prepare("SELECT id FROM pages WHERE deleted_at IS NULL")?;
        let live_ids: std::collections::HashSet<String> = live_stmt
            .query_map([], |r| r.get(0))?
            .filter_map(std::result::Result::ok)
            .collect();

        for row in db_rows.flatten() {
            let (source_id, parent_id, cells) = row;
            let Some(parent_id) = parent_id else { continue };
            let Some(prop_ids) = active_relations.get(&parent_id) else { continue };

            if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&cells) {
                for prop_id in prop_ids {
                    if let Some(val) = map.get(prop_id) {
                        if let Some(arr) = val.as_array() {
                            for item in arr {
                                if let Some(target) = item.as_str() {
                                    if target != source_id && live_ids.contains(target) {
                                        pairs.push((source_id.clone(), target.to_string()));
                                    }
                                }
                            }
                        } else if let Some(target) = val.as_str() {
                            if target != source_id && live_ids.contains(target) {
                                pairs.push((source_id.clone(), target.to_string()));
                            }
                        }
                    }
                }
            }
        }
        Ok(pairs)
    }

    /// Replaces an item's tags. Returns the cleaned, de-duplicated list.
    pub fn set_item_tags(&self, table: Table, id: &str, tags: &[String]) -> Result<Vec<String>> {
        let mut clean: Vec<String> = Vec::new();
        for t in tags.iter().map(|t| clean_tag(t)).filter(|t| !t.is_empty()) {
            if !clean.contains(&t) {
                clean.push(t);
            }
        }
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let sql = format!("UPDATE {} SET tags = ?1 WHERE id = ?2", table.name());
        if tx.execute(&sql, params![serde_json::to_string(&clean)?, id])? == 0 {
            return fail("Item not found");
        }
        let stamp = crate::sync::tick(&tx)?;
        if table == crate::db::Table::Pages {
            crate::db::stamp_page(&tx, id, &["tags"], &stamp)?;
        }
        for t in &clean {
            let changed = tx.execute(
                "INSERT INTO tags (name, color, created_at, clock, deleted) VALUES (?1, '', ?2, ?3, 0)
                 ON CONFLICT(name) DO UPDATE SET deleted = 0",
                params![t, now(), stamp],
            )?;
            if changed > 0 {
                crate::sync::mark(&tx, "tag", t, &stamp)?;
            }
        }
        tx.commit()?;
        Ok(clean)
    }

    pub fn set_tag_color(&self, name: &str, color: &str) -> Result<()> {
        if color.len() > 16 || !color.chars().all(|c| c.is_ascii_alphanumeric()) {
            return fail("Unknown colour");
        }
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let stamp = crate::sync::tick(&tx)?;
        tx.execute(
            "INSERT INTO tags (name, color, created_at, clock, deleted) VALUES (?1, ?2, ?3, ?4, 0)
             ON CONFLICT(name) DO UPDATE SET color = excluded.color, clock = excluded.clock, deleted = 0",
            params![name, color, now(), stamp],
        )?;
        crate::sync::mark(&tx, "tag", name, &stamp)?;
        tx.commit()?;
        Ok(())
    }

    /// Renames a tag everywhere; renaming onto an existing tag merges them.
    /// `to = None` deletes the tag from every item.
    pub fn rename_tag(&self, from: &str, to: Option<&str>) -> Result<()> {
        let to = to.map(clean_tag);
        if to.as_deref() == Some("") {
            return fail("A tag needs a name");
        }
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let stamp = crate::sync::tick(&tx)?;
        let needle = format!("%{}%", serde_json::to_string(from)?);
        for table in TAGGED {
            let rows: Vec<(String, String)> = {
                let sql = format!("SELECT id, tags FROM {} WHERE tags LIKE ?1", table.name());
                let mut stmt = tx.prepare(&sql)?;
                let rows = stmt.query_map([&needle], |r| Ok((r.get(0)?, r.get(1)?)))?;
                rows.collect::<rusqlite::Result<_>>()?
            };
            for (id, raw) in rows {
                let mut tags: Vec<String> = Vec::new();
                for t in parse_tags(&raw) {
                    let t = if t == from { to.clone() } else { Some(t) };
                    if let Some(t) = t {
                        if !tags.contains(&t) {
                            tags.push(t);
                        }
                    }
                }
                let sql = format!("UPDATE {} SET tags = ?1 WHERE id = ?2", table.name());
                tx.execute(&sql, params![serde_json::to_string(&tags)?, id])?;
                if table == crate::db::Table::Pages {
                    crate::db::stamp_page(&tx, &id, &["tags"], &stamp)?;
                }
            }
        }
        match &to {
            Some(to) => {
                let color: String = tx
                    .query_row("SELECT color FROM tags WHERE name = ?1", [from], |r| r.get(0))
                    .optional()?
                    .unwrap_or_default();
                tx.execute(
                    "UPDATE tags SET deleted = 1, clock = ?1 WHERE name = ?2",
                    params![stamp, from],
                )?;
                crate::sync::mark(&tx, "tag", from, &stamp)?;
                tx.execute(
                    "INSERT INTO tags (name, color, created_at, clock, deleted) VALUES (?1, ?2, ?3, ?4, 0)
                     ON CONFLICT (name) DO UPDATE SET color = case when tags.color = '' then excluded.color else tags.color end,
                                                      clock = excluded.clock, deleted = 0",
                    params![to, color, now(), stamp],
                )?;
                crate::sync::mark(&tx, "tag", to, &stamp)?;
            }
            None => {
                tx.execute(
                    "UPDATE tags SET deleted = 1, clock = ?1 WHERE name = ?2",
                    params![stamp, from],
                )?;
                crate::sync::mark(&tx, "tag", from, &stamp)?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Live pages whose content links to `id` (a page, assignment, event or file).
    pub fn backlinks(&self, id: &str) -> Result<Vec<String>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT p.id FROM page_links l JOIN pages p ON p.rid = l.page_rid
             WHERE l.target = ?1 AND p.deleted_at IS NULL AND p.id != ?1
             ORDER BY p.updated_at DESC",
        )?;
        let rows = stmt.query_map([id], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Titles of everything a mention can point at.
    pub(crate) fn titles(&self) -> Result<HashMap<String, String>> {
        let conn = self.conn();
        let mut map = HashMap::new();
        for sql in [
            "SELECT id, title FROM pages",
            "SELECT id, title FROM assignments",
            "SELECT id, title FROM events",
            "SELECT id, name FROM files",
        ] {
            let mut stmt = conn.prepare(sql)?;
            let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
            for (id, title) in rows.flatten() {
                map.insert(id, title);
            }
        }
        Ok(map)
    }

    /// Every unchecked to-do in live pages, page by page in sidebar order.
    pub fn list_todos(&self) -> Result<Vec<Todo>> {
        let titles = self.titles()?;
        let pages: Vec<(String, String)> = {
            let conn = self.conn();
            let mut stmt = conn.prepare(
                "SELECT p.id, d.todos FROM page_derived d JOIN pages p ON p.rid = d.rid
                 WHERE p.deleted_at IS NULL AND d.todos != '[]'
                 ORDER BY p.updated_at DESC",
            )?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let mut out = Vec::new();
        for (page_id, raw) in pages {
            let Ok(items) = serde_json::from_str::<Vec<(usize, Value)>>(&raw) else { continue };
            for (index, first) in items {
                let text = block_text(Some(&first), Some(&titles));
                if !text.is_empty() {
                    out.push(Todo { page_id: page_id.clone(), index, text, key: block_text(Some(&first), None) });
                }
            }
        }
        Ok(out)
    }

    /// Every non-empty inline `taskItem` across live non-legacy-task pages.
    pub fn list_inline_tasks(&self) -> Result<Vec<InlineTask>> {
        let titles = self.titles()?;
        let pages: Vec<(String, i64, i64, String)> = {
            let conn = self.conn();
            let mut stmt = conn.prepare(
                "SELECT p.id, p.created_at, p.updated_at, d.tasks FROM page_derived d JOIN pages p ON p.rid = d.rid
                 WHERE p.deleted_at IS NULL
                   AND p.id != 'system-tasks'
                   AND COALESCE(p.parent_id, '') != 'system-tasks'
                   AND d.tasks != '[]'
                 ORDER BY p.updated_at DESC",
            )?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let mut out = Vec::new();
        for (page_id, page_created_at, page_updated_at, raw) in pages {
            if let Ok(items) = serde_json::from_str::<Vec<(usize, String, String, i64, i64, Value)>>(&raw) {
                for (index, task_id, status, item_created, item_updated, first) in items {
                    let text = block_text(Some(&first), Some(&titles));
                    if text.is_empty() {
                        continue;
                    }
                    let id = if task_id.is_empty() {
                        format!("{page_id}:{index}")
                    } else {
                        format!("{page_id}:{task_id}")
                    };
                    let created_at = if item_created > 0 { item_created } else { page_created_at };
                    let updated_at = if item_updated > 0 { item_updated } else { page_updated_at };
                    let reminder_at = earliest_reminder_at(&first);
                    out.push(InlineTask { id, page_id: page_id.clone(), index, text, status, created_at, updated_at, reminder_at });
                }
            } else if let Ok(items) = serde_json::from_str::<Vec<(usize, String, String, Value)>>(&raw) {
                for (index, task_id, status, first) in items {
                    let text = block_text(Some(&first), Some(&titles));
                    if text.is_empty() {
                        continue;
                    }
                    let id = if task_id.is_empty() {
                        format!("{page_id}:{index}")
                    } else {
                        format!("{page_id}:{task_id}")
                    };
                    let reminder_at = earliest_reminder_at(&first);
                    out.push(InlineTask {
                        id,
                        page_id: page_id.clone(),
                        index,
                        text,
                        status,
                        created_at: page_created_at,
                        updated_at: page_updated_at,
                        reminder_at,
                    });
                }
            }
        }
        Ok(out)
    }

    /// Every block across live pages that has at least one inline reminder matching `date`
    /// (including repeating reminders and, when `missed_from` is provided, missed past
    /// occurrences in `[missed_from, date)`). Completed tasks are included identically to text.
    pub fn list_reminders_for_date(&self, date: &str, missed_from: Option<&str>) -> Result<Vec<ReminderBlock>> {
        let yesterday = add_days_ymd(date, -1);
        let missed_window = missed_from.and_then(|mf| {
            yesterday.as_ref().and_then(|y| if mf <= y.as_str() { Some((mf, y.clone())) } else { None })
        });
        let mut out = Vec::new();
        self.walk_reminder_blocks(|page_id, _block_key, block_kind, task_status, text, chips| {
            let mut on_date: Vec<(String, &str, &str, Option<&str>)> = Vec::new();
            let mut missed: Vec<(String, &str, &str, Option<&str>)> = Vec::new();
            for chip in chips {
                let time = chip.at.get(11..16).filter(|t| !t.is_empty());
                let format_occ = |d: &str| match time {
                    Some(t) => format!("{d}T{t}"),
                    None => d.to_string(),
                };
                if !expand_reminder_dates(chip.at, chip.repeat, chip.until, date, date).is_empty() {
                    on_date.push((format_occ(date), chip.at, chip.repeat, chip.until));
                } else if let Some((mf, ref yest)) = missed_window {
                    let past = expand_reminder_dates(chip.at, chip.repeat, chip.until, mf, yest);
                    let picked = if chip.repeat != "none" { past.last() } else { past.first() };
                    if let Some(d) = picked {
                        missed.push((format_occ(d), chip.at, chip.repeat, chip.until));
                    }
                }
            }
            if !on_date.is_empty() {
                on_date.sort_by(|a, b| a.0.cmp(&b.0));
                let first = &on_date[0];
                out.push(ReminderBlock {
                    page_id: page_id.to_string(),
                    at: first.0.clone(),
                    source_at: first.1.to_string(),
                    times: on_date.iter().map(|x| x.0.clone()).collect(),
                    text: text.clone(),
                    kind: block_kind.to_string(),
                    status: task_status.map(str::to_string),
                    repeat: first.2.to_string(),
                    until: first.3.map(str::to_string),
                    is_missed: false,
                });
            }
            if !missed.is_empty() {
                missed.sort_by(|a, b| b.0.cmp(&a.0));
                let first = &missed[0];
                out.push(ReminderBlock {
                    page_id: page_id.to_string(),
                    at: first.0.clone(),
                    source_at: first.1.to_string(),
                    times: missed.iter().map(|x| x.0.clone()).collect(),
                    text: text.clone(),
                    kind: block_kind.to_string(),
                    status: task_status.map(str::to_string),
                    repeat: first.2.to_string(),
                    until: first.3.map(str::to_string),
                    is_missed: true,
                });
            }
        })?;
        out.sort_by(|a, b| match (a.is_missed, b.is_missed) {
            (false, true) => std::cmp::Ordering::Less,
            (true, false) => std::cmp::Ordering::Greater,
            (false, false) => a.at.cmp(&b.at),
            (true, true) => b.at.cmp(&a.at),
        });
        Ok(out)
    }

    /// Expands all inline reminders across live pages occurring in `[from, to]` inclusive.
    pub fn list_reminders_in_range(&self, from: &str, to: &str) -> Result<Vec<ReminderOccurrence>> {
        let mut out = Vec::new();
        self.walk_reminder_blocks(|page_id, block_key, _block_kind, _task_status, text, chips| {
            for (idx, chip) in chips.iter().enumerate() {
                let time = chip.at.get(11..16).filter(|t| !t.is_empty());
                for d in expand_reminder_dates(chip.at, chip.repeat, chip.until, from, to) {
                    let occ_at = match time {
                        Some(t) => format!("{d}T{t}"),
                        None => d,
                    };
                    out.push(ReminderOccurrence {
                        key: format!("i:{page_id}:{block_key}:{idx}:{occ_at}"),
                        page_id: page_id.to_string(),
                        at: occ_at,
                        text: text.clone(),
                        repeat: chip.repeat.to_string(),
                    });
                }
            }
        })?;
        out.sort_by(|a, b| a.at.cmp(&b.at));
        Ok(out)
    }

    fn walk_reminder_blocks<F>(&self, mut visit: F) -> Result<()>
    where
        F: FnMut(&str, &str, &str, Option<&str>, &String, &[InlineReminderChip<'_>]),
    {
        let titles = self.titles()?;
        let pages: Vec<(String, String)> = {
            let conn = self.conn();
            let mut stmt = conn.prepare(
                "SELECT p.id, c.content FROM page_content c JOIN pages p ON p.rid = c.rid
                 WHERE p.deleted_at IS NULL AND c.content LIKE '%\"reminder\"%'",
            )?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };

        fn walk<'a, F>(
            node: &'a Value,
            page_id: &str,
            task_key: Option<&str>,
            task_status: Option<&str>,
            titles: &HashMap<String, String>,
            seq: &mut usize,
            visit: &mut F,
        ) where
            F: FnMut(&str, &str, &str, Option<&str>, &String, &[InlineReminderChip<'_>]),
        {
            let Some(kind) = node.get("type").and_then(Value::as_str) else { return };
            if kind == "taskItem" {
                let checked = node.pointer("/attrs/checked").and_then(Value::as_bool).unwrap_or(false);
                let raw_status = node.pointer("/attrs/status").and_then(Value::as_str).unwrap_or("");
                let status = normalize_task_status(raw_status, checked);
                let tid = node.pointer("/attrs/id").and_then(Value::as_str).filter(|s| !s.is_empty());
                if let Some(children) = node.get("content").and_then(Value::as_array) {
                    for (idx, child) in children.iter().enumerate() {
                        walk(
                            child,
                            page_id,
                            if idx == 0 { tid } else { None },
                            if idx == 0 { Some(status) } else { None },
                            titles,
                            seq,
                            visit,
                        );
                    }
                }
                return;
            }

            if let Some(children) = node.get("content").and_then(Value::as_array) {
                let mut chips: Vec<InlineReminderChip<'a>> = Vec::new();
                for child in children {
                    if child.get("type").and_then(Value::as_str) == Some("reminder") {
                        let at = child.pointer("/attrs/at").and_then(Value::as_str).unwrap_or("");
                        if !at.is_empty() {
                            let repeat = norm_repeat(child.pointer("/attrs/repeat").and_then(Value::as_str));
                            let until = child
                                .pointer("/attrs/until")
                                .and_then(Value::as_str)
                                .filter(|s| !s.is_empty());
                            chips.push(InlineReminderChip { at, repeat, until });
                        }
                    }
                }
                if !chips.is_empty() {
                    let my_seq = *seq;
                    *seq += 1;
                    let fallback;
                    let block_key = match task_key {
                        Some(k) => k,
                        None => {
                            fallback = my_seq.to_string();
                            &fallback
                        }
                    };
                    let block_kind = if task_status.is_some() { "taskItem" } else { kind };
                    let text = block_text(Some(node), Some(titles));
                    visit(page_id, block_key, block_kind, task_status, &text, &chips);
                }
                for child in children {
                    walk(child, page_id, None, None, titles, seq, visit);
                }
            }
        }

        for (page_id, raw) in pages {
            let Ok(doc) = serde_json::from_str::<Value>(&raw) else { continue };
            let mut seq = 0;
            walk(&doc, &page_id, None, None, &titles, &mut seq, &mut visit);
        }
        Ok(())
    }

    fn mutate_page_doc<F, R>(&self, page_id: &str, f: F) -> Result<(i64, R)>
    where
        F: FnOnce(&mut Value, i64, i64) -> Result<R>,
    {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let row: Option<(i64, i64, String)> = tx
            .query_row(
                "SELECT rid, created_at, content FROM pages JOIN page_content USING (rid) WHERE id = ?1 AND deleted_at IS NULL",
                [page_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((rid, created_at, content)) = row else {
            return fail("Page not found");
        };
        let Ok(mut doc) = serde_json::from_str::<Value>(&content) else {
            return fail("This page hasn't been opened yet");
        };
        let ts = now();
        let out = f(&mut doc, created_at, ts)?;
        let content = serde_json::to_string(&doc)?;
        tx.execute("UPDATE page_content SET content = ?1 WHERE rid = ?2", params![content, rid])?;
        tx.execute("UPDATE pages SET updated_at = ?1 WHERE rid = ?2", params![ts, rid])?;
        // Clear any stale Yjs snapshot so the next editor open re-seeds from updated content.
        tx.execute("DELETE FROM page_yjs WHERE id = ?1", [page_id])?;
        crate::db::index_content(&tx, rid, &content)?;
        let stamp = crate::sync::tick(&tx)?;
        crate::db::stamp_page(&tx, page_id, &["content"], &stamp)?;
        tx.commit()?;
        Ok((ts, out))
    }

    /// Checks or unchecks a to-do in a page. `key` must still match the item,
    /// so a page edited in the meantime is never changed in the wrong place.
    /// Returns the page's new `updated_at`.
    pub fn set_todo(&self, page_id: &str, index: usize, key: &str, checked: bool) -> Result<i64> {
        let (ts, _) = self.mutate_page_doc(page_id, |doc, created_at, ts| {
            let mut at = 0;
            let mut found = false;
            walk_todos(doc, &mut |item| {
                if at == index && item_text(item, None) == key {
                    if let Some(attrs) = item.get_mut("attrs").and_then(Value::as_object_mut) {
                        attrs.insert("checked".into(), Value::Bool(checked));
                        attrs.insert("status".into(), Value::String(if checked { "done" } else { "todo" }.into()));
                        if !attrs.get("createdAt").and_then(Value::as_i64).is_some_and(|v| v > 0) {
                            attrs.insert("createdAt".into(), created_at.into());
                        }
                        attrs.insert("updatedAt".into(), ts.into());
                        found = true;
                    }
                }
                at += 1;
            });
            if !found {
                return fail("That to-do changed. Refresh and try again.");
            }
            Ok(())
        })?;
        Ok(ts)
    }

    /// Updates an inline `taskItem`'s status and/or title directly inside its parent page.
    pub fn update_inline_task(
        &self,
        page_id: &str,
        index: usize,
        task_id: Option<&str>,
        status: Option<&str>,
        text: Option<&str>,
    ) -> Result<UpdateInlineTask> {
        const VALID: &[&str] = &["backlog", "todo", "in_progress", "waiting", "done", "canceled"];
        if let Some(s) = status {
            if !VALID.contains(&s) {
                return fail("Unknown task status");
            }
        }
        let cleaned_text = text.map(|raw| raw.replace(['\r', '\n'], " ").trim().to_string());
        if let Some(ref t) = cleaned_text {
            if t.is_empty() {
                return fail("Task title cannot be empty");
            }
        }
        let titles = self.titles().unwrap_or_default();
        let wanted_id = task_id.unwrap_or("");
        let (ts, (new_text, new_status)) = self.mutate_page_doc(page_id, |doc, created_at, ts| {
            let mut at = 0usize;
            let mut found = false;
            let mut out_text = String::new();
            let mut out_status = String::new();
            walk_todos(doc, &mut |item| {
                if found {
                    at += 1;
                    return;
                }
                let item_id = item.pointer("/attrs/id").and_then(Value::as_str).unwrap_or("");
                let is_match = if !item_id.is_empty() && !wanted_id.is_empty() {
                    item_id == wanted_id
                } else {
                    item_id.is_empty() && at == index
                };
                if is_match {
                    let obj = item.as_object_mut();
                    if let Some(map) = obj {
                        let attrs = map
                            .entry("attrs")
                            .or_insert_with(|| Value::Object(Default::default()));
                        if let Some(a) = attrs.as_object_mut() {
                            if !a.get("createdAt").and_then(Value::as_i64).is_some_and(|v| v > 0) {
                                a.insert("createdAt".into(), created_at.into());
                            }
                            a.insert("updatedAt".into(), ts.into());
                            if let Some(s) = status {
                                a.insert("status".into(), Value::String(s.to_string()));
                                a.insert("checked".into(), Value::Bool(s == "done" || s == "canceled"));
                            }
                            let checked = a.get("checked").and_then(Value::as_bool).unwrap_or(false);
                            let raw_s = a.get("status").and_then(Value::as_str).unwrap_or("");
                            out_status = normalize_task_status(raw_s, checked).to_string();
                        }
                        if let Some(ref next_text) = cleaned_text {
                            let content = map
                                .entry("content")
                                .or_insert_with(|| Value::Array(Vec::new()));
                            if let Some(blocks) = content.as_array_mut() {
                                if blocks.is_empty() {
                                    blocks.push(serde_json::json!({ "type": "paragraph", "content": [] }));
                                }
                                if let Some(first) = blocks[0].as_object_mut() {
                                    first.insert(
                                        "content".into(),
                                        Value::Array(vec![serde_json::json!({ "type": "text", "text": next_text })]),
                                    );
                                }
                            }
                        }
                    }
                    out_text = item_text(item, Some(&titles));
                    found = true;
                }
                at += 1;
            });
            if !found {
                return fail("That task changed. Refresh and try again.");
            }
            Ok((out_text, out_status))
        })?;
        Ok(UpdateInlineTask {
            updated_at: ts,
            page_updated_at: ts,
            text: new_text,
            status: new_status,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::PagePatch;
    use std::path::PathBuf;

    fn temp_db() -> Db {
        let dir: PathBuf = std::env::temp_dir().join(format!("td-test-{}", uuid::Uuid::new_v4().simple()));
        Db::open(&dir).expect("open db")
    }

    #[test]
    fn tags_are_cleaned_renamed_and_deleted() {
        let db = temp_db();
        let page = db.create_page(None, None, "Notes", "").unwrap();
        let tags = db
            .set_item_tags(Table::Pages, &page.id, &["#Final Exam".into(), "final-exam".into(), " ".into(), "bio".into()])
            .unwrap();
        assert_eq!(tags, vec!["final-exam", "bio"]);
        let f = db.import_file(b"x", "a.txt", "").unwrap();
        db.set_item_tags(Table::Files, &f.id, &["bio".into()]).unwrap();
        db.set_tag_color("bio", "green").unwrap();

        // Renaming onto an existing tag merges and keeps one copy.
        db.rename_tag("final-exam", Some("bio")).unwrap();
        let p = db.get_page(&page.id).unwrap().meta;
        assert_eq!(p.tags, vec!["bio"]);
        let names: Vec<String> = db.list_tags().unwrap().into_iter().map(|t| t.name).collect();
        assert_eq!(names, vec!["bio"]);

        db.rename_tag("bio", Some("Biology 101")).unwrap();
        assert_eq!(db.list_files().unwrap()[0].tags, vec!["biology-101"]);
        assert_eq!(db.list_tags().unwrap()[0].color, "green", "colour follows a rename");

        db.rename_tag("biology-101", None).unwrap();
        assert!(db.get_page(&page.id).unwrap().meta.tags.is_empty());
        assert!(db.list_tags().unwrap().is_empty());
        assert!(db.set_item_tags(Table::Events, "nope", &[]).is_err());
    }

    #[test]
    fn backlinks_find_pages_that_mention_an_item() {
        let db = temp_db();
        let target = db.create_page(None, None, "Target", "").unwrap();
        let linker = db.create_page(None, None, "Linker", "").unwrap();
        let content = format!(r#"{{"type":"doc","content":[{{"type":"mention","attrs":{{"id":"{}"}}}}]}}"#, target.id);
        db.update_page(&linker.id, PagePatch { content: Some(content), ..Default::default() }).unwrap();
        assert_eq!(db.backlinks(&target.id).unwrap(), vec![linker.id.clone()]);
        assert!(db.backlinks(&linker.id).unwrap().is_empty());
        db.trash_page(&linker.id).unwrap();
        assert!(db.backlinks(&target.id).unwrap().is_empty(), "trashed pages don't count");
    }

    #[test]
    fn todos_roll_up_and_toggle_safely() {
        let db = temp_db();
        let other = db.create_page(None, None, "Reading list", "").unwrap();
        let page = db.create_page(None, None, "Week 3", "").unwrap();
        let content = format!(
            r#"{{"type":"doc","content":[{{"type":"taskList","content":[
              {{"type":"taskItem","attrs":{{"checked":true}},"content":[{{"type":"paragraph","content":[{{"type":"text","text":"Done already"}}]}}]}},
              {{"type":"taskItem","attrs":{{"checked":false}},"content":[
                {{"type":"paragraph","content":[{{"type":"text","text":"Read "}},{{"type":"mention","attrs":{{"id":"{}"}}}}]}},
                {{"type":"taskList","content":[{{"type":"taskItem","attrs":{{"checked":false}},"content":[{{"type":"paragraph","content":[{{"type":"text","text":"Nested step"}}]}}]}}]}}
              ]}}
            ]}}]}}"#,
            other.id
        );
        db.update_page(&page.id, PagePatch { content: Some(content), ..Default::default() }).unwrap();

        let todos = db.list_todos().unwrap();
        let texts: Vec<&str> = todos.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(texts, vec!["Read Reading list", "Nested step"]);
        assert_eq!((todos[0].index, todos[1].index), (1, 2));

        // A stale key is refused; the right one checks the item off.
        assert!(db.set_todo(&page.id, 1, "something else", true).is_err());
        db.set_todo(&page.id, todos[0].index, &todos[0].key, true).unwrap();
        let left: Vec<String> = db.list_todos().unwrap().into_iter().map(|t| t.text).collect();
        assert_eq!(left, vec!["Nested step"]);
        // Renaming the linked page doesn't break the key.
        db.update_page(&other.id, PagePatch { title: Some("Books".into()), ..Default::default() }).unwrap();
        db.set_todo(&page.id, todos[0].index, &todos[0].key, false).unwrap();
        assert_eq!(db.list_todos().unwrap()[0].text, "Read Books");
    }

    #[test]
    fn inline_tasks_index_all_statuses_and_skip_empty() {
        let db = temp_db();
        let page = db.create_page(None, None, "Sprint", "").unwrap();
        let content = r#"{"type":"doc","content":[{"type":"taskList","content":[
            {"type":"taskItem","attrs":{"id":"t1","checked":false,"status":"in_progress"},"content":[{"type":"paragraph","content":[{"type":"text","text":"Build UI"}]}]},
            {"type":"taskItem","attrs":{"id":"t2","checked":true,"status":"canceled","createdAt":1700000000000,"updatedAt":1700000005000},"content":[{"type":"paragraph","content":[{"type":"text","text":"Drop old flow"}]}]},
            {"type":"taskItem","attrs":{"id":"t3","checked":false,"status":"todo"},"content":[{"type":"paragraph","content":[]}]}
        ]}]}"#;
        db.update_page(&page.id, PagePatch { content: Some(content.into()), ..Default::default() }).unwrap();

        let tasks = db.list_inline_tasks().unwrap();
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].text, "Build UI");
        assert_eq!(tasks[0].status, "in_progress");
        assert!(tasks[0].created_at > 0);
        assert!(tasks[0].updated_at >= tasks[0].created_at);
        assert_eq!(tasks[1].text, "Drop old flow");
        assert_eq!(tasks[1].status, "canceled");
        assert_eq!(tasks[1].created_at, 1_700_000_000_000);
        assert_eq!(tasks[1].updated_at, 1_700_000_005_000);
    }

    #[test]
    fn inline_tasks_update_status_and_title_keeps_nested_and_clears_yjs() {
        let db = temp_db();
        let page = db.create_page(None, None, "Plan", "").unwrap();
        let content = r#"{"type":"doc","content":[{"type":"taskList","content":[
            {"type":"taskItem","attrs":{"id":"t1","checked":false,"status":"todo"},"content":[
                {"type":"paragraph","content":[{"type":"text","text":"Parent task"}]},
                {"type":"taskList","content":[
                    {"type":"taskItem","attrs":{"id":"t2","checked":false,"status":"todo"},"content":[{"type":"paragraph","content":[{"type":"text","text":"Child step"}]}]}
                ]}
            ]}
        ]}]}"#;
        db.update_page(&page.id, PagePatch { content: Some(content.into()), ..Default::default() }).unwrap();
        db.save_page_yjs(&page.id, &[1, 2, 3, 4]).unwrap();

        let res = db
            .update_inline_task(&page.id, 0, Some("t1"), Some("in_progress"), Some("Renamed parent"))
            .unwrap();
        assert_eq!(res.text, "Renamed parent");
        assert_eq!(res.status, "in_progress");
        assert!(db.get_page_yjs(&page.id).unwrap().is_empty(), "stale yjs snapshot cleared after offline task edit");

        let tasks = db.list_inline_tasks().unwrap();
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].text, "Renamed parent");
        assert_eq!(tasks[0].status, "in_progress");
        assert_eq!(tasks[1].text, "Child step", "nested sub-task preserved");
    }

    #[test]
    fn list_reminders_for_date_collects_tasks_and_paragraphs() {
        let db = temp_db();
        let page = db.create_page(None, None, "Notes", "").unwrap();
        let content = r#"{"type":"doc","content":[
            {"type":"paragraph","content":[{"type":"text","text":"Call Alex "},{"type":"reminder","attrs":{"at":"2026-12-02T17:30"}}]},
            {"type":"taskList","content":[
                {"type":"taskItem","attrs":{"id":"t1","checked":false,"status":"in_progress"},"content":[
                    {"type":"paragraph","content":[{"type":"text","text":"Submit report "},{"type":"reminder","attrs":{"at":"2026-12-02T09:00"}},{"type":"reminder","attrs":{"at":"2026-12-02T11:00"}}]}
                ]},
                {"type":"taskItem","attrs":{"id":"t2","checked":false,"status":"todo"},"content":[
                    {"type":"paragraph","content":[{"type":"text","text":"Tomorrow task "},{"type":"reminder","attrs":{"at":"2026-12-03T10:00"}}]}
                ]}
            ]},
            {"type":"paragraph","content":[{"type":"reminder","attrs":{"at":"2026-12-02T08:00"}}]}
        ]}"#;
        db.update_page(&page.id, PagePatch { content: Some(content.into()), ..Default::default() }).unwrap();

        let dec2 = db.list_reminders_for_date("2026-12-02", None).unwrap();
        assert_eq!(dec2.len(), 3);
        assert_eq!(dec2[0].at, "2026-12-02T08:00");
        assert_eq!(dec2[0].text, "");
        assert_eq!(dec2[1].kind, "taskItem");
        assert_eq!(dec2[1].status.as_deref(), Some("in_progress"));
        assert_eq!(dec2[1].text, "Submit report");
        assert_eq!(dec2[1].times, vec!["2026-12-02T09:00", "2026-12-02T11:00"]);
        assert_eq!(dec2[2].kind, "paragraph");
        assert_eq!(dec2[2].text, "Call Alex");

        let dec3 = db.list_reminders_for_date("2026-12-03", None).unwrap();
        assert_eq!(dec3.len(), 1);
        assert_eq!(dec3[0].text, "Tomorrow task");
    }

    #[test]
    fn list_reminders_expands_repeats_missed_and_completed_tasks() {
        let db = temp_db();
        let page = db.create_page(None, None, "Planner", "").unwrap();
        let content = r#"{"type":"doc","content":[
            {"type":"paragraph","content":[{"type":"text","text":"Daily standup "},{"type":"reminder","attrs":{"at":"2026-11-30T09:30","repeat":"daily","until":"2026-12-03"}}]},
            {"type":"paragraph","content":[{"type":"text","text":"Weekly review "},{"type":"reminder","attrs":{"at":"2026-11-24T18:00","repeat":"weekly"}}]},
            {"type":"paragraph","content":[{"type":"text","text":"Monthly bill "},{"type":"reminder","attrs":{"at":"2026-10-30T10:00","repeat":"monthly"}}]},
            {"type":"paragraph","content":[{"type":"text","text":"End-of-month bill "},{"type":"reminder","attrs":{"at":"2026-01-31T10:00","repeat":"monthly"}}]},
            {"type":"taskList","content":[
                {"type":"taskItem","attrs":{"id":"done1","checked":true,"status":"done"},"content":[
                    {"type":"paragraph","content":[{"type":"text","text":"Done but reminded "},{"type":"reminder","attrs":{"at":"2026-12-01T15:00"}}]}
                ]}
            ]}
        ]}"#;
        db.update_page(&page.id, PagePatch { content: Some(content.into()), ..Default::default() }).unwrap();

        // Viewing Today (2026-12-02) with 14-day missed lookback:
        let today = db.list_reminders_for_date("2026-12-02", Some("2026-11-18")).unwrap();
        // Daily matches today -> not marked missed.
        assert!(today.iter().any(|r| r.text == "Daily standup" && !r.is_missed && r.at == "2026-12-02T09:30" && r.repeat == "daily"));
        // Weekly (Nov 24 -> Dec 1 -> Dec 8): Dec 1 missed on Dec 2!
        assert!(today.iter().any(|r| r.text == "Weekly review" && r.is_missed && r.at == "2026-12-01T18:00" && r.repeat == "weekly"));
        // Monthly Oct 30 -> Nov 30 (missed on Dec 2)!
        assert!(today.iter().any(|r| r.text == "Monthly bill" && r.is_missed && r.at == "2026-11-30T10:00"));
        // Completed task keeps showing as missed on Dec 2:
        assert!(today.iter().any(|r| r.text == "Done but reminded" && r.is_missed && r.status.as_deref() == Some("done")));

        // Past until=2026-12-03 -> Dec 4 does not include Daily standup:
        let dec4 = db.list_reminders_for_date("2026-12-04", None).unwrap();
        assert!(!dec4.iter().any(|r| r.text == "Daily standup"));

        // Range query skips non-existent Feb 31 and expands multiple daily occurrences:
        let feb = db.list_reminders_in_range("2026-02-01", "2026-03-31").unwrap();
        let monthly_feb_mar: Vec<&str> = feb.iter().filter(|o| o.text == "End-of-month bill").map(|o| o.at.as_str()).collect();
        assert_eq!(monthly_feb_mar, vec!["2026-03-31T10:00"]);

        let range = db.list_reminders_in_range("2026-11-30", "2026-12-04").unwrap();
        let daily_occ: Vec<&str> = range.iter().filter(|o| o.text == "Daily standup").map(|o| o.at.as_str()).collect();
        assert_eq!(daily_occ, vec!["2026-11-30T09:30", "2026-12-01T09:30", "2026-12-02T09:30", "2026-12-03T09:30"]);
    }
}
