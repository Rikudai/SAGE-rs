//! `Brain`: the command loop, triage (chat / one action / task) and the orchestrated run:
//! pick a playbook, plan, run waves of workers, gate them, synthesize, report.

use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant};

use chrono::Utc;
use futures::future::join_all;
use serde_json::Value;
use tokio::sync::{Semaphore, mpsc};
use tokio_util::sync::CancellationToken;

use sage_core::config::Config;
use sage_core::events::{AppStatus, Command, EventBus, SageEvent};
use sage_core::llm::{
    AgentCli, AgentMode, ChatRequest, ChatResponse, Llm, LlmError, Message, ModelHub, ModelRef, Tier, Usage,
    WorkerStatus,
};
use sage_core::tools::{MemoryHook, ToolResult, Toolbox};

use crate::budget::{Budget, BudgetLimits, BudgetState, WhenLow};
use crate::confirm::Confirmer;
use crate::gate::{self, Attempts, GateReply, NextStep, Verdict};
use crate::jsonx::{self, clip};
use crate::lock;
use crate::plan::{self, Plan, PlaybookChoice, UnitKind, UnitSpec, ValidatedPlan};
use crate::playbooks::{
    Playbook, Playbooks, QuotaPolicy, RuleContext, is_cli_provider, match_rule, tier_down, tier_name,
};
use crate::prompts::{CorePrompts, Prompts};
use crate::quota::{QuotaState, SharedQuota};
use crate::report::{GateRecord, RunReport, RunStatus, WaveReport, WorkerReport, status_label};
use crate::templates;
use crate::worker::{self, ApiJob, CliJob, WorkerEnv, WorkerRun};

/// Unit id / phase id used when the lead does the request itself.
const LEAD_UNIT: &str = "lead";
const LEAD_PHASE: &str = "lead";
/// `text::complexity` from which a "chat" triage is treated as a task.
const TASK_COMPLEXITY: f32 = 0.72;
const TURN_QUEUE: usize = 16;
/// Tarefas orquestradas ao mesmo tempo em segundo plano (as outras esperam a vez).
/// Tarefas orquestradas rodando ao mesmo tempo; as demais esperam na fila ("Na fila").
const MAX_BACKGROUND_TASKS: usize = 3;
/// Falhas seguidas em chamadas JSON do lead que tiram um agente de CLI do papel.
const LEAD_STRIKES: u32 = 2;
const LEAD_REST: Duration = Duration::from_secs(3600);
const DEFAULT_MAX_UNITS: usize = 12;
const STOPPED_NOTE: &str = "Parei a execução, como você pediu.";

/// Tunables of the brain.
#[derive(Debug, Clone)]
pub struct BrainSettings {
    /// Conversation turns sent to triage and chat.
    pub context_turns: usize,
    /// Model calls one API worker may make.
    pub worker_max_steps: u32,
    /// Wall time of one API worker.
    pub worker_max_secs: u64,
    /// How long a `ConfirmRequest` waits for an answer.
    pub confirm_timeout_secs: u64,
}

impl Default for BrainSettings {
    fn default() -> Self {
        Self { context_turns: 8, worker_max_steps: 12, worker_max_secs: 300, confirm_timeout_secs: 120 }
    }
}

/// Everything [`Brain::with_options`] needs besides the shared services.
pub struct BrainOptions {
    pub playbooks: Playbooks,
    /// Re-read on `Command::ReloadConfig` when set.
    pub playbooks_path: Option<PathBuf>,
    pub prompts: Arc<dyn Prompts>,
    /// Holds `quota.json` and `runs/`.
    pub data_dir: PathBuf,
    pub settings: BrainSettings,
    pub memory: Option<Arc<dyn MemoryHook>>,
}

impl BrainOptions {
    pub fn new(playbooks: Playbooks, data_dir: PathBuf) -> Self {
        Self {
            playbooks,
            playbooks_path: None,
            prompts: Arc::new(CorePrompts),
            data_dir,
            settings: BrainSettings::default(),
            memory: None,
        }
    }

