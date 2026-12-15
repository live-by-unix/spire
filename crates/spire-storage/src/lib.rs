//! SQLite-backed storage for Spire: lists, rules, activity, bypasses,
//! settings, and pairing state.

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use spire_core::domain::Domain;
use spire_core::error::{SpireError, SpireResult};
use spire_core::models::*;
use spire_core::settings::Settings;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use uuid::Uuid;

const SCHEMA_VERSION: i64 = 1;

/// Handle to the Spire database. Internally synchronized; clone cheaply
/// via `Arc` at call sites.
pub struct Storage {
    conn: Mutex<Connection>,
}

impl Storage {
    /// Open (or create) the database at `path`, running migrations.
    pub fn open(path: &Path) -> SpireResult<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path).map_err(|e| SpireError::Storage(e.to_string()))?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        conn.pragma_update(None, "foreign_keys", "ON")
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        conn.pragma_update(None, "busy_timeout", 5000)
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        let storage = Self {
            conn: Mutex::new(conn),
        };
        storage.migrate()?;
        Ok(storage)
    }

    /// In-memory database for tests.
    pub fn in_memory() -> SpireResult<Self> {
        let conn = Connection::open_in_memory().map_err(|e| SpireError::Storage(e.to_string()))?;
        conn.pragma_update(None, "foreign_keys", "ON")
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        let storage = Self {
            conn: Mutex::new(conn),
        };
        storage.migrate()?;
        Ok(storage)
    }

    fn conn(&self) -> SpireResult<MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| SpireError::Storage("database lock poisoned".into()))
    }

    fn migrate(&self) -> SpireResult<()> {
        let conn = self.conn()?;
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS lists (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                author TEXT NOT NULL DEFAULT '',
                version TEXT NOT NULL DEFAULT '1.0.0',
                homepage TEXT,
                license TEXT,
                source_url TEXT,
                builtin INTEGER NOT NULL DEFAULT 0,
                essential INTEGER NOT NULL DEFAULT 0,
                enabled INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                last_update_check TEXT,
                content_hash TEXT
            );

            CREATE TABLE IF NOT EXISTS rules (
                id TEXT PRIMARY KEY,
                list_id TEXT REFERENCES lists(id) ON DELETE CASCADE,
                kind TEXT NOT NULL,
                kind_value TEXT NOT NULL,
                action TEXT NOT NULL,
                enabled INTEGER NOT NULL DEFAULT 1,
                priority INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                source_kind TEXT NOT NULL,
                source_list_name TEXT,
                source_origin TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_rules_list ON rules(list_id);
            CREATE INDEX IF NOT EXISTS idx_rules_value ON rules(kind_value);

            CREATE TABLE IF NOT EXISTS activity (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                domain TEXT NOT NULL,
                query_type TEXT NOT NULL,
                action TEXT NOT NULL,
                rule_id TEXT,
                rule_value TEXT,
                list_id TEXT,
                list_name TEXT,
                timestamp TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_activity_ts ON activity(timestamp);
            CREATE INDEX IF NOT EXISTS idx_activity_domain ON activity(domain);

            CREATE TABLE IF NOT EXISTS bypasses (
                id TEXT PRIMARY KEY,
                domain TEXT NOT NULL UNIQUE,
                expires_at TEXT,
                created_at TEXT NOT NULL,
                created_by TEXT NOT NULL DEFAULT 'user'
            );

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS pairings (
                code TEXT PRIMARY KEY,
                expires_at TEXT NOT NULL,
                used INTEGER NOT NULL DEFAULT 0
            );
            "#,
        )
        .map_err(|e| SpireError::Storage(e.to_string()))?;

        // Schema versioning.
        let version: i64 = conn
            .query_row(
                "SELECT value FROM meta WHERE key='schema_version'",
                [],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(|e| SpireError::Storage(e.to_string()))?
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        if version < SCHEMA_VERSION {
            // Future migrations go here keyed on version.
            conn.execute(
                "INSERT INTO meta(key,value) VALUES('schema_version',?1) \
                 ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                params![SCHEMA_VERSION.to_string()],
            )
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        }
        Ok(())
    }

    // ---------- Lists ----------

    pub fn upsert_list(&self, meta: &ListMeta) -> SpireResult<()> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO lists(id,name,description,author,version,homepage,license,\
             source_url,builtin,essential,enabled,created_at,updated_at,last_update_check,content_hash)\
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)\
             ON CONFLICT(id) DO UPDATE SET name=excluded.name,description=excluded.description,\
             author=excluded.author,version=excluded.version,homepage=excluded.homepage,\
             license=excluded.license,source_url=excluded.source_url,builtin=excluded.builtin,\
             essential=excluded.essential,enabled=excluded.enabled,updated_at=excluded.updated_at,\
             last_update_check=excluded.last_update_check,content_hash=excluded.content_hash",
            params![
                meta.id,
                meta.name,
                meta.description,
                meta.author,
                meta.version,
                meta.homepage,
                meta.license,
                meta.source_url,
                meta.builtin as i64,
                meta.essential as i64,
                meta.enabled as i64,
                meta.created_at.to_rfc3339(),
                meta.updated_at.to_rfc3339(),
                meta.last_update_check.map(|t| t.to_rfc3339()),
                meta.content_hash,
            ],
        )
        .map_err(|e| SpireError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn get_list(&self, id: &str) -> SpireResult<Option<ListMeta>> {
        let conn = self.conn()?;
        conn.query_row(
            "SELECT id,name,description,author,version,homepage,license,source_url,builtin,\
             essential,enabled,created_at,updated_at,last_update_check,content_hash FROM lists WHERE id=?1",
            params![id],
            row_to_list_meta,
        )
        .optional()
        .map_err(|e| SpireError::Storage(e.to_string()))
    }

    pub fn list_lists(&self) -> SpireResult<Vec<ListMeta>> {
        let mut out = {
            let conn = self.conn()?;
            let mut stmt = conn
                .prepare(
                    "SELECT id,name,description,author,version,homepage,license,source_url,builtin,\
                     essential,enabled,created_at,updated_at,last_update_check,content_hash \
                     FROM lists ORDER BY builtin DESC, name",
                )
                .map_err(|e| SpireError::Storage(e.to_string()))?;
            let rows = stmt
                .query_map([], row_to_list_meta)
                .map_err(|e| SpireError::Storage(e.to_string()))?;
            let mut v = Vec::new();
            for r in rows {
                v.push(r.map_err(|e| SpireError::Storage(e.to_string()))?);
            }
            v
        };
        // Fill rule counts (count_rules_for_list re-locks the connection).
        for m in &mut out {
            m.rule_count = self.count_rules_for_list(&m.id)?;
        }
        Ok(out)
    }

    pub fn delete_list(&self, id: &str) -> SpireResult<()> {
        let conn = self.conn()?;
        conn.execute("DELETE FROM lists WHERE id=?1", params![id])
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn set_list_enabled(&self, id: &str, enabled: bool) -> SpireResult<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE lists SET enabled=?2, updated_at=?3 WHERE id=?1",
            params![id, enabled as i64, Utc::now().to_rfc3339()],
        )
        .map_err(|e| SpireError::Storage(e.to_string()))?;
        Ok(())
    }

    // ---------- Rules ----------

    pub fn add_rule(&self, rule: &Rule) -> SpireResult<()> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO rules(id,list_id,kind,kind_value,action,enabled,priority,created_at,\
             source_kind,source_list_name,source_origin) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![
                rule.id,
                rule.list_id,
                kind_tag(&rule.kind),
                kind_value(&rule.kind),
                action_tag(rule.action),
                rule.enabled as i64,
                rule.priority,
                rule.created_at.to_rfc3339(),
                source_kind(&rule.source),
                source_list_name(&rule.source),
                source_origin(&rule.source),
            ],
        )
        .map_err(|e| SpireError::Storage(e.to_string()))?;
        Ok(())
    }

    /// Replace all rules belonging to a list (used by import/update).
    pub fn replace_list_rules(&self, list_id: &str, rules: &[Rule]) -> SpireResult<()> {
        let mut conn = self.conn()?;
        let tx = conn
            .transaction()
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        tx.execute("DELETE FROM rules WHERE list_id=?1", params![list_id])
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        for r in rules {
            tx.execute(
                "INSERT INTO rules(id,list_id,kind,kind_value,action,enabled,priority,created_at,\
                 source_kind,source_list_name,source_origin) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                params![
                    r.id,
                    r.list_id,
                    kind_tag(&r.kind),
                    kind_value(&r.kind),
                    action_tag(r.action),
                    r.enabled as i64,
                    r.priority,
                    r.created_at.to_rfc3339(),
                    source_kind(&r.source),
                    source_list_name(&r.source),
                    source_origin(&r.source),
                ],
            )
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        }
        tx.commit()
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn get_rule(&self, id: &str) -> SpireResult<Option<Rule>> {
        let conn = self.conn()?;
        conn.query_row(
            "SELECT id,list_id,kind,kind_value,action,enabled,priority,created_at,\
             source_kind,source_list_name,source_origin FROM rules WHERE id=?1",
            params![id],
            row_to_rule,
        )
        .optional()
        .map_err(|e| SpireError::Storage(e.to_string()))
    }

    pub fn list_rules(&self, list_id: Option<&str>) -> SpireResult<Vec<Rule>> {
        let conn = self.conn()?;
        let (sql, p): (&str, Vec<Box<dyn rusqlite::ToSql>>) = match list_id {
            Some(id) => (
                "SELECT id,list_id,kind,kind_value,action,enabled,priority,created_at,\
                 source_kind,source_list_name,source_origin FROM rules WHERE list_id=?1 ORDER BY kind_value",
                vec![Box::new(id.to_string())],
            ),
            None => (
                "SELECT id,list_id,kind,kind_value,action,enabled,priority,created_at,\
                 source_kind,source_list_name,source_origin FROM rules ORDER BY kind_value",
                vec![],
            ),
        };
        let mut stmt = conn
            .prepare(sql)
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        let params_ref: Vec<&dyn rusqlite::ToSql> = p.iter().map(|b| b.as_ref()).collect();
        let rows = stmt
            .query_map(params_ref.as_slice(), row_to_rule)
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| SpireError::Storage(e.to_string()))?);
        }
        Ok(out)
    }

    /// All enabled rules whose list is enabled — what the engine loads.
    pub fn active_rules(&self) -> SpireResult<Vec<Rule>> {
        let conn = self.conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT r.id,r.list_id,r.kind,r.kind_value,r.action,r.enabled,r.priority,r.created_at,\
                 r.source_kind,r.source_list_name,r.source_origin \
                 FROM rules r LEFT JOIN lists l ON r.list_id = l.id \
                 WHERE r.enabled=1 AND (r.list_id IS NULL OR l.enabled=1) \
                 ORDER BY r.kind_value",
            )
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map([], row_to_rule_joined)
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| SpireError::Storage(e.to_string()))?);
        }
        Ok(out)
    }

    pub fn delete_rule(&self, id: &str) -> SpireResult<()> {
        let conn = self.conn()?;
        conn.execute("DELETE FROM rules WHERE id=?1", params![id])
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn set_rule_enabled(&self, id: &str, enabled: bool) -> SpireResult<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE rules SET enabled=?2 WHERE id=?1",
            params![id, enabled as i64],
        )
        .map_err(|e| SpireError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn count_rules_for_list(&self, list_id: &str) -> SpireResult<u64> {
        let conn = self.conn()?;
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM rules WHERE list_id=?1",
                params![list_id],
                |r| r.get(0),
            )
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        Ok(n as u64)
    }

    /// Find duplicate normalized rule values across all rules.
    /// Returns (kind_value, count) pairs with count > 1.
    pub fn duplicate_rule_values(&self) -> SpireResult<Vec<(String, u64)>> {
        let conn = self.conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT kind_value, COUNT(*) c FROM rules GROUP BY kind_value,kind,action HAVING c>1",
            )
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            let (v, c) = r.map_err(|e| SpireError::Storage(e.to_string()))?;
            out.push((v, c as u64));
        }
        Ok(out)
    }

    // ---------- Activity ----------

    pub fn record_activity(&self, ev: &ActivityEvent) -> SpireResult<()> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO activity(domain,query_type,action,rule_id,rule_value,list_id,list_name,timestamp)\
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![
                ev.domain,
                ev.query_type.as_str(),
                action_tag(ev.action),
                ev.rule_id,
                ev.rule_value,
                ev.list_id,
                ev.list_name,
                ev.timestamp.to_rfc3339(),
            ],
        )
        .map_err(|e| SpireError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn list_activity(
        &self,
        limit: u32,
        offset: u32,
        action: Option<Action>,
        search: Option<&str>,
    ) -> SpireResult<Vec<ActivityEvent>> {
        let conn = self.conn()?;
        let mut sql = String::from(
            "SELECT id,domain,query_type,action,rule_id,rule_value,list_id,list_name,timestamp \
             FROM activity WHERE 1=1",
        );
        let mut vals: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
        if let Some(a) = action {
            sql.push_str(" AND action=?");
            vals.push(Box::new(action_tag(a).to_string()));
        }
        if let Some(s) = search {
            if !s.is_empty() {
                sql.push_str(" AND domain LIKE ?");
                vals.push(Box::new(format!("%{s}%")));
            }
        }
        sql.push_str(" ORDER BY id DESC LIMIT ? OFFSET ?");
        vals.push(Box::new(limit as i64));
        vals.push(Box::new(offset as i64));

        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        let params_ref: Vec<&dyn rusqlite::ToSql> = vals.iter().map(|b| b.as_ref()).collect();
        let rows = stmt
            .query_map(params_ref.as_slice(), row_to_activity)
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| SpireError::Storage(e.to_string()))?);
        }
        Ok(out)
    }

    pub fn clear_activity(&self) -> SpireResult<()> {
        let conn = self.conn()?;
        conn.execute("DELETE FROM activity", [])
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        Ok(())
    }

    /// Delete activity older than the retention window.
    pub fn prune_activity(&self, retention: spire_core::settings::Retention) -> SpireResult<u64> {
        let Some(days) = retention.days() else {
            return Ok(0);
        };
        let cutoff = Utc::now() - chrono::Duration::days(days as i64);
        let conn = self.conn()?;
        let n = conn
            .execute(
                "DELETE FROM activity WHERE timestamp < ?1",
                params![cutoff.to_rfc3339()],
            )
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        Ok(n as u64)
    }

    // ---------- Stats ----------

    pub fn stats(&self, since: DateTime<Utc>) -> SpireResult<Stats> {
        let conn = self.conn()?;
        let since_s = since.to_rfc3339();

        let total_blocked: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM activity WHERE action='block' AND timestamp>=?1",
                params![since_s],
                |r| r.get(0),
            )
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        let total_allowed: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM activity WHERE action='allow' AND timestamp>=?1",
                params![since_s],
                |r| r.get(0),
            )
            .map_err(|e| SpireError::Storage(e.to_string()))?;

        let mut stmt = conn
            .prepare(
                "SELECT domain, COUNT(*) c FROM activity WHERE action='block' AND timestamp>=?1 \
                 GROUP BY domain ORDER BY c DESC LIMIT 10",
            )
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map(params![since_s], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        let mut top_blocked = Vec::new();
        for r in rows {
            let (d, c) = r.map_err(|e| SpireError::Storage(e.to_string()))?;
            top_blocked.push((d, c as u64));
        }

        // Hourly timeline for the last 24h.
        let mut stmt = conn
            .prepare(
                "SELECT substr(timestamp,1,13) bucket, action, COUNT(*) c FROM activity \
                 WHERE timestamp>=?1 GROUP BY bucket, action ORDER BY bucket",
            )
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map(params![since_s], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        use std::collections::BTreeMap;
        let mut tl: BTreeMap<String, (u64, u64)> = BTreeMap::new();
        for r in rows {
            let (b, a, c) = r.map_err(|e| SpireError::Storage(e.to_string()))?;
            let e = tl.entry(b).or_default();
            if a == "block" {
                e.0 += c as u64;
            } else {
                e.1 += c as u64;
            }
        }
        let timeline = tl
            .into_iter()
            .filter_map(|(b, (blocked, allowed))| {
                let ts = format!("{b}:00:00+00:00");
                DateTime::parse_from_rfc3339(&ts)
                    .ok()
                    .map(|d| TimelinePoint {
                        bucket: d.with_timezone(&Utc),
                        blocked,
                        allowed,
                    })
            })
            .collect();

        // Per-list block counts.
        let mut stmt = conn
            .prepare(
                "SELECT COALESCE(list_name,'(manual)'), COUNT(*) c FROM activity \
                 WHERE action='block' AND timestamp>=?1 GROUP BY list_name ORDER BY c DESC",
            )
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map(params![since_s], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        let mut per_list = Vec::new();
        for r in rows {
            let (name, c) = r.map_err(|e| SpireError::Storage(e.to_string()))?;
            per_list.push(ListStat {
                list_id: name.clone(),
                list_name: name,
                blocked: c as u64,
            });
        }

        Ok(Stats {
            total_blocked: total_blocked as u64,
            total_allowed: total_allowed as u64,
            top_blocked,
            timeline,
            per_list,
        })
    }

    // ---------- Bypasses ----------

    pub fn add_bypass(
        &self,
        domain: &Domain,
        ttl_secs: Option<u64>,
        created_by: &str,
    ) -> SpireResult<Bypass> {
        let conn = self.conn()?;
        // Upsert: clear existing entry for the domain.
        conn.execute(
            "DELETE FROM bypasses WHERE domain=?1",
            params![domain.as_str()],
        )
        .map_err(|e| SpireError::Storage(e.to_string()))?;
        let id = Uuid::new_v4().to_string();
        let now = Utc::now();
        let expires = ttl_secs.map(|s| now + chrono::Duration::seconds(s as i64));
        conn.execute(
            "INSERT INTO bypasses(id,domain,expires_at,created_at,created_by) VALUES(?1,?2,?3,?4,?5)",
            params![
                id,
                domain.as_str(),
                expires.map(|t| t.to_rfc3339()),
                now.to_rfc3339(),
                created_by,
            ],
        )
        .map_err(|e| SpireError::Storage(e.to_string()))?;
        Ok(Bypass {
            id,
            domain: domain.clone(),
            expires_at: expires,
            created_at: now,
            created_by: created_by.into(),
        })
    }

    /// Check whether a domain (or any parent) has an active bypass.
    /// Returns the matching bypass domain if found.
    pub fn find_bypass(&self, domain: &Domain) -> SpireResult<Option<Bypass>> {
        let conn = self.conn()?;
        let now = Utc::now().to_rfc3339();
        // Check the domain and each parent suffix.
        let labels: Vec<&str> = domain.as_str().split('.').collect();
        for i in 0..labels.len() {
            let suffix = labels[i..].join(".");
            let row = conn
                .query_row(
                    "SELECT id,domain,expires_at,created_at,created_by FROM bypasses \
                     WHERE domain=?1 AND (expires_at IS NULL OR expires_at > ?2)",
                    params![suffix, now],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, Option<String>>(2)?,
                            r.get::<_, String>(3)?,
                            r.get::<_, String>(4)?,
                        ))
                    },
                )
                .optional()
                .map_err(|e| SpireError::Storage(e.to_string()))?;
            if let Some((id, dom, exp, cat, cby)) = row {
                return Ok(Some(Bypass {
                    id,
                    domain: Domain::parse(&dom)?,
                    expires_at: exp
                        .and_then(|s| DateTime::parse_from_rfc3339(&s).ok())
                        .map(|d| d.with_timezone(&Utc)),
                    created_at: DateTime::parse_from_rfc3339(&cat)
                        .map(|d| d.with_timezone(&Utc))
                        .unwrap_or_else(|_| Utc::now()),
                    created_by: cby,
                }));
            }
        }
        Ok(None)
    }

    pub fn list_bypasses(&self) -> SpireResult<Vec<Bypass>> {
        let conn = self.conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id,domain,expires_at,created_at,created_by FROM bypasses ORDER BY created_at DESC",
            )
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            let (id, dom, exp, cat, cby) = r.map_err(|e| SpireError::Storage(e.to_string()))?;
            out.push(Bypass {
                id,
                domain: Domain::parse(&dom)?,
                expires_at: exp
                    .and_then(|s| DateTime::parse_from_rfc3339(&s).ok())
                    .map(|d| d.with_timezone(&Utc)),
                created_at: DateTime::parse_from_rfc3339(&cat)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
                created_by: cby,
            });
        }
        Ok(out)
    }

    pub fn remove_bypass(&self, id: &str) -> SpireResult<()> {
        let conn = self.conn()?;
        conn.execute("DELETE FROM bypasses WHERE id=?1", params![id])
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        Ok(())
    }

    // ---------- Settings ----------

    pub fn get_settings(&self) -> SpireResult<Settings> {
        let conn = self.conn()?;
        let mut stmt = conn
            .prepare("SELECT key,value FROM settings")
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        let mut map = std::collections::HashMap::new();
        for r in rows {
            let (k, v) = r.map_err(|e| SpireError::Storage(e.to_string()))?;
            map.insert(k, v);
        }
        drop(stmt);
        let mut settings = Settings::default();
        if let Some(v) = map.get("settings_json") {
            if let Ok(s) = serde_json::from_str::<Settings>(v) {
                settings = s;
            }
        }
        Ok(settings)
    }

    pub fn set_settings(&self, settings: &Settings) -> SpireResult<()> {
        let conn = self.conn()?;
        let json = serde_json::to_string(settings)?;
        conn.execute(
            "INSERT INTO settings(key,value) VALUES('settings_json',?1) \
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![json],
        )
        .map_err(|e| SpireError::Storage(e.to_string()))?;
        Ok(())
    }

    // ---------- Pairing ----------

    /// Create a short-lived pairing code for browser extensions.
    pub fn create_pairing_code(&self, ttl_secs: u64) -> SpireResult<String> {
        let conn = self.conn()?;
        // Invalidate old codes.
        conn.execute("DELETE FROM pairings", [])
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        let code = format!("{:06}", rand_code());
        let expires = (Utc::now() + chrono::Duration::seconds(ttl_secs as i64)).to_rfc3339();
        conn.execute(
            "INSERT INTO pairings(code,expires_at,used) VALUES(?1,?2,0)",
            params![code, expires],
        )
        .map_err(|e| SpireError::Storage(e.to_string()))?;
        Ok(code)
    }

    /// Exchange a valid pairing code for the API token.
    pub fn redeem_pairing_code(&self, code: &str, token: &str) -> SpireResult<bool> {
        let conn = self.conn()?;
        let now = Utc::now().to_rfc3339();
        let n = conn
            .execute(
                "UPDATE pairings SET used=1 WHERE code=?1 AND used=0 AND expires_at>?2",
                params![code, now],
            )
            .map_err(|e| SpireError::Storage(e.to_string()))?;
        if n == 0 {
            return Ok(false);
        }
        // Store issued token hash (SHA-256) so the raw token isn't at rest.
        let hash = sha256_hex(token);
        conn.execute(
            "INSERT INTO settings(key,value) VALUES('ext_token_hash',?1) \
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![hash],
        )
        .map_err(|e| SpireError::Storage(e.to_string()))?;
        Ok(true)
    }

    pub fn extension_token_hash(&self) -> SpireResult<Option<String>> {
        let conn = self.conn()?;
        conn.query_row(
            "SELECT value FROM settings WHERE key='ext_token_hash'",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| SpireError::Storage(e.to_string()))
    }
}

