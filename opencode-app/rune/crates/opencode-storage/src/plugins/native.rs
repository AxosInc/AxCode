
use rusqlite::{Connection, params};

use super::PluginRecord;

pub(crate) fn write(conn: &Connection, id: &str, record: &PluginRecord, now_ms: i64) -> rusqlite::Result<()> {
    match record.enabled {
        Some(on) => conn.prepare_cached("INSERT INTO plugin (id, enabled) VALUES (?1, ?2) ON CONFLICT (id) DO UPDATE SET enabled = excluded.enabled")?.execute(params![id, on])?,
        None => conn.prepare_cached("DELETE FROM plugin WHERE id = ?1")?.execute([id])?,
    };
    match &record.trusted {
        Some(sha) => conn
            .prepare_cached("INSERT INTO plugin_trust (id, sha256, trusted_at) VALUES (?1, ?2, ?3) ON CONFLICT (id) DO UPDATE SET sha256 = excluded.sha256, trusted_at = excluded.trusted_at")?
            .execute(params![id, sha, now_ms])?,
        None => conn.prepare_cached("DELETE FROM plugin_trust WHERE id = ?1")?.execute([id])?,
    };
    Ok(())
}

pub(crate) fn slice_rows(conn: &Connection, shown: &[&str]) -> rusqlite::Result<Vec<(String, String, Option<String>)>> {
    let cap = super::VALUE_CAP as i64;
    let mut rows: Vec<(String, String, Option<String>)> = conn
        .prepare_cached(
            "SELECT name, key, CASE WHEN length(CAST(value AS BLOB)) <= ?1 THEN value ELSE NULL END \
             FROM state WHERE name > 'plugin.' AND name < 'plugin/' AND name != 'plugin.terminal' AND instr(key, '@') = 0",
        )?
        .query_map([cap], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    for session in shown {
        let mut stmt = conn.prepare_cached(
            "SELECT name, key, CASE WHEN length(CAST(value AS BLOB)) <= ?2 THEN value ELSE NULL END \
             FROM state WHERE name > 'plugin.' AND name < 'plugin/' AND name != 'plugin.terminal' AND instr(key, '@') > 0 \
             AND (substr(CAST(key AS BLOB), -length(CAST(?1 AS BLOB)) - 1) = CAST('/' || ?1 AS BLOB) \
             OR substr(CAST(key AS BLOB), -length(CAST(?1 AS BLOB)) - 1) = CAST('@' || ?1 AS BLOB))",
        )?;
        let found = stmt.query_map(params![session, cap], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        for row in found {
            rows.push(row?);
        }
    }
    rows.retain(|(name, key, _)| super::wanted(name, key, shown));
    Ok(rows)
}