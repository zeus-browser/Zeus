//! Durable hypotheses and typed research evidence in the caller's scope.

use rusqlite::{params, OptionalExtension, Row, TransactionBehavior};
use serde_json::{json, Value};

use super::{
    db_error, now_ms, offset_i64, page, page_limit, read_text_json, select_rows, ZeusResearchDb,
};

pub const HYPOTHESIS_STATUSES: &[&str] = &[
    "open",
    "testing",
    "supported",
    "refuted",
    "inconclusive",
    "superseded",
];
pub const EVIDENCE_KINDS: &[&str] = &[
    "observed_fact",
    "source_fact",
    "synthetic_test",
    "live_test",
    "external",
    "inference",
];
pub const EVIDENCE_STANCES: &[&str] = &["supporting", "refuting", "neutral", "inconclusive"];

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS hypotheses (
    hypothesis_id TEXT NOT NULL CHECK(length(trim(hypothesis_id)) > 0), scope_key TEXT NOT NULL,
    title TEXT NOT NULL CHECK(length(trim(title)) > 0),
    statement TEXT NOT NULL CHECK(length(trim(statement)) > 0),
    status TEXT NOT NULL CHECK(status IN ('open','testing','supported','refuted','inconclusive','superseded')),
    falsifiable_prediction TEXT,
    dependencies_json TEXT NOT NULL CHECK(json_type(dependencies_json) = 'array'),
    experiment_ids_json TEXT NOT NULL CHECK(json_type(experiment_ids_json) = 'array'),
    unresolved_json TEXT NOT NULL CHECK(json_type(unresolved_json) = 'array'),
    created_epoch_ms INTEGER NOT NULL, updated_epoch_ms INTEGER NOT NULL,
    PRIMARY KEY(scope_key, hypothesis_id)
) STRICT;
CREATE TABLE IF NOT EXISTS evidence (
    evidence_id TEXT NOT NULL CHECK(length(trim(evidence_id)) > 0), scope_key TEXT NOT NULL,
    hypothesis_id TEXT,
    evidence_kind TEXT NOT NULL CHECK(evidence_kind IN ('observed_fact','source_fact','synthetic_test','live_test','external','inference')),
    stance TEXT NOT NULL CHECK(stance IN ('supporting','refuting','neutral','inconclusive')),
    summary TEXT NOT NULL CHECK(length(trim(summary)) > 0),
    source_ref TEXT, run_id TEXT, event_id TEXT, build_id TEXT,
    meta_json TEXT NOT NULL CHECK(json_valid(meta_json)), created_epoch_ms INTEGER NOT NULL,
    PRIMARY KEY(scope_key, evidence_id)
) STRICT;
CREATE INDEX IF NOT EXISTS hypotheses_updated ON hypotheses(scope_key, updated_epoch_ms DESC, hypothesis_id);
CREATE INDEX IF NOT EXISTS evidence_hypothesis ON evidence(scope_key, hypothesis_id, stance);
CREATE INDEX IF NOT EXISTS evidence_created ON evidence(scope_key, created_epoch_ms DESC, evidence_id);
";

const HYPOTHESIS_COLUMNS: &str = "hypothesis_id,title,statement,status,falsifiable_prediction,
    dependencies_json,experiment_ids_json,unresolved_json,created_epoch_ms,updated_epoch_ms";
const EVIDENCE_COLUMNS: &str = "evidence_id,hypothesis_id,evidence_kind,stance,summary,
    source_ref,run_id,event_id,build_id,meta_json,created_epoch_ms";

fn hypothesis_row(row: &Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        "hypothesis_id":row.get::<_, String>(0)?, "title":row.get::<_, String>(1)?,
        "statement":row.get::<_, String>(2)?, "status":row.get::<_, String>(3)?,
        "falsifiable_prediction":row.get::<_, Option<String>>(4)?,
        "dependencies":read_text_json(row, 5)?, "experiment_ids":read_text_json(row, 6)?,
        "unresolved":read_text_json(row, 7)?, "created_epoch_ms":row.get::<_, i64>(8)?,
        "updated_epoch_ms":row.get::<_, i64>(9)?,
    }))
}

fn evidence_row(row: &Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        "evidence_id":row.get::<_, String>(0)?, "hypothesis_id":row.get::<_, Option<String>>(1)?,
        "evidence_kind":row.get::<_, String>(2)?, "stance":row.get::<_, String>(3)?,
        "summary":row.get::<_, String>(4)?, "source_ref":row.get::<_, Option<String>>(5)?,
        "run_id":row.get::<_, Option<String>>(6)?, "event_id":row.get::<_, Option<String>>(7)?,
        "build_id":row.get::<_, Option<String>>(8)?, "meta_json":read_text_json(row, 9)?,
        "created_epoch_ms":row.get::<_, i64>(10)?,
    }))
}

pub(super) fn hypothesis_exists(
    conn: &rusqlite::Connection,
    scope: &str,
    id: &str,
) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM hypotheses WHERE scope_key=?1 AND hypothesis_id=?2)",
        params![scope, id],
        |row| row.get(0),
    )
}