fn rand_code() -> u32 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    // Not cryptographic — pairing codes are short-lived and single-use;
    // the API token itself is random.
    nanos % 1_000_000
}

fn sha256_hex(data: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(data.as_bytes());
    hex::encode(h.finalize())
}

fn row_to_list_meta(r: &rusqlite::Row) -> rusqlite::Result<ListMeta> {
    let parse_ts = |s: String| {
        DateTime::parse_from_rfc3339(&s)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now())
    };
    Ok(ListMeta {
        id: r.get(0)?,
        name: r.get(1)?,
        description: r.get(2)?,
        author: r.get(3)?,
        version: r.get(4)?,
        homepage: r.get(5)?,
        license: r.get(6)?,
        source_url: r.get(7)?,
        builtin: r.get::<_, i64>(8)? != 0,
        essential: r.get::<_, i64>(9)? != 0,
        enabled: r.get::<_, i64>(10)? != 0,
        created_at: parse_ts(r.get::<_, String>(11)?),
        updated_at: parse_ts(r.get::<_, String>(12)?),
        last_update_check: r.get::<_, Option<String>>(13)?.map(parse_ts),
        content_hash: r.get(14)?,
        rule_count: 0,
    })
}

fn row_to_rule(r: &rusqlite::Row) -> rusqlite::Result<Rule> {
    row_to_rule_inner(r, 0)
}

