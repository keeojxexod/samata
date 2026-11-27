//! Databases: pages laid out as a table, board, gallery, list, calendar,
//! chart, timeline or form.
//!
//! A database is a page whose `kind` is "database", and each row is a page
//! inside it, so a row has a body, links, tags, search, favourites and the
//! trash like any other page (and the row's title is its page's title). What
//! makes it a database lives here: typed properties, saved views and
//! automations (the schema), and each row's values (`cells`, keyed by
//! property id). A row can also be a template: a page that new rows start
//! from (its values and its body), kept apart from the rows themselves.
//!
//! Everything is shaped to sync between devices later (see sync.rs):
//! properties, views and select options have stable ids; rows, properties
//! and views are ordered by fractional keys (strings that sort, so putting
//! one between two others never renumbers the rest); every value carries its
//! own clock stamp, so concurrent edits to different cells of a row both
//! survive; deleted properties and views are kept as tombstones; and each
//! change lands in the sync outbox.

use crate::db::{
    extract_text, fail, index_content, insert_page, insert_page_as, is_database, is_db_or_row, meta_by_id, now, place,
    replace_ids, Db, PageMeta, Result,
};
use crate::organize::parse_tags;
use crate::sync;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use serde_json::{Map, Value};
use std::collections::HashMap;

/// Property types the UI knows how to show and edit.
const PROPERTY_TYPES: &[&str] = &[
    "title",
    "text",
    "number",
    "select",
    "multiSelect",
    "status",
    "date",
    "checkbox",
    "url",
    "email",
    "phone",
    "files",
    "relation",
    "rollup",
    "formula",
    "created",
    "edited",
    "tags",
    "course",
    "id",
    "button",
];

const VIEW_TYPES: &[&str] = &["table", "board", "gallery", "list", "calendar", "chart", "timeline", "form"];

/// What starts an automation: a row being added, or a value changing.
const AUTOMATION_TYPES: &[&str] = &["added", "changed"];

/// The title property's fixed id (its values are the row pages' titles).
const TITLE: &str = "title";

/// Most rows one call may create or change (a pasted sheet, an import).
const MAX_BATCH: usize = 20_000;

/// A property or a view: an id, a name, a type, its settings, and its place
/// in order.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SchemaItem {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default = "empty_object")]
    pub config: Value,
    pub sort_key: String,
}

fn empty_object() -> Value {
    Value::Object(Map::new())
}

/// A database's schema (its title and icon are its page's).
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Database {
    pub id: String,
    pub description: String,
    pub properties: Vec<SchemaItem>,
    pub views: Vec<SchemaItem>,
    pub automations: Vec<SchemaItem>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    /// The row's page id.
    pub id: String,
    pub db_id: String,
    pub sort_key: String,
    /// Assigned in order of creation (for "ID" properties like TASK-12).
    pub number: i64,
    /// Property id → value. Titles, tags and times come from the page.
    pub cells: Map<String, Value>,
    /// The first image in the row's page (a gallery card's picture).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    /// A template new rows can start from, not a row of its own.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub template: bool,
}

/// A row as the UI loads it: its values passed along as stored, unparsed
/// (loading every row at start-up is the biggest read the app makes).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedRow {
    pub id: String,
    pub db_id: String,
    pub sort_key: String,
    pub number: i64,
    pub cells: Box<RawValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub template: bool,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct NewRow {
    pub title: String,
    pub icon: String,
    pub sort_key: String,
    pub cells: Map<String, Value>,
    /// Make a template rather than a row.
    pub template: bool,
    /// A template (or row) of the same database whose body and tags the new
    /// row starts with: making a row from a template, or a template from a row.
    pub from_template: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DatabaseInput {
    pub id: Option<String>,
    pub description: String,
    pub properties: Vec<SchemaItem>,
    pub views: Vec<SchemaItem>,
    pub automations: Vec<SchemaItem>,
    pub rows: Vec<NewRow>,
}

/// Values to set on a row (null clears one) and/or its new place in order.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RowChange {
    pub id: String,
    #[serde(default)]
    pub cells: Option<Map<String, Value>>,
    #[serde(default)]
    pub sort_key: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedRow {
    pub page: PageMeta,
    pub row: Row,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedDatabase {
    pub page: PageMeta,
    pub database: Database,
    pub rows: Vec<CreatedRow>,
}

// ------------------------------------------------------------------ validation

/// Ids of properties, views and options: short, plain ASCII.
fn check_id(id: &str) -> Result<()> {
    if (1..=40).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        Ok(())
    } else {
        fail("Unexpected id")
    }
}

/// Fractional order keys: letters and digits only.
fn check_key(key: &str) -> Result<()> {
    if (1..=255).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_alphanumeric()) {
        Ok(())
    } else {
        fail("Unexpected order key")
    }
}

fn check_item(item: &SchemaItem, types: &[&str], what: &str) -> Result<()> {
    check_id(&item.id)?;
    check_key(&item.sort_key)?;
    if !types.contains(&item.kind.as_str()) {
        return fail(&format!("Unknown {what} type “{}”", item.kind));
    }
    if item.name.chars().count() > 200 {
        return fail("Names can be up to 200 characters");
    }
    if !item.config.is_object() || item.config.to_string().len() > 64 * 1024 {
        return fail("Settings are too large");
    }
    Ok(())
}

fn check_property(item: &SchemaItem) -> Result<()> {
    check_item(item, PROPERTY_TYPES, "property")?;
    // Exactly one title property, always with the same id.
    if (item.kind == "title") != (item.id == TITLE) {
        return fail("The title property can't be changed into another type");
    }
    Ok(())
}

fn check_cells(cells: &Map<String, Value>) -> Result<()> {
    for key in cells.keys() {
        check_id(key)?;
    }
    if serde_json::to_string(cells)?.len() > 256 * 1024 {
        return fail("This row holds too much to save");
    }
    Ok(())
}