    pub fn with_prompts(mut self, prompts: Arc<dyn Prompts>) -> Self {
        self.prompts = prompts;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnKind {
    Chat,
    Action,
    Task,
}

/// What one request produced (also emitted as `SageEvent::Reply`).
#[derive(Debug, Clone)]
pub struct TurnOutcome {
    pub kind: TurnKind,
    pub spoken: String,
    pub full: String,
    pub emotion: Option<String>,
    pub report: Option<RunReport>,
    pub report_path: Option<PathBuf>,
    /// A tarefa foi para o segundo plano: o resultado chega depois, numa `Reply` própria.
    pub background: bool,
}

impl TurnOutcome {
    fn text(kind: TurnKind, text: impl Into<String>, emotion: Option<String>) -> Self {
        let full = text.into();
        Self { kind, spoken: full.clone(), full, emotion, report: None, report_path: None, background: false }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Triage {
    kind: TurnKind,
    reply: String,
    action: Option<String>,
    params: Value,
    emotion: Option<String>,
}

fn parse_triage(text: &str) -> Option<Triage> {
    let v = jsonx::extract_object(text)?;
    let kind = match jsonx::str_field(&v, "kind").trim().to_lowercase().as_str() {
        "chat" => TurnKind::Chat,
        "action" => TurnKind::Action,
        "task" => TurnKind::Task,
        _ => return None,
    };
    let params = match v.get("action_params") {
        Some(p @ Value::Object(_)) => p.clone(),
        _ => Value::Object(serde_json::Map::new()),
    };
    Some(Triage {
        kind,
        reply: jsonx::str_field(&v, "reply").trim().to_string(),
        action: jsonx::opt_str(&v, "action").filter(|a| !a.eq_ignore_ascii_case("none")),
        params,
        emotion: jsonx::opt_str(&v, "emotion"),
    })
}

/// The parts of `Config` the brain reads, copied out of the lock.
#[derive(Debug, Clone)]
struct CfgView {
    user_name: Option<String>,
    profile: Option<String>,
    max_workers: Option<u32>,
    max_cost: Option<f64>,
    cli_timeout: u64,
    agent_dirs: Vec<String>,
    /// `model_config.brain` + `fallbacks`, a fallback lead chain.
    brain_chain: Vec<ModelRef>,
    fast: Option<ModelRef>,
    full_access: bool,
}

fn usable_ref(m: &ModelRef) -> bool {
    !m.provider.trim().is_empty() && !m.model.trim().is_empty()
}

fn cfg_view(cfg: &Config) -> CfgView {
    let mut brain_chain = vec![cfg.model_config.brain.clone()];
    brain_chain.extend(cfg.model_config.fallbacks.iter().cloned());
    brain_chain.retain(usable_ref);
    CfgView {
        user_name: cfg.user_name.clone().filter(|n| !n.trim().is_empty()),
        profile: cfg.brain_profile.clone(),
        max_workers: cfg.brain_max_workers,
        max_cost: cfg.brain_max_cost_usd,
        cli_timeout: cfg.cli_timeout_seconds.unwrap_or(900),
        agent_dirs: cfg.claude_agent_dirs.clone(),
        brain_chain,
        fast: Some(cfg.model_config.fast.clone()).filter(usable_ref),
        full_access: cfg.full_access,
    }
}

fn dedup(chain: Vec<ModelRef>) -> Vec<ModelRef> {
    let mut out: Vec<ModelRef> = Vec::new();
    for m in chain {
        if !out.iter().any(|o| o.provider == m.provider && o.model == m.model) {
            out.push(m);
        }
    }
    out
}

/// Confere no disco os arquivos citados pelos workers (caminhos do Windows e links
/// file:///): existe, tamanho e se foi modificado durante a tarefa. Evidência real para a
/// verificação, que não depende de o worker ter contado as próprias ferramentas.
fn check_files(text: &str, run_started: std::time::SystemTime) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    let text = text.replace("file:///", "").replace("%20", " ");
    let bytes: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i + 2 < bytes.len() && out.len() < 8 {
        let is_drive = bytes[i].is_ascii_alphabetic()
            && bytes[i + 1] == ':'
            && (bytes[i + 2] == '\\' || bytes[i + 2] == '/')
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric());
        if !is_drive {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < bytes.len() && !matches!(bytes[j], '\n' | '\r' | '"' | '\'' | '`' | '<' | '>' | '|' | '*' | '?' | ')' | ']' | '(' | '[') {
            j += 1;
        }
        let raw: String = bytes[i..j].iter().collect();
        i = j;
        // Corta pontuação final e espaços ("arquivo.pdf." / "arquivo.pdf, e").
        // Candidatos: o trecho inteiro e os cortes em cada espaço (do maior para o menor).
        let mut cands: Vec<String> = Vec::new();
        let mut cand = raw.trim_end_matches(['.', ',', ';', ':', ' ']).to_string();
        loop {
            cands.push(cand.clone());
            match cand.rfind(' ') {
                Some(k) => cand = cand[..k].trim_end_matches(['.', ',', ';', ':', ' ']).to_string(),
                None => break,
            }
        }
        let has_ext = |c: &str| {
            let name = c.rsplit(['\\', '/']).next().unwrap_or("");
            name.rsplit_once('.').is_some_and(|(stem, ext)| !stem.is_empty() && (1..=6).contains(&ext.len()) && ext.chars().all(|ch| ch.is_ascii_alphanumeric()))
        };
        let Some(chosen) = cands
            .iter()
            .find(|c| std::path::Path::new(c.as_str()).exists())
            .or_else(|| cands.iter().find(|c| has_ext(c)))
        else {
            continue;
        };
        let path = std::path::PathBuf::from(chosen);
        let key = path.to_string_lossy().to_lowercase();
        if key.len() < 4 || seen.contains(&key) {
            continue;
        }
        seen.push(key);
        match std::fs::metadata(&path) {
            Ok(md) if md.is_file() => {
                let fresh = md.modified().ok().is_some_and(|m| m >= run_started);
                let ago = md.modified().ok().and_then(|m| m.elapsed().ok()).map(|d| d.as_secs()).unwrap_or(0);
                out.push(format!(
                    "{} existe, {} bytes, modificado há {ago}s ({})",
                    path.display(),
                    md.len(),
                    if fresh { "durante esta tarefa" } else { "ANTES desta tarefa" }
                ));
            }
            Ok(md) if md.is_dir() => out.push(format!("{} é uma pasta que existe", path.display())),
            _ => out.push(format!("{} NÃO existe no disco", path.display())),
        }
    }
    out
}

/// Todos os modelos citados nos playbooks (lead, triagem, revisão e tiers), para o banco.
fn configured_models(pb: &Playbooks) -> Vec<ModelRef> {
    let mut out: Vec<ModelRef> = pb.lead.iter().chain(&pb.triage).chain(&pb.review).cloned().collect();
    for (_, by_provider) in &pb.tiers {
        for (provider, tm) in by_provider {
            out.push(ModelRef { provider: provider.clone(), model: tm.model.clone(), effort: tm.effort.clone() });
        }
    }
    for prof in pb.profiles.values() {
        for (_, by_provider) in &prof.tiers {
            for (provider, tm) in by_provider {
                out.push(ModelRef { provider: provider.clone(), model: tm.model.clone(), effort: tm.effort.clone() });
            }
        }
    }
    out.retain(|m| !m.model.trim().is_empty());
    out
}

fn new_run_id() -> String {
    let short: String = uuid::Uuid::new_v4().simple().to_string().chars().take(8).collect();
    format!("{}-{short}", Utc::now().format("%Y%m%d-%H%M%S"))
}

/// One orchestrated run.
struct RunCtx {
    request: String,
    pb: Arc<Playbooks>,
    profile: String,
    policy: QuotaPolicy,
    cfg: CfgView,
    env: WorkerEnv,
    lead_chain: Vec<ModelRef>,
    /// O que a memória lembrou quando a tarefa começou (o chat segue mudando o `recall`).
    recall: String,
    /// The user's answer to "every provider is low, continue?", asked once per run.
    low_quota_ok: tokio::sync::Mutex<Option<bool>>,
    /// Agentes de CLI que já devolveram uma resposta inútil ao lead nesta execução
    /// (por exemplo, fizeram a tarefa em vez de devolver o JSON do plano): não são
    /// chamados de novo nesta execução.
    failed_lead: Mutex<Vec<String>>,
    /// Início da execução (para saber se um arquivo citado foi gerado nesta tarefa).
    started: std::time::SystemTime,
}

/// A lead call: chain, prompts, where to stream.
struct Call<'a> {
    chain: &'a [ModelRef],
    system: String,
    user: String,
    stream: Option<&'a str>,
    max_tokens: Option<u32>,
}

enum Selection {
    Api(Vec<(ModelRef, Arc<dyn Llm>)>),
    Cli(Vec<(ModelRef, Arc<dyn AgentCli>)>),
}

/// What a unit accumulated over its attempts.
struct Tally {
    started: Instant,
    attempts: u32,
    usage: Usage,
    tool_calls: u32,
    gates: Vec<GateRecord>,
}

fn worker_report(
    unit: &UnitSpec,
    run: Option<&WorkerRun>,
    tier: Tier,
    tally: Tally,
    used: bool,
    note: Option<String>,
) -> WorkerReport {
    let (provider, model, status, summary, output) = match run {
        Some(r) => (
            r.model.provider.clone(),
            r.model.label(),
            r.outcome.status,
            r.outcome.summary.trim().to_string(),
            clip(r.outcome.text.trim(), 8000),
        ),
        None => (String::new(), String::new(), WorkerStatus::Failed, String::new(), String::new()),
    };
    let summary = match note {
        Some(n) if summary.is_empty() => n,
        Some(n) => format!("{summary} ({n})"),
        None => summary,
    };
    WorkerReport {
        id: unit.id.clone(),
        phase: unit.phase.clone(),
        role: unit.role.clone(),
        kind: unit.kind.as_str().to_string(),
        provider,
        model,
        tier,
        duration_secs: tally.started.elapsed().as_secs_f64(),
        usage: tally.usage,
        status,
        summary,
        output,
        attempts: tally.attempts,
        tool_calls: tally.tool_calls,
        gates: tally.gates,
        used,
    }
}

/// The unit the lead runs itself when the plan has no waves (playbook `direct`).
fn lead_unit(request: &str, playbook: &Playbook) -> UnitSpec {
    let phase = playbook.phases.iter().find(|p| p.is_lead() && !p.read_only);
    UnitSpec {
        id: LEAD_UNIT.to_string(),
        phase: LEAD_PHASE.to_string(),
        role: "lead".to_string(),
        brief: request.trim().to_string(),
        kind: UnitKind::Pc,
        owned_paths: Vec::new(),
        tier: Tier::Strong,
        tags: Vec::new(),
        read_only: false,
        isolate: false,
        does: phase
            .map(|p| p.does.clone())
            .unwrap_or_else(|| "Resolva o pedido você mesmo, com as ferramentas.".to_string()),
        returns: Some("O resultado com evidências.".to_string()),
        gate: None,
        cwd: None,
        provider: None,
        effort: None,
        rules: Vec::new(),
        needs: Vec::new(),
    }
}

fn unit_cwd(ctx: &RunCtx, unit: &UnitSpec) -> PathBuf {
    unit.cwd
        .iter()
        .chain(ctx.cfg.agent_dirs.iter())
        .map(PathBuf::from)
        .find(|p| p.is_dir())
        .unwrap_or_else(|| sage_core::paths::root().to_path_buf())
}

fn fallback_synthesis(waves: &[WaveReport], missing: &[String], note: Option<&str>) -> (String, String, Option<String>) {
    let mut full = String::new();
    if let Some(n) = note {
        full.push_str(n);
        full.push_str("\n\n");
    }
    for r in waves.iter().flat_map(|w| w.workers.iter()) {
        full.push_str(&format!("- **{}** ({}): {}\n", r.id, status_label(r.status), r.summary.trim()));
    }
    if !missing.is_empty() {
        full.push_str(&format!("\nFicou faltando: {}\n", missing.join(", ")));
    }
    let spoken = note.map_or_else(|| "Terminei. Os detalhes estão no chat.".to_string(), str::to_string);
    (spoken, full.trim().to_string(), None)
}

struct Inner {
    cfg: Arc<RwLock<Config>>,
    hub: Arc<dyn ModelHub>,
    tools: Arc<dyn Toolbox>,
    bus: EventBus,
    prompts: Arc<dyn Prompts>,
    playbooks: RwLock<Arc<Playbooks>>,
    playbooks_path: Option<PathBuf>,
    quota: SharedQuota,
    runs_dir: PathBuf,
    history: Mutex<VecDeque<(String, String)>>,
    confirmer: Confirmer,
    /// Cancellation of the request in progress.
    current: Mutex<Option<CancellationToken>>,
    settings: BrainSettings,
    /// Memória de longo prazo (opcional) e o que ela lembrou para o pedido atual.
    memory: Option<Arc<dyn MemoryHook>>,
    recall: Mutex<String>,
    /// Tarefas longas rodam em segundo plano e o chat segue livre (ligado pelo app).
    background: AtomicBool,
    /// Tarefas em segundo plano: chave -> (título, cancelamento).
    bg_runs: Mutex<BTreeMap<String, (String, CancellationToken)>>,
    bg_slots: Arc<Semaphore>,
    /// `run_id` of the orchestration running in the foreground (background tasks off).
    fg_run: Mutex<Option<String>>,
    /// Falhas seguidas de cada agente de CLI nas chamadas JSON do lead.
    lead_strikes: Mutex<BTreeMap<String, (u32, Instant)>>,
    /// Imagens do pedido atual (vão na última mensagem do usuário).
    images: Mutex<Vec<Vec<u8>>>,
    modules: RwLock<Option<Arc<sage_core::ModuleRegistry>>>,
}

/// The orchestrator brain. Cheap to clone (shared state).
#[derive(Clone)]
pub struct Brain {
    inner: Arc<Inner>,
}

impl Brain {
    /// Loads `config/playbooks.yaml` and keeps quota and runs under `data/`.
    pub fn new(
        cfg: Arc<RwLock<Config>>,
        hub: Arc<dyn ModelHub>,
        tools: Arc<dyn Toolbox>,
        bus: EventBus,
    ) -> anyhow::Result<Self> {
        Self::new_with_memory(cfg, hub, tools, bus, None)
    }

    /// Igual a `new`, com memória de longo prazo (lembra antes de responder e registra cada turno).
    pub fn new_with_memory(
        cfg: Arc<RwLock<Config>>,
        hub: Arc<dyn ModelHub>,
        tools: Arc<dyn Toolbox>,
        bus: EventBus,
        memory: Option<Arc<dyn MemoryHook>>,
    ) -> anyhow::Result<Self> {
        let path = sage_core::paths::playbooks_file();
        let playbooks = Playbooks::load(&path)?;
        let mut opts = BrainOptions::new(playbooks, sage_core::paths::data());
        opts.playbooks_path = Some(path);
        opts.memory = memory;
        Ok(Self::with_options(cfg, hub, tools, bus, opts))
    }

    pub fn with_options(
        cfg: Arc<RwLock<Config>>,
        hub: Arc<dyn ModelHub>,
        tools: Arc<dyn Toolbox>,
        bus: EventBus,
        opts: BrainOptions,
    ) -> Self {
        let mut quota = SharedQuota::load(opts.data_dir.join("quota.json"));
        match crate::models_db::ModelDb::open(&opts.data_dir.join("modelos.db")) {
            Ok(db) => {
                let db = Arc::new(db);
                db.ensure_all(configured_models(&opts.playbooks).iter());
                quota = quota.with_db(db);
            }
            Err(e) => tracing::warn!("banco de modelos indisponível (seguindo sem ele): {e:#}"),
        }
        let confirmer = Confirmer::new(bus.clone(), Duration::from_secs(opts.settings.confirm_timeout_secs));
        let runs_dir = opts.data_dir.join("runs");
        Self {
            inner: Arc::new(Inner {
                cfg,
                hub,
                tools,
                bus,
                prompts: opts.prompts,
                playbooks: RwLock::new(Arc::new(opts.playbooks)),
                playbooks_path: opts.playbooks_path,
                quota,
                runs_dir,
                history: Mutex::new(VecDeque::new()),
                confirmer,
                current: Mutex::new(None),
                settings: opts.settings,
                memory: opts.memory,
                recall: Mutex::new(String::new()),
                background: AtomicBool::new(false),
                fg_run: Mutex::new(None),
                lead_strikes: Mutex::new(BTreeMap::new()),
                bg_runs: Mutex::new(BTreeMap::new()),
                bg_slots: Arc::new(Semaphore::new(MAX_BACKGROUND_TASKS)),
                images: Mutex::new(Vec::new()),
                modules: RwLock::new(None),
            }),
        }
    }

    pub fn bus(&self) -> &EventBus {
        &self.inner.bus
    }

    pub fn quota(&self) -> &SharedQuota {
        &self.inner.quota
    }

    pub fn playbooks(&self) -> Arc<Playbooks> {
        self.inner.playbooks.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// A request is being handled.
    pub fn is_busy(&self) -> bool {
        lock(&self.inner.current).is_some()
    }

    /// Tarefas orquestradas passam a rodar em segundo plano: o S.A.G.E. responde na hora
    /// e continua conversando (e aceitando novas tarefas) enquanto elas rodam.
    pub fn enable_background_tasks(&self) {
        self.inner.background.store(true, Ordering::Relaxed);
    }

    /// Títulos das tarefas rodando em segundo plano.
    pub fn background_tasks(&self) -> Vec<String> {
        lock(&self.inner.bg_runs).values().map(|(t, _)| t.clone()).collect()
    }

    /// Cancels the request in progress and every background task (`Command::StopRun`);
    /// false when idle.
    pub fn stop(&self) -> bool {
        let mut any = false;
        if let Some(t) = lock(&self.inner.current).as_ref() {
            t.cancel();
            any = true;
        }
        for (_, t) in lock(&self.inner.bg_runs).values() {
            t.cancel();
            any = true;
        }
        any
    }

    /// Cancels one orchestrated task by its `run_id` (`Command::CancelRun`): a background
    /// task (queued or running) or the foreground request when it is that run. False when
    /// no such task is running.
    pub fn cancel_run(&self, run_id: &str) -> bool {
        if let Some((_, t)) = lock(&self.inner.bg_runs).get(run_id) {
            t.cancel();
            return true;
        }
        let fg = lock(&self.inner.fg_run).clone();
        if fg.as_deref() == Some(run_id)
            && let Some(t) = lock(&self.inner.current).as_ref()
        {
            t.cancel();
            return true;
        }
        false
    }

    /// Answers a `ConfirmRequest` (`Command::Confirm`).
    pub fn confirm(&self, id: &str, yes: bool) -> bool {
        self.inner.confirmer.answer(id, yes)
    }

    /// Conecta o registro de módulos do S.A.G.E.
    pub fn set_modules(&self, modules: Arc<sage_core::ModuleRegistry>) {
        *self.inner.modules.write().unwrap_or_else(PoisonError::into_inner) = Some(modules);
    }

    /// Re-reads `playbooks.yaml` when the brain was built from a file.
    pub fn reload_playbooks(&self) -> anyhow::Result<()> {
        let Some(path) = &self.inner.playbooks_path else {
            return Ok(());
        };
        let fresh = Playbooks::load(path)?;
        if let Some(db) = self.inner.quota.db() {
            db.ensure_all(configured_models(&fresh).iter());
        }
        *self.inner.playbooks.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(fresh);
        Ok(())
    }

    /// Main loop: consumes commands until the channel closes. Requests run one at a time
    /// on their own task, so `Confirm` and `StopRun` are handled while one is running.
    pub async fn run(self, mut rx: mpsc::Receiver<Command>) {
        let (turn_tx, mut turn_rx) = mpsc::channel::<(String, bool, Vec<String>)>(TURN_QUEUE);
        let brain = self.clone();
        let turns = tokio::spawn(async move {
            while let Some((text, from_voice, images)) = turn_rx.recv().await {
                brain.ask_with_images(&text, from_voice, &images).await;
            }
        });
        while let Some(cmd) = rx.recv().await {
            match cmd {
                Command::Ask { text, from_voice, images } => {
                    if self.is_busy() {
                        self.notice("Anotado; respondo assim que terminar o pedido atual.");
                    }
                    match turn_tx.try_send((text, from_voice, images)) {
                        Ok(()) => {}
                        Err(mpsc::error::TrySendError::Full(_)) => {
                            self.notice("Tem pedidos demais na fila; espere eu terminar.");
                        }
                        Err(mpsc::error::TrySendError::Closed(_)) => break,
                    }
                }
                Command::Confirm { id, yes } => {
                    if !self.confirm(&id, yes) {
                        tracing::debug!("confirmação {id} sem pergunta pendente");
                    }
                }
                Command::StopRun => {
                    self.stop();
                }
                Command::CancelRun { run_id } => {
                    if !self.cancel_run(&run_id) {
                        tracing::debug!("cancelar {run_id}: a tarefa já tinha terminado");
                    }
                }
                Command::ReloadConfig => {
                    if let Err(e) = self.reload_playbooks() {
                        self.notice(&format!("Não consegui recarregar o playbooks.yaml: {e}"));
                    }
                }
            }
        }
        drop(turn_tx);
        self.stop();
        if let Err(e) = turns.await {
            tracing::warn!("a fila de pedidos terminou com erro: {e}");
        }
    }

    /// Handles one request end to end and emits its `Reply`.
    pub async fn ask(&self, text: &str, from_voice: bool) -> TurnOutcome {
        self.ask_with_images(text, from_voice, &[]).await
    }

    /// Igual a `ask`, com imagens coladas no chat (caminhos de PNG): vão para o modelo
    /// junto com a mensagem, e os caminhos entram no pedido para os workers abrirem.
    pub async fn ask_with_images(&self, text: &str, from_voice: bool, images: &[String]) -> TurnOutcome {
        let bytes: Vec<Vec<u8>> = images.iter().filter_map(|p| std::fs::read(p).ok()).collect();
        *lock(&self.inner.images) = bytes;
        let with_paths;
        let text = if images.is_empty() {
            text
        } else {
            let base = if text.trim().is_empty() { "O que você vê nesta imagem?" } else { text.trim() };
            with_paths = format!("{base}

[Imagens coladas pelo usuário: {}]", images.join(", "));
            with_paths.as_str()
        };
        let out = self.ask_inner(text, from_voice).await;
        lock(&self.inner.images).clear();
        out
    }

    async fn ask_inner(&self, text: &str, from_voice: bool) -> TurnOutcome {
        let text = text.trim();
        let cancel = CancellationToken::new();
        *lock(&self.inner.current) = Some(cancel.clone());
        self.inner.bus.emit(SageEvent::UserText { text: text.to_string(), from_voice });
        self.inner.bus.status(AppStatus::Thinking, "Pensando...");
        if let Some(m) = &self.inner.memory {
            let m = m.clone();
            let q = text.to_string();
            let block = tokio::task::spawn_blocking(move || m.recall(&q)).await.unwrap_or_default();
            *lock(&self.inner.recall) = block;
        }
        let out = if text.is_empty() {
            TurnOutcome::text(TurnKind::Chat, "Não entendi; pode repetir?", None)
        } else {
            self.turn(text, &cancel).await
        };
        if let Some(m) = &self.inner.memory
            && !text.is_empty()
        {
            let m = m.clone();
            let (u, r) = (text.to_string(), out.full.clone());
            tokio::task::spawn_blocking(move || m.observe(&u, &r));
        }
        *lock(&self.inner.current) = None;
        if out.background {
            // A confirmação já foi dita; o resultado vem numa resposta própria.
            self.push_history(text, "(tarefa iniciada em segundo plano; o resultado chega quando terminar)");
            self.idle_if_free();
            return out;
        }
        if !text.is_empty() {
            self.push_history(text, &out.full);
        }
        self.inner.bus.emit(SageEvent::Reply {
            spoken: out.spoken.clone(),
            full: out.full.clone(),
            emotion: out.emotion.clone(),
        });
        if let Some(e) = &out.emotion {
            self.inner.bus.emit(SageEvent::Emotion { name: e.clone() });
        }
        self.idle_if_free();
        out
    }

    /// Volta o status para ocioso, ou para "N tarefas em segundo plano".
    fn idle_if_free(&self) {
        if self.is_busy() {
            return;
        }
        let n = lock(&self.inner.bg_runs).len();
        if n == 0 {
            self.inner.bus.status(AppStatus::Idle, "");
        } else {
            let s = if n == 1 { "1 tarefa em segundo plano".to_string() } else { format!("{n} tarefas em segundo plano") };
            self.inner.bus.status(AppStatus::Idle, s);
        }
    }

    /// Orquestra a tarefa: em segundo plano quando ligado (responde na hora e libera o chat),
    /// senão aqui mesmo.
    async fn start_task(&self, text: &str, cfg: &CfgView, cancel: &CancellationToken) -> TurnOutcome {
        let recall = lock(&self.inner.recall).clone();
        let key = new_run_id();
        let title = short_title(text);
        self.inner.bus.emit(SageEvent::TaskQueued { run_id: key.clone(), title: title.clone(), request: text.to_string() });
        if !self.inner.background.load(Ordering::Relaxed) {
            *lock(&self.inner.fg_run) = Some(key.clone());
            self.inner.bus.emit(SageEvent::TaskStarted { run_id: key.clone() });
            let out = self.orchestrate(text, cfg, cancel, recall, key).await;
            *lock(&self.inner.fg_run) = None;
            return out;
        }
        let token = CancellationToken::new();
        lock(&self.inner.bg_runs).insert(key.clone(), (title, token.clone()));
        let (me, req, cfg) = (self.clone(), text.to_string(), cfg.clone());
        tokio::spawn(async move {
            // Cancelada ainda na fila: não chega a ocupar uma vaga.
            let permit = tokio::select! {
                p = me.inner.bg_slots.clone().acquire_owned() => p.ok(),
                _ = token.cancelled() => None,
            };
            if permit.is_some() {
                me.inner.bus.emit(SageEvent::TaskStarted { run_id: key.clone() });
            }
            let out = me.orchestrate(&req, &cfg, &token, recall, key.clone()).await;
            drop(permit);
            lock(&me.inner.bg_runs).remove(&key);
            if let Some(m) = &me.inner.memory {
                let m = m.clone();
                let (u, r) = (req.clone(), out.full.clone());
                tokio::task::spawn_blocking(move || m.observe(&u, &r));
            }
            me.push_history(&format!("(resultado da tarefa) {}", clip(&req, 300)), &out.full);
            me.inner.bus.emit(SageEvent::Reply { spoken: out.spoken.clone(), full: out.full.clone(), emotion: out.emotion.clone() });
            if let Some(e) = &out.emotion {
                me.inner.bus.emit(SageEvent::Emotion { name: e.clone() });
            }
            me.idle_if_free();
        });
        TurnOutcome { background: true, ..TurnOutcome::text(TurnKind::Task, "", None) }
    }

    // ------------------------------------------------------------------ helpers

    /// Acrescenta ao prompt de sistema o que a memória lembrou para este pedido.
    fn with_memory(&self, system: String) -> String {
        let recall = lock(&self.inner.recall).clone();
        let mut system = self.with_recall(system, &recall);
        let bg = self.background_tasks();
        if !bg.is_empty() {
            system.push_str(&format!(
                "\n\nTAREFAS RODANDO EM SEGUNDO PLANO AGORA (outras instâncias suas cuidam delas; o resultado chega sozinho): {}. \
Se o usuário perguntar delas, diga que estão em andamento. Você segue livre para conversar e aceitar novas tarefas.",
                bg.join("; ")
            ));
        }
        system
    }

    fn with_recall(&self, system: String, recall: &str) -> String {
        let system = self.with_access(system);
        let catalog = self.modules_catalog();
        let system = if catalog.trim().is_empty() {
            system
        } else {
            format!("{system}\n\n{catalog}")
        };
        if recall.trim().is_empty() { system } else { format!("{system}\n\n{recall}") }
    }

    fn modules_catalog(&self) -> String {
        if let Some(reg) = self.inner.modules.read().unwrap_or_else(PoisonError::into_inner).as_ref() {
            return reg.catalog_prompt();
        }
        let p = sage_core::paths::modules();
        if p.is_dir() {
            sage_core::ModuleRegistry::open(&p).catalog_prompt()
        } else {
            String::new()
        }
    }

    /// Acrescenta o lembrete de acesso total quando ele está ligado.
    fn with_access(&self, system: String) -> String {
        if self.cfg_view().full_access {
            format!("{system}\n\n{}", sage_core::persona::access_rules())
        } else {
            system
        }
    }

    fn notice(&self, text: &str) {
        self.inner.bus.emit(SageEvent::Notice { text: text.to_string() });
    }

    fn cfg_view(&self) -> CfgView {
        cfg_view(&self.inner.cfg.read().unwrap_or_else(PoisonError::into_inner))
    }

    fn current_policy(&self, cfg: &CfgView) -> QuotaPolicy {
        let pb = self.playbooks();
        pb.quota_policy(&pb.active_profile(cfg.profile.as_deref()))
    }

    fn lead_chain(&self, pb: &Playbooks, cfg: &CfgView) -> Vec<ModelRef> {
        let mut chain = dedup(pb.lead.iter().chain(cfg.brain_chain.iter()).cloned().collect());
        chain.retain(|m| !pb.is_disabled(&m.provider));
        chain
    }

    fn triage_chain(&self, pb: &Playbooks, cfg: &CfgView) -> Vec<ModelRef> {
        let mut chain: Vec<ModelRef> = pb.triage.clone();
        chain.extend(cfg.fast.iter().cloned());
        chain.extend(self.lead_chain(pb, cfg).into_iter().filter(|m| !is_cli_provider(&m.provider)));
        chain.retain(|m| !pb.is_disabled(&m.provider));
        dedup(chain)
    }

    /// A mensagem do usuário com as imagens coladas neste pedido.
    fn user_message(&self, text: &str) -> Message {
        let mut m = Message::user(text);
        m.images = lock(&self.inner.images).clone();
        m
    }

    fn history_messages(&self) -> Vec<Message> {
        lock(&self.inner.history)
            .iter()
            .flat_map(|(u, a)| [Message::user(u.clone()), Message::assistant(a.clone())])
            .collect()
    }

    fn push_history(&self, user: &str, reply: &str) {
        let mut h = lock(&self.inner.history);
        h.push_back((user.to_string(), clip(reply, 2000)));
        while h.len() > self.inner.settings.context_turns {
            h.pop_front();
        }
    }

    fn note_switch(&self, run: Option<&RunCtx>, from: &str, to: &str) {
        if from == to {
            return;
        }
        let reason = worker::switch_reason(from, to, 100.0);
        match run {
            Some(r) => r.env.switch_provider(from, to, reason),
            None => self.inner.bus.emit(SageEvent::ProviderSwitch { from: from.to_string(), to: to.to_string(), reason }),
        }
    }

    /// Tries each model of `chain` that is available and not blocked; moves on on
    /// transient errors. Returns the reply and the model that answered.
    /// Um agente de CLI que falhou numa chamada do lead não é chamado de novo na mesma
    /// execução; com 2 falhas seguidas em chamadas JSON (plano, escopo, playbook) ele
    /// descansa 1 hora nesse papel. Evita o laço "tenta o agente, espera 3 min, falha".
    fn strike_lead(&self, m: &ModelRef, json: bool, run: Option<&RunCtx>) {
        if !is_cli_provider(&m.provider) {
            return;
        }
        if let Some(r) = run {
            let mut f = lock(&r.failed_lead);
            if !f.contains(&m.label()) {
                f.push(m.label());
            }
        }
        if json {
            let mut st = lock(&self.inner.lead_strikes);
            let e = st.entry(m.label()).or_insert((0, Instant::now()));
            e.0 += 1;
            e.1 = Instant::now();
            if e.0 == LEAD_STRIKES {
                self.notice(&format!(
                    "{} falhou {LEAD_STRIKES} vezes seguidas planejando; fica fora do lead por 1 hora.",
                    m.label()
                ));
            }
        }
    }

    fn lead_struck(&self, m: &ModelRef, json: bool, run: Option<&RunCtx>) -> bool {
        if !is_cli_provider(&m.provider) {
            return false;
        }
        if run.is_some_and(|r| lock(&r.failed_lead).contains(&m.label())) {
            return true;
        }
        json && lock(&self.inner.lead_strikes)
            .get(&m.label())
            .is_some_and(|(n, at)| *n >= LEAD_STRIKES && at.elapsed() < LEAD_REST)
    }

    fn clear_strikes(&self, m: &ModelRef) {
        lock(&self.inner.lead_strikes).remove(&m.label());
    }

    async fn call_chain(
        &self,
        chain: &[ModelRef],
        req: &ChatRequest,
        stream: Option<&str>,
        run: Option<&RunCtx>,
        cancel: &CancellationToken,
    ) -> Result<(ChatResponse, ModelRef), LlmError> {
        let available = self.inner.hub.available();
        let policy = match run {
            Some(r) => r.policy.clone(),
            None => self.current_policy(&self.cfg_view()),
        };
        let now = Utc::now();
        let usable: Vec<&ModelRef> = chain
            .iter()
            .filter(|m| available.contains(&m.provider))
            .filter(|m| !self.lead_struck(m, req.json, run))
            .filter(|m| {
                // Modelos de API descansam um a um; o bloqueio do provedor inteiro vale só para as CLIs.
                if crate::quota::is_api_provider(&m.provider) {
                    !self.inner.quota.model_resting(m)
                } else {
                    self.inner.quota.model_available(m)
                        && self.inner.quota.read(|q| q.state(&m.provider, &policy, now)) != QuotaState::Blocked
                }
            })
            .collect();
        let usable: Vec<&ModelRef> = if req.messages.iter().any(|msg| !msg.images.is_empty()) {
            let (see, blind): (Vec<&ModelRef>, Vec<&ModelRef>) =
                usable.into_iter().partition(|m| self.inner.quota.model_has(m, crate::models_db::CAP_VISION));
            if see.is_empty() { blind } else { see }
        } else {
            usable
        };
        let mut last_err: Option<LlmError> = None;
        for (i, m) in usable.iter().enumerate() {
            if is_cli_provider(&m.provider) {
                let Some(cli) = self.inner.hub.agent(&m.provider).filter(|a| a.installed()) else { continue };
                let mut prompt = String::new();
                if !req.system.trim().is_empty() {
                    prompt.push_str(req.system.trim());
                    prompt.push_str("\n\n");
                }
                for msg in &req.messages {
                    prompt.push_str(&msg.text);
                    prompt.push_str("\n\n");
                }
                if req.json {
                    prompt.push_str("Responda APENAS com um único objeto JSON válido, sem markdown extra e sem executar comandos de escrita.\n");
                }
                let task = sage_core::llm::AgentTask {
                    id: format!("lead-{}", new_run_id()),
                    prompt,
                    model: m.model.clone(),
                    effort: m.effort.clone(),
                    mode: AgentMode::ReadOnly,
                    cwd: sage_core::paths::root().to_path_buf(),
                    timeout_secs: 180,
                    resume_session: None,
                };
                let sink = stream.map(|s| worker::stream_sink(&self.inner.bus, run.map_or("", |r| r.env.run_id.as_str()), s));
                let t0 = Instant::now();
                let res = tokio::select! {
                    _ = cancel.cancelled() => return Err(LlmError::Other(anyhow::anyhow!("execução cancelada"))),
                    r = cli.run(task, sink) => r,
                };
                if let Ok(out) = &res {
                    // Limite de uso: fora da lista por 30 min; resposta: tempo de resposta.
                    self.inner.quota.observe_cli(m, out, t0.elapsed());
                } else if let (Err(e), Some(db)) = (&res, self.inner.quota.db()) {
                    db.mark_error(m, &e.to_string(), Some(t0.elapsed()));
                }
                match res {
                    Ok(out)
                        if matches!(out.status, WorkerStatus::Done | WorkerStatus::DoneWithConcerns)
                            && !out.text.trim().is_empty()
                            && (!req.json || jsonx::extract_object(&out.text).is_some()) =>
                    {
                        if let Some(run) = run {
                            lock(&run.env.budget).record(&out.usage);
                        }
                        self.clear_strikes(m);
                        return Ok((
                            ChatResponse {
                                text: out.text,
                                thoughts: String::new(),
                                usage: out.usage,
                                model: ModelRef::clone(m),
                            },
                            ModelRef::clone(m),
                        ));
                    }
                    Ok(out) => {
                        let limited = matches!(out.failure, Some(sage_core::llm::FailureKind::RateLimited));
                        if limited && let Some(next) = usable.get(i + 1) && next.provider != m.provider {
                            self.note_switch(run, &m.provider, &next.provider);
                        }
                        let detail = if out.summary.trim().is_empty() { "agente CLI não retornou resposta".to_string() } else { out.summary };
                        let why = if req.json && matches!(out.status, WorkerStatus::Done | WorkerStatus::DoneWithConcerns) {
                            "respondeu sem o JSON pedido"
                        } else {
                            "falhou"
                        };
                        tracing::warn!("agente lead {} {why}: {}", m.label(), clip(&detail, 200));
                        self.strike_lead(m, req.json, run);
                        last_err = Some(if limited {
                            LlmError::RateLimited { provider: m.provider.clone(), detail, retry_after_secs: None }
                        } else {
                            LlmError::Provider { provider: m.provider.clone(), detail }
                        });
                    }
                    Err(e) => {
                        tracing::warn!("agente lead {} erro: {e}", m.label());
                        self.strike_lead(m, req.json, run);
                        last_err = Some(LlmError::Provider { provider: m.provider.clone(), detail: e.to_string() });
                    }
                }
                continue;
            }
            let Some(llm) = self.inner.hub.llm(m) else { continue };
            let mut this_req = req.clone();
            if m.effort.is_some() {
                this_req.thinking.clone_from(&m.effort);
            }
            let sink = stream.map(|s| worker::stream_sink(&self.inner.bus, run.map_or("", |r| r.env.run_id.as_str()), s));
            let call_timeout = Duration::from_secs(if run.is_some() { 60 } else { 20 });
            let t0 = Instant::now();
            let res = tokio::select! {
                _ = cancel.cancelled() => return Err(LlmError::Other(anyhow::anyhow!("execução cancelada"))),
                r = tokio::time::timeout(call_timeout, llm.chat(this_req, sink)) => match r {
                    Ok(inner) => inner,
                    Err(_) => Err(LlmError::Timeout(call_timeout.as_secs())),
                },
            };
            match res {
                Ok(resp) => {
                    self.inner.quota.observe_ok(m, t0.elapsed());
                    if let Some(run) = run {
                        lock(&run.env.budget).record(&resp.usage);
                    }
                    return Ok((resp, ModelRef::clone(m)));
                }
                Err(e) => {
                    let limited = self.inner.quota.observe_failure(m, &e, Some(t0.elapsed()));
                    if !e.is_transient() {
                        return Err(e);
                    }
                    if limited && let Some(next) = usable.get(i + 1)
                        && next.provider != m.provider
                    {
                        self.note_switch(run, &m.provider, &next.provider);
                    }
                    tracing::warn!("modelo {} falhou: {e}", m.label());
                    last_err = Some(e);
                }
            }
        }
        Err(last_err.unwrap_or_else(|| LlmError::Provider {
            provider: "nenhum".to_string(),
            detail: "nenhum modelo disponível; confira as chaves e os provedores em Configurações".to_string(),
        }))
    }

    /// A JSON call to the lead; on a reply `parse` rejects, asks once more with the error.
    async fn lead_json<T, F>(&self, call: Call<'_>, run: Option<&RunCtx>, cancel: &CancellationToken, parse: F) -> Result<T, String>
    where
        F: Fn(&str) -> Result<T, String> + Send + Sync,
        T: Send,
    {
        let mut messages = vec![Message::user(call.user)];
        let mut last_err = String::from("sem resposta do lead");
        for attempt in 0..2 {
            let req = ChatRequest {
                system: call.system.clone(),
                messages: messages.clone(),
                temperature: Some(0.3),
                max_tokens: call.max_tokens,
                json: true,
                thinking: None,
            };
            let (resp, _) =
                self.call_chain(call.chain, &req, call.stream, run, cancel).await.map_err(|e| e.to_string())?;
            match parse(&resp.text) {
                Ok(v) => return Ok(v),
                Err(e) => {
                    if attempt == 0 {
                        messages.push(Message::assistant(resp.text));
                        messages.push(Message::user(format!(
                            "Sua resposta não passou na validação: {e}. Devolva só o objeto JSON corrigido."
                        )));
                    }
                    last_err = e;
                }
            }
        }
        Err(last_err)
    }

    // ------------------------------------------------------------------ triage

    async fn turn(&self, text: &str, cancel: &CancellationToken) -> TurnOutcome {
        let cfg = self.cfg_view();
        let triage = self.triage(text, &cfg, cancel).await;
        if cancel.is_cancelled() {
            return TurnOutcome::text(TurnKind::Chat, "Tudo bem, parei.", None);
        }
        let prompts = &self.inner.prompts;
        let heuristic_task = prompts.looks_like_task(text) && prompts.complexity(text) >= TASK_COMPLEXITY;
        let screen_task = sage_core::text::needs_screen_context(text);
        match triage {
            Some(t)
                if t.kind == TurnKind::Task
                    || (t.kind == TurnKind::Chat
                        && ((heuristic_task && (t.reply.is_empty() || prompts.complexity(text) >= 0.78))
                            || screen_task)) =>
            {
                self.acknowledge(text, &t.reply);
                self.start_task(text, &cfg, cancel).await
            }
            Some(t) if t.kind == TurnKind::Chat && claims_unverified_action(&t.reply) => {
                // Bloqueia alucinação: o modelo disse que tirou print/clicou/abriu/editou no modo chat (0 ferramentas).
                tracing::warn!("anti-alucinação: resposta chat bloqueada por alegar ação sem ferramenta");
                if prompts.looks_like_task(text) || screen_task {
                    self.acknowledge(text, "");
                    self.start_task(text, &cfg, cancel).await
                } else {
                    self.honest_chat_reply(text, &cfg, cancel).await
                }
            }
            Some(t) if t.kind == TurnKind::Action => match t.action {
                Some(action) => self.single_action(text, &cfg, &action, t.params, &t.reply, t.emotion, cancel).await,
                None if heuristic_task || screen_task => {
                    self.acknowledge(text, &t.reply);
                    self.start_task(text, &cfg, cancel).await
                }
                None => self.chat_reply(text, &cfg, cancel).await,
            },
            Some(t) if !t.reply.is_empty() => TurnOutcome::text(TurnKind::Chat, t.reply, t.emotion),
            Some(_) => self.chat_reply(text, &cfg, cancel).await,
            None if heuristic_task || screen_task => {
                self.acknowledge(text, "");
                self.start_task(text, &cfg, cancel).await
            }
            None => self.chat_reply(text, &cfg, cancel).await,
        }
    }

    /// Resposta de chat com aviso explícito de que NENHUMA ferramenta foi executada (usado quando a triagem alucina ação).
    async fn honest_chat_reply(&self, text: &str, cfg: &CfgView, cancel: &CancellationToken) -> TurnOutcome {
        let pb = self.playbooks();
        let mut messages = self.history_messages();
        messages.push(self.user_message(text));
        let system = format!(
            "{}\n\nATENÇÃO CRÍTICA: NENHUMA ferramenta foi executada neste turno. É PROIBIDO dizer que você tirou print, \
olhou a tela, clicou, abriu, editou ou verificou algo. Se o usuário estava apenas dando uma instrução ou feedback, \
reconheça com honestidade que entendeu e que vai aplicar nas próximas tarefas (sem fingir que já executou agora).",
            self.with_memory(self.inner.prompts.chat(cfg.user_name.as_deref(), true))
        );
        let req = ChatRequest {
            system,
            messages,
            temperature: Some(0.3),
            max_tokens: Some(1024),
            json: false,
            thinking: None,
        };
        let chain = self.triage_chain(&pb, cfg);
        match self.call_chain(&chain, &req, Some("chat"), None, cancel).await {
            Ok((resp, _)) if !resp.text.trim().is_empty() => TurnOutcome::text(TurnKind::Chat, resp.text.trim(), Some("envergonhado".into())),
            _ => TurnOutcome::text(TurnKind::Chat, "Entendido — ainda não executei nenhuma ação neste turno, mas vou seguir essa verificação nas tarefas.", Some("alerta".into())),
        }
    }

    /// Responde na hora que vai fazer a tarefa (falado e no chat) enquanto a
    /// orquestração começa; o resultado chega depois, numa segunda resposta.
    fn acknowledge(&self, request: &str, triage_reply: &str) {
        let reply = triage_reply.trim();
        let text = if !reply.is_empty() && reply.chars().count() <= 220 {
            reply.to_string()
        } else {
            ack_text(request)
        };
        self.inner.bus.emit(SageEvent::Reply { spoken: text.clone(), full: text, emotion: Some("determinado".into()) });
        self.inner.bus.status(AppStatus::Orchestrating, "Planejando...");
    }

    async fn triage(&self, text: &str, cfg: &CfgView, cancel: &CancellationToken) -> Option<Triage> {
        let pb = self.playbooks();
        let specs = self.inner.tools.specs();
        let system = format!(
            "{}\n\n{}",
            self.with_memory(self.inner.prompts.chat(cfg.user_name.as_deref(), false)),
            templates::triage_instructions(&specs, &self.inner.prompts.emotions())
        );
        let mut messages = self.history_messages();
        messages.push(self.user_message(text));
        let req =
            ChatRequest { system, messages, temperature: Some(0.2), max_tokens: Some(1024), json: true, thinking: None };
        let chain = self.triage_chain(&pb, cfg);
        let (resp, _) = self.call_chain(&chain, &req, None, None, cancel).await.ok()?;
        parse_triage(&resp.text)
    }

    async fn chat_reply(&self, text: &str, cfg: &CfgView, cancel: &CancellationToken) -> TurnOutcome {
        let pb = self.playbooks();
        let mut messages = self.history_messages();
        messages.push(self.user_message(text));
        let req = ChatRequest {
            system: self.with_memory(self.inner.prompts.chat(cfg.user_name.as_deref(), true)),
            messages,
            temperature: Some(0.7),
            max_tokens: Some(2048),
            json: false,
            thinking: None,
        };
        let chain = self.triage_chain(&pb, cfg);
        match self.call_chain(&chain, &req, Some("chat"), None, cancel).await {
            Ok((resp, _)) if !resp.text.trim().is_empty() => TurnOutcome::text(TurnKind::Chat, resp.text.trim(), None),
            Ok(_) => TurnOutcome::text(TurnKind::Chat, "Fiquei sem resposta agora; pode repetir?", None),
            Err(e) => TurnOutcome::text(
                TurnKind::Chat,
                format!(
                    "Não consegui falar com nenhum modelo agora ({}). Confira as chaves em Configurações.",
                    clip(&e.to_string(), 160)
                ),
                None,
            ),
        }
    }

    /// One Toolbox call chosen by triage, then a short sentence.
    #[allow(clippy::too_many_arguments)]
    async fn single_action(
        &self,
        request: &str,
        cfg: &CfgView,
        name: &str,
        params: Value,
        reply: &str,
        emotion: Option<String>,
        cancel: &CancellationToken,
    ) -> TurnOutcome {
        let specs = self.inner.tools.specs();
        let Some(spec) = specs.iter().find(|s| s.name == name) else {
            return TurnOutcome::text(TurnKind::Action, format!("Não conheço a ação '{name}'."), None);
        };
        self.inner.bus.status(AppStatus::Thinking, format!("Executando {name}..."));
        if spec.needs_confirmation {
            let question =
                format!("Posso executar '{name}'? {} ({})", spec.description, clip(&params.to_string(), 160));
            if !self.inner.confirmer.ask(&question, cancel).await {
                return TurnOutcome::text(TurnKind::Action, "Tudo bem, não fiz nada.", None);
            }
        }
        let args = clip(&params.to_string(), 300);
        let result = tokio::select! {
            _ = cancel.cancelled() => ToolResult::err("Ação cancelada."),
            r = self.inner.tools.call(name, params) => r,
        };
        self.inner.bus.emit(SageEvent::WorkerTool {
            worker: "sage".to_string(),
            tool: name.to_string(),
            args,
            ok: result.ok,
            run_id: String::new(),
        });
        // Ferramenta de consulta: o resultado volta ao modelo, que responde com o dado
        // de fato (em vez de "vou checar..." dito antes de saber a resposta).
        let summary = if result.ok && !spec.mutates && !result.details.trim().is_empty() {
            self.summarize_result(request, name, &result.details, cfg, cancel).await
        } else {
            None
        };
        let spoken = if let Some(s) = summary.clone() {
            s
        } else if result.ok && !reply.trim().is_empty() {
            reply.trim().to_string()
        } else if !result.spoken.trim().is_empty() {
            result.spoken.trim().to_string()
        } else if result.ok {
            "Feito.".to_string()
        } else {
            "Não consegui fazer isso.".to_string()
        };
        let mut full = spoken.clone();
        let details = result.details.trim();
        if !details.is_empty() && details != spoken && summary.is_none() {
            full.push_str(&format!("\n\n```\n{}\n```", clip(details, 4000)));
        }
        TurnOutcome {
            kind: TurnKind::Action,
            spoken,
            full,
            emotion: if result.ok { emotion } else { None },
            report: None,
            report_path: None,
            background: false,
        }
    }

    /// Resposta curta, na voz do S.A.G.E., a partir do resultado de uma ferramenta de consulta.
    async fn summarize_result(
        &self,
        request: &str,
        tool: &str,
        details: &str,
        cfg: &CfgView,
        cancel: &CancellationToken,
    ) -> Option<String> {
        let pb = self.playbooks();
        let system = format!(
            "{}

Você acabou de executar a ferramenta '{tool}' para atender o pedido. Responda ao usuário              com o resultado concreto, em 1 ou 2 frases curtas para serem faladas, sem markdown, sem dizer              que vai checar (já checou) e sem repetir a pergunta.",
            self.with_memory(self.inner.prompts.chat(cfg.user_name.as_deref(), false))
        );
        let req = ChatRequest {
            system,
            messages: vec![Message::user(format!("Pedido: {request}

Resultado da ferramenta:
{}", clip(details, 3000)))],
            temperature: Some(0.3),
            max_tokens: Some(300),
            json: false,
            thinking: None,
        };
        let chain = self.triage_chain(&pb, cfg);
        match self.call_chain(&chain, &req, None, None, cancel).await {
            Ok((resp, _)) if !resp.text.trim().is_empty() => Some(resp.text.trim().to_string()),
            _ => None,
        }
    }

    // ------------------------------------------------------------------ orchestration

    async fn orchestrate(
        &self,
        request: &str,
        cfg: &CfgView,
        cancel: &CancellationToken,
        recall: String,
        run_id: String,
    ) -> TurnOutcome {
        let started = Instant::now();
        let started_at = Utc::now();
        let pb = self.playbooks();
        let profile = pb.active_profile(cfg.profile.as_deref());
        let policy = pb.quota_policy(&profile);
        let env = WorkerEnv {
            run_id: run_id.clone(),
            bus: self.inner.bus.clone(),
            tools: Arc::clone(&self.inner.tools),
            quota: self.inner.quota.clone(),
            budget: Arc::new(Mutex::new(Budget::from_policy(&pb.budget, None, cfg.max_cost))),
            switches: Arc::new(Mutex::new(Vec::new())),
            confirmer: self.inner.confirmer.clone(),
            cancel: cancel.clone(),
            max_steps: self.inner.settings.worker_max_steps,
            max_secs: self.inner.settings.worker_max_secs,
        };
        let ctx = RunCtx {
            request: request.to_string(),
            pb: Arc::clone(&pb),
            profile,
            policy,
            cfg: cfg.clone(),
            env,
            lead_chain: self.lead_chain(&pb, cfg),
            recall,
            low_quota_ok: tokio::sync::Mutex::new(None),
            failed_lead: Mutex::new(Vec::new()),
            started: std::time::SystemTime::now(),
        };
        let bus = &self.inner.bus;

        // Passo 1: definir escopo + critério de verificação e checar se o S.A.G.E. é capaz.
        bus.status(AppStatus::Orchestrating, "Definindo escopo e checando capacidade...");
        let assessment = if cancel.is_cancelled() {
            ScopeAssessment::default_for(request)
        } else {
            self.assess_scope(&ctx).await
        };
        if !assessment.capable && !assessment.missing_capability.is_empty() && !cancel.is_cancelled() {
            self.try_build_missing_module(&ctx, &assessment.missing_capability, &assessment.module_scope).await;
        }

        bus.status(AppStatus::Orchestrating, "Escolhendo o playbook...");
        let choice = self.pick_playbook(&ctx).await;
        let playbook = pb.playbook(&choice.playbook).cloned().unwrap_or_default();
        bus.status(AppStatus::Orchestrating, format!("Planejando ({})...", choice.playbook));
        let plan =
            if cancel.is_cancelled() { ValidatedPlan::default() } else { self.make_plan(&ctx, &choice, &playbook).await };
        lock(&ctx.env.budget).limits = BudgetLimits::merge(plan.budget.as_ref(), &pb.budget, cfg.max_cost);

        let lead_alone = plan.waves.is_empty();
        let units = if lead_alone { vec![LEAD_UNIT.to_string()] } else { plan.unit_ids() };
        bus.emit(SageEvent::PlanReady {
            run_id: run_id.clone(),
            title: if choice.title.trim().is_empty() { short_title(request) } else { clip(choice.title.trim(), 60) },
            playbook: choice.playbook.clone(),
            why: choice.why.clone(),
            units,
        });

        let mut waves: Vec<WaveReport> = Vec::new();
        let mut missing: Vec<String> = Vec::new();
        let mut note: Option<String> = None;
        let mut active_scope = assessment.scope.clone();
        let verify_how = assessment.verify_how.clone();
        const MAX_VERIFY_ATTEMPTS: u8 = 3;

        for attempt in 1..=MAX_VERIFY_ATTEMPTS {
            let mut attempt_waves: Vec<WaveReport> = Vec::new();
            let mut prior = String::new();
            let mut downgrade = false;
            note = None;

            let scoped_brief = format!(
                "{}\n\nESCOPO DEFINIDO (tentativa {attempt}/{MAX_VERIFY_ATTEMPTS}):\n{}\n\nCOMO CONFIRMAR A CONCLUSÃO:\n{}",
                request.trim(),
                active_scope.trim(),
                verify_how.trim()
            );

            if lead_alone && !cancel.is_cancelled() {
                let mut unit = lead_unit(&scoped_brief, &playbook);
                if attempt > 1 {
                    unit.id = format!("{LEAD_UNIT}-t{attempt}");
                }
                bus.status(AppStatus::Orchestrating, format!("Executando e verificando (tentativa {attempt}/{MAX_VERIFY_ATTEMPTS})..."));
                let rep = self.run_unit(&ctx, &unit, "", false).await;
                attempt_waves.push(WaveReport { phase: unit.phase.clone(), workers: vec![rep] });
            }
            for (wi, wave) in plan.waves.iter().enumerate() {
                if cancel.is_cancelled() {
                    note = Some(STOPPED_NOTE.to_string());
                } else {
                    let (state, warned, pct, when_low) = {
                        let mut b = lock(&ctx.env.budget);
                        let warned = b.take_warning();
                        (b.state(), warned, b.percent(), b.when_low)
                    };
                    if warned {
                        self.notice(&format!("Orçamento da execução em {pct:.0}%."));
                    }
                    match state {
                        BudgetState::Exhausted => {
                            note = Some("O orçamento da execução acabou; parei antes das próximas fases.".to_string());
                        }
                        BudgetState::Low => match when_low {
                            WhenLow::Stop => note = Some("Orçamento baixo; parei antes das próximas fases.".to_string()),
                            WhenLow::FinishAndReport if wi > 0 => {
                                note = Some("Orçamento baixo; terminei o que estava em andamento e parei.".to_string());
                            }
                            WhenLow::FinishAndReport => {}
                            WhenLow::DowngradeTier => downgrade = true,
                        },
                        BudgetState::Healthy => {}
                    }
                }
                if note.is_some() {
                    for w in &plan.waves[wi..] {
                        missing.extend(w.units.iter().map(|u| format!("{} ({})", u.id, w.phase)));
                    }
                    break;
                }
                bus.status(AppStatus::Orchestrating, format!("Fase {}: {} worker(s)", wave.phase, wave.units.len()));
                let sem = Semaphore::new(ctx.pb.max_concurrent());
                let prior_with_scope = if attempt == 1 {
                    prior.clone()
                } else {
                    format!("ESCOPO REDEFINIDO (tentativa {attempt}): {active_scope}\nCRITÉRIO DE CONFIRMAÇÃO: {verify_how}\n{prior}")
                };
                let reports = {
                    let (ctx_ref, sem_ref, prior_ref) = (&ctx, &sem, prior_with_scope.as_str());
                    join_all(wave.units.iter().map(|u| async move {
                        let _permit = sem_ref.acquire().await.ok();
                        self.run_unit(ctx_ref, u, prior_ref, downgrade).await
                    }))
                    .await
                };
                for r in &reports {
                    prior.push_str(&format!(
                        "- [{}] {} ({}, tool_calls={}): {}\n",
                        r.phase,
                        r.id,
                        status_label(r.status),
                        r.tool_calls,
                        clip(&r.summary, 300)
                    ));
                }
                attempt_waves.push(WaveReport { phase: wave.phase.clone(), workers: reports });
            }

            waves.extend(attempt_waves.iter().cloned());

            if cancel.is_cancelled() || note.is_some() {
                break;
            }

            // Passo 4: conferir com evidência real se a tarefa foi realmente concluída.
            bus.status(AppStatus::Orchestrating, "Confirmando conclusão com evidência real...");
            let check = self.verify_task(&ctx, &active_scope, &verify_how, &attempt_waves, attempt).await;
            if check.verified {
                break;
            }

            // Passo 5: não confirmou -> diagnosticar erro, criar módulo se faltar, redefinir escopo e tentar de novo.
            let diag = if check.diagnosis.trim().is_empty() {
                "A verificação não encontrou evidência concreta de conclusão.".to_string()
            } else {
                check.diagnosis.clone()
            };
            if attempt < MAX_VERIFY_ATTEMPTS && !cancel.is_cancelled() {
                if !check.needs_module.trim().is_empty() {
                    let scope = if check.needs_module.to_lowercase().contains("aba")
                        || check.needs_module.to_lowercase().contains("interface")
                        || check.needs_module.to_lowercase().contains("configura")
                        || check.needs_module.to_lowercase().contains("volume")
                        || check.needs_module.to_lowercase().contains("native")
                    {
                        "native"
                    } else {
                        "module"
                    };
                    self.try_build_missing_module(&ctx, &check.needs_module, scope).await;
                }
                let next_scope = if check.redefined_scope.trim().is_empty() {
                    format!("{active_scope}\nErro anterior: {diag}. Corrija o problema, execute a ação real e confirme com evidência (ex.: print/saída).")
                } else {
                    format!("{}\n(Corrigindo erro anterior: {diag})", check.redefined_scope.trim())
                };
                active_scope = next_scope;
                bus.status(
                    AppStatus::Orchestrating,
                    format!("Não confirmado — redefinindo escopo (tentativa {}/{MAX_VERIFY_ATTEMPTS})...", attempt + 1),
                );
                tracing::info!("verificação falhou na tentativa {attempt}: {diag}; tentando novamente");
            } else {
                missing.push(format!("Verificação final falhou após {attempt} tentativa(s): {diag}"));
            }
        }

        let stopped = cancel.is_cancelled();
        if stopped {
            note = Some(STOPPED_NOTE.to_string());
        }
        let synth = if stopped { None } else { self.synthesize(&ctx, &choice, &waves, &missing).await };
        let (spoken, full, emotion) = match synth {
            Some((spoken, full, emotion)) => {
                let full = match &note {
                    Some(n) => format!("{full}\n\n_{n}_"),
                    None => full,
                };
                (spoken, full, emotion)
            }
            None => fallback_synthesis(&waves, &missing, note.as_deref()),
        };

        let (usage, calls) = {
            let b = lock(&ctx.env.budget);
            (b.usage.clone(), b.calls)
        };
        let switches = lock(&ctx.env.switches).clone();
        let report = RunReport {
            run_id: run_id.clone(),
            request: request.to_string(),
            playbook: choice.playbook.clone(),
            why: choice.why.clone(),
            profile: ctx.profile.clone(),
            status: RunStatus::decide(&waves, &missing, stopped),
            started_at,
            finished_at: Utc::now(),
            duration_secs: started.elapsed().as_secs_f64(),
            waves,
            switches,
            missing,
            calls,
            usage: usage.clone(),
            spoken: spoken.clone(),
            full: full.clone(),
        };
        let path = match report.write(&self.inner.runs_dir) {
            Ok(p) => Some(p),
            Err(e) => {
                tracing::warn!("não consegui salvar o relatório {run_id}: {e}");
                self.notice(&format!("Não consegui salvar o relatório da execução: {e}"));
                None
            }
        };
        bus.emit(SageEvent::RunReport {
            run_id,
            summary: report.summary_line(),
            usage,
            path: path.as_ref().map(|p| p.display().to_string()).unwrap_or_default(),
            status: report.status.key().to_string(),
        });
        TurnOutcome { kind: TurnKind::Task, spoken, full, emotion, report: Some(report), report_path: path, background: false }
    }

    fn lead_system(&self, ctx: &RunCtx) -> String {
        let mut base = templates::lead_system(
            &self.with_recall(self.inner.prompts.lead(ctx.cfg.user_name.as_deref()), &ctx.recall),
            &ctx.pb.principles,
        );
        base.push_str(
            "\n\nAUTO-ARQUITETURA E ROTEAMENTO DE DOCUMENTAÇÃO DO S.A.G.E.:\n\
- O S.A.G.E. é um workspace Rust Cargo em C:\\SAGE: `app/src/settings.rs` (abas de Configurações egui), `app/src/ui.rs`, `app/src/runtime.rs`, `crates/sage-core/src/config.rs` (Config), `crates/sage-voice/src/` (áudio/TTS/SFX com rodio), `crates/sage-brain/src/`, `crates/sage-tools/src/`, `crates/sage-providers/src/`.\n\
- Módulos em `C:\\SAGE\\modules\\<id>\\` são declarativos (`MODULE.yaml`, `INSTRUCTIONS.md`, `config.json`, `scripts/*`). NUNCA crie um crate Rust `cdylib` dentro de `modules/`.\n\
- Sempre que uma tarefa envolver alterar o próprio S.A.G.E., instrua os workers a ler PRIMEIRO `docs/INDEX.md` (roteamento para subdocumentações temáticas) e `docs/FUNCTION_INDEX.md` (índice exato de arquivo:linha das funções).\n\
- Adapte os subagents de acordo com a complexidade da tarefa: use `tier: \"cheap\"` para leituras/scouts simples, `tier: \"standard\"` para implementações rotineiras/scripts e `tier: \"strong\"` (Neon medium / Opus 5.5 medium) para arquitetura, UI egui, motor de áudio ou código Rust multi-crate.\n\
- Para criar um módulo + integração nativa (UI/Config/Áudio), prefira `module_build` com `scope: \"native\"` ou um único worker `kind: \"code\"` focado que edita os crates Rust e cria o manifesto em `modules/<id>/`, validando com `cargo check --workspace` e `cargo test --workspace`.\n"
        );
        base
    }

    async fn assess_scope(&self, ctx: &RunCtx) -> ScopeAssessment {
        let specs = self.inner.tools.specs();
        let call = Call {
            chain: &ctx.lead_chain,
            system: self.lead_system(ctx),
            user: templates::scope_prompt(&ctx.request, &specs),
            stream: None,
            max_tokens: Some(512),
        };
        let req = ChatRequest {
            system: call.system,
            messages: vec![Message::user(call.user)],
            temperature: Some(0.2),
            max_tokens: call.max_tokens,
            json: true,
            thinking: None,
        };
        let Ok((resp, _)) = self.call_chain(call.chain, &req, None, Some(ctx), &ctx.env.cancel).await else {
            return ScopeAssessment::default_for(&ctx.request);
        };
        parse_scope(&resp.text).unwrap_or_else(|| ScopeAssessment::default_for(&ctx.request))
    }

    async fn verify_task(
        &self,
        ctx: &RunCtx,
        scope: &str,
        verify_how: &str,
        waves: &[WaveReport],
        attempt: u8,
    ) -> VerifyOutcome {
        let workers: Vec<&WorkerReport> = waves.iter().flat_map(|w| w.workers.iter()).collect();
        let any_failed = workers.iter().any(|w| matches!(w.status, WorkerStatus::Failed | WorkerStatus::Blocked));
        let total_tools: u32 = workers.iter().map(|w| w.tool_calls).sum();
        // Workers CLI (agy/claude/codex) executam suas próprias ferramentas internamente (tool_calls == 0 no relatório da API).
        let needs_api_tools = workers
            .iter()
            .any(|w| w.kind == "pc" && !is_cli_provider(&w.provider));

        // Verificação programática anti-alucinação: se exigia ação via API no PC e rodou 0 ferramentas, rejeita.
        if needs_api_tools && total_tools == 0 && !any_failed {
            // Só permite 0 tool_calls se a toolbox estiver realmente vazia (ex.: testes sem ferramentas).
            if !self.inner.tools.specs().is_empty() {
                return VerifyOutcome {
                    verified: false,
                    diagnosis: "Nenhuma ferramenta foi executada para realizar ou confirmar a tarefa.".into(),
                    redefined_scope: format!("{scope} (Execute as ferramentas reais e confirme o resultado antes de concluir.)"),
                    needs_module: String::new(),
                };
            }
        }

        let req = ChatRequest {
            system: self.lead_system(ctx),
            messages: vec![Message::user(templates::verify_prompt(
                &ctx.request,
                scope,
                verify_how,
                waves,
                attempt,
                &check_files(workers.iter().map(|w| format!("{}\n{}", w.summary, w.output)).collect::<Vec<_>>().join("\n").as_str(), ctx.started),
            ))],
            temperature: Some(0.1),
            max_tokens: Some(512),
            json: true,
            thinking: None,
        };
        match self.call_chain(&ctx.lead_chain, &req, None, Some(ctx), &ctx.env.cancel).await {
            Ok((resp, _)) => parse_verify(&resp.text).unwrap_or_else(|| VerifyOutcome {
                verified: !any_failed,
                diagnosis: if any_failed { "Um ou mais workers falharam ou ficaram bloqueados.".into() } else { String::new() },
                redefined_scope: String::new(),
                needs_module: String::new(),
            }),
            Err(_) => VerifyOutcome {
                verified: !any_failed,
                diagnosis: if any_failed { "Um ou mais workers falharam.".into() } else { String::new() },
                redefined_scope: String::new(),
                needs_module: String::new(),
            },
        }
    }

    async fn try_build_missing_module(&self, ctx: &RunCtx, capability: &str, scope: &str) {
        if !self.inner.tools.specs().iter().any(|s| s.name == "module_build") {
            return;
        }
        let scope = if scope.eq_ignore_ascii_case("native") { "native" } else { "module" };
        self.inner.bus.status(AppStatus::Orchestrating, format!("Construindo módulo ({scope}) para: {}...", clip(capability, 48)));
        let args = serde_json::json!({ "goal": capability, "scope": scope });
        let res = tokio::select! {
            _ = ctx.env.cancel.cancelled() => ToolResult::err("Construção de módulo cancelada."),
            r = self.inner.tools.call("module_build", args) => r,
        };
        self.inner.bus.emit(SageEvent::WorkerTool {
            worker: "module-builder".to_string(),
            tool: "module_build".to_string(),
            args: clip(capability, 200),
            ok: res.ok,
            run_id: ctx.env.run_id.clone(),
        });
    }

    async fn pick_playbook(&self, ctx: &RunCtx) -> PlaybookChoice {
        let pb = &ctx.pb;
        let fallback = || PlaybookChoice {
            playbook: pb.default_playbook().unwrap_or_default(),
            why: "Escolha padrão: o lead não respondeu com um playbook válido.".to_string(),
            title: String::new(),
        };
        if pb.playbooks.is_empty() {
            return fallback();
        }
        let ids = pb.playbooks.keys().map(String::as_str).collect::<Vec<_>>().join(", ");
        let call = Call {
            chain: &ctx.lead_chain,
            system: self.lead_system(ctx),
            user: templates::pick_prompt(&ctx.request, pb),
            stream: Some("lead"),
            max_tokens: Some(512),
        };
        let res = self
            .lead_json(call, Some(ctx), &ctx.env.cancel, |text| {
                let c: PlaybookChoice = jsonx::parse(text)?;
                let id = c.playbook.trim().to_string();
                if pb.playbook(&id).is_some() {
                    Ok(PlaybookChoice { playbook: id, why: c.why.trim().to_string(), title: c.title.trim().to_string() })
                } else {
                    Err(format!("o playbook '{id}' não existe; use um destes: {ids}"))
                }
            })
            .await;
        res.unwrap_or_else(|e| {
            tracing::warn!("escolha do playbook falhou: {e}");
            fallback()
        })
    }

    async fn make_plan(&self, ctx: &RunCtx, choice: &PlaybookChoice, playbook: &Playbook) -> ValidatedPlan {
        if !playbook.phases.iter().any(|p| p.is_wave()) {
            return ValidatedPlan::default();
        }
        let max_units = ctx.cfg.max_workers.map_or(DEFAULT_MAX_UNITS, |n| n as usize).clamp(1, 32);
        let call = Call {
            chain: &ctx.lead_chain,
            system: self.lead_system(ctx),
            user: templates::plan_prompt(
                &ctx.request,
                &choice.playbook,
                playbook,
                max_units,
                &self.inner.quota.db().map(|db| db.prompt_block()).unwrap_or_default(),
            ),
            stream: Some("lead"),
            max_tokens: Some(4096),
        };
        let res = self
            .lead_json(call, Some(ctx), &ctx.env.cancel, |text| {
                let p: Plan = jsonx::parse(text)?;
                plan::validate(&p, playbook, max_units).map_err(|errs| errs.join("; "))
            })
            .await;
        match res {
            Ok(p) => p,
            Err(e) => {
                if !ctx.env.cancel.is_cancelled() {
                    self.notice(&format!("O plano do lead veio inválido ({}); vou resolver eu mesmo.", clip(&e, 200)));
                }
                ValidatedPlan::default()
            }
        }
    }

    async fn synthesize(
        &self,
        ctx: &RunCtx,
        choice: &PlaybookChoice,
        waves: &[WaveReport],
        missing: &[String],
    ) -> Option<(String, String, Option<String>)> {
        let emotions = self.inner.prompts.emotions();
        let call = Call {
            chain: &ctx.lead_chain,
            system: self.lead_system(ctx),
            user: templates::synthesis_prompt(&ctx.request, &choice.playbook, waves, missing, &emotions),
            stream: Some("lead"),
            max_tokens: Some(4096),
        };
        let res = self
            .lead_json(call, Some(ctx), &ctx.env.cancel, |text| {
                let v = jsonx::extract_object(text).ok_or("nenhum objeto JSON na resposta")?;
                let spoken = jsonx::str_field(&v, "spoken").trim().to_string();
                let full = jsonx::str_field(&v, "full").trim().to_string();
                if spoken.is_empty() && full.is_empty() {
                    return Err("faltam \"spoken\" e \"full\"".to_string());
                }
                Ok((spoken, full, jsonx::opt_str(&v, "emotion")))
            })
            .await;
        match res {
            Ok((spoken, full, emotion)) => {
                let spoken = if spoken.is_empty() { jsonx::first_sentence(&full) } else { spoken };
                let full = if full.is_empty() { spoken.clone() } else { full };
                Some((spoken, full, emotion))
            }
            Err(e) => {
                tracing::warn!("síntese falhou: {e}");
                None
            }
        }
    }

    /// Runs a unit with its gate: retry once with feedback, escalate one tier once.
    async fn run_unit(&self, ctx: &RunCtx, unit: &UnitSpec, prior: &str, downgrade: bool) -> WorkerReport {
        let mut tier = if downgrade { tier_down(unit.tier) } else { unit.tier };
        if unit.is_risky() && tier == Tier::Cheap {
            tier = Tier::Standard;
        }
        let mut tally = Tally { started: Instant::now(), attempts: 0, usage: Usage::default(), tool_calls: 0, gates: Vec::new() };
        let mut tries = Attempts::default();
        let mut feedback: Option<String> = None;
        let mut resume: Option<String> = None;
        // Depois de uma falha do provedor, a próxima tentativa troca de via (API <-> CLI)
        // quando há alternativa, em vez de bater de novo no mesmo modelo sobrecarregado.
        let mut flip = false;
        loop {
            tally.attempts += 1;
            let brief = worker::build_brief(unit, prior, feedback.as_deref());
            let (run, used_tier) = match self.execute(ctx, unit, tier, brief, resume.take(), flip).await {
                Ok(r) => r,
                Err(msg) => {
                    self.notice(&format!("{}: {msg}", unit.id));
                    return worker_report(unit, None, tier, tally, false, Some(msg));
                }
            };
            tier = used_tier;
            tally.usage.add(&run.outcome.usage);
            tally.tool_calls += run.tool_calls;
            self.inner.bus.emit(SageEvent::WorkerEnd {
                run_id: ctx.env.run_id.clone(),
                worker: unit.id.clone(),
                status: run.outcome.status,
                summary: run.outcome.summary.clone(),
                usage: run.outcome.usage.clone(),
            });
            if run.cancelled || ctx.env.cancel.is_cancelled() {
                return worker_report(unit, Some(&run), tier, tally, false, Some("cancelado".to_string()));
            }
            let budget_left = lock(&ctx.env.budget).state() != BudgetState::Exhausted;
            let infra = run.outcome.status == WorkerStatus::Failed && run.outcome.failure.is_some();
            let step = if infra {
                feedback = Some(format!(
                    "A tentativa anterior falhou por infraestrutura ({}); comece do zero.",
                    run.outcome.summary
                ));
                // Falha do provedor (503, cota): até 2 novas tentativas, com espera crescente,
                // para dar tempo ao provedor ou ao rodízio da cota escolher outro.
                if tries.retries < 2 && budget_left {
                    let wait = Duration::from_secs(4 * (u64::from(tries.retries) + 1));
                    tokio::select! {
                        _ = ctx.env.cancel.cancelled() => {}
                        _ = tokio::time::sleep(wait) => {}
                    }
                    NextStep::Retry
                } else {
                    NextStep::GiveUp
                }
            } else if let Some(criterion) = unit.gate.as_deref()
                && budget_left
            {
                let (reply, reviewer) = self.check_gate(ctx, unit, criterion, &run).await;
                self.inner.bus.emit(SageEvent::Gate {
                    run_id: ctx.env.run_id.clone(),
                    worker: unit.id.clone(),
                    verdict: reply.verdict.as_str().to_string(),
                    note: reply.note.clone(),
                });
                tally.gates.push(GateRecord {
                    verdict: reply.verdict.as_str().to_string(),
                    note: reply.note.clone(),
                    reviewer,
                });
                let step = gate::decide(reply.verdict, tries, tier, true);
                if step != NextStep::Accept {
                    feedback = Some(reply.note);
                }
                step
            } else {
                NextStep::Accept
            };
            match step {
                NextStep::Accept => {
                    let used = matches!(run.outcome.status, WorkerStatus::Done | WorkerStatus::DoneWithConcerns);
                    return worker_report(unit, Some(&run), tier, tally, used, None);
                }
                NextStep::Retry => {
                    tries.retries += 1;
                    if infra {
                        flip = !flip;
                    }
                    if !infra {
                        resume.clone_from(&run.outcome.session_id);
                    }
                }
                NextStep::Escalate(up) => {
                    tries.escalations += 1;
                    tier = up;
                }
                NextStep::GiveUp => {
                    let why = if infra { "falha de infraestrutura" } else { "não passou no gate" };
                    return worker_report(unit, Some(&run), tier, tally, false, Some(why.to_string()));
                }
            }
        }
    }

    async fn execute(
        &self,
        ctx: &RunCtx,
        unit: &UnitSpec,
        tier: Tier,
        brief: String,
        resume: Option<String>,
        flip: bool,
    ) -> Result<(WorkerRun, Tier), String> {
        let (selection, tier) = self.select_models(ctx, unit, tier, flip).await?;
        let persona = self.with_access(self.inner.prompts.worker(&worker::role_text(unit)));
        let run = match selection {
            Selection::Api(models) => {
                let first = models.first().map(|(m, _)| m.label()).unwrap_or_default();
                self.emit_start(ctx, unit, &first, tier);
                let extra = if unit.kind == UnitKind::Pc { self.inner.prompts.windows_rules() } else { String::new() };
                let specs = worker::allowed_specs(self.inner.tools.specs(), unit.read_only);
                let system = worker::api_worker_system(&persona, &extra, &specs, unit.read_only);
                let job = ApiJob { worker_id: unit.id.clone(), system, brief, models, read_only: unit.read_only };
                worker::run_api_worker(&ctx.env, job).await
            }
            Selection::Cli(agents) => {
                let first = agents.first().map(|(m, _)| m.label()).unwrap_or_default();
                self.emit_start(ctx, unit, &first, tier);
                let job = CliJob {
                    worker_id: unit.id.clone(),
                    prompt: worker::cli_worker_prompt(&persona, &brief),
                    agents,
                    mode: if unit.read_only { AgentMode::ReadOnly } else { AgentMode::Write },
                    cwd: unit_cwd(ctx, unit),
                    timeout_secs: ctx.cfg.cli_timeout,
                    resume_session: resume,
                };
                worker::run_cli_worker(&ctx.env, job).await
            }
        };
        Ok((run, tier))
    }

    fn emit_start(&self, ctx: &RunCtx, unit: &UnitSpec, model: &str, tier: Tier) {
        self.inner.bus.emit(SageEvent::WorkerStart {
            run_id: ctx.env.run_id.clone(),
            worker: unit.id.clone(),
            role: unit.role.clone(),
            model: model.to_string(),
            tier,
            brief: clip(&unit.brief, 400),
        });
    }

    /// Tier -> models: phase rules, preferred provider, profile overrides, availability
    /// and quota (first healthy provider at the same tier). Returns the tier used.
    /// Quem executa a unidade do próprio lead (playbook `direct`): o ranking do lead da
    /// página "IAs", na ordem, sem modelos em descanso, provedores bloqueados ou agentes
    /// que já falharam nesta execução. A via (CLI ou API) é a do primeiro utilizável;
    /// `flip` (depois de uma falha de infraestrutura) troca de via quando dá. Os modelos
    /// da Configuração (`config.json`) só entram quando o ranking não tem nenhum utilizável.
    fn select_lead(&self, ctx: &RunCtx, tier: Tier, flip: bool) -> Result<(Selection, Tier), String> {
        let hub = &self.inner.hub;
        let available = hub.available();
        let now = Utc::now();
        let usable = |m: &ModelRef| -> bool {
            if !available.contains(&m.provider) || ctx.pb.is_disabled(&m.provider) {
                return false;
            }
            if is_cli_provider(&m.provider) {
                !lock(&ctx.failed_lead).contains(&m.label())
                    && self.inner.quota.model_available(m)
                    && self.inner.quota.read(|q| q.state(&m.provider, &ctx.policy, now)) != QuotaState::Blocked
            } else {
                !self.inner.quota.model_resting(m)
            }
        };
        let build = |chain: &[ModelRef]| {
            let mut cli: Vec<(ModelRef, Arc<dyn AgentCli>)> = Vec::new();
            let mut api: Vec<(ModelRef, Arc<dyn Llm>)> = Vec::new();
            let mut first_cli: Option<bool> = None;
            for m in chain.iter().filter(|m| usable(m)) {
                if is_cli_provider(&m.provider) {
                    if let Some(a) = hub.agent(&m.provider).filter(|a| a.installed()) {
                        first_cli.get_or_insert(true);
                        cli.push((m.clone(), a));
                    }
                } else if let Some(l) = hub.llm(m) {
                    first_cli.get_or_insert(false);
                    api.push((m.clone(), l));
                }
            }
            (cli, api, first_cli)
        };
        let (mut cli, mut api, mut first_cli) = build(&ctx.pb.lead);
        if first_cli.is_none() {
            (cli, api, first_cli) = build(&ctx.lead_chain);
        }
        let Some(mut use_cli) = first_cli else {
            return Err("Nenhum modelo do lead está disponível (todos em descanso, sem cota ou desligados).".to_string());
        };
        if flip && (if use_cli { !api.is_empty() } else { !cli.is_empty() }) {
            use_cli = !use_cli;
        }
        Ok((if use_cli { Selection::Cli(cli) } else { Selection::Api(api) }, tier))
    }

    async fn select_models(&self, ctx: &RunCtx, unit: &UnitSpec, tier: Tier, flip: bool) -> Result<(Selection, Tier), String> {
        let hub = &self.inner.hub;
        let available = hub.available();
        if unit.phase == LEAD_PHASE {
            return self.select_lead(ctx, tier, flip);
        }

        let now = Utc::now();
        let quota_pct = self.inner.quota.read(|q| q.snapshot(now));
        let budget_low = lock(&ctx.env.budget).state() != BudgetState::Healthy;
        let rule = match_rule(
            &unit.rules,
            &RuleContext { tags: unit.tags.clone(), budget_low, quota_pct, critical: ctx.policy.critical_threshold },
        );
        let mut tier = tier;
        let mut front = unit.provider.clone();
        if let Some(r) = &rule {
            if let Some(t) = r.apply.tier {
                tier = t;
            }
            if r.apply.provider.is_some() {
                front.clone_from(&r.apply.provider);
            }
        }
        let route = ctx.pb.kind_route(unit.kind.as_str()).cloned().unwrap_or_default();
        if let Some(min) = route.min_tier
            && tier < min
        {
            tier = min;
        }
        if unit.is_risky() && tier == Tier::Cheap {
            tier = Tier::Standard;
        }
        let mut order: Vec<String> =
            ctx.pb.provider_order_for(unit.kind.as_str()).into_iter().filter(|p| available.contains(p)).collect();
        if let Some(p) = front
            && let Some(pos) = order.iter().position(|x| *x == p)
        {
            let item = order.remove(pos);
            order.insert(0, item);
        }
        let adjust = |mut m: ModelRef| -> ModelRef {
            if unit.effort.is_some() {
                m.effort.clone_from(&unit.effort);
            }
            if let Some(r) = &rule {
                let hinted = r.provider_hint.as_deref() == Some(m.provider.as_str());
                if hinted && let Some(model) = &r.apply.model {
                    m.model.clone_from(model);
                }
                if (hinted || r.provider_hint.is_none()) && r.apply.effort.is_some() {
                    m.effort.clone_from(&r.apply.effort);
                }
            }
            m
        };
        let profile = ctx.profile.as_str();
        let cli: Vec<(ModelRef, Arc<dyn AgentCli>)> = order
            .iter()
            .filter(|p| is_cli_provider(p))
            .filter_map(|p| {
                let agent = hub.agent(p)?;
                if !agent.installed() {
                    return None;
                }
                Some((adjust(ctx.pb.resolve(tier, p, profile)?), agent))
            })
            .collect();
        // Modelo do tier pedido em cada provedor e, como reserva, os dos tiers vizinhos:
        // um 503 ("high demand") num modelo passa para outro em vez de derrubar o worker.
        let mut tiers = vec![tier];
        tiers.extend(tier.up());
        if tier_down(tier) != tier {
            tiers.push(tier_down(tier));
        }
        let mut api: Vec<(ModelRef, Arc<dyn Llm>)> = Vec::new();
        for t in &tiers {
            for p in order.iter().filter(|p| !is_cli_provider(p)) {
                let Some(m) = ctx.pb.resolve(*t, p, profile).map(&adjust) else { continue };
                if api.iter().any(|(x, _)| x.provider == m.provider && x.model == m.model) || self.inner.quota.model_resting(&m) {
                    continue;
                }
                if let Some(llm) = hub.llm(&m) {
                    api.push((m, llm));
                }
            }
        }
        let cli: Vec<(ModelRef, Arc<dyn AgentCli>)> =
            cli.into_iter().filter(|(m, _)| self.inner.quota.model_available(m)).collect();
        let cli = self.with_caps(cli, &unit.needs, &unit.id);
        let api = self.with_caps(api, &unit.needs, &unit.id);
        let (cli, cli_low) = self.order_by_quota(ctx, cli);
        let (api, api_low) = self.order_by_quota(ctx, api);
        if cli.is_empty() && api.is_empty() {
            return Err(format!(
                "Nenhum modelo disponível para o tier {} (provedores ativos: {}).",
                tier_name(tier),
                available.join(", ")
            ));
        }
        let wants_cli = route.prefer_cli.unwrap_or(unit.kind == UnitKind::Code);
        let mut use_cli = (wants_cli && !cli.is_empty()) || api.is_empty();
        if flip && (if use_cli { !api.is_empty() } else { !cli.is_empty() }) {
            use_cli = !use_cli;
        }
        let low = if use_cli { cli_low } else { api_low };
        if low && ctx.policy.on_both_critical == "ask" && !self.confirm_low_quota(ctx).await {
            return Err("A cota está baixa em todos os provedores e você preferiu não continuar.".to_string());
        }
        let selection = if use_cli { Selection::Cli(cli) } else { Selection::Api(api) };
        Ok((selection, tier))
    }

    /// Mantém só os modelos com as capacidades exigidas pela unidade (banco de modelos).
    /// Se nenhum tiver, segue com a lista inteira e avisa, em vez de travar a unidade.
    fn with_caps<T>(&self, list: Vec<(ModelRef, T)>, needs: &[String], unit: &str) -> Vec<(ModelRef, T)> {
        if needs.is_empty() || list.is_empty() {
            return list;
        }
        let fits = |m: &ModelRef| needs.iter().all(|n| self.inner.quota.model_has(m, n));
        if !list.iter().any(|(m, _)| fits(m)) {
            tracing::info!("{unit}: nenhum modelo com {} no banco; usando a lista inteira", needs.join(", "));
            return list;
        }
        list.into_iter().filter(|(m, _)| fits(m)).collect()
    }

    /// Chosen candidate first, then the healthy ones after it, then the critical ones
    /// before it; blocked ones are dropped. Emits `ProviderSwitch` for passed-over ones.
    fn order_by_quota<T>(&self, ctx: &RunCtx, list: Vec<(ModelRef, T)>) -> (Vec<(ModelRef, T)>, bool) {
        if list.is_empty() {
            return (list, false);
        }
        let refs: Vec<ModelRef> = list.iter().map(|(m, _)| m.clone()).collect();
        let now = Utc::now();
        let (pick, blocked) = self.inner.quota.read(|q| {
            let blocked: Vec<bool> =
                refs.iter().map(|m| q.state(&m.provider, &ctx.policy, now) == QuotaState::Blocked).collect();
            (q.pick(&refs, &ctx.policy, now), blocked)
        });
        let Some(pick) = pick else {
            return (Vec::new(), false);
        };
        let chosen_provider = refs[pick.chosen].provider.clone();
        for (from, pct) in &pick.passed_over {
            ctx.env.switch_provider(from, &chosen_provider, worker::switch_reason(from, &chosen_provider, *pct));
        }
        let mut first = Vec::with_capacity(list.len());
        let mut after = Vec::new();
        let mut before = Vec::new();
        for (i, item) in list.into_iter().enumerate() {
            if i == pick.chosen {
                first.push(item);
            } else if !blocked[i] {
                if i > pick.chosen {
                    after.push(item);
                } else {
                    before.push(item);
                }
            }
        }
        first.extend(after);
        first.extend(before);
        (first, pick.all_low)
    }

    async fn confirm_low_quota(&self, ctx: &RunCtx) -> bool {
        let mut answer = ctx.low_quota_ok.lock().await;
        if let Some(a) = *answer {
            return a;
        }
        let question = format!(
            "Todos os provedores estão com a cota acima de {:.0}%. Continuar mesmo assim?",
            ctx.policy.critical_threshold
        );
        let yes = self.inner.confirmer.ask(&question, &ctx.env.cancel).await;
        *answer = Some(yes);
        yes
    }

    /// The phase gate, judged by a standard-tier model of another provider (then the lead).
    async fn check_gate(&self, ctx: &RunCtx, unit: &UnitSpec, criterion: &str, run: &WorkerRun) -> (GateReply, String) {
        let available = self.inner.hub.available();
        let worker_provider = run.model.provider.as_str();
        let mut chain: Vec<ModelRef> = if ctx.pb.review.is_empty() {
            ctx.pb
                .provider_order()
                .iter()
                .filter(|p| !is_cli_provider(p) && p.as_str() != worker_provider && available.contains(p))
                .filter_map(|p| ctx.pb.resolve(Tier::Standard, p, &ctx.profile))
                .collect()
        } else {
            // Ranking da página "IAs": outro provedor primeiro (uma segunda opinião de
            // outra família de modelo), o mesmo provedor do worker por último.
            let usable = |m: &&ModelRef| available.contains(&m.provider);
            let (other, same): (Vec<&ModelRef>, Vec<&ModelRef>) =
                ctx.pb.review.iter().filter(usable).partition(|m| m.provider != worker_provider);
            other.into_iter().chain(same).cloned().collect()
        };
        chain.extend(ctx.lead_chain.iter().cloned());
        let mut chain = dedup(chain);
        if unit.kind == UnitKind::Code {
            // Conferir código: quem o banco diz que revisa código vai na frente.
            chain.sort_by_key(|m| !self.inner.quota.model_has(m, crate::models_db::CAP_CODE_REVIEW));
        }
        let req = ChatRequest {
            system: gate::gate_system(),
            messages: vec![Message::user(gate::gate_user(criterion, &unit.brief, &run.outcome))],
            temperature: Some(0.1),
            max_tokens: Some(512),
            json: true,
            thinking: None,
        };
        match self.call_chain(&chain, &req, None, Some(ctx), &ctx.env.cancel).await {
            Ok((resp, model)) => match gate::parse_gate(&resp.text) {
                Some(reply) => (reply, model.label()),
                None => (
                    GateReply { verdict: Verdict::Ok, note: "Veredito ilegível; aceito sem revisão.".to_string() },
                    model.label(),
                ),
            },
            Err(e) => (
                GateReply {
                    verdict: Verdict::Ok,
                    note: format!("Revisor indisponível ({}); aceito sem revisão.", clip(&e.to_string(), 120)),
                },
                String::new(),
            ),
        }
    }
}

/// Resposta imediata específica (fallback quando a triagem não escreve a frase própria).
fn ack_text(request: &str) -> String {
    let titulo = short_title(request);
    if titulo == "Tarefa" {
        "Certo, vou executar e confirmar isso agora; já te retorno com o resultado.".to_string()
    } else {
        format!("Certo — vou começar agora: {titulo}. Assim que executar e confirmar, te retorno.")
    }
}

#[derive(Debug, Clone)]
struct ScopeAssessment {
    scope: String,
    verify_how: String,
    capable: bool,
    missing_capability: String,
    module_scope: String,
}

impl ScopeAssessment {
    fn default_for(request: &str) -> Self {
        Self {
            scope: request.trim().to_string(),
            verify_how: "Confirmar o resultado com evidência real (saída de comando ou screenshot se envolver tela/navegador).".into(),
            capable: true,
            missing_capability: String::new(),
            module_scope: "module".into(),
        }
    }
}

fn parse_scope(text: &str) -> Option<ScopeAssessment> {
    let v = jsonx::extract_object(text)?;
    let scope = jsonx::str_field(&v, "scope").trim().to_string();
    let verify_how = jsonx::str_field(&v, "verify_how").trim().to_string();
    if scope.is_empty() && verify_how.is_empty() {
        return None;
    }
    let capable = v.get("capable").and_then(Value::as_bool).unwrap_or(true);
    let missing_capability = jsonx::str_field(&v, "missing_capability").trim().to_string();
    let module_scope = match jsonx::str_field(&v, "module_scope").trim().to_lowercase().as_str() {
        "native" | "nativo" | "rust" => "native".to_string(),
        _ => "module".to_string(),
    };
    Some(ScopeAssessment { scope, verify_how, capable, missing_capability, module_scope })
}

#[derive(Debug, Clone)]
struct VerifyOutcome {
    verified: bool,
    diagnosis: String,
    redefined_scope: String,
    needs_module: String,
}

fn parse_verify(text: &str) -> Option<VerifyOutcome> {
    let v = jsonx::extract_object(text)?;
    let verified = v.get("verified")?.as_bool()?;
    Some(VerifyOutcome {
        verified,
        diagnosis: jsonx::str_field(&v, "diagnosis").trim().to_string(),
        redefined_scope: jsonx::str_field(&v, "redefined_scope").trim().to_string(),
        needs_module: jsonx::str_field(&v, "needs_module").trim().to_string(),
    })
}

/// Detecta respostas de `chat` (0 ferramentas executadas) que mentem/alucinam ter realizado uma ação real no PC.
pub(crate) fn claims_unverified_action(reply: &str) -> bool {
    let low = reply.to_lowercase();
    const FAKE_CLAIMS: &[&str] = &[
        "tirei o print",
        "tirei um print",
        "captura está na sua tela",
        "captura esta na sua tela",
        "confirmei que o player",
        "confirmei visualmente",
        "verifiquei na tela",
        "já cliquei",
        "ja cliquei",
        "cliquei no botão",
        "cliquei no botao",
        "editei o arquivo",
        "compilei o projeto",
        "atualizei o código",
        "atualizei o codigo",
        "instalei o pacote",
        "criei o módulo",
        "criei o modulo",
        "os pixels não mentem",
        "os pixels nao mentem",
    ];
    FAKE_CLAIMS.iter().any(|p| low.contains(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claims_unverified_action_detects_lies_and_allows_normal_chat() {
        assert!(claims_unverified_action("Tirei o print e confirmei que o player carregou corretamente."));
        assert!(claims_unverified_action("A captura está na sua tela, os pixels não mentem."));
        assert!(claims_unverified_action("Já cliquei no botão de play e editei o arquivo."));
        assert!(!claims_unverified_action("2 + 2 é 4."));
        assert!(!claims_unverified_action("Entendido, nas próximas tarefas vou tirar print para confirmar."));
    }

    #[test]
    fn parses_scope_and_verify_json() {
        let s = parse_scope(r#"{"scope":"Abrir vídeo e tocar","verify_how":"Tirar screenshot","capable":false,"missing_capability":"controle de navegador"}"#).unwrap();
        assert!(!s.capable);
        assert_eq!(s.missing_capability, "controle de navegador");
        let v = parse_verify(r#"{"verified":false,"diagnosis":"Player pausado","redefined_scope":"Clicar no play e tirar novo print","needs_module":""}"#).unwrap();
        assert!(!v.verified);
        assert_eq!(v.diagnosis, "Player pausado");
    }

    #[test]
    fn triage_json() {
        let t = parse_triage(r#"{"kind":"Action","reply":"Abrindo.","action":"open_app","action_params":{"target":"spotify"},"emotion":"feliz"}"#).unwrap();
        assert_eq!(t.kind, TurnKind::Action);
        assert_eq!(t.action.as_deref(), Some("open_app"));
        assert_eq!(t.params["target"], "spotify");
        assert_eq!(t.emotion.as_deref(), Some("feliz"));
        let t = parse_triage(r#"{"kind":"chat","reply":"Oi!","action":"none","action_params":null}"#).unwrap();
        assert_eq!((t.kind, t.action), (TurnKind::Chat, None));
        assert!(parse_triage(r#"{"kind":"outro"}"#).is_none());
    }

    #[test]
    fn chains_dedup_and_cfg_view() {
        let mut cfg = Config::default();
        cfg.model_config.brain = ModelRef::new("gemini", "gemini-4-hydrogen");
        cfg.model_config.fallbacks = vec![ModelRef::new("groq", "x"), ModelRef::new("", "")];
        let v = cfg_view(&cfg);
        assert_eq!(v.brain_chain.len(), 2);
        assert!(v.fast.is_none());
        let d = dedup(vec![ModelRef::new("a", "m"), ModelRef::new("a", "m"), ModelRef::new("b", "m")]);
        assert_eq!(d.len(), 2);
        assert!(new_run_id().len() > 16);
    }

    #[test]
    fn check_files_confirms_cited_files_on_disk() {
        let started = std::time::SystemTime::now() - std::time::Duration::from_secs(5);
        let dir = std::env::temp_dir().join(format!("sage chk {}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let pdf = dir.join("mural final.pdf");
        std::fs::write(&pdf, b"12345").unwrap();
        let text = format!(
            "Pronto — gerei o [mural](file:///{}) e conferi. Também {}.",
            pdf.display().to_string().replace(' ', "%20"),
            dir.join("nao-existe.png").display()
        );
        let lines = check_files(&text, started);
        assert!(lines.iter().any(|l| l.contains("mural final.pdf existe, 5 bytes") && l.contains("durante esta tarefa")), "{lines:?}");
        assert!(lines.iter().any(|l| l.contains("nao-existe.png NÃO existe")), "{lines:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Título curto de uma tarefa quando o lead não deu um: as primeiras palavras do pedido,
/// sem "eu preciso que você", "por favor" e afins.
pub fn short_title(request: &str) -> String {
    const FILLER: &[&str] = &[
        "eu", "preciso", "quero", "que", "você", "voce", "tu", "por", "favor", "faz", "fazendo", "olha", "só",
        "seiji", "sage", "ai", "aí", "então", "agora", "pra", "mim", "me", "na", "verdade", "cara", "e",
    ];
    let words: Vec<&str> = request
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | '.' | '!' | '?' | ';' | ':'))
        .filter(|w| !w.is_empty())
        .collect();
    let start = words.iter().position(|w| !FILLER.contains(&w.to_lowercase().as_str())).unwrap_or(0);
    let picked: Vec<&str> = words.iter().skip(start).take(6).copied().collect();
    let mut t = picked.join(" ");
    if let Some(c) = t.chars().next() {
        t = c.to_uppercase().collect::<String>() + &t[c.len_utf8()..];
    }
    if t.is_empty() { "Tarefa".to_string() } else { clip(&t, 60) }
}

#[cfg(test)]
mod title_tests {
    use super::short_title;

    #[test]
    fn short_title_drops_filler_and_keeps_it_short() {
        assert_eq!(short_title("eu preciso que tu instale o freecad para mim faz o download"), "Instale o freecad para mim faz");
        assert_eq!(short_title("   "), "Tarefa");
    }
}