fn row_to_rule_joined(r: &rusqlite::Row) -> rusqlite::Result<Rule> {
    row_to_rule_inner(r, 0)
}

fn row_to_rule_inner(r: &rusqlite::Row, _off: usize) -> rusqlite::Result<Rule> {
    let kind_tag: String = r.get(2)?;
    let kind_value: String = r.get(3)?;
    let action: String = r.get(4)?;
    let created: String = r.get(7)?;
    let source_kind: String = r.get(8)?;
    let source_list_name: Option<String> = r.get(9)?;
    let source_origin: Option<String> = r.get(10)?;

    let kind = match kind_tag.as_str() {
        "domain" => RuleKind::Domain { value: kind_value },
        "host" => RuleKind::Host { value: kind_value },
        "wildcard" => RuleKind::Wildcard { value: kind_value },
        "tld" => RuleKind::Tld { value: kind_value },
        _ => RuleKind::Domain { value: kind_value },
    };
    let source = match source_kind.as_str() {
        "builtin" => RuleSource::Builtin {
            list_name: source_list_name.unwrap_or_default(),
        },
        "list" => RuleSource::List {
            list_id: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
            list_name: source_list_name.unwrap_or_default(),
        },
        "import" => RuleSource::Import {
            origin: source_origin.unwrap_or_default(),
        },
        _ => RuleSource::Manual,
    };

    Ok(Rule {
        id: r.get(0)?,
        list_id: r.get(1)?,
        kind,
        action: if action == "block" {
            Action::Block
        } else {
            Action::Allow
        },
        enabled: r.get::<_, i64>(5)? != 0,
        priority: r.get(6)?,
        created_at: DateTime::parse_from_rfc3339(&created)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now()),
        source,
    })
}