fn parse_map(raw: &str) -> Map<String, Value> {
    match serde_json::from_str(raw) {
        Ok(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

/// The schema tables, and what their records are called in the sync outbox.
const SCHEMA_TABLES: &[(&str, &str)] = &[("db_properties", "property"), ("db_views", "view"), ("db_automations", "automation")];

fn entity_of(table: &str) -> &'static str {
    SCHEMA_TABLES.iter().find(|(t, _)| *t == table).map_or("view", |(_, e)| e)
}

fn table_of(entity: &str) -> Option<&'static str> {
    SCHEMA_TABLES.iter().find(|(_, e)| *e == entity).map(|(t, _)| *t)
}

// --------------------------------------------------------------------- reading

fn item_from(r: &rusqlite::Row) -> rusqlite::Result<(String, SchemaItem)> {
    Ok((
        r.get(0)?,
        SchemaItem {
            id: r.get(1)?,
            name: r.get(2)?,
            kind: r.get(3)?,
            config: serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or_else(|_| empty_object()),
            sort_key: r.get(5)?,
        },
    ))
}

/// Live properties or views, by database, in order.
fn items(conn: &Connection, table: &str, db_id: Option<&str>) -> Result<HashMap<String, Vec<SchemaItem>>> {
    let sql = format!(
        "SELECT db_id, id, name, type, config, sort_key FROM {table}
         WHERE deleted = 0 AND (?1 IS NULL OR db_id = ?1) ORDER BY db_id, sort_key, id"
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut out: HashMap<String, Vec<SchemaItem>> = HashMap::new();
    for row in stmt.query_map([db_id], item_from)? {
        let (db, item) = row?;
        out.entry(db).or_default().push(item);
    }
    Ok(out)
}

fn database_by_id(conn: &Connection, id: &str) -> Result<Database> {
    let description: Option<String> = conn
        .query_row("SELECT description FROM databases WHERE page_id = ?1", [id], |r| r.get(0))
        .optional()?;
    let Some(description) = description else {
        return fail("Database not found");
    };
    Ok(Database {
        id: id.to_string(),
        description,
        properties: items(conn, "db_properties", Some(id))?.remove(id).unwrap_or_default(),
        views: items(conn, "db_views", Some(id))?.remove(id).unwrap_or_default(),
        automations: items(conn, "db_automations", Some(id))?.remove(id).unwrap_or_default(),
    })
}

const ROW_COLS: &str = "r.page_id, p.parent_id, r.sort_key, r.number, r.cells, r.cover, r.template";
const ROW_FROM: &str = "db_rows r JOIN pages p ON p.id = r.page_id";

/// A row as the UI lists it, its values passed through as stored.
fn listed_from(r: &rusqlite::Row) -> rusqlite::Result<ListedRow> {
    let cells: String = r.get(4)?;
    Ok(ListedRow {
        id: r.get(0)?,
        db_id: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
        sort_key: r.get(2)?,
        number: r.get(3)?,
        // Written by this module as a JSON object; anything else reads as empty.
        cells: RawValue::from_string(cells)
            .ok()
            .filter(|v| v.get().starts_with('{'))
            .unwrap_or_else(|| RawValue::from_string("{}".into()).expect("valid JSON")),
        cover: r.get(5)?,
        template: r.get(6)?,
    })
}

fn row_from(r: &rusqlite::Row) -> rusqlite::Result<Row> {
    Ok(Row {
        id: r.get(0)?,
        db_id: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
        sort_key: r.get(2)?,
        number: r.get(3)?,
        cells: parse_map(&r.get::<_, String>(4)?),
        cover: r.get(5)?,
        template: r.get(6)?,
    })
}

fn row_by_id(conn: &Connection, id: &str) -> Result<Row> {
    Ok(conn.query_row(&format!("SELECT {ROW_COLS} FROM {ROW_FROM} WHERE r.page_id = ?1"), [id], row_from)?)
}

/// After a page body was saved: a row keeps its first image (its gallery card's picture).
pub(crate) fn cover_changed(conn: &Connection, id: &str, content: &str) -> Result<()> {
    conn.execute("UPDATE db_rows SET cover = ?1 WHERE page_id = ?2", params![first_image(content), id])?;
    Ok(())
}

/// Every row's picture, worked out once (upgrading to a version that keeps them).
pub(crate) fn fill_covers(conn: &Connection) -> Result<()> {
    let found: Vec<(String, String)> = {
        let mut stmt = conn.prepare(
            "SELECT r.page_id, c.content FROM db_rows r JOIN pages p ON p.id = r.page_id JOIN page_content c ON c.rid = p.rid
             WHERE c.content LIKE '%\"image\"%'",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for (id, content) in found {
        cover_changed(conn, &id, &content)?;
    }
    Ok(())
}

/// The source of the first image in a page body (editor JSON).
fn first_image(content: &str) -> Option<String> {
    if !content.contains("\"image\"") {
        return None;
    }
    fn walk(node: &Value) -> Option<String> {
        if node.get("type").and_then(Value::as_str) == Some("image") {
            return node.pointer("/attrs/src").and_then(Value::as_str).map(str::to_string);
        }
        node.get("content")?.as_array()?.iter().find_map(walk)
    }
    walk(&serde_json::from_str(content).ok()?)
}

/// Fails unless `id` is a database that isn't in the trash.
fn live_database(conn: &Connection, id: &str) -> Result<()> {
    let state: Option<(String, Option<i64>)> = conn
        .query_row("SELECT kind, deleted_at FROM pages WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    match state {
        Some((kind, None)) if kind == "database" => Ok(()),
        Some((kind, Some(_))) if kind == "database" => fail("This database is in the trash"),
        _ => fail("Database not found"),
    }
}

// --------------------------------------------------------------------- writing

/// Inserts or replaces a property or view (bringing back a deleted one).
fn put_item(conn: &Connection, table: &str, db_id: &str, item: &SchemaItem, stamp: &str) -> Result<()> {
    conn.execute(
        &format!(
            "INSERT INTO {table} (db_id, id, name, type, config, sort_key, deleted, clock)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7)
             ON CONFLICT (db_id, id) DO UPDATE SET name = excluded.name, type = excluded.type,
               config = excluded.config, sort_key = excluded.sort_key, deleted = 0, clock = excluded.clock"
        ),
        params![db_id, item.id, item.name, item.kind, item.config.to_string(), item.sort_key, stamp],
    )?;
    sync::mark(conn, entity_of(table), &format!("{db_id}/{}", item.id), stamp)
}

fn next_number(conn: &Connection, db_id: &str) -> Result<i64> {
    Ok(conn.query_row("SELECT next_number FROM databases WHERE page_id = ?1", [db_id], |r| r.get(0))?)
}

fn insert_rows(tx: &Transaction, db_id: &str, rows: &[NewRow], stamp: &str) -> Result<Vec<CreatedRow>> {
    if rows.len() > MAX_BATCH {
        return fail("That's too many rows at once");
    }
    let mut number = next_number(tx, db_id)?;
    let mut out = Vec::with_capacity(rows.len());
    for new in rows {
        check_key(&new.sort_key)?;
        check_cells(&new.cells)?;
        let (content, text) = if new.from_template.is_empty() { Default::default() } else { template_body(tx, db_id, &new.from_template)? };
        let id = insert_page(tx, Some(db_id), &new.title, &new.icon, &content, &text)?;
        if !new.from_template.is_empty() {
            tx.execute("UPDATE pages SET tags = (SELECT tags FROM pages WHERE id = ?1) WHERE id = ?2", params![new.from_template, id])?;
        }
        let cover = first_image(&content);
        let mut clocks = Map::new();
        for key in new.cells.keys().map(String::as_str).chain(["$title", "$icon", "$order"]) {
            clocks.insert(key.to_string(), Value::String(stamp.to_string()));
        }
        // Templates aren't counted (their number is never shown).
        let n = if new.template { 0 } else { number };
        tx.execute(
            "INSERT INTO db_rows (page_id, sort_key, number, cells, clocks, template, cover) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![id, new.sort_key, n, Value::Object(new.cells.clone()).to_string(), Value::Object(clocks).to_string(), new.template, cover],
        )?;
        sync::mark(tx, "row", &id, stamp)?;
        out.push(CreatedRow { page: meta_by_id(tx, &id)?, row: row_by_id(tx, &id)? });
        if !new.template {
            number += 1;
        }
    }
    tx.execute("UPDATE databases SET next_number = ?1 WHERE page_id = ?2", params![number, db_id])?;
    Ok(out)
}

/// The body of a template or row of `db_id`: its editor JSON and its
/// searchable text.
fn template_body(conn: &Connection, db_id: &str, id: &str) -> Result<(String, String)> {
    let found: Option<(String, String)> = conn
        .query_row(
            "SELECT c.content, coalesce(f.body, '') FROM db_rows r
               JOIN pages p ON p.id = r.page_id
               JOIN page_content c ON c.rid = p.rid
               LEFT JOIN pages_fts f ON f.rowid = p.rid
             WHERE r.page_id = ?1 AND p.parent_id = ?2",
            params![id, db_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    match found {
        Some(body) => Ok(body),
        None => fail("That template no longer exists"),
    }
}

/// Stamps fields of a row (its cells by property id, or "$title", "$icon",
/// "$order" and "$deleted").
fn stamp_row(conn: &Connection, id: &str, keys: &[&str], stamp: &str) -> Result<()> {
    let raw: Option<String> =
        conn.query_row("SELECT clocks FROM db_rows WHERE page_id = ?1", [id], |r| r.get(0)).optional()?;
    let Some(raw) = raw else {
        return Ok(());
    };
    let mut clocks = parse_map(&raw);
    for key in keys {
        clocks.insert(key.to_string(), Value::String(stamp.to_string()));
    }
    conn.execute(
        "UPDATE db_rows SET clocks = ?1 WHERE page_id = ?2",
        params![Value::Object(clocks).to_string(), id],
    )?;
    sync::mark(conn, "row", id, stamp)
}

fn stamp_database(conn: &Connection, id: &str, stamp: &str) -> Result<()> {
    conn.execute("UPDATE databases SET clock = ?1 WHERE page_id = ?2", params![stamp, id])?;
    sync::mark(conn, "database", id, stamp)
}

impl Db {
    /// Every database's schema (trashed ones too: the UI hides them).
    pub fn list_databases(&self) -> Result<Vec<Database>> {
        let conn = self.conn();
        let mut props = items(&conn, "db_properties", None)?;
        let mut views = items(&conn, "db_views", None)?;
        let mut automations = items(&conn, "db_automations", None)?;
        let mut stmt = conn.prepare("SELECT page_id, description FROM databases")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut out = Vec::new();
        for row in rows {
            let (id, description) = row?;
            out.push(Database {
                properties: props.remove(&id).unwrap_or_default(),
                views: views.remove(&id).unwrap_or_default(),
                automations: automations.remove(&id).unwrap_or_default(),
                id,
                description,
            });
        }
        Ok(out)
    }

    /// The rows of some databases (or of all of them), for the UI (see
    /// `ListedRow`). The UI reads a database's rows when it's first shown.
    pub fn list_rows_raw(&self, db_ids: Option<&[String]>) -> Result<Vec<ListedRow>> {
        let conn = self.reader();
        let ids: Vec<&str> = db_ids.unwrap_or_default().iter().map(String::as_str).collect();
        let filter = match db_ids {
            Some(_) => " WHERE p.parent_id IN (SELECT value FROM json_each(?1))".to_string(),
            None => String::new(),
        };
        let mut stmt = conn.prepare(&format!("SELECT {ROW_COLS} FROM {ROW_FROM}{filter}"))?;
        let params: Vec<String> = if db_ids.is_some() { vec![serde_json::to_string(&ids)?] } else { Vec::new() };
        let rows = stmt.query_map(rusqlite::params_from_iter(params), listed_from)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A database's first `limit` live rows in its own order: enough to draw
    /// a first screen of a big table while the rest are read.
    pub fn list_rows_head(&self, db_id: &str, limit: usize) -> Result<Vec<ListedRow>> {
        let conn = self.reader();
        let mut stmt = conn.prepare(&format!(
            "SELECT {ROW_COLS} FROM {ROW_FROM}
             WHERE p.parent_id = ?1 AND p.deleted_at IS NULL AND r.template = 0
             ORDER BY r.sort_key, r.page_id LIMIT ?2"
        ))?;
        let rows = stmt.query_map(params![db_id, limit.min(1000) as i64], listed_from)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// How many live rows each database has (templates aside), without
    /// reading them: what the sidebar and title bar show before one is opened.
    pub fn row_counts(&self) -> Result<HashMap<String, usize>> {
        let conn = self.reader();
        let mut stmt = conn.prepare(&format!(
            "SELECT p.parent_id, count(*) FROM {ROW_FROM}
             WHERE p.deleted_at IS NULL AND r.template = 0 AND p.parent_id IS NOT NULL
             GROUP BY p.parent_id"
        ))?;
        let counts = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as usize)))?;
        Ok(counts.collect::<rusqlite::Result<_>>()?)
    }

    /// Every row of every database, parsed (rows in the trash too: their pages say so).
    #[cfg(test)]
    pub fn list_rows(&self) -> Result<Vec<Row>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!("SELECT {ROW_COLS} FROM {ROW_FROM}"))?;
        let rows = stmt.query_map([], row_from)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Makes a database page (inside `parent_id`, or at the top) with its
    /// schema and any first rows, all at once.
    pub fn create_database(
        &self,
        parent_id: Option<&str>,
        title: &str,
        icon: &str,
        input: DatabaseInput,
    ) -> Result<CreatedDatabase> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        if let Some(pid) = parent_id {
            let alive: Option<Option<i64>> =
                tx.query_row("SELECT deleted_at FROM pages WHERE id = ?1", [pid], |r| r.get(0)).optional()?;
            if !matches!(alive, Some(None)) {
                return fail("Parent page no longer exists");
            }
            if is_database(&tx, pid)? {
                return fail("A database can't go inside another database");
            }
        }
        let mut properties = input.properties;
        if !properties.iter().any(|p| p.id == TITLE) {
            properties.insert(
                0,
                SchemaItem { id: TITLE.into(), name: "Name".into(), kind: "title".into(), config: empty_object(), sort_key: "a0".into() },
            );
        }
        if !properties.iter().any(|p| p.kind == "created" || p.id == "created") {
            properties.push(SchemaItem {
                id: "created".into(),
                name: "Created".into(),
                kind: "created".into(),
                config: empty_object(),
                sort_key: "z8".into(),
            });
        }
        if !properties.iter().any(|p| p.kind == "edited" || p.id == "edited") {
            properties.push(SchemaItem {
                id: "edited".into(),
                name: "Edited".into(),
                kind: "edited".into(),
                config: empty_object(),
                sort_key: "z9".into(),
            });
        }
        let mut views = input.views;
        if views.is_empty() {
            views.push(SchemaItem {
                id: "table".into(),
                name: "Table".into(),
                kind: "table".into(),
                config: empty_object(),
                sort_key: "a0".into(),
            });
        }
        for p in &properties {
            check_property(p)?;
        }
        for v in &views {
            check_item(v, VIEW_TYPES, "view")?;
        }
        for a in &input.automations {
            check_item(a, AUTOMATION_TYPES, "automation")?;
        }

        let id = match input.id.as_deref().filter(|s| !s.is_empty()) {
            Some(custom_id) => {
                insert_page_as(&tx, custom_id, parent_id, title, icon, "", "", None, None)?;
                custom_id.to_string()
            }
            None => insert_page(&tx, parent_id, title, icon, "", "")?,
        };
        tx.execute("UPDATE pages SET kind = 'database' WHERE id = ?1", [&id])?;
        place(&tx, &id, parent_id, None)?;
        let stamp = sync::tick(&tx)?;
        tx.execute(
            "INSERT INTO databases (page_id, description, clock) VALUES (?1, ?2, ?3)",
            params![id, input.description, stamp],
        )?;
        sync::mark(&tx, "database", &id, &stamp)?;
        for p in &properties {
            put_item(&tx, "db_properties", &id, p, &stamp)?;
        }
        for v in &views {
            put_item(&tx, "db_views", &id, v, &stamp)?;
        }
        for a in &input.automations {
            put_item(&tx, "db_automations", &id, a, &stamp)?;
        }
        let rows = insert_rows(&tx, &id, &input.rows, &stamp)?;
        let created = CreatedDatabase { page: meta_by_id(&tx, &id)?, database: database_by_id(&tx, &id)?, rows };
        tx.commit()?;
        Ok(created)
    }

    pub fn update_database(&self, id: &str, description: &str) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        live_database(&tx, id)?;
        let stamp = sync::tick(&tx)?;
        tx.execute("UPDATE databases SET description = ?1 WHERE page_id = ?2", params![description, id])?;
        stamp_database(&tx, id, &stamp)?;
        tx.commit()?;
        Ok(())
    }

    /// Adds or changes a property (or brings back a deleted one).
    pub fn save_property(&self, db_id: &str, property: SchemaItem) -> Result<()> {
        check_property(&property)?;
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        live_database(&tx, db_id)?;
        let stamp = sync::tick(&tx)?;
        put_item(&tx, "db_properties", db_id, &property, &stamp)?;
        tx.commit()?;
        Ok(())
    }

    /// Deletes a property. Its values stay with the rows, so it can come back.
    pub fn delete_property(&self, db_id: &str, id: &str) -> Result<()> {
        if id == TITLE {
            return fail("Every database keeps its title property");
        }
        self.tombstone("db_properties", db_id, id)
    }

    pub fn save_view(&self, db_id: &str, view: SchemaItem) -> Result<()> {
        check_item(&view, VIEW_TYPES, "view")?;
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        live_database(&tx, db_id)?;
        let stamp = sync::tick(&tx)?;
        put_item(&tx, "db_views", db_id, &view, &stamp)?;
        tx.commit()?;
        Ok(())
    }

    pub fn delete_view(&self, db_id: &str, id: &str) -> Result<()> {
        let left: i64 = self.conn().query_row(
            "SELECT count(*) FROM db_views WHERE db_id = ?1 AND deleted = 0 AND id != ?2",
            params![db_id, id],
            |r| r.get(0),
        )?;
        if left == 0 {
            return fail("A database needs at least one view");
        }
        self.tombstone("db_views", db_id, id)
    }

    /// Adds or changes an automation (or brings back a deleted one).
    pub fn save_automation(&self, db_id: &str, automation: SchemaItem) -> Result<()> {
        check_item(&automation, AUTOMATION_TYPES, "automation")?;
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        live_database(&tx, db_id)?;
        let stamp = sync::tick(&tx)?;
        put_item(&tx, "db_automations", db_id, &automation, &stamp)?;
        tx.commit()?;
        Ok(())
    }

    pub fn delete_automation(&self, db_id: &str, id: &str) -> Result<()> {
        self.tombstone("db_automations", db_id, id)
    }

    fn tombstone(&self, table: &str, db_id: &str, id: &str) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let stamp = sync::tick(&tx)?;
        let n = tx.execute(
            &format!("UPDATE {table} SET deleted = 1, clock = ?1 WHERE db_id = ?2 AND id = ?3"),
            params![stamp, db_id, id],
        )?;
        if n > 0 {
            sync::mark(&tx, entity_of(table), &format!("{db_id}/{id}"), &stamp)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn create_rows(&self, db_id: &str, rows: Vec<NewRow>) -> Result<Vec<CreatedRow>> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        live_database(&tx, db_id)?;
        let stamp = sync::tick(&tx)?;
        let out = insert_rows(&tx, db_id, &rows, &stamp)?;
        tx.commit()?;
        Ok(out)
    }

    /// Sets values and/or order on rows. Returns the time, the rows' new
    /// "last edited" when values changed.
    pub fn update_rows(&self, changes: Vec<RowChange>) -> Result<i64> {
        if changes.len() > MAX_BATCH {
            return fail("That's too many rows at once");
        }
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let stamp = sync::tick(&tx)?;
        let ts = now();
        for change in changes {
            let found: Option<(String, String, String)> = tx
                .query_row("SELECT cells, clocks, sort_key FROM db_rows WHERE page_id = ?1", [&change.id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })
                .optional()?;
            // A row deleted for good in the meantime has nothing to update.
            let Some((cells_raw, clocks_raw, mut sort_key)) = found else {
                continue;
            };
            let mut cells = parse_map(&cells_raw);
            let mut clocks = parse_map(&clocks_raw);
            let edited = change.cells.is_some();
            if let Some(patch) = change.cells {
                check_cells(&patch)?;
                for (key, value) in patch {
                    if value.is_null() {
                        cells.remove(&key);
                    } else {
                        cells.insert(key.clone(), value);
                    }
                    clocks.insert(key, Value::String(stamp.clone()));
                }
            }
            if let Some(key) = change.sort_key {
                check_key(&key)?;
                sort_key = key;
                clocks.insert("$order".into(), Value::String(stamp.clone()));
            }
            tx.execute(
                "UPDATE db_rows SET cells = ?1, clocks = ?2, sort_key = ?3 WHERE page_id = ?4",
                params![Value::Object(cells).to_string(), Value::Object(clocks).to_string(), sort_key, change.id],
            )?;
            if edited {
                tx.execute("UPDATE pages SET updated_at = ?1 WHERE id = ?2", params![ts, change.id])?;
            }
            sync::mark(&tx, "row", &change.id, &stamp)?;
        }
        tx.commit()?;
        Ok(ts)
    }
}

// ----------------------------------------------- hooks from the page functions

/// After a page's title or icon changed: stamps it if it's a database or row.
pub(crate) fn page_edited(conn: &Connection, id: &str, title: bool, icon: bool) -> Result<()> {
    if !title && !icon {
        return Ok(());
    }
    let (is_db, is_row): (bool, bool) = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM databases WHERE page_id = ?1), EXISTS (SELECT 1 FROM db_rows WHERE page_id = ?1)",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if is_db {
        let stamp = sync::tick(conn)?;
        stamp_database(conn, id, &stamp)?;
    } else if is_row {
        let stamp = sync::tick(conn)?;
        let keys: Vec<&str> = [(title, "$title"), (icon, "$icon")].into_iter().filter(|(on, _)| *on).map(|(_, k)| k).collect();
        stamp_row(conn, id, &keys, &stamp)?;
    }
    Ok(())
}

