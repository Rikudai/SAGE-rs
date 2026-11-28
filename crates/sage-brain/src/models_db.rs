//! Banco interno de modelos (`data/modelos.db`, SQLite): o que o S.A.G.E. sabe, em tempo
//! real, de cada IA instalada nele.
//!
//! Uma linha por (provedor, modelo) com:
//! - **disponibilidade**: status ("disponivel", "sem_cota", "erro", "desconhecido"), o
//!   motivo, quando o status mudou pela última vez e até quando o modelo fica fora da lista.
//!   Um erro de cota tira o modelo da lista por [`CLI_REST`] (agentes de CLI / assinaturas)
//!   ou [`API_REST`] (modelos de API), contados a partir do último teste que falhou. Isso
//!   vale mesmo quando os leitores de cota dos provedores não informam nada.
//! - **capacidades**: lê imagem, ouve áudio, revisa código, chama ferramentas (com padrões
//!   por nome do modelo; o usuário corrige na página "IAs" e a correção manual prevalece).
//! - **desempenho**: chamadas, sucessos, falhas, limites de cota, tempo de resposta médio,
//!   último, mínimo e máximo.
//!
//! O cérebro consulta a tabela antes de usar um modelo e atualiza a cada chamada. Colunas
//! novas entram por [`ModelDb::migrate`] (`ALTER TABLE ... ADD COLUMN`), sem apagar dados.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use chrono::{DateTime, Utc};
use rusqlite::{Connection, OptionalExtension, params};

use sage_core::llm::ModelRef;

use crate::lock;
use crate::playbooks::is_cli_provider;

/// Quanto tempo um agente de CLI (assinatura) sem cota fica fora da lista.
pub const CLI_REST: Duration = Duration::from_secs(30 * 60);
/// Quanto tempo um modelo de API sem cota fica fora da lista.
pub const API_REST: Duration = Duration::from_secs(5 * 60);
/// Eventos guardados no histórico.
const MAX_EVENTS: i64 = 5000;

pub const STATUS_OK: &str = "disponivel";
pub const STATUS_NO_QUOTA: &str = "sem_cota";
pub const STATUS_ERROR: &str = "erro";
pub const STATUS_UNKNOWN: &str = "desconhecido";

/// Capacidades que uma unidade do plano pode exigir (`needs`).
pub const CAP_VISION: &str = "imagem";
pub const CAP_AUDIO: &str = "audio";
pub const CAP_CODE_REVIEW: &str = "revisao-codigo";
pub const CAP_TOOLS: &str = "ferramentas";

/// Uma linha da tabela `models`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ModelRow {
    pub provider: String,
    pub model: String,
    /// "cli" ou "api".
    pub kind: String,
    pub status: String,
    pub status_note: String,
    pub status_at: Option<DateTime<Utc>>,
    pub unavailable_until: Option<DateTime<Utc>>,
    pub vision: bool,
    pub audio: bool,
    pub code_review: bool,
    pub tools: bool,
    /// As capacidades foram ajustadas à mão (os padrões não as sobrescrevem).
    pub caps_manual: bool,
    pub enabled: bool,
    pub notes: String,
    pub calls: i64,
    pub ok_calls: i64,
    pub fail_calls: i64,
    pub quota_hits: i64,
    pub avg_ms: Option<f64>,
    pub last_ms: Option<i64>,
    pub min_ms: Option<i64>,
    pub max_ms: Option<i64>,
    pub last_used_at: Option<DateTime<Utc>>,
}

impl ModelRow {
    /// Disponível agora: ligado e fora do período de descanso.
    pub fn available_at(&self, now: DateTime<Utc>) -> bool {
        self.enabled && self.unavailable_until.is_none_or(|u| u <= now)
    }

    pub fn has(&self, cap: &str) -> bool {
        match cap {
            CAP_VISION => self.vision,
            CAP_AUDIO => self.audio,
            CAP_CODE_REVIEW => self.code_review,
            CAP_TOOLS => self.tools,
            _ => true,
        }
    }