fn row_to_activity(r: &rusqlite::Row) -> rusqlite::Result<ActivityEvent> {
    let qt: String = r.get(2)?;
    let action: String = r.get(3)?;
    let ts: String = r.get(8)?;
    Ok(ActivityEvent {
        id: r.get(0)?,
        domain: r.get(1)?,
        query_type: match qt.as_str() {
            "A" => QueryType::A,
            "AAAA" => QueryType::Aaaa,
            "CNAME" => QueryType::Cname,
            "MX" => QueryType::Mx,
            "TXT" => QueryType::Txt,
            "PTR" => QueryType::Ptr,
            "SRV" => QueryType::Srv,
            _ => QueryType::Other,
        },
        action: if action == "block" {
            Action::Block
        } else {
            Action::Allow
        },
        rule_id: r.get(4)?,
        rule_value: r.get(5)?,
        list_id: r.get(6)?,
        list_name: r.get(7)?,
        timestamp: DateTime::parse_from_rfc3339(&ts)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now()),
    })
}

fn kind_tag(k: &RuleKind) -> &'static str {
    match k {
        RuleKind::Domain { .. } => "domain",
        RuleKind::Host { .. } => "host",
        RuleKind::Wildcard { .. } => "wildcard",
        RuleKind::Tld { .. } => "tld",
    }
}

fn kind_value(k: &RuleKind) -> String {
    match k {
        RuleKind::Domain { value }
        | RuleKind::Host { value }
        | RuleKind::Wildcard { value }
        | RuleKind::Tld { value } => value.clone(),
    }
}

fn action_tag(a: Action) -> &'static str {
    match a {
        Action::Block => "block",
        Action::Allow => "allow",
    }
}

fn source_kind(s: &RuleSource) -> &'static str {
    match s {
        RuleSource::Builtin { .. } => "builtin",
        RuleSource::List { .. } => "list",
        RuleSource::Import { .. } => "import",
        RuleSource::Manual => "manual",
    }
}

fn source_list_name(s: &RuleSource) -> Option<String> {
    match s {
        RuleSource::Builtin { list_name } | RuleSource::List { list_name, .. } => {
            Some(list_name.clone())
        }
        _ => None,
    }
}

fn source_origin(s: &RuleSource) -> Option<String> {
    match s {
        RuleSource::Import { origin } => Some(origin.clone()),
        _ => None,
    }
}