/// Databases and rows among `ids` (pages that went to or came out of the
/// trash), stamped together: a whole database of rows in a few statements.
fn stamp_trash_state(conn: &Connection, ids: &[String]) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let list = serde_json::to_string(ids)?;
    const IN: &str = "(SELECT value FROM json_each(?1))";
    let any: bool = conn.query_row(
        &format!("SELECT EXISTS (SELECT 1 FROM db_rows WHERE page_id IN {IN}) OR EXISTS (SELECT 1 FROM databases WHERE page_id IN {IN})"),
        [&list],
        |r| r.get(0),
    )?;
    if !any {
        return Ok(());
    }
    let stamp = sync::tick(conn)?;
    conn.execute(&format!("UPDATE databases SET clock = ?2 WHERE page_id IN {IN}"), params![list, stamp])?;
    conn.execute(
        &format!(
            "UPDATE db_rows SET clocks = json_set(CASE WHEN json_valid(clocks) THEN clocks ELSE '{{}}' END, '$.\"$deleted\"', ?2)
             WHERE page_id IN {IN}"
        ),
        params![list, stamp],
    )?;
    for (entity, table) in [("database", "databases"), ("row", "db_rows")] {
        conn.execute(
            &format!(
                "INSERT INTO sync_outbox (entity, id, clock) SELECT ?3, page_id, ?2 FROM {table} WHERE page_id IN {IN}
                 ON CONFLICT (entity, id) DO UPDATE SET clock = max(clock, excluded.clock)"
            ),
            params![list, stamp, entity],
        )?;
    }
    Ok(())
}