    pub fn success_pct(&self) -> Option<f64> {
        (self.calls > 0).then(|| 100.0 * self.ok_calls as f64 / self.calls as f64)
    }

    /// Linha curta para o prompt do lead.
    pub fn brief(&self, now: DateTime<Utc>) -> String {
        let mut caps = Vec::new();
        if self.vision {
            caps.push("imagem");
        }
        if self.audio {
            caps.push("áudio");
        }
        if self.code_review {
            caps.push("revisa código");
        }
        if self.tools {
            caps.push("ferramentas");
        }
        let speed = self.avg_ms.map(|ms| format!(", ~{:.1}s por resposta", ms / 1000.0)).unwrap_or_default();
        let ok = self.success_pct().map(|p| format!(", {p:.0}% de acerto em {} chamadas", self.calls)).unwrap_or_default();
        let state = if self.available_at(now) { "disponível".to_string() } else { "SEM COTA agora".to_string() };
        format!(
            "- {}:{} ({}, {state}; {}{speed}{ok})",
            self.provider,
            self.model,
            if self.kind == "cli" { "agente de CLI" } else { "API" },
            if caps.is_empty() { "só texto".to_string() } else { caps.join(", ") }
        )
    }
}

/// Capacidades padrão a partir do nome (corrigíveis na página "IAs").
pub fn default_caps(provider: &str, model: &str) -> (bool, bool, bool, bool) {
    let m = model.to_lowercase();
    let has = |k: &str| m.contains(k);
    let transcriber = has("whisper") || has("transcribe");
    let lite = has("lite") || has("20b") || has("8b") || has("haiku") || has("luna-mini") || has("-low");
    let tools = !transcriber;
    let (vision, audio, review) = match provider {
        "claude" | "codex" | "agy" => (true, false, !has("haiku")),
        "gemini" => (!transcriber, true, !lite && !transcriber),
        _ => (
            has("vision") || has("-vl") || has("llama-4") || has("gemma-3") || has("pixtral") || has("gpt-4o"),
            transcriber,
            !lite && !transcriber && (has("120b") || has("coder") || has("qwen3") || has("deepseek") || has("kimi") || has("glm")),
        ),
    };
    (vision, audio, review, tools)
}

fn ts(t: DateTime<Utc>) -> String {
    t.to_rfc3339()
}

fn parse_ts(s: Option<String>) -> Option<DateTime<Utc>> {
    s.and_then(|s| DateTime::parse_from_rfc3339(&s).ok()).map(|t| t.with_timezone(&Utc))
}

/// O banco. Barato de chamar: cada operação é uma consulta pequena numa conexão local.
pub struct ModelDb {
    conn: Mutex<Connection>,
    path: Option<PathBuf>,
}