impl ZeusResearchDb {
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_hypothesis(
        &self,
        scope_key: &str,
        hypothesis_id: Option<&str>,
        title: &str,
        statement: &str,
        status: &str,
        falsifiable_prediction: Option<&str>,
        dependencies: &[String],
        experiment_ids: &[String],
        unresolved: &[String],
        force_reopen: bool,
    ) -> Result<Value, String> {
        if !HYPOTHESIS_STATUSES.contains(&status) {
            return Err("Invalid hypothesis status.".into());
        }
        if title.trim().is_empty() || statement.trim().is_empty() {
            return Err("Hypothesis title and statement must be non-empty.".into());
        }
        if hypothesis_id.is_some_and(|id| id.trim().is_empty()) {
            return Err("Invalid hypothesis ID.".into());
        }
        let id = hypothesis_id.map_or_else(
            || format!("hyp_{}", u128::from(ulid::Ulid::new())),
            str::to_owned,
        );
        // A decision and its returned record must settle together. A busy database
        // returns an error without queueing a future status change.
        let mut conn = self.connection()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error)?;
        if !force_reopen && status != "refuted" {
            let refuting_count = tx.query_row(
                "SELECT (SELECT count(*) FROM evidence e WHERE e.scope_key=h.scope_key
                    AND e.hypothesis_id=h.hypothesis_id AND e.stance='refuting')
                 FROM hypotheses h WHERE h.scope_key=?1 AND h.hypothesis_id=?2 AND h.status='refuted'",
                params![scope_key, id],
                |row| row.get::<_, i64>(0),
            ).optional().map_err(db_error)?;
            if let Some(count) = refuting_count {
                return Ok(json!({"ok":false,"error":"hypothesis_already_refuted",
                    "hypothesis_id":id,"refuting_evidence_count":count}));
            }
        }
        let sql = format!("INSERT INTO hypotheses AS h
            (scope_key,hypothesis_id,title,statement,status,falsifiable_prediction,
             dependencies_json,experiment_ids_json,unresolved_json,created_epoch_ms,updated_epoch_ms)
            VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?10)
            ON CONFLICT(scope_key,hypothesis_id) DO UPDATE SET title=excluded.title,
             statement=excluded.statement,status=excluded.status,
             falsifiable_prediction=excluded.falsifiable_prediction,dependencies_json=excluded.dependencies_json,
             experiment_ids_json=excluded.experiment_ids_json,unresolved_json=excluded.unresolved_json,
             updated_epoch_ms=max(h.updated_epoch_ms,excluded.updated_epoch_ms)
            RETURNING {HYPOTHESIS_COLUMNS}");
        let record = tx
            .query_row(
                &sql,
                params![
                    scope_key,
                    id,
                    title,
                    statement,
                    status,
                    falsifiable_prediction,
                    json!(dependencies).to_string(),
                    json!(experiment_ids).to_string(),
                    json!(unresolved).to_string(),
                    now_ms()
                ],
                hypothesis_row,
            )
            .map_err(db_error)?;
        tx.commit().map_err(db_error)?;
        Ok(record)
    }

    pub fn refute_hypothesis(&self, scope_key: &str, hypothesis_id: &str) -> Result<Value, String> {
        self.connection()?
            .query_row(
                &format!(
                    "UPDATE hypotheses SET status='refuted',
                    updated_epoch_ms=CASE WHEN status='refuted' THEN updated_epoch_ms
                        ELSE max(updated_epoch_ms,?3) END
                    WHERE scope_key=?1 AND hypothesis_id=?2 RETURNING {HYPOTHESIS_COLUMNS}"
                ),
                params![scope_key, hypothesis_id, now_ms()],
                hypothesis_row,
            )
            .optional()
            .map_err(db_error)?
            .ok_or_else(|| "Hypothesis is unavailable in this scope.".into())
    }

    pub fn list_hypotheses(
        &self,
        scope_key: &str,
        status: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> Result<Value, String> {
        if status.is_some_and(|status| !HYPOTHESIS_STATUSES.contains(&status)) {
            return Err("Invalid hypothesis status.".into());
        }
        let limit = page_limit(limit);
        let conn = self.connection()?;
        let sql = format!("SELECT {HYPOTHESIS_COLUMNS},
            (SELECT count(*) FROM evidence e WHERE e.scope_key=h.scope_key AND e.hypothesis_id=h.hypothesis_id AND e.stance='supporting'),
            (SELECT count(*) FROM evidence e WHERE e.scope_key=h.scope_key AND e.hypothesis_id=h.hypothesis_id AND e.stance='refuting'),
            (SELECT count(*) FROM evidence e WHERE e.scope_key=h.scope_key AND e.hypothesis_id=h.hypothesis_id AND e.stance='neutral'),
            (SELECT count(*) FROM evidence e WHERE e.scope_key=h.scope_key AND e.hypothesis_id=h.hypothesis_id AND e.stance='inconclusive')
            FROM hypotheses h WHERE scope_key=?1 AND (?2 IS NULL OR status=?2)
            ORDER BY updated_epoch_ms DESC,hypothesis_id LIMIT ?3 OFFSET ?4");
        let mut rows = select_rows(
            &conn,
            &sql,
            params![scope_key, status, limit + 1, offset_i64(offset)],
            |row| {
                let mut hypothesis = hypothesis_row(row)?;
                for (index, stance) in EVIDENCE_STANCES.iter().enumerate() {
                    hypothesis[format!("{stance}_evidence_count")] =
                        json!(row.get::<_, i64>(10 + index)?);
                }
                Ok(hypothesis)
            },
        )?;
        Ok(page(&mut rows, "hypotheses", limit, offset))
    }

    pub fn get_hypothesis(
        &self,
        scope_key: &str,
        hypothesis_id: &str,
    ) -> Result<Option<Value>, String> {
        let conn = self.connection()?;
        let tx = conn.unchecked_transaction().map_err(db_error)?;
        let Some(mut hypothesis) = tx
            .query_row(
                &format!(
                    "SELECT {HYPOTHESIS_COLUMNS} FROM hypotheses h
            WHERE scope_key=?1 AND hypothesis_id=?2"
                ),
                params![scope_key, hypothesis_id],
                hypothesis_row,
            )
            .optional()
            .map_err(db_error)?
        else {
            return Ok(None);
        };
        let mut grouped = json!({"supporting":[],"refuting":[],"neutral":[],"inconclusive":[]});
        for evidence in select_rows(
            &tx,
            &format!(
                "SELECT {EVIDENCE_COLUMNS} FROM evidence
            WHERE scope_key=?1 AND hypothesis_id=?2 ORDER BY created_epoch_ms DESC,evidence_id"
            ),
            params![scope_key, hypothesis_id],
            evidence_row,
        )? {
            let stance = evidence["stance"]
                .as_str()
                .expect("validated evidence stance");
            grouped[stance]
                .as_array_mut()
                .expect("evidence group")
                .push(evidence);
        }
        hypothesis["evidence"] = grouped;
        Ok(Some(hypothesis))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_evidence(
        &self,
        scope_key: &str,
        hypothesis_id: Option<&str>,
        evidence_kind: &str,
        stance: &str,
        summary: &str,
        source_ref: Option<&str>,
        run_id: Option<&str>,
        event_id: Option<&str>,
        build_id: Option<&str>,
        meta: &Value,
    ) -> Result<Value, String> {
        validate_evidence_filters(Some(evidence_kind), Some(stance))?;
        if summary.trim().is_empty() {
            return Err("Evidence summary must be non-empty.".into());
        }
        let id = format!("evid_{}", u128::from(ulid::Ulid::new()));
        let mut conn = self.connection()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error)?;
        if let Some(hypothesis_id) = hypothesis_id {
            if !hypothesis_exists(&tx, scope_key, hypothesis_id).map_err(db_error)? {
                return Err("Hypothesis is unavailable in this scope.".into());
            }
        }
        let record = tx
            .query_row(
                &format!(
                    "INSERT INTO evidence
            (scope_key,{EVIDENCE_COLUMNS}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)
            RETURNING {EVIDENCE_COLUMNS}"
                ),
                params![
                    scope_key,
                    id,
                    hypothesis_id,
                    evidence_kind,
                    stance,
                    summary,
                    source_ref,
                    run_id,
                    event_id,
                    build_id,
                    meta.to_string(),
                    now_ms()
                ],
                evidence_row,
            )
            .map_err(db_error)?;
        tx.commit().map_err(db_error)?;
        Ok(record)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn list_evidence(
        &self,
        scope_key: &str,
        hypothesis_id: Option<&str>,
        evidence_kind: Option<&str>,
        stance: Option<&str>,
        run_id: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> Result<Value, String> {
        validate_evidence_filters(evidence_kind, stance)?;
        let limit = page_limit(limit);
        let conn = self.connection()?;
        let mut rows = select_rows(
            &conn,
            &format!(
                "SELECT {EVIDENCE_COLUMNS} FROM evidence WHERE scope_key=?1
            AND (?2 IS NULL OR hypothesis_id=?2) AND (?3 IS NULL OR evidence_kind=?3)
            AND (?4 IS NULL OR stance=?4) AND (?5 IS NULL OR run_id=?5)
            ORDER BY created_epoch_ms DESC,evidence_id LIMIT ?6 OFFSET ?7"
            ),
            params![
                scope_key,
                hypothesis_id,
                evidence_kind,
                stance,
                run_id,
                limit + 1,
                offset_i64(offset)
            ],
            evidence_row,
        )?;
        Ok(page(&mut rows, "evidence", limit, offset))
    }
}

fn validate_evidence_filters(kind: Option<&str>, stance: Option<&str>) -> Result<(), String> {
    if kind.is_some_and(|kind| !EVIDENCE_KINDS.contains(&kind)) {
        return Err("Invalid evidence kind.".into());
    }
    if stance.is_some_and(|stance| !EVIDENCE_STANCES.contains(&stance)) {
        return Err("Invalid evidence stance.".into());
    }
    Ok(())
}