/// After pages were moved to the trash at `ts`.
pub(crate) fn trashed(conn: &Connection, ts: i64) -> Result<()> {
    let ids: Vec<String> = {
        let mut stmt = conn.prepare(
            "SELECT page_id FROM databases WHERE page_id IN (SELECT id FROM pages WHERE deleted_at = ?1)
             UNION ALL
             SELECT page_id FROM db_rows WHERE page_id IN (SELECT id FROM pages WHERE deleted_at = ?1)",
        )?;
        let rows = stmt.query_map([ts], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    stamp_trash_state(conn, &ids)
}

/// After pages came back from the trash.
pub(crate) fn restored(conn: &Connection, ids: &[String]) -> Result<()> {
    stamp_trash_state(conn, ids)
}

fn note_gone(conn: &Connection, ids: Vec<(String, String)>) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    // A copy that has never synced has no one to tell: forget the records
    // instead of keeping a note of each deletion forever.
    if !sync::has_peer(conn)? {
        let mut stmt = conn.prepare_cached("DELETE FROM sync_outbox WHERE entity = ?1 AND id = ?2")?;
        for (entity, id) in ids {
            stmt.execute(params![entity, id])?;
        }
        return Ok(());
    }
    let stamp = sync::tick(conn)?;
    for (entity, id) in ids {
        sync::mark(conn, &entity, &id, &stamp)?;
        sync::record_tombstone(conn, &entity, &id, &stamp)?;
    }
    Ok(())
}

/// Before a page and everything below it is deleted for good: the databases
/// and rows among them are noted as gone, for other copies to delete too.
pub(crate) fn forget_subtree(conn: &Connection, root: &str) -> Result<()> {
    let ids: Vec<(String, String)> = {
        let mut stmt = conn.prepare(
            "WITH RECURSIVE sub(id) AS (
               SELECT ?1
               UNION ALL
               SELECT p.id FROM pages p JOIN sub ON p.parent_id = sub.id
             )
             SELECT 'database', page_id FROM databases WHERE page_id IN sub
             UNION ALL
             SELECT 'row', page_id FROM db_rows WHERE page_id IN sub",
        )?;
        let rows = stmt.query_map([root], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    note_gone(conn, ids)
}

/// Before the trash is emptied.
pub(crate) fn forget_trashed(conn: &Connection) -> Result<()> {
    let ids: Vec<(String, String)> = {
        let mut stmt = conn.prepare(
            "SELECT 'database', page_id FROM databases JOIN pages ON id = page_id WHERE deleted_at IS NOT NULL
             UNION ALL
             SELECT 'row', page_id FROM db_rows JOIN pages ON id = page_id WHERE deleted_at IS NOT NULL",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    note_gone(conn, ids)
}

/// After pages were copied (`map`: old id → new id): a copied database gets
/// its schema, and a copied row its values. Links between copied pages (a
/// relation to another copied row) point at the copies.
pub(crate) fn duplicated(tx: &Transaction, map: &HashMap<String, String>) -> Result<()> {
    let mut stamp: Option<String> = None;
    let mut stamp_now = |tx: &Transaction| -> Result<String> {
        if stamp.is_none() {
            stamp = Some(sync::tick(tx)?);
        }
        Ok(stamp.clone().unwrap_or_default())
    };
    for (old, new) in map {
        let found: Option<(String, i64)> = tx
            .query_row("SELECT description, next_number FROM databases WHERE page_id = ?1", [old], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        let Some((description, next)) = found else {
            continue;
        };
        let stamp = stamp_now(tx)?;
        tx.execute(
            "INSERT INTO databases (page_id, description, next_number, clock) VALUES (?1, ?2, ?3, ?4)",
            params![new, description, next, stamp],
        )?;
        sync::mark(tx, "database", new, &stamp)?;
        for (table, _) in SCHEMA_TABLES {
            for mut item in items(tx, table, Some(old))?.remove(old).unwrap_or_default() {
                item.config = serde_json::from_str(&replace_ids(&item.config.to_string(), map)).unwrap_or_else(|_| empty_object());
                put_item(tx, table, new, &item, &stamp)?;
            }
        }
    }
    for (old, new) in map {
        /// Order key, number, values, database, template, picture.
        type Copied = (String, i64, String, Option<String>, bool, Option<String>);
        let found: Option<Copied> = tx
            .query_row(
                "SELECT r.sort_key, r.number, r.cells, p.parent_id, r.template, r.cover FROM db_rows r JOIN pages p ON p.id = r.page_id WHERE r.page_id = ?1",
                [old],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .optional()?;
        let Some((sort_key, number, cells, parent, template, cover)) = found else {
            continue;
        };
        let stamp = stamp_now(tx)?;
        let db_id = parent.unwrap_or_default();
        // A row copied on its own goes right after the original and gets
        // the next number (a template isn't numbered); rows of a copied
        // database keep theirs.
        let after = |key: String| if key.len() < 255 { format!("{key}V") } else { key };
        let (sort_key, number) = if map.contains_key(&db_id) {
            (sort_key, number)
        } else if template {
            (after(sort_key), 0)
        } else {
            let n = next_number(tx, &db_id)?;
            tx.execute("UPDATE databases SET next_number = ?1 WHERE page_id = ?2", params![n + 1, db_id])?;
            (after(sort_key), n)
        };
        let cells = parse_map(&replace_ids(&cells, map));
        let mut clocks = Map::new();
        for key in cells.keys().map(String::as_str).chain(["$title", "$icon", "$order"]) {
            clocks.insert(key.to_string(), Value::String(stamp.clone()));
        }
        tx.execute(
            "INSERT INTO db_rows (page_id, sort_key, number, cells, clocks, template, cover) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![new, sort_key, number, Value::Object(cells).to_string(), Value::Object(clocks).to_string(), template, cover],
        )?;
        sync::mark(tx, "row", new, &stamp)?;
    }
    Ok(())
}

// ------------------------------------------------------------------------ sync

/// One record as it travels between copies. A copy applying it keeps, field
/// by field, whichever version has the later stamp.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Change {
    Page {
        id: String,
        parent_id: Option<String>,
        title: String,
        icon: String,
        position: i64,
        favorite: i64,
        full_width: bool,
        show_backlinks: bool,
        tags: Vec<String>,
        page_kind: String,
        created_at: i64,
        #[serde(default)]
        updated_at: i64,
        deleted_at: Option<i64>,
        content: String,
        text: String,
        #[serde(default)]
        is_row_or_db: bool,
        #[serde(default)]
        title_rich: String,
        /// Stamp of each page field ("title", "icon", "parent", "position",
        /// "favorite", "fullWidth", "showBacklinks", "tags", "deleted", "content").
        clocks: Map<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        yjs_update: Option<String>,
    },
    Database {
        id: String,
        parent_id: Option<String>,
        title: String,
        icon: String,
        description: String,
        deleted: bool,
        clock: String,
        #[serde(default)]
        created_at: i64,
        #[serde(default)]
        updated_at: i64,
    },
    Property {
        db_id: String,
        item: SchemaItem,
        deleted: bool,
        clock: String,
    },
    View {
        db_id: String,
        item: SchemaItem,
        deleted: bool,
        clock: String,
    },
    Automation {
        db_id: String,
        item: SchemaItem,
        deleted: bool,
        clock: String,
    },
    Row {
        id: String,
        db_id: String,
        title: String,
        icon: String,
        sort_key: String,
        number: i64,
        deleted: bool,
        /// A template rather than a row (fixed when it's made).
        #[serde(default)]
        template: bool,
        cells: Map<String, Value>,
        /// Stamp of each cell (by property id) and of "$title", "$icon",
        /// "$order" and "$deleted".
        clocks: Map<String, Value>,
        #[serde(default)]
        created_at: i64,
        #[serde(default)]
        updated_at: i64,
    },
    Tag {
        name: String,
        color: String,
        deleted: bool,
        clock: String,
    },
    /// Deleted for good (a page, database or row).
    Gone { entity: String, id: String, clock: String },
}

impl Change {
    /// Plain pages first, then databases and their schema, then rows, then
    /// database/row page bodies, deletions last.
    fn rank(&self) -> u8 {
        match self {
            Change::Tag { .. } => 0,
            Change::Page { is_row_or_db: false, .. } => 0,
            Change::Database { .. } => 1,
            Change::Property { .. } | Change::View { .. } | Change::Automation { .. } => 2,
            Change::Row { .. } => 3,
            Change::Page { is_row_or_db: true, .. } => 4,
            Change::Gone { .. } => 5,
        }
    }
}

fn schema_change(conn: &Connection, entity: &str, key: &str) -> Result<Option<Change>> {
    let Some((db_id, id)) = key.split_once('/') else {
        return Ok(None);
    };
    let Some(table) = table_of(entity) else {
        return Ok(None);
    };
    let found = conn
        .query_row(
            &format!("SELECT db_id, id, name, type, config, sort_key, deleted, clock FROM {table} WHERE db_id = ?1 AND id = ?2"),
            params![db_id, id],
            |r| Ok((item_from(r)?, r.get::<_, bool>(6)?, r.get::<_, String>(7)?)),
        )
        .optional()?;
    Ok(found.map(|((db_id, item), deleted, clock)| match entity {
        "property" => Change::Property { db_id, item, deleted, clock },
        "automation" => Change::Automation { db_id, item, deleted, clock },
        _ => Change::View { db_id, item, deleted, clock },
    }))
}

fn newer(remote: &Value, local: Option<&Value>) -> bool {
    let remote = remote.as_str().unwrap_or("");
    let local = local.and_then(Value::as_str).unwrap_or("");
    remote > local
}

fn set_title(conn: &Connection, id: &str, title: &str) -> Result<()> {
    conn.execute("UPDATE pages SET title = ?1 WHERE id = ?2", params![title, id])?;
    conn.execute(
        "UPDATE pages_fts SET title = ?1 WHERE rowid = (SELECT rid FROM pages WHERE id = ?2)",
        params![title, id],
    )?;
    Ok(())
}

fn set_deleted(conn: &Connection, id: &str, deleted: bool) -> Result<()> {
    if deleted {
        conn.execute("UPDATE pages SET deleted_at = coalesce(deleted_at, ?1) WHERE id = ?2", params![now(), id])?;
    } else {
        conn.execute("UPDATE pages SET deleted_at = NULL WHERE id = ?1", [id])?;
    }
    Ok(())
}

fn apply_item(tx: &Transaction, table: &str, db_id: &str, item: &SchemaItem, deleted: bool, clock: &str) -> Result<()> {
    if !is_database(tx, db_id)? {
        return Ok(());
    }
    let local: Option<String> = tx
        .query_row(&format!("SELECT clock FROM {table} WHERE db_id = ?1 AND id = ?2"), params![db_id, item.id], |r| r.get(0))
        .optional()?;
    if local.is_some_and(|l| l.as_str() >= clock) {
        return Ok(());
    }
    tx.execute(
        &format!(
            "INSERT INTO {table} (db_id, id, name, type, config, sort_key, deleted, clock)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT (db_id, id) DO UPDATE SET name = excluded.name, type = excluded.type,
               config = excluded.config, sort_key = excluded.sort_key, deleted = excluded.deleted, clock = excluded.clock"
        ),
        params![db_id, item.id, item.name, item.kind, item.config.to_string(), item.sort_key, deleted, clock],
    )?;
    Ok(())
}

fn valid_parent(tx: &Transaction, id: &str, candidate: Option<&str>, force_root: bool) -> Result<Option<String>> {
    if force_root {
        return Ok(None);
    }
    let Some(pid) = candidate else {
        return Ok(None);
    };
    if pid == id || is_database(tx, pid)? {
        return Ok(None);
    }
    let exists: bool = tx.query_row("SELECT EXISTS (SELECT 1 FROM pages WHERE id = ?1)", [pid], |r| r.get(0))?;
    if !exists {
        return Ok(None);
    }
    // Prevent cycles if both copies reparented pages under each other offline.
    let mut cursor = Some(pid.to_string());
    while let Some(cur) = cursor {
        if cur == id {
            return Ok(None);
        }
        cursor = tx
            .query_row("SELECT parent_id FROM pages WHERE id = ?1", [&cur], |r| r.get(0))
            .optional()?
            .flatten();
    }
    Ok(Some(pid.to_string()))
}

fn ensure_tags(tx: &Transaction, tags: &[String]) -> Result<()> {
    if tags.is_empty() {
        return Ok(());
    }
    let ts = now();
    let mut stmt = tx.prepare_cached(
        "INSERT OR IGNORE INTO tags (name, color, created_at, clock, deleted) VALUES (?1, '', ?2, '', 0)",
    )?;
    for tag in tags {
        stmt.execute(params![tag, ts])?;
    }
    Ok(())
}

fn max_map_stamp(map: &serde_json::Map<String, Value>) -> String {
    map.values()
        .filter_map(Value::as_str)
        .max()
        .unwrap_or("")
        .to_string()
}

fn tombstone_allows(tx: &Transaction, id: &str, incoming_clock: &str) -> Result<bool> {
    let tomb: Option<String> = tx
        .query_row("SELECT max(clock) FROM sync_tombstones WHERE id = ?1", [id], |r| r.get(0))?;
    match tomb {
        Some(t) if incoming_clock <= t.as_str() => Ok(false),
        Some(_) => {
            sync::clear_tombstone(tx, id)?;
            Ok(true)
        }
        None => Ok(true),
    }
}

fn local_max_clock(tx: &Transaction, id: &str) -> Result<Option<String>> {
    let page_clocks: Option<String> = tx
        .query_row("SELECT clocks FROM pages WHERE id = ?1", [id], |r| r.get(0))
        .optional()?;
    let Some(page_clocks) = page_clocks else {
        return Ok(None);
    };
    let mut best = max_map_stamp(&parse_map(&page_clocks));
    if let Some(db_clk) = tx
        .query_row("SELECT clock FROM databases WHERE page_id = ?1", [id], |r| r.get::<_, String>(0))
        .optional()?
    {
        if db_clk > best {
            best = db_clk;
        }
    }
    if let Some(row_clocks) = tx
        .query_row("SELECT clocks FROM db_rows WHERE page_id = ?1", [id], |r| r.get::<_, String>(0))
        .optional()?
    {
        let row_best = max_map_stamp(&parse_map(&row_clocks));
        if row_best > best {
            best = row_best;
        }
    }
    Ok(Some(best))
}

fn apply_page_change(tx: &Transaction, change: Change, force_root: bool) -> Result<()> {
    let Change::Page {
        id,
        parent_id,
        title,
        icon,
        position,
        favorite,
        full_width,
        show_backlinks,
        tags,
        page_kind,
        created_at,
        updated_at,
        deleted_at,
        content,
        text,
        is_row_or_db,
        title_rich,
        clocks,
        yjs_update,
    } = change
    else {
        return Ok(());
    };
    for stamp in clocks.values().filter_map(Value::as_str) {
        sync::observe(tx, stamp)?;
    }
    let max_stamp = max_map_stamp(&clocks);
    if !tombstone_allows(tx, &id, &max_stamp)? {
        return Ok(());
    }
    let effective_body = if text.is_empty() { extract_text(&content) } else { text };
    let effective_updated_at = if updated_at > 0 { updated_at } else { created_at };
    let local: Option<(i64, String)> = tx
        .query_row("SELECT rid, clocks FROM pages WHERE id = ?1", [&id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    match local {
        None => {
            if is_row_or_db {
                return Ok(());
            }
            let parent = valid_parent(tx, &id, parent_id.as_deref(), force_root)?;
            tx.execute(
                "INSERT INTO pages (id, parent_id, title, icon, position, favorite, full_width,
                                    show_backlinks, created_at, updated_at, deleted_at, tags, kind, clocks, title_rich)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                params![
                    id,
                    parent,
                    title,
                    icon,
                    position,
                    favorite,
                    full_width as i64,
                    show_backlinks as i64,
                    created_at,
                    effective_updated_at,
                    deleted_at,
                    serde_json::to_string(&tags)?,
                    page_kind,
                    Value::Object(clocks.clone()).to_string(),
                    title_rich
                ],
            )?;
            let rid = tx.last_insert_rowid();
            tx.execute("INSERT INTO page_content (rid, content) VALUES (?1, ?2)", params![rid, content])?;
            index_content(tx, rid, &content)?;
            tx.execute(
                "INSERT INTO pages_fts (rowid, title, body) VALUES (?1, ?2, ?3)",
                params![rid, title, effective_body],
            )?;
            ensure_tags(tx, &tags)?;
            if let Some(ref remote_b64) = yjs_update {
                use base64::Engine;
                if let Ok(remote_bytes) = base64::engine::general_purpose::STANDARD.decode(remote_b64) {
                    if !remote_bytes.is_empty() {
                        let content_clock = clocks.get("content").and_then(Value::as_str).unwrap_or("");
                        tx.execute(
                            "INSERT INTO page_yjs (id, state, clock) VALUES (?1, ?2, ?3)
                             ON CONFLICT(id) DO UPDATE SET state = excluded.state, clock = excluded.clock",
                            params![id, remote_bytes, content_clock],
                        )?;
                    }
                }
            }
        }
        Some((rid, local_clocks_raw)) => {
            let (local_db, local_row) = is_db_or_row(tx, &id)?;
            let owned_by_db = local_db || local_row || is_row_or_db;
            let mut local_clocks = parse_map(&local_clocks_raw);
            let mut changed = false;
            for (key, stamp) in &clocks {
                if !newer(stamp, local_clocks.get(key)) {
                    continue;
                }
                match key.as_str() {
                    "title" if !owned_by_db => set_title(tx, &id, &title)?,
                    "titleRich" => {
                        tx.execute("UPDATE pages SET title_rich = ?1 WHERE rid = ?2", params![title_rich, rid])?;
                    }
                    "icon" if !owned_by_db => {
                        tx.execute("UPDATE pages SET icon = ?1 WHERE rid = ?2", params![icon, rid])?;
                    }
                    "parent" if !owned_by_db => {
                        let parent = valid_parent(tx, &id, parent_id.as_deref(), force_root)?;
                        tx.execute("UPDATE pages SET parent_id = ?1 WHERE rid = ?2", params![parent, rid])?;
                    }
                    "position" if !owned_by_db => {
                        tx.execute("UPDATE pages SET position = ?1 WHERE rid = ?2", params![position, rid])?;
                    }
                    "deleted" if !owned_by_db => {
                        tx.execute("UPDATE pages SET deleted_at = ?1 WHERE rid = ?2", params![deleted_at, rid])?;
                    }
                    "favorite" => {
                        tx.execute("UPDATE pages SET favorite = ?1 WHERE rid = ?2", params![favorite, rid])?;
                    }
                    "fullWidth" => {
                        tx.execute("UPDATE pages SET full_width = ?1 WHERE rid = ?2", params![full_width as i64, rid])?;
                    }
                    "showBacklinks" => {
                        tx.execute(
                            "UPDATE pages SET show_backlinks = ?1 WHERE rid = ?2",
                            params![show_backlinks as i64, rid],
                        )?;
                    }
                    "tags" => {
                        tx.execute(
                            "UPDATE pages SET tags = ?1 WHERE rid = ?2",
                            params![serde_json::to_string(&tags)?, rid],
                        )?;
                        ensure_tags(tx, &tags)?;
                    }
                    "content" => {
                        tx.execute("UPDATE page_content SET content = ?1 WHERE rid = ?2", params![content, rid])?;
                        index_content(tx, rid, &content)?;
                        tx.execute(
                            "UPDATE pages_fts SET body = ?1 WHERE rowid = ?2",
                            params![effective_body, rid],
                        )?;
                        cover_changed(tx, &id, &content)?;
                    }
                    _ => {}
                }
                local_clocks.insert(key.clone(), stamp.clone());
                changed = true;
            }
            if changed {
                tx.execute(
                    "UPDATE pages SET clocks = ?1, updated_at = max(updated_at, ?2) WHERE rid = ?3",
                    params![Value::Object(local_clocks).to_string(), effective_updated_at, rid],
                )?;
            }
            if let Some(ref remote_b64) = yjs_update {
                use base64::Engine;
                if let Ok(remote_bytes) = base64::engine::general_purpose::STANDARD.decode(remote_b64) {
                    if !remote_bytes.is_empty() {
                        let local_bytes: Option<Vec<u8>> = tx
                            .query_row("SELECT state FROM page_yjs WHERE id = ?1", [&id], |r| r.get(0))
                            .optional()?;
                        let merged = match local_bytes {
                            Some(lb) if !lb.is_empty() => crate::sync::merge_yjs_updates(&lb, &remote_bytes)?,
                            _ => remote_bytes,
                        };
                        let remote_clock = clocks.get("content").and_then(Value::as_str).unwrap_or("");
                        let local_clock: Option<String> = tx
                            .query_row("SELECT clock FROM page_yjs WHERE id = ?1", [&id], |r| r.get(0))
                            .optional()?;
                        let best_clock = if remote_clock > local_clock.as_deref().unwrap_or("") {
                            remote_clock
                        } else {
                            local_clock.as_deref().unwrap_or(remote_clock)
                        };
                        tx.execute(
                            "INSERT INTO page_yjs (id, state, clock) VALUES (?1, ?2, ?3)
                             ON CONFLICT(id) DO UPDATE SET state = excluded.state, clock = excluded.clock",
                            params![id, merged, best_clock],
                        )?;
                    }
                }
            }
        }
    }
    Ok(())
}

fn load_change(conn: &Connection, entity: &str, id: &str) -> Result<Option<Change>> {
    match entity {
        // Cached statements: a first sync / snapshot can list every record there is.
        "page" => Ok(conn
            .prepare_cached(
                "SELECT p.parent_id, p.title, p.icon, p.position, p.favorite, p.full_width,
                        p.show_backlinks, p.tags, p.kind, p.created_at, p.deleted_at,
                        c.content, coalesce(f.body, ''), p.clocks,
                        (p.kind = 'database' OR EXISTS (SELECT 1 FROM db_rows r WHERE r.page_id = p.id)),
                        p.updated_at,
                        y.state,
                        p.title_rich
                 FROM pages p
                 JOIN page_content c ON c.rid = p.rid
                 LEFT JOIN pages_fts f ON f.rowid = p.rid
                 LEFT JOIN page_yjs y ON y.id = p.id
                 WHERE p.id = ?1",
            )?
            .query_row([id], |r| {
                let yjs_bytes: Option<Vec<u8>> = r.get(16)?;
                use base64::Engine;
                let yjs_update = yjs_bytes.and_then(|b| {
                    if b.is_empty() {
                        None
                    } else {
                        Some(base64::engine::general_purpose::STANDARD.encode(&b))
                    }
                });
                Ok(Change::Page {
                    id: id.to_string(),
                    parent_id: r.get(0)?,
                    title: r.get(1)?,
                    icon: r.get(2)?,
                    position: r.get(3)?,
                    favorite: r.get(4)?,
                    full_width: r.get::<_, i64>(5)? != 0,
                    show_backlinks: r.get::<_, i64>(6)? != 0,
                    tags: parse_tags(&r.get::<_, String>(7)?),
                    page_kind: r.get(8)?,
                    created_at: r.get(9)?,
                    deleted_at: r.get(10)?,
                    content: r.get(11)?,
                    text: r.get(12)?,
                    clocks: parse_map(&r.get::<_, String>(13)?),
                    is_row_or_db: r.get(14)?,
                    updated_at: r.get(15)?,
                    title_rich: r.get(17)?,
                    yjs_update,
                })
            })
            .optional()?),
        "database" => Ok(conn
            .prepare_cached(
                "SELECT p.parent_id, p.title, p.icon, p.deleted_at IS NOT NULL, d.description, d.clock, p.created_at, p.updated_at
                 FROM databases d JOIN pages p ON p.id = d.page_id WHERE d.page_id = ?1",
            )?
            .query_row([id], |r| {
                Ok(Change::Database {
                    id: id.to_string(),
                    parent_id: r.get(0)?,
                    title: r.get(1)?,
                    icon: r.get(2)?,
                    deleted: r.get(3)?,
                    description: r.get(4)?,
                    clock: r.get(5)?,
                    created_at: r.get(6)?,
                    updated_at: r.get(7)?,
                })
            })
            .optional()?),
        "property" | "view" | "automation" => schema_change(conn, entity, id),
        "row" => Ok(conn
            .prepare_cached(
                "SELECT p.parent_id, p.title, p.icon, p.deleted_at IS NOT NULL, r.sort_key, r.number, r.cells, r.clocks, r.template, p.created_at, p.updated_at
                 FROM db_rows r JOIN pages p ON p.id = r.page_id WHERE r.page_id = ?1",
            )?
            .query_row([id], |r| {
                Ok(Change::Row {
                    id: id.to_string(),
                    db_id: r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                    title: r.get(1)?,
                    icon: r.get(2)?,
                    deleted: r.get(3)?,
                    sort_key: r.get(4)?,
                    number: r.get(5)?,
                    cells: parse_map(&r.get::<_, String>(6)?),
                    clocks: parse_map(&r.get::<_, String>(7)?),
                    template: r.get(8)?,
                    created_at: r.get(9)?,
                    updated_at: r.get(10)?,
                })
            })
            .optional()?),
        "tag" => Ok(conn
            .prepare_cached("SELECT name, color, deleted, clock FROM tags WHERE name = ?1")?
            .query_row([id], |r| {
                Ok(Change::Tag {
                    name: r.get(0)?,
                    color: r.get(1)?,
                    deleted: r.get::<_, i64>(2)? != 0,
                    clock: r.get(3)?,
                })
            })
            .optional()?),
        _ => Ok(None),
    }
}

fn stamp_unstamped_tx(tx: &Transaction) -> Result<()> {
    let stamp = sync::tick(tx)?;

    // 1. Plain pages.
    let plain_ids: Vec<String> = {
        let mut stmt = tx.prepare(
            "SELECT p.id FROM pages p
             WHERE p.id != 'all-pages'
               AND p.kind != 'database'
               AND p.clocks = '{}'
               AND NOT EXISTS (SELECT 1 FROM db_rows r WHERE r.page_id = p.id)",
        )?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for id in &plain_ids {
        crate::db::stamp_page(tx, id, crate::db::PAGE_FIELDS, &stamp)?;
    }

    // 2. Databases and their schema items.
    let db_ids: Vec<String> = {
        let mut stmt = tx.prepare("SELECT page_id FROM databases WHERE page_id != 'all-pages' AND clock = ''")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for id in &db_ids {
        stamp_database(tx, id, &stamp)?;
    }
    // Seed standard 'created' and 'edited' properties if missing.
    let db_ids_for_props: Vec<String> = {
        let mut stmt = tx.prepare("SELECT page_id FROM databases WHERE page_id != 'all-pages'")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for db_id in db_ids_for_props {
        tx.execute(
            "INSERT OR IGNORE INTO db_properties (db_id, id, name, type, config, sort_key, deleted, clock)
             VALUES (?1, 'created', 'Created', 'created', '{}', 'z8', 0, '')",
            params![db_id],
        )?;
        tx.execute(
            "INSERT OR IGNORE INTO db_properties (db_id, id, name, type, config, sort_key, deleted, clock)
             VALUES (?1, 'edited', 'Edited', 'edited', '{}', 'z9', 0, '')",
            params![db_id],
        )?;
    }
    for (table, _) in SCHEMA_TABLES {
        let item_ids: Vec<(String, String)> = {
            let mut stmt = tx.prepare(&format!("SELECT db_id, id FROM {table} WHERE clock = ''"))?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let entity = entity_of(table);
        for (db_id, id) in item_ids {
            tx.execute(
                &format!("UPDATE {table} SET clock = ?1 WHERE db_id = ?2 AND id = ?3"),
                params![stamp, db_id, id],
            )?;
            sync::mark(tx, entity, &format!("{db_id}/{id}"), &stamp)?;
        }
    }

    // 3. Database rows.
    let row_entries: Vec<(String, String)> = {
        let mut stmt = tx.prepare("SELECT page_id, cells FROM db_rows WHERE clocks = '{}'")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for (id, cells_raw) in &row_entries {
        let cells = parse_map(cells_raw);
        let mut keys: Vec<String> = ["$title", "$icon", "$order", "$deleted"].iter().map(|s| (*s).to_string()).collect();
        for k in cells.keys() {
            keys.push(k.clone());
        }
        let key_refs: Vec<&str> = keys.iter().map(String::as_str).collect();
        stamp_row(tx, id, &key_refs, &stamp)?;
    }

    // 4. Page bodies / page-specific attributes on databases and rows.
    let db_owned_pages: Vec<String> = {
        let mut stmt = tx.prepare(
            "SELECT p.id FROM pages p
             JOIN page_content c ON c.rid = p.rid
             WHERE p.id != 'all-pages'
               AND p.clocks = '{}'
               AND (p.kind = 'database' OR EXISTS (SELECT 1 FROM db_rows r WHERE r.page_id = p.id))
               AND (c.content != '' OR p.favorite != 0 OR p.full_width != 0 OR p.show_backlinks = 0 OR p.tags != '[]')",
        )?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for id in &db_owned_pages {
        crate::db::stamp_page(tx, id, &["content", "favorite", "fullWidth", "showBacklinks", "tags"], &stamp)?;
    }

    // 5. Unstamped tags.
    let unstamped_tags: Vec<String> = {
        let mut stmt = tx.prepare("SELECT name FROM tags WHERE clock = ''")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for tag in &unstamped_tags {
        tx.execute("UPDATE tags SET clock = ?1 WHERE name = ?2", params![stamp, tag])?;
        sync::mark(tx, "tag", tag, &stamp)?;
    }

    tx.execute("INSERT OR REPLACE INTO sync_meta (key, value) VALUES ('seeded_all', '1')", [])?;
    Ok(())
}

impl Db {
    /// Everything changed since the last sync, as records to send.
    pub fn sync_pending(&self) -> Result<Vec<Change>> {
        Ok(self.sync_pending_batch()?.0)
    }

    /// Everything changed since the last sync, paired with the highest outbox
    /// clock in the snapshot so `sync_sent` never forgets newer concurrent edits.
    pub fn sync_pending_batch(&self) -> Result<(Vec<Change>, String)> {
        let conn = self.conn();
        let entries: Vec<(String, String, String)> = {
            let mut stmt = conn.prepare("SELECT entity, id, clock FROM sync_outbox ORDER BY clock")?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let mut max_clock = String::new();
        let mut out = Vec::with_capacity(entries.len());
        for (entity, id, clock) in entries {
            if clock > max_clock {
                max_clock = clock.clone();
            }
            let change = load_change(&conn, &entity, &id)?;
            // Nothing left of it here: it was deleted for good.
            out.push(change.unwrap_or(Change::Gone { entity, id, clock }));
        }
        Ok((out, max_clock))
    }

    /// Collects the complete current workspace state (all pages, databases,
    /// schema, rows, and known permanent deletion tombstones) for `snapshot.json`.
    pub fn sync_snapshot_batch(&self) -> Result<(Vec<Change>, String)> {
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            stamp_unstamped_tx(&tx)?;
            tx.commit()?;
        }
        let conn = self.conn();
        let outbox_max: String = conn
            .query_row("SELECT coalesce(max(clock), '') FROM sync_outbox", [], |r| r.get(0))?;

        let mut pairs: Vec<(String, String)> = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT 'page', p.id FROM pages p
                 WHERE p.id != 'all-pages'
                   AND p.kind != 'database'
                   AND NOT EXISTS (SELECT 1 FROM db_rows r WHERE r.page_id = p.id)",
            )?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            for r in rows {
                pairs.push(r?);
            }
        }
        {
            let mut stmt = conn.prepare("SELECT 'database', page_id FROM databases WHERE page_id != 'all-pages'")?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            for r in rows {
                pairs.push(r?);
            }
        }
        for (table, _) in SCHEMA_TABLES {
            let entity = entity_of(table);
            let mut stmt = conn.prepare(&format!("SELECT db_id || '/' || id FROM {table}"))?;
            let rows = stmt.query_map([], |r| Ok((entity.to_string(), r.get(0)?)))?;
            for r in rows {
                pairs.push(r?);
            }
        }
        {
            let mut stmt = conn.prepare("SELECT 'row', page_id FROM db_rows")?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            for r in rows {
                pairs.push(r?);
            }
        }
        {
            let mut stmt = conn.prepare("SELECT 'tag', name FROM tags WHERE deleted = 0")?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            for r in rows {
                pairs.push(r?);
            }
        }
        {
            let mut stmt = conn.prepare(
                "SELECT 'page', p.id FROM pages p
                 JOIN page_content c ON c.rid = p.rid
                 WHERE p.id != 'all-pages'
                   AND (p.kind = 'database' OR EXISTS (SELECT 1 FROM db_rows r WHERE r.page_id = p.id))
                   AND (c.content != '' OR p.favorite != 0 OR p.full_width != 0 OR p.show_backlinks = 0 OR p.tags != '[]' OR p.clocks != '{}')",
            )?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            for r in rows {
                pairs.push(r?);
            }
        }

        let mut out = Vec::with_capacity(pairs.len());
        for (entity, id) in pairs {
            if let Some(c) = load_change(&conn, &entity, &id)? {
                out.push(c);
            }
        }
        {
            let mut stmt = conn.prepare("SELECT entity, id, clock FROM sync_tombstones")?;
            let rows = stmt.query_map([], |r| {
                Ok(Change::Gone {
                    entity: r.get(0)?,
                    id: r.get(1)?,
                    clock: r.get(2)?,
                })
            })?;
            for r in rows {
                out.push(r?);
            }
        }
        // Any orphaned deletions sitting only in outbox before becoming tombstones.
        {
            let mut stmt = conn.prepare("SELECT entity, id, clock FROM sync_outbox")?;
            let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
            for r in rows {
                let (entity, id, clock) = r?;
                if matches!(entity.as_str(), "page" | "database" | "row") {
                    let exists: bool = conn.query_row("SELECT EXISTS (SELECT 1 FROM pages WHERE id = ?1)", [&id], |row| row.get(0))?;
                    let has_tomb: bool = conn.query_row(
                        "SELECT EXISTS (SELECT 1 FROM sync_tombstones WHERE entity = ?1 AND id = ?2)",
                        params![entity, id],
                        |row| row.get(0),
                    )?;
                    if !exists && !has_tomb {
                        out.push(Change::Gone { entity, id, clock });
                    }
                }
            }
        }
        Ok((out, outbox_max))
    }

    /// Ensures any existing local workspace data created before sync was enabled
    /// is stamped and queued once in `sync_outbox`.
    pub fn sync_seed_existing(&self) -> Result<()> {
        let mut conn = self.conn();
        let done: Option<String> = conn
            .query_row("SELECT value FROM sync_meta WHERE key = 'seeded_all'", [], |r| r.get(0))
            .optional()?;
        if done.as_deref() == Some("1") {
            return Ok(());
        }
        let tx = conn.transaction()?;
        stamp_unstamped_tx(&tx)?;
        tx.commit()?;
        Ok(())
    }

    /// Forgets outbox entries up to `clock` once they've been sent.
    pub fn sync_sent(&self, clock: &str) -> Result<()> {
        let conn = self.conn();
        sync::met_peer(&conn)?;
        conn.execute("DELETE FROM sync_outbox WHERE clock <= ?1", [clock])?;
        Ok(())
    }

    /// Applies records from another copy, keeping the later of each field.
    pub fn sync_apply(&self, mut changes: Vec<Change>) -> Result<()> {
        changes.sort_by_key(Change::rank);
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        sync::met_peer(&tx)?;

        // Plain pages can form a tree (e.g. nested pages); defer children until
        // their parents are inserted, then insert any remaining orphans at root.
        let mut plain_pages = Vec::new();
        let mut rest = Vec::with_capacity(changes.len());
        for c in changes {
            if matches!(c, Change::Page { is_row_or_db: false, .. }) {
                plain_pages.push(c);
            } else {
                rest.push(c);
            }
        }
        let mut deferred = Vec::new();
        while !plain_pages.is_empty() {
            let mut progress = false;
            deferred.clear();
            for c in plain_pages.drain(..) {
                let Change::Page { ref id, ref parent_id, .. } = c else {
                    continue;
                };
                let exists: bool = tx
                    .query_row("SELECT EXISTS (SELECT 1 FROM pages WHERE id = ?1)", [id], |r| r.get(0))?;
                let ready = match parent_id {
                    None => true,
                    Some(pid) => {
                        exists
                            || tx.query_row("SELECT EXISTS (SELECT 1 FROM pages WHERE id = ?1)", [pid], |r| r.get(0))?
                    }
                };
                if ready {
                    apply_page_change(&tx, c, false)?;
                    progress = true;
                } else {
                    deferred.push(c);
                }
            }
            if !progress {
                for c in deferred.drain(..) {
                    apply_page_change(&tx, c, true)?;
                }
                break;
            }
            std::mem::swap(&mut plain_pages, &mut deferred);
        }

        for change in rest {
            match change {
                c @ Change::Page { .. } => {
                    apply_page_change(&tx, c, false)?;
                }
                Change::Database { id, parent_id, title, icon, description, deleted, clock, created_at, updated_at } => {
                    sync::observe(&tx, &clock)?;
                    if !tombstone_allows(&tx, &id, &clock)? {
                        continue;
                    }
                    let local: Option<String> = tx
                        .query_row("SELECT clock FROM databases WHERE page_id = ?1", [&id], |r| r.get(0))
                        .optional()?;
                    let effective_updated_at = if updated_at > 0 { updated_at } else { created_at };
                    match local {
                        None => {
                            let parent = match &parent_id {
                                Some(pid) if is_database(&tx, pid)? => None,
                                Some(pid) => tx
                                    .query_row("SELECT id FROM pages WHERE id = ?1", [pid], |r| r.get::<_, String>(0))
                                    .optional()?,
                                None => None,
                            };
                            insert_page_as(&tx, &id, parent.as_deref(), &title, &icon, "", "", Some(created_at), Some(effective_updated_at))?;
                            tx.execute("UPDATE pages SET kind = 'database' WHERE id = ?1", [&id])?;
                            tx.execute(
                                "INSERT INTO databases (page_id, description, clock) VALUES (?1, ?2, ?3)",
                                params![id, description, clock],
                            )?;
                            set_deleted(&tx, &id, deleted)?;
                        }
                        Some(local) if clock > local => {
                            set_title(&tx, &id, &title)?;
                            tx.execute("UPDATE pages SET icon = ?1, updated_at = max(updated_at, ?2) WHERE id = ?3", params![icon, effective_updated_at, id])?;
                            tx.execute(
                                "UPDATE databases SET description = ?1, clock = ?2 WHERE page_id = ?3",
                                params![description, clock, id],
                            )?;
                            set_deleted(&tx, &id, deleted)?;
                        }
                        Some(_) => {}
                    }
                }
                Change::Property { db_id, item, deleted, clock } => {
                    sync::observe(&tx, &clock)?;
                    apply_item(&tx, "db_properties", &db_id, &item, deleted, &clock)?;
                }
                Change::View { db_id, item, deleted, clock } => {
                    sync::observe(&tx, &clock)?;
                    apply_item(&tx, "db_views", &db_id, &item, deleted, &clock)?;
                }
                Change::Automation { db_id, item, deleted, clock } => {
                    sync::observe(&tx, &clock)?;
                    apply_item(&tx, "db_automations", &db_id, &item, deleted, &clock)?;
                }
                Change::Row { id, db_id, title, icon, sort_key, number, deleted, template, cells, clocks, created_at, updated_at } => {
                    for stamp in clocks.values().filter_map(Value::as_str) {
                        sync::observe(&tx, stamp)?;
                    }
                    let row_max = max_map_stamp(&clocks);
                    if !tombstone_allows(&tx, &id, &row_max)? {
                        continue;
                    }
                    if !is_database(&tx, &db_id)? {
                        continue;
                    }
                    let local: Option<(String, String)> = tx
                        .query_row("SELECT cells, clocks FROM db_rows WHERE page_id = ?1", [&id], |r| {
                            Ok((r.get(0)?, r.get(1)?))
                        })
                        .optional()?;
                    let effective_updated_at = if updated_at > 0 { updated_at } else { created_at };
                    match local {
                        None => {
                            insert_page_as(&tx, &id, Some(&db_id), &title, &icon, "", "", Some(created_at), Some(effective_updated_at))?;
                            tx.execute(
                                "INSERT INTO db_rows (page_id, sort_key, number, cells, clocks, template) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                                params![id, sort_key, number, Value::Object(cells).to_string(), Value::Object(clocks).to_string(), template],
                            )?;
                            tx.execute(
                                "UPDATE databases SET next_number = max(next_number, ?1) WHERE page_id = ?2",
                                params![number + 1, db_id],
                            )?;
                            set_deleted(&tx, &id, deleted)?;
                        }
                        Some((local_cells, local_clocks)) => {
                            let mut local_cells = parse_map(&local_cells);
                            let mut local_clocks = parse_map(&local_clocks);
                            let mut row_changed = false;
                            for (key, stamp) in &clocks {
                                if !newer(stamp, local_clocks.get(key)) {
                                    continue;
                                }
                                row_changed = true;
                                match key.as_str() {
                                    "$title" => set_title(&tx, &id, &title)?,
                                    "$icon" => {
                                        tx.execute("UPDATE pages SET icon = ?1 WHERE id = ?2", params![icon, id])?;
                                    }
                                    "$order" => {
                                        tx.execute("UPDATE db_rows SET sort_key = ?1 WHERE page_id = ?2", params![sort_key, id])?;
                                    }
                                    "$deleted" => set_deleted(&tx, &id, deleted)?,
                                    prop => match cells.get(prop) {
                                        Some(v) => {
                                            local_cells.insert(prop.to_string(), v.clone());
                                        }
                                        None => {
                                            local_cells.remove(prop);
                                        }
                                    },
                                }
                                local_clocks.insert(key.clone(), stamp.clone());
                            }
                            if row_changed {
                                tx.execute(
                                    "UPDATE db_rows SET cells = ?1, clocks = ?2 WHERE page_id = ?3",
                                    params![Value::Object(local_cells).to_string(), Value::Object(local_clocks).to_string(), id],
                                )?;
                                tx.execute(
                                    "UPDATE pages SET updated_at = max(updated_at, ?1) WHERE id = ?2",
                                    params![effective_updated_at, id],
                                )?;
                            }
                        }
                    }
                }
                Change::Tag { name, color, deleted, clock } => {
                    sync::observe(&tx, &clock)?;
                    if !tombstone_allows(&tx, &name, &clock)? {
                        continue;
                    }
                    let local: Option<(String, bool)> = tx
                        .query_row("SELECT clock, deleted FROM tags WHERE name = ?1", [&name], |r| {
                            Ok((r.get(0)?, r.get::<_, i64>(1)? != 0))
                        })
                        .optional()?;
                    match local {
                        None => {
                            tx.execute(
                                "INSERT INTO tags (name, color, created_at, clock, deleted) VALUES (?1, ?2, ?3, ?4, ?5)",
                                params![name, color, now(), clock, deleted as i64],
                            )?;
                        }
                        Some((local_clock, _)) if clock > local_clock => {
                            tx.execute(
                                "UPDATE tags SET color = ?1, deleted = ?2, clock = ?3 WHERE name = ?4",
                                params![color, deleted as i64, clock, name],
                            )?;
                        }
                        Some(_) => {}
                    }
                }
                Change::Gone { entity, id, clock } => {
                    sync::observe(&tx, &clock)?;
                    if entity == "page" || entity == "database" || entity == "row" {
                        let keep_local = local_max_clock(&tx, &id)?
                            .is_some_and(|local| local.as_str() > clock.as_str());
                        if !keep_local {
                            sync::record_tombstone(&tx, &entity, &id, &clock)?;
                            tx.execute("DELETE FROM pages WHERE id = ?1", [&id])?;
                        }
                    }
                }
            }
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::PagePatch;
    use serde_json::json;

    fn temp_db() -> Db {
        let dir = std::env::temp_dir().join(format!("td-db-test-{}", uuid::Uuid::new_v4().simple()));
        Db::open(&dir).expect("open db")
    }

    fn prop(id: &str, name: &str, kind: &str, key: &str, config: Value) -> SchemaItem {
        SchemaItem { id: id.into(), name: name.into(), kind: kind.into(), config, sort_key: key.into() }
    }

    fn new_row(title: &str, key: &str, cells: Value) -> NewRow {
        NewRow {
            title: title.into(),
            icon: String::new(),
            sort_key: key.into(),
            cells: cells.as_object().cloned().unwrap_or_default(),
            ..Default::default()
        }
    }

    fn reading_list(db: &Db) -> CreatedDatabase {
        db.create_database(
            None,
            "Reading list",
            "📚",
            DatabaseInput {
                id: None,
                description: "Books to read".into(),
                properties: vec![
                    prop("status", "Status", "status", "a1", json!({"options": [{"id": "todo", "name": "To read"}, {"id": "done", "name": "Read"}]})),
                    prop("pages", "Pages", "number", "a2", json!({})),
                ],
                views: vec![],
                automations: vec![],
                rows: vec![
                    new_row("Dune", "a0", json!({"status": "todo", "pages": 412})),
                    new_row("Emma", "a1", json!({"status": "done"})),
                ],
            },
        )
        .unwrap()
    }

    fn row(db: &Db, id: &str) -> Row {
        db.list_rows().unwrap().into_iter().find(|r| r.id == id).unwrap()
    }

    #[test]
    fn creates_schema_rows_and_edits() {
        let db = temp_db();
        let created = reading_list(&db);
        let id = created.page.id.clone();
        assert_eq!(created.page.kind, "database");
        let schema = &created.database;
        assert_eq!(schema.properties.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), vec!["title", "status", "pages", "created", "edited"]);
        assert_eq!(schema.views.len(), 1, "a table view is added when none is given");
        assert_eq!(created.rows.len(), 2);
        assert_eq!(created.rows[0].row.number, 1);
        assert_eq!(created.rows[1].row.number, 2);
        assert_eq!(created.rows[0].page.parent_id.as_deref(), Some(id.as_str()));

        // Set one value, clear another, move the row.
        let dune = created.rows[0].page.id.clone();
        db.update_rows(vec![RowChange {
            id: dune.clone(),
            cells: Some(json!({"status": "done", "pages": null}).as_object().cloned().unwrap()),
            sort_key: Some("a2".into()),
        }])
        .unwrap();
        let r = row(&db, &dune);
        assert_eq!(r.cells.get("status"), Some(&json!("done")));
        assert!(!r.cells.contains_key("pages"));
        assert_eq!(r.sort_key, "a2");

        // More rows keep counting.
        let more = db.create_rows(&id, vec![new_row("Ulysses", "a3", json!({}))]).unwrap();
        assert_eq!(more[0].row.number, 3);

        // Properties: rename, delete (values kept), bring back.
        let mut pages = schema.properties[2].clone();
        pages.name = "Length".into();
        db.save_property(&id, pages.clone()).unwrap();
        db.delete_property(&id, "status").unwrap();
        let names = |db: &Db| {
            db.list_databases()
                .unwrap()
                .into_iter()
                .find(|d| d.id == id)
                .unwrap()
                .properties
                .iter()
                .map(|p| p.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&db), vec!["Name", "Length", "Created", "Edited"]);
        assert_eq!(row(&db, &dune).cells.get("status"), Some(&json!("done")), "values outlive a deleted property");
        db.save_property(&id, schema.properties[1].clone()).unwrap();
        assert_eq!(names(&db), vec!["Name", "Status", "Length", "Created", "Edited"]);

        // Rules that keep a database whole.
        assert!(db.delete_property(&id, "title").is_err());
        assert!(db.save_property(&id, prop("x", "X", "title", "a5", json!({}))).is_err());
        assert!(db.save_property(&id, prop("y", "Y", "nonsense", "a5", json!({}))).is_err());
        assert!(db.save_property(&id, prop("bad id!", "Y", "text", "a5", json!({}))).is_err());
        let view = schema.views[0].id.clone();
        assert!(db.delete_view(&id, &view).is_err(), "the last view stays");
        db.save_view(&id, prop("board", "Board", "board", "a1", json!({"group": "status"}))).unwrap();
        db.delete_view(&id, &view).unwrap();
        assert_eq!(db.list_databases().unwrap().into_iter().find(|d| d.id == id).unwrap().views[0].id, "board");
        assert!(db.create_page(Some(&id), None, "Loose page", "").is_err(), "rows are made with create_rows");
        assert!(db.move_page(&dune, None, 0).is_err(), "rows stay in their database");

        db.update_database(&id, "All the books").unwrap();
        assert_eq!(db.list_databases().unwrap().into_iter().find(|d| d.id == id).unwrap().description, "All the books");
    }

    #[test]
    fn trash_restore_and_duplicate() {
        let db = temp_db();
        let created = reading_list(&db);
        let id = created.page.id.clone();
        let dune = created.rows[0].page.id.clone();
        let emma = created.rows[1].page.id.clone();
        // Emma links to Dune.
        db.save_property(&id, prop("rel", "Related", "relation", "a4", json!({ "database": id }))).unwrap();
        db.update_rows(vec![RowChange { id: emma.clone(), cells: Some(json!({ "rel": [dune] }).as_object().cloned().unwrap()), sort_key: None }])
            .unwrap();

        // A row trashed on its own, then the whole database: restoring the
        // row brings the database back too, with the rows trashed with it.
        db.trash_page(&dune).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
        db.trash_page(&id).unwrap();
        let alive = |db: &Db, pid: &str| db.get_page(pid).unwrap().meta.deleted_at.is_none();
        assert!(!alive(&db, &emma));
        db.restore_page(&dune).unwrap();
        assert!(alive(&db, &id) && alive(&db, &emma) && alive(&db, &dune));
        assert_eq!(db.get_page(&dune).unwrap().meta.parent_id.as_deref(), Some(id.as_str()));

        // Copying the database copies schema and rows; links point at copies.
        let copy = db.duplicate_page(&id).unwrap();
        assert_eq!(copy.kind, "database");
        let schemas = db.list_databases().unwrap();
        let copied = schemas.iter().find(|d| d.id == copy.id).unwrap();
        assert_eq!(copied.properties.iter().find(|p| p.id == "rel").unwrap().config["database"], json!(copy.id));
        let rows: Vec<Row> = db.list_rows().unwrap().into_iter().filter(|r| r.db_id == copy.id).collect();
        assert_eq!(rows.len(), 2);
        let copied_emma = rows.iter().find(|r| r.cells.contains_key("rel")).unwrap();
        let target = copied_emma.cells["rel"][0].as_str().unwrap();
        assert!(rows.iter().any(|r| r.id == target), "the relation points into the copy");
        assert_eq!(copied_emma.number, 2);

        // Copying one row: same database, right after it, a new number.
        let dup = db.duplicate_page(&emma).unwrap();
        let r = row(&db, &dup.id);
        assert_eq!(r.db_id, id);
        assert_eq!(r.number, 3);
        assert_eq!(r.sort_key, format!("{}V", row(&db, &emma).sort_key));
        assert_eq!(r.cells["rel"], json!([dune]));

        // Deleting for good removes values with the pages.
        db.delete_page(&id).unwrap();
        assert!(db.list_rows().unwrap().iter().all(|r| r.db_id != id));
        assert!(db.list_databases().unwrap().iter().all(|d| d.id != id));
    }

    #[test]
    fn finds_the_first_image() {
        let body = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"image"}]},{"type":"callout","content":[{"type":"image","attrs":{"src":"http://tdfile.localhost/a.png"}}]},{"type":"image","attrs":{"src":"b.png"}}]}"#;
        assert_eq!(first_image(body).as_deref(), Some("http://tdfile.localhost/a.png"));
        assert_eq!(first_image(r#"{"type":"doc","content":[]}"#), None);
        assert_eq!(first_image("<p>old html</p>"), None);
    }

    /// Two copies change the same database while apart, then swap changes
    /// (in either order): they end up the same.
    #[test]
    fn two_copies_converge() {
        let a = temp_db();
        let b = temp_db();
        let created = reading_list(&a);
        let id = created.page.id.clone();
        let dune = created.rows[0].page.id.clone();
        let emma = created.rows[1].page.id.clone();
        b.sync_apply(a.sync_pending().unwrap()).unwrap();
        // Sent: A's outbox empties.
        a.sync_sent("9999999999999").unwrap();
        assert!(a.sync_pending().unwrap().is_empty());
        assert_eq!(b.list_rows().unwrap().len(), 2);
        assert_eq!(b.get_page(&dune).unwrap().meta.title, "Dune");

        // Apart: both change Dune's status (B later), A its pages, B its
        // title; A adds a row, B renames a property and trashes Emma.
        let set = |db: &Db, id: &str, cells: Value| {
            db.update_rows(vec![RowChange { id: id.into(), cells: Some(cells.as_object().cloned().unwrap()), sort_key: None }])
                .unwrap();
        };
        set(&a, &dune, json!({"status": "todo", "pages": 500}));
        a.create_rows(&id, vec![new_row("Middlemarch", "a5", json!({}))]).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(3));
        set(&b, &dune, json!({"status": "done"}));
        b.update_page(&dune, PagePatch { title: Some("Dune (1965)".into()), ..Default::default() }).unwrap();
        let mut status = b
            .list_databases()
            .unwrap()
            .into_iter()
            .find(|d| d.id == id)
            .unwrap()
            .properties[1]
            .clone();
        status.name = "Progress".into();
        b.save_property(&id, status).unwrap();
        b.trash_page(&emma).unwrap();

        let from_a = a.sync_pending().unwrap();
        let from_b = b.sync_pending().unwrap();
        a.sync_apply(from_b).unwrap();
        b.sync_apply(from_a).unwrap();

        let snapshot = |db: &Db| {
            let mut rows: Vec<(String, String, Map<String, Value>, bool)> = db
                .list_rows()
                .unwrap()
                .into_iter()
                .map(|r| {
                    let meta = db.get_page(&r.id).unwrap().meta;
                    (r.id, meta.title, r.cells, meta.deleted_at.is_some())
                })
                .collect();
            rows.sort_by(|x, y| x.0.cmp(&y.0));
            let props: Vec<String> = db
                .list_databases()
                .unwrap()
                .into_iter()
                .find(|d| d.id == id)
                .unwrap()
                .properties
                .iter()
                .map(|p| p.name.clone())
                .collect();
            (rows, props)
        };
        let (rows_a, props_a) = snapshot(&a);
        assert_eq!(snapshot(&a), snapshot(&b));
        assert_eq!(rows_a.len(), 3);
        let dune_a = rows_a.iter().find(|r| r.0 == dune).unwrap();
        assert_eq!(dune_a.1, "Dune (1965)");
        assert_eq!(dune_a.2["status"], json!("done"), "the later edit wins");
        assert_eq!(dune_a.2["pages"], json!(500), "an edit to another cell survives");
        assert!(rows_a.iter().find(|r| r.0 == emma).unwrap().3, "trashed on both");
        assert_eq!(props_a[1], "Progress");

        // Deleting for good travels too.
        b.delete_page(&emma).unwrap();
        a.sync_apply(b.sync_pending().unwrap()).unwrap();
        assert!(a.get_page(&emma).is_err());

        // A stamp from a copy whose clock runs ahead is still beaten by the
        // next local edit.
        let future = format!("{:013}-0000-ffffffff", now() + 60_000);
        b.sync_apply(vec![Change::Row {
            id: dune.clone(),
            db_id: id.clone(),
            title: "Dune (1965)".into(),
            icon: String::new(),
            sort_key: "a0".into(),
            number: 1,
            deleted: false,
            template: false,
            cells: json!({"pages": 1}).as_object().cloned().unwrap(),
            clocks: json!({"pages": future}).as_object().cloned().unwrap(),
            created_at: 0,
            updated_at: 0,
        }])
        .unwrap();
        assert_eq!(row(&b, &dune).cells["pages"], json!(1));
        set(&b, &dune, json!({"pages": 2}));
        assert_eq!(row(&b, &dune).cells["pages"], json!(2));
    }

    #[test]
    fn templates_and_automations() {
        let db = temp_db();
        let created = reading_list(&db);
        let id = created.page.id.clone();

        // A template is a page with values, kept apart and not numbered.
        let made = db
            .create_rows(&id, vec![NewRow { template: true, ..new_row("Book report", "a5", json!({"status": "done"})) }])
            .unwrap();
        let tpl = made[0].row.clone();
        assert!(tpl.template);
        assert_eq!(tpl.number, 0);
        db.update_page(
            &tpl.id,
            PagePatch {
                content: Some(r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Summary"}]}]}"#.into()),
                text: Some("Summary".into()),
                ..Default::default()
            },
        )
        .unwrap();

        // A row made from it starts with its body, and takes the next number.
        let from = db
            .create_rows(&id, vec![NewRow { from_template: tpl.id.clone(), ..new_row("Book report", "a6", json!({"status": "done"})) }])
            .unwrap();
        let fresh = &from[0].row;
        assert!(!fresh.template);
        assert_eq!(fresh.number, 3);
        assert!(db.get_page(&fresh.id).unwrap().content.contains("Summary"));
        // A row can become a template the same way; a page from elsewhere can't.
        let saved = db
            .create_rows(&id, vec![NewRow { template: true, from_template: fresh.id.clone(), ..new_row("Report 2", "a7", json!({})) }])
            .unwrap();
        assert!(db.get_page(&saved[0].row.id).unwrap().content.contains("Summary"));
        let elsewhere = db.create_page(None, None, "", "").unwrap();
        assert!(db
            .create_rows(&id, vec![NewRow { from_template: elsewhere.id, ..new_row("x", "a8", json!({})) }])
            .is_err());

        // Duplicating a template makes another template.
        let copy = db.duplicate_page(&tpl.id).unwrap();
        assert!(row(&db, &copy.id).template);

        // Automations are part of the schema, deleted as tombstones, and sync.
        let rule = prop("r1", "Finished date", "changed", "a0", json!({"prop": "status", "actions": []}));
        db.save_automation(&id, rule.clone()).unwrap();
        assert!(db.save_automation(&id, prop("r2", "x", "nonsense", "a1", json!({}))).is_err());
        assert_eq!(db.list_databases().unwrap().into_iter().find(|d| d.id == id).unwrap().automations, vec![rule.clone()]);

        let other = temp_db();
        other.sync_apply(db.sync_pending().unwrap()).unwrap();
        let schema = other.list_databases().unwrap().into_iter().find(|d| d.id == id).unwrap();
        assert_eq!(schema.automations, vec![rule]);
        assert!(other.list_rows().unwrap().iter().any(|r| r.id == tpl.id && r.template));

        db.delete_automation(&id, "r1").unwrap();
        assert!(db.list_databases().unwrap().into_iter().find(|d| d.id == id).unwrap().automations.is_empty());
        other.sync_apply(db.sync_pending().unwrap()).unwrap();
        assert!(other.list_databases().unwrap().into_iter().find(|d| d.id == id).unwrap().automations.is_empty());
    }

    #[test]
    fn outbox_and_listing_stay_lean() {
        let db = temp_db();
        let created = reading_list(&db);
        let id = created.page.id.clone();
        let dune = created.rows[0].row.id.clone();

        // The UI's listing passes values through as stored.
        let listed = db.list_rows_raw(None).unwrap();
        let raw: Value = serde_json::from_str(listed.iter().find(|r| r.id == dune).unwrap().cells.get()).unwrap();
        assert_eq!(raw, json!({"status": "todo", "pages": 412}));

        // One database's rows on their own, and counts without reading rows.
        let other = db.create_database(None, "Other", "", DatabaseInput { rows: vec![new_row("X", "a0", json!({}))], ..Default::default() }).unwrap();
        assert_eq!(db.list_rows_raw(Some(&[id.clone()])).unwrap().len(), 2);
        assert_eq!(db.list_rows_raw(Some(&[other.page.id.clone()])).unwrap().len(), 1);
        assert_eq!(db.list_rows_raw(Some(&[])).unwrap().len(), 0);
        assert_eq!(db.list_rows_raw(None).unwrap().len(), 3);
        let head = db.list_rows_head(&id, 1).unwrap();
        assert_eq!(head.iter().map(|r| r.sort_key.as_str()).collect::<Vec<_>>(), ["a0"], "the first rows, in order");
        let template = db.create_rows(&id, vec![NewRow { template: true, ..new_row("Weekly", "z0", json!({})) }]).unwrap();
        db.trash_page(&created.rows[1].row.id).unwrap();
        let counts = db.row_counts().unwrap();
        assert_eq!((counts[&id], counts[&other.page.id]), (1, 1), "templates and trashed rows aren't counted");
        db.restore_page(&created.rows[1].row.id).unwrap();
        db.trash_page(&template[0].row.id).unwrap();
        db.delete_page(&template[0].row.id).unwrap();

        // Trashing and restoring a row keeps it in its database.
        db.trash_page(&dune).unwrap();
        db.restore_page(&dune).unwrap();
        assert_eq!(db.list_rows().unwrap().iter().filter(|r| r.db_id == id).count(), 2);

        // Never synced: a row deleted for good leaves nothing behind.
        let before: i64 = db.conn().query_row("SELECT count(*) FROM sync_outbox", [], |r| r.get(0)).unwrap();
        db.trash_page(&dune).unwrap();
        db.delete_page(&dune).unwrap();
        let after: i64 = db.conn().query_row("SELECT count(*) FROM sync_outbox", [], |r| r.get(0)).unwrap();
        assert_eq!(after, before - 1);
        assert!(db.sync_pending().unwrap().iter().all(|c| !matches!(c, Change::Gone { .. })));

        // Once it has synced, deletions are noted for the other copy.
        db.sync_sent("").unwrap();
        let emma = created.rows[1].row.id.clone();
        db.trash_page(&emma).unwrap();
        db.delete_page(&emma).unwrap();
        assert!(db.sync_pending().unwrap().iter().any(|c| matches!(c, Change::Gone { id, .. } if *id == emma)));
    }

    #[test]
    fn two_pages_converge_with_search_and_backlinks() {
        let a = temp_db();
        let b = temp_db();

        // Create pages on A and sync to B.
        let target = a.create_page(None, None, "Project Hub", "icon:compass:blue").unwrap();
        let note = a.create_page(None, None, "Daily Note", "").unwrap();
        let body = format!(
            r#"{{"type":"doc","content":[{{"type":"paragraph","content":[{{"type":"mention","attrs":{{"id":"{}"}}}},{{"type":"text","text":" architecture review"}}]}},{{"type":"taskList","content":[{{"type":"taskItem","attrs":{{"checked":false}},"content":[{{"type":"paragraph","content":[{{"type":"text","text":"Ship sync MVP"}}]}}]}}]}}]}}"#,
            target.id
        );
        a.update_page(
            &note.id,
            PagePatch {
                content: Some(body),
                text: Some("Project Hub architecture review Ship sync MVP".into()),
                ..Default::default()
            },
        )
        .unwrap();

        b.sync_apply(a.sync_pending().unwrap()).unwrap();
        a.sync_sent("9999999999999").unwrap();
        assert!(a.sync_pending().unwrap().is_empty());

        // Verify B has the synced pages, FTS5 search index, backlinks, and todos.
        assert_eq!(b.get_page(&note.id).unwrap().meta.title, "Daily Note");
        let hits = b.search("architecture", 10).unwrap();
        assert_eq!(hits.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(), vec![note.id.as_str()]);
        assert_eq!(b.backlinks(&target.id).unwrap(), vec![note.id.clone()]);
        assert_eq!(b.list_todos().unwrap().len(), 1);

        // Concurrent offline edits on A and B to different fields of the same page:
        // A toggles favorite & tags; B later renames title & sets full_width.
        a.update_page(&note.id, PagePatch { favorite: Some(true), ..Default::default() }).unwrap();
        a.set_item_tags(crate::db::Table::Pages, &note.id, &["sync".into()]).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(3));
        b.update_page(
            &note.id,
            PagePatch {
                title: Some("Daily Note v2".into()),
                full_width: Some(true),
                ..Default::default()
            },
        )
        .unwrap();

        let from_a = a.sync_pending().unwrap();
        let from_b = b.sync_pending().unwrap();
        a.sync_apply(from_b).unwrap();
        b.sync_apply(from_a).unwrap();

        for copy in [&a, &b] {
            let p = copy.get_page(&note.id).unwrap().meta;
            assert_eq!(p.title, "Daily Note v2");
            assert!(p.favorite > 0);
            assert!(p.full_width);
            assert_eq!(p.tags, vec!["sync".to_string()]);
        }

        // Trashing and permanently deleting a plain page propagates to peer.
        a.sync_sent("9999999999999").unwrap();
        b.sync_sent("9999999999999").unwrap();
        a.trash_page(&note.id).unwrap();
        b.sync_apply(a.sync_pending().unwrap()).unwrap();
        assert!(b.get_page(&note.id).unwrap().meta.deleted_at.is_some());
        assert!(b.backlinks(&target.id).unwrap().is_empty());

        a.sync_sent("9999999999999").unwrap();
        a.delete_page(&note.id).unwrap();
        b.sync_apply(a.sync_pending().unwrap()).unwrap();
        assert!(b.get_page(&note.id).is_err());
    }
}