impl ModelDb {
    /// Abre (ou cria) o banco em `path`.
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path)?;
        let db = Self { conn: Mutex::new(conn), path: Some(path.to_path_buf()) };
        db.migrate()?;
        Ok(db)
    }

    /// Banco em memória (testes).
    pub fn in_memory() -> anyhow::Result<Self> {
        let db = Self { conn: Mutex::new(Connection::open_in_memory()?), path: None };
        db.migrate()?;
        Ok(db)
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Cria as tabelas e acrescenta colunas que faltarem (versões antigas do banco).
    pub fn migrate(&self) -> anyhow::Result<()> {
        let c = lock(&self.conn);
        c.busy_timeout(Duration::from_secs(3))?;
        // WAL: a página "IAs" lê enquanto o cérebro escreve.
        let _ = c.pragma_update(None, "journal_mode", "WAL");
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS models (
                provider TEXT NOT NULL,
                model TEXT NOT NULL,
                kind TEXT NOT NULL DEFAULT 'api',
                PRIMARY KEY (provider, model)
            );
            CREATE TABLE IF NOT EXISTS model_events (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                at TEXT NOT NULL,
                provider TEXT NOT NULL,
                model TEXT NOT NULL,
                event TEXT NOT NULL,
                latency_ms INTEGER,
                note TEXT NOT NULL DEFAULT ''
            );",
        )?;
        let cols: &[(&str, &str)] = &[
            ("status", "TEXT NOT NULL DEFAULT 'desconhecido'"),
            ("status_note", "TEXT NOT NULL DEFAULT ''"),
            ("status_at", "TEXT"),
            ("unavailable_until", "TEXT"),
            ("vision", "INTEGER NOT NULL DEFAULT 0"),
            ("audio", "INTEGER NOT NULL DEFAULT 0"),
            ("code_review", "INTEGER NOT NULL DEFAULT 0"),
            ("tools", "INTEGER NOT NULL DEFAULT 1"),
            ("caps_manual", "INTEGER NOT NULL DEFAULT 0"),
            ("enabled", "INTEGER NOT NULL DEFAULT 1"),
            ("notes", "TEXT NOT NULL DEFAULT ''"),
            ("calls", "INTEGER NOT NULL DEFAULT 0"),
            ("ok_calls", "INTEGER NOT NULL DEFAULT 0"),
            ("fail_calls", "INTEGER NOT NULL DEFAULT 0"),
            ("quota_hits", "INTEGER NOT NULL DEFAULT 0"),
            ("avg_ms", "REAL"),
            ("last_ms", "INTEGER"),
            ("min_ms", "INTEGER"),
            ("max_ms", "INTEGER"),
            ("last_used_at", "TEXT"),
            ("created_at", "TEXT"),
            ("updated_at", "TEXT"),
        ];
        let existing: Vec<String> = {
            let mut st = c.prepare("PRAGMA table_info(models)")?;
            st.query_map([], |r| r.get::<_, String>(1))?.collect::<Result<_, _>>()?
        };
        for (name, decl) in cols {
            if !existing.iter().any(|e| e == name) {
                c.execute_batch(&format!("ALTER TABLE models ADD COLUMN {name} {decl};"))?;
            }
        }
        Ok(())
    }

    /// Garante a linha do modelo, com as capacidades padrão quando é nova.
    pub fn ensure(&self, m: &ModelRef) {
        if m.provider.trim().is_empty() || m.model.trim().is_empty() {
            return;
        }
        let (v, a, r, t) = default_caps(&m.provider, &m.model);
        let kind = if is_cli_provider(&m.provider) { "cli" } else { "api" };
        let now = ts(Utc::now());
        let c = lock(&self.conn);
        let res = c.execute(
            "INSERT OR IGNORE INTO models (provider, model, kind, vision, audio, code_review, tools, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![m.provider, m.model, kind, v, a, r, t, now],
        );
        if let Err(e) = res {
            tracing::warn!("modelos.db: ensure {}: {e}", m.label());
        }
    }

    /// Garante todas as linhas de uma vez (modelos configurados nos playbooks).
    pub fn ensure_all<'a>(&self, models: impl IntoIterator<Item = &'a ModelRef>) {
        for m in models {
            self.ensure(m);
        }
    }

    pub fn get(&self, provider: &str, model: &str) -> Option<ModelRow> {
        let c = lock(&self.conn);
        c.query_row(&format!("SELECT {COLS} FROM models WHERE provider = ?1 AND model = ?2"), params![provider, model], row)
            .optional()
            .ok()
            .flatten()
    }

    pub fn list(&self) -> Vec<ModelRow> {
        let c = lock(&self.conn);
        let Ok(mut st) = c.prepare(&format!("SELECT {COLS} FROM models ORDER BY provider, model")) else { return Vec::new() };
        st.query_map([], row).map(|it| it.filter_map(Result::ok).collect()).unwrap_or_default()
    }

    /// Consultado antes de usar o modelo. Modelo desconhecido conta como disponível.
    pub fn is_available(&self, m: &ModelRef) -> bool {
        self.get(&m.provider, &m.model).is_none_or(|r| r.available_at(Utc::now()))
    }

    /// O modelo tem a capacidade? Desconhecido usa o padrão pelo nome.
    pub fn has_cap(&self, m: &ModelRef, cap: &str) -> bool {
        match self.get(&m.provider, &m.model) {
            Some(r) => r.has(cap),
            None => {
                let (v, a, r, t) = default_caps(&m.provider, &m.model);
                ModelRow { vision: v, audio: a, code_review: r, tools: t, ..Default::default() }.has(cap)
            }
        }
    }

    /// Erro de cota: fora da lista por 30 min (CLI) ou 5 min (API) a partir de agora.
    pub fn mark_no_quota(&self, m: &ModelRef, reason: &str) -> DateTime<Utc> {
        self.ensure(m);
        let now = Utc::now();
        let rest = if is_cli_provider(&m.provider) { CLI_REST } else { API_REST };
        let until = now + chrono::Duration::from_std(rest).unwrap_or_default();
        let note = clip(reason, 300);
        let c = lock(&self.conn);
        let _ = c.execute(
            "UPDATE models SET status = ?3, status_note = ?4, status_at = ?5, unavailable_until = ?6,
                 calls = calls + 1, fail_calls = fail_calls + 1, quota_hits = quota_hits + 1,
                 last_used_at = ?5, updated_at = ?5
             WHERE provider = ?1 AND model = ?2",
            params![m.provider, m.model, STATUS_NO_QUOTA, note, ts(now), ts(until)],
        );
        event(&c, m, "sem_cota", None, &note);
        tracing::info!("modelos.db: {} sem cota até {}", m.label(), until.to_rfc3339());
        until
    }

    /// Resposta boa: disponível, com o tempo de resposta.
    pub fn mark_ok(&self, m: &ModelRef, latency: Duration) {
        self.ensure(m);
        let ms = i64::try_from(latency.as_millis()).unwrap_or(i64::MAX);
        let now = ts(Utc::now());
        let c = lock(&self.conn);
        let _ = c.execute(
            "UPDATE models SET
                 status = ?3, status_note = '', status_at = ?4, unavailable_until = NULL,
                 calls = calls + 1, ok_calls = ok_calls + 1,
                 avg_ms = CASE WHEN avg_ms IS NULL THEN ?5 ELSE avg_ms + (?5 - avg_ms) / (ok_calls + 1) END,
                 last_ms = ?5,
                 min_ms = CASE WHEN min_ms IS NULL OR ?5 < min_ms THEN ?5 ELSE min_ms END,
                 max_ms = CASE WHEN max_ms IS NULL OR ?5 > max_ms THEN ?5 ELSE max_ms END,
                 last_used_at = ?4, updated_at = ?4
             WHERE provider = ?1 AND model = ?2",
            params![m.provider, m.model, STATUS_OK, now, ms],
        );
        event(&c, m, "ok", Some(ms), "");
    }

    /// Falha que não é de cota (formato, tempo esgotado, 500): conta, mas não tira da lista.
    pub fn mark_error(&self, m: &ModelRef, reason: &str, latency: Option<Duration>) {
        self.ensure(m);
        let ms = latency.map(|l| i64::try_from(l.as_millis()).unwrap_or(i64::MAX));
        let now = ts(Utc::now());
        let note = clip(reason, 300);
        let c = lock(&self.conn);
        let _ = c.execute(
            "UPDATE models SET status = ?3, status_note = ?4, status_at = ?5,
                 calls = calls + 1, fail_calls = fail_calls + 1, last_ms = COALESCE(?6, last_ms),
                 last_used_at = ?5, updated_at = ?5
             WHERE provider = ?1 AND model = ?2",
            params![m.provider, m.model, STATUS_ERROR, note, now, ms],
        );
        event(&c, m, "erro", ms, &note);
    }

    /// Volta o modelo para a lista na hora (botão "Liberar" da página "IAs").
    pub fn release(&self, provider: &str, model: &str) {
        let now = ts(Utc::now());
        let c = lock(&self.conn);
        let _ = c.execute(
            "UPDATE models SET unavailable_until = NULL, status = ?3, status_note = 'liberado à mão', status_at = ?4, updated_at = ?4
             WHERE provider = ?1 AND model = ?2",
            params![provider, model, STATUS_UNKNOWN, now],
        );
    }

    /// Ajuste manual de capacidades, ligado/desligado e notas.
    #[allow(clippy::too_many_arguments)]
    pub fn set_caps(&self, provider: &str, model: &str, vision: bool, audio: bool, code_review: bool, tools: bool, enabled: bool, notes: &str) {
        let now = ts(Utc::now());
        let c = lock(&self.conn);
        let _ = c.execute(
            "UPDATE models SET vision = ?3, audio = ?4, code_review = ?5, tools = ?6, enabled = ?7, notes = ?8,
                 caps_manual = 1, updated_at = ?9
             WHERE provider = ?1 AND model = ?2",
            params![provider, model, vision, audio, code_review, tools, enabled, notes, now],
        );
    }

    /// Apaga a linha (modelo que não existe mais).
    pub fn remove(&self, provider: &str, model: &str) {
        let c = lock(&self.conn);
        let _ = c.execute("DELETE FROM models WHERE provider = ?1 AND model = ?2", params![provider, model]);
    }

    /// Bloco para o prompt do lead: o que está instalado, disponível e o que cada um faz.
    pub fn prompt_block(&self) -> String {
        let now = Utc::now();
        let rows: Vec<ModelRow> = self.list().into_iter().filter(|r| r.enabled).collect();
        if rows.is_empty() {
            return String::new();
        }
        let mut s = String::from("MODELOS INSTALADOS AGORA (banco interno, em tempo real):\n");
        for r in &rows {
            s.push_str(&r.brief(now));
            s.push('\n');
        }
        s
    }

    /// Últimos eventos (mais novos primeiro): (quando, provedor, modelo, evento, ms, nota).
    pub fn recent_events(&self, limit: i64) -> Vec<(DateTime<Utc>, String, String, String, Option<i64>, String)> {
        let c = lock(&self.conn);
        let Ok(mut st) =
            c.prepare("SELECT at, provider, model, event, latency_ms, note FROM model_events ORDER BY id DESC LIMIT ?1")
        else {
            return Vec::new();
        };
        st.query_map([limit], |r| {
            Ok((
                parse_ts(r.get(0)?).unwrap_or_default(),
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })
        .map(|it| it.filter_map(Result::ok).collect())
        .unwrap_or_default()
    }
}

const COLS: &str = "provider, model, kind, status, status_note, status_at, unavailable_until, vision, audio, code_review, tools, \
caps_manual, enabled, notes, calls, ok_calls, fail_calls, quota_hits, avg_ms, last_ms, min_ms, max_ms, last_used_at";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ModelRow> {
    Ok(ModelRow {
        provider: r.get(0)?,
        model: r.get(1)?,
        kind: r.get(2)?,
        status: r.get(3)?,
        status_note: r.get(4)?,
        status_at: parse_ts(r.get(5)?),
        unavailable_until: parse_ts(r.get(6)?),
        vision: r.get(7)?,
        audio: r.get(8)?,
        code_review: r.get(9)?,
        tools: r.get(10)?,
        caps_manual: r.get(11)?,
        enabled: r.get(12)?,
        notes: r.get(13)?,
        calls: r.get(14)?,
        ok_calls: r.get(15)?,
        fail_calls: r.get(16)?,
        quota_hits: r.get(17)?,
        avg_ms: r.get(18)?,
        last_ms: r.get(19)?,
        min_ms: r.get(20)?,
        max_ms: r.get(21)?,
        last_used_at: parse_ts(r.get(22)?),
    })
}

fn event(c: &Connection, m: &ModelRef, kind: &str, ms: Option<i64>, note: &str) {
    let _ = c.execute(
        "INSERT INTO model_events (at, provider, model, event, latency_ms, note) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![ts(Utc::now()), m.provider, m.model, kind, ms, note],
    );
    let _ = c.execute(
        "DELETE FROM model_events WHERE id <= (SELECT MAX(id) FROM model_events) - ?1",
        params![MAX_EVENTS],
    );
}

fn clip(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { s.chars().take(n).collect::<String>() + "…" }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(p: &str, model: &str) -> ModelRef {
        ModelRef::new(p, model)
    }

    #[test]
    fn quota_error_rests_api_5_min_and_cli_30_min() {
        let db = ModelDb::in_memory().unwrap();
        let api = m("gemini", "gemini-3.5-flash");
        let cli = m("claude", "claude-opus-5-5");
        assert!(db.is_available(&api), "desconhecido conta como disponível");
        let now = Utc::now();
        let a = db.mark_no_quota(&api, "429");
        let c = db.mark_no_quota(&cli, "limite");
        assert!(!db.is_available(&api) && !db.is_available(&cli));
        let a_min = (a - now).num_minutes();
        let c_min = (c - now).num_minutes();
        assert!((4..=5).contains(&a_min), "{a_min}");
        assert!((29..=30).contains(&c_min), "{c_min}");
        let row = db.get("gemini", "gemini-3.5-flash").unwrap();
        assert_eq!(row.status, STATUS_NO_QUOTA);
        assert_eq!(row.quota_hits, 1);
        assert!(row.status_at.is_some());
        db.release("gemini", "gemini-3.5-flash");
        assert!(db.is_available(&api));
    }

    #[test]
    fn success_records_latency_and_clears_rest() {
        let db = ModelDb::in_memory().unwrap();
        let x = m("groq", "openai/gpt-oss-120b");
        db.mark_no_quota(&x, "429");
        db.mark_ok(&x, Duration::from_millis(1000));
        db.mark_ok(&x, Duration::from_millis(3000));
        let r = db.get("groq", "openai/gpt-oss-120b").unwrap();
        assert!(db.is_available(&x));
        assert_eq!(r.status, STATUS_OK);
        assert_eq!((r.calls, r.ok_calls, r.fail_calls), (3, 2, 1));
        assert!((r.avg_ms.unwrap() - 2000.0).abs() < 1.0, "{:?}", r.avg_ms);
        assert_eq!((r.min_ms, r.max_ms, r.last_ms), (Some(1000), Some(3000), Some(3000)));
        assert_eq!(db.recent_events(10).len(), 3);
    }

    #[test]
    fn errors_do_not_remove_from_list_and_caps_are_editable() {
        let db = ModelDb::in_memory().unwrap();
        let x = m("groq", "openai/gpt-oss-20b");
        db.mark_error(&x, "json inválido", Some(Duration::from_millis(500)));
        assert!(db.is_available(&x));
        assert!(!db.has_cap(&x, CAP_VISION));
        assert!(!db.has_cap(&x, CAP_CODE_REVIEW), "modelo pequeno não revisa código por padrão");
        db.set_caps("groq", "openai/gpt-oss-20b", true, false, true, true, true, "testado");
        assert!(db.has_cap(&x, CAP_VISION) && db.has_cap(&x, CAP_CODE_REVIEW));
        db.set_caps("groq", "openai/gpt-oss-20b", true, false, true, true, false, "");
        assert!(!db.is_available(&x), "desligado sai da lista");
    }

    #[test]
    fn default_caps_by_name() {
        assert_eq!(default_caps("gemini", "gemini-3.6-flash"), (true, true, true, true));
        assert_eq!(default_caps("gemini", "gemini-3.1-flash-lite"), (true, true, false, true));
        assert!(default_caps("claude", "claude-opus-5-5").2);
        assert!(!default_caps("groq", "openai/gpt-oss-20b").0);
        assert!(default_caps("groq", "whisper-large-v3").1);
    }

    #[test]
    fn migrate_is_idempotent_and_reopens() {
        let dir = std::env::temp_dir().join(format!("sage-mdb-{}", uuid::Uuid::new_v4().simple()));
        let p = dir.join("modelos.db");
        {
            let db = ModelDb::open(&p).unwrap();
            db.mark_ok(&m("gemini", "g"), Duration::from_millis(10));
        }
        let db = ModelDb::open(&p).unwrap();
        db.migrate().unwrap();
        assert_eq!(db.get("gemini", "g").unwrap().ok_calls, 1);
        assert!(db.prompt_block().contains("gemini:g"));
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
