//! Painel de tarefas: o que o cérebro está fazendo agora e o controle sobre cada tarefa.
//!
//! Princípios (pesquisa de UX de agentes, ver docs/ui/TASK_PANEL.md):
//! - Visão geral primeiro: contadores de "em execução / na fila / concluídas", custo e
//!   tokens da sessão no topo; as tarefas ativas sempre no alto e abertas.
//! - Estado legível sem depender de cor: cada estado tem ícone, rótulo e cor.
//! - Progresso real: workers concluídos de N, fase atual ("Planejando", "Executando 2
//!   workers", "Sintetizando") e tempo correndo.
//! - Controle por tarefa, não só "parar tudo": cancelar (com confirmação em dois cliques),
//!   repetir, copiar o resultado, abrir o relatório e dispensar.
//! - Intervenção rápida: um pedido de confirmação do cérebro aparece no topo do painel.
//! - Detalhe sob demanda: raciocínio do lead, brief, ferramentas e veredito de cada worker
//!   ficam em acordeões.

use crate::theme::{self, Kind, Palette, RowStatus};
use egui::{Align, Color32, CornerRadius, Layout, Margin, RichText, Stroke};
use sage_core::{SageEvent, WorkerStatus};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// Estado de uma tarefa no painel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TaskState {
    Queued,
    Running,
    Cancelling,
    Completed,
    Partial,
    Stopped,
    Failed,
}

impl TaskState {
    pub fn active(self) -> bool {
        matches!(self, Self::Queued | Self::Running | Self::Cancelling)
    }

    fn from_report(status: &str) -> Self {
        match status {
            "partial" => Self::Partial,
            "stopped" => Self::Stopped,
            "failed" => Self::Failed,
            _ => Self::Completed,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Queued => "Na fila",
            Self::Running => "Executando",
            Self::Cancelling => "Cancelando…",
            Self::Completed => "Concluída",
            Self::Partial => "Parcial",
            Self::Stopped => "Interrompida",
            Self::Failed => "Falhou",
        }
    }

    pub fn color(self, p: &Palette) -> Color32 {
        match self {
            Self::Queued => p.subtle,
            Self::Running => p.accent,
            Self::Cancelling | Self::Partial | Self::Stopped => p.warn,
            Self::Completed => p.ok,
            Self::Failed => p.err,
        }
    }

    fn row(self) -> RowStatus {
        match self {
            Self::Queued => RowStatus::None,
            Self::Running | Self::Cancelling => RowStatus::Busy,
            Self::Completed => RowStatus::Ok,
            Self::Partial | Self::Stopped => RowStatus::Warn,
            Self::Failed => RowStatus::Err,
        }
    }
}

#[derive(Default)]
pub struct WorkerCard {
    pub role: String,
    pub model: String,
    pub tier: String,
    pub brief: String,
    pub status: Option<WorkerStatus>,
    pub summary: String,
    pub tokens: u64,
    pub cost: Option<f64>,
    pub tools: Vec<(bool, String)>,
    pub gate: Option<(String, String)>,
    pub live: String,
    pub started: Option<Instant>,
    pub secs: Option<u64>,
}

pub struct TaskCard {
    pub run_id: String,
    pub title: String,
    pub request: String,
    pub playbook: String,
    pub why: String,
    pub when: String,
    pub state: TaskState,
    pub queued_at: Instant,
    pub started: Option<Instant>,
    pub elapsed: Option<u64>,
    pub units: usize,
    pub planned: bool,
    pub workers: BTreeMap<String, WorkerCard>,
    /// Raciocínio ao vivo do lead nesta tarefa.
    pub live: String,
    pub summary: String,
    pub tokens: u64,
    pub cost: Option<f64>,
    pub report_path: String,
}

impl TaskCard {
    fn new(run_id: String, title: String, request: String) -> Self {
        Self {
            run_id,
            title: if title.trim().is_empty() { task_title(&request) } else { title },
            request,
            playbook: String::new(),
            why: String::new(),
            when: chrono::Local::now().format("%H:%M").to_string(),
            state: TaskState::Queued,
            queued_at: Instant::now(),
            started: None,
            elapsed: None,
            units: 0,
            planned: false,
            workers: BTreeMap::new(),
            live: String::new(),
            summary: String::new(),
            tokens: 0,
            cost: None,
            report_path: String::new(),
        }
    }

    fn done_workers(&self) -> usize {
        self.workers.values().filter(|w| w.status.is_some()).count()
    }

    fn running_workers(&self) -> usize {
        self.workers.values().filter(|w| w.status.is_none()).count()
    }

    fn failed_workers(&self) -> usize {
        self.workers
            .values()
            .filter(|w| matches!(w.status, Some(WorkerStatus::Failed | WorkerStatus::Blocked)))
            .count()
    }

    /// Fase atual, derivada dos eventos desta tarefa (vale com várias tarefas ao mesmo tempo).
    fn phase(&self) -> String {
        match self.state {
            TaskState::Queued => "Na fila: já há 3 tarefas rodando; começa quando uma terminar".into(),
            TaskState::Cancelling => "Parando os workers…".into(),
            TaskState::Running if !self.planned => "Definindo escopo e montando o plano…".into(),
            TaskState::Running => {
                let running = self.running_workers();
                if running > 0 {
                    let names: Vec<String> = self
                        .workers
                        .iter()
                        .filter(|(_, w)| w.status.is_none())
                        .map(|(id, w)| worker_title(id, &w.role))
                        .take(2)
                        .collect();
                    let s = if running == 1 { "worker" } else { "workers" };
                    format!("Executando {running} {s}: {}", names.join(", "))
                } else if self.workers.is_empty() {
                    "O lead está resolvendo sozinho…".into()
                } else {
                    "Conferindo e sintetizando a resposta…".into()
                }
            }
            _ => String::new(),
        }
    }

    fn secs(&self) -> u64 {
        self.elapsed.unwrap_or_else(|| self.started.map_or(0, |s| s.elapsed().as_secs()))
    }

    fn progress(&self) -> Option<f32> {
        let total = self.units.max(self.workers.len());
        (total > 0).then(|| self.done_workers() as f32 / total as f32)
    }
}

/// O que o painel pede ao app.
pub enum TaskAction {
    Cancel(String),
    CancelAll,
    /// Repetir: o pedido original vai de novo para o cérebro.
    Retry(String),
    Confirm(bool),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    Active,
    Finished,
    All,
}

pub struct TaskBoard {
    pub tasks: Vec<TaskCard>,
    filter: Filter,
    search: String,
    /// Tarefa com "cancelar" clicado uma vez (o segundo clique em até 4 s confirma).
    arm_cancel: Option<(String, Instant)>,
    arm_cancel_all: Option<Instant>,
    copied: Option<(String, Instant)>,
}

const ARM_SECS: u64 = 4;
const LIVE_MAX: usize = 6000;

impl Default for TaskBoard {
    fn default() -> Self {
        Self { tasks: Vec::new(), filter: Filter::Active, search: String::new(), arm_cancel: None, arm_cancel_all: None, copied: None }
    }
}

fn push_live(buf: &mut String, text: &str) {
    buf.push_str(text);
    if buf.len() > LIVE_MAX {
        let cut = buf.len() - LIVE_MAX;
        let cut = (cut..buf.len()).find(|i| buf.is_char_boundary(*i)).unwrap_or(0);
        buf.drain(..cut);
    }
}

impl TaskBoard {
    pub fn active_count(&self) -> usize {
        self.tasks.iter().filter(|t| t.state.active()).count()
    }

    fn get(&mut self, run_id: &str) -> Option<&mut TaskCard> {
        if run_id.is_empty() {
            return None;
        }
        self.tasks.iter_mut().rev().find(|t| t.run_id == run_id)
    }

    /// Marca a tarefa como "cancelando" assim que o pedido sai (resposta imediata na UI).
    pub fn mark_cancelling(&mut self, run_id: Option<&str>) {
        for t in self.tasks.iter_mut().filter(|t| t.state.active()) {
            if run_id.is_none_or(|id| id == t.run_id) {
                t.state = TaskState::Cancelling;
            }
        }
    }

    /// Aplica um evento do cérebro. Devolve `false` para um `Stream` que não é de nenhuma
    /// tarefa (o chat cuida dele).
    pub fn apply(&mut self, ev: &SageEvent) -> bool {
        match ev {
            SageEvent::TaskQueued { run_id, title, request } => {
                if self.get(run_id).is_none() {
                    self.tasks.push(TaskCard::new(run_id.clone(), title.clone(), request.clone()));
                }
            }
            SageEvent::TaskStarted { run_id } => {
                if let Some(t) = self.get(run_id)
                    && t.state == TaskState::Queued
                {
                    t.state = TaskState::Running;
                    t.started = Some(Instant::now());
                }
            }
            SageEvent::PlanReady { run_id, title, playbook, why, units } => {
                if self.get(run_id).is_none() {
                    // Execução sem `TaskQueued` (versões antigas do cérebro, testes).
                    self.tasks.push(TaskCard::new(run_id.clone(), title.clone(), String::new()));
                }
                if let Some(t) = self.get(run_id) {
                    if !title.trim().is_empty() {
                        t.title.clone_from(title);
                    }
                    t.playbook.clone_from(playbook);
                    t.why.clone_from(why);
                    t.units = units.len();
                    t.planned = true;
                    if t.state == TaskState::Queued {
                        t.state = TaskState::Running;
                    }
                    t.started.get_or_insert_with(Instant::now);
                }
            }
            SageEvent::WorkerStart { run_id, worker, role, model, tier, brief } => {
                if let Some(t) = self.get(run_id) {
                    t.workers.insert(
                        worker.clone(),
                        WorkerCard {
                            role: role.clone(),
                            model: model.clone(),
                            tier: format!("{tier:?}").to_lowercase(),
                            brief: brief.clone(),
                            started: Some(Instant::now()),
                            ..Default::default()
                        },
                    );
                }
            }
            SageEvent::WorkerTool { run_id, worker, tool, ok, .. } => {
                if let Some(w) = self.get(run_id).and_then(|t| t.workers.get_mut(worker)) {
                    w.tools.push((*ok, tool.clone()));
                }
            }
            SageEvent::WorkerEnd { run_id, worker, status, summary, usage } => {
                if let Some(t) = self.get(run_id) {
                    t.tokens += usage.total();
                    if let Some(c) = usage.cost_usd {
                        *t.cost.get_or_insert(0.0) += c;
                    }
                    if let Some(w) = t.workers.get_mut(worker) {
                        w.status = Some(*status);
                        w.summary.clone_from(summary);
                        w.tokens = usage.total();
                        w.cost = usage.cost_usd;
                        w.secs = w.started.map(|s| s.elapsed().as_secs());
                    }
                }
            }
            SageEvent::Gate { run_id, worker, verdict, note } => {
                if let Some(w) = self.get(run_id).and_then(|t| t.workers.get_mut(worker)) {
                    w.gate = Some((verdict.clone(), note.clone()));
                }
            }
            SageEvent::RunReport { run_id, summary, usage, path, status } => {
                if let Some(t) = self.get(run_id) {
                    let cancelled = t.state == TaskState::Cancelling;
                    t.elapsed = Some(t.started.unwrap_or(t.queued_at).elapsed().as_secs());
                    t.state = if cancelled && status.is_empty() { TaskState::Stopped } else { TaskState::from_report(status) };
                    t.summary.clone_from(summary);
                    t.tokens = t.tokens.max(usage.total());
                    if usage.cost_usd.is_some() {
                        t.cost = usage.cost_usd;
                    }
                    t.report_path.clone_from(path);
                }
            }
            SageEvent::Stream { source, text, run_id, .. } => {
                let Some(t) = self.get(run_id) else { return false };
                match t.workers.get_mut(source) {
                    Some(w) => push_live(&mut w.live, text),
                    None => push_live(&mut t.live, text),
                }
            }
            _ => {}
        }
        true
    }

    // ------------------------------------------------------------------ desenho

    /// Painel lateral (ao lado da Conversa): compacto, ativas abertas, concluídas em lista.
    pub fn side_panel(&mut self, ui: &mut egui::Ui, confirm: Option<&str>, chat_live: Option<&str>) -> Vec<TaskAction> {
        let p = theme::palette(ui);
        let mut out = Vec::new();
        self.header(ui, &p, &mut out, false);
        ui.add_space(8.0);
        egui::ScrollArea::vertical().id_salt("tasks-side").auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            if let Some(q) = confirm {
                confirm_card(ui, &p, q, &mut out);
            }
            if self.tasks.is_empty() {
                empty_state(ui, &p);
            }
            let active: Vec<usize> = (0..self.tasks.len()).rev().filter(|i| self.tasks[*i].state.active()).collect();
            for i in active {
                self.active_card(ui, &p, i, false, &mut out);
            }
            if let Some(text) = chat_live.filter(|t| !t.trim().is_empty()) {
                theme::disclosure(ui, egui::Id::unique("live-chat"), false, RowStatus::Busy, "Pensando…", "conversa", false, |ui| {
                    live_box(ui, &p, text, 900);
                });
            }
            let finished: Vec<usize> = (0..self.tasks.len()).rev().filter(|i| !self.tasks[*i].state.active()).collect();
            if !finished.is_empty() {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    theme::overline(ui, "Concluídas");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if theme::chip_button(ui, Kind::Ghost, "Limpar").on_hover_text("Tira as concluídas do painel (o relatório fica em Tarefas › Histórico)").clicked() {
                            self.tasks.retain(|t| t.state.active());
                        }
                    });
                });
                for i in finished.into_iter().take(12) {
                    if i < self.tasks.len() {
                        self.finished_row(ui, &p, i, &mut out);
                    }
                }
            }
        });
        out
    }

    /// Página "Tarefas": visão geral, filtros, busca e cartões largos.
    pub fn page(&mut self, ui: &mut egui::Ui, confirm: Option<&str>) -> Vec<TaskAction> {
        let p = theme::palette(ui);
        let mut out = Vec::new();
        self.stats(ui, &p);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let n_active = self.active_count();
            let n_done = self.tasks.len() - n_active;
            let a = format!("Ativas ({n_active})");
            let d = format!("Concluídas ({n_done})");
            let t = format!("Todas ({})", self.tasks.len());
            theme::segmented(ui, "task-filter", &mut self.filter, &[(Filter::Active, &a), (Filter::Finished, &d), (Filter::All, &t)]);
            ui.add_space(8.0);
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Buscar tarefa…").desired_width(220.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.cancel_all_button(ui, &mut out);
            });
        });
        ui.add_space(10.0);
        if let Some(q) = confirm {
            confirm_card(ui, &p, q, &mut out);
            ui.add_space(6.0);
        }
        let needle = self.search.trim().to_lowercase();
        let shown: Vec<usize> = (0..self.tasks.len())
            .rev()
            .filter(|i| {
                let t = &self.tasks[*i];
                let f = match self.filter {
                    Filter::Active => t.state.active(),
                    Filter::Finished => !t.state.active(),
                    Filter::All => true,
                };
                f && (needle.is_empty()
                    || t.title.to_lowercase().contains(&needle)
                    || t.request.to_lowercase().contains(&needle)
                    || t.playbook.to_lowercase().contains(&needle))
            })
            .collect();
        if shown.is_empty() {
            ui.add_space(16.0);
            ui.vertical_centered(|ui| {
                let msg = match self.filter {
                    Filter::Active if self.tasks.is_empty() => "Nenhuma tarefa nesta sessão.",
                    Filter::Active => "Nada rodando agora.",
                    _ => "Nenhuma tarefa encontrada.",
                };
                ui.label(RichText::new(msg).size(14.0).color(p.muted));
                ui.label(RichText::new("Pedidos grandes na Conversa viram tarefas divididas entre workers.").size(12.5).color(p.subtle));
            });
        }
        for i in shown {
            if i >= self.tasks.len() {
                break;
            }
            if self.tasks[i].state.active() {
                self.active_card(ui, &p, i, true, &mut out);
            } else {
                self.finished_row(ui, &p, i, &mut out);
            }
        }
        out
    }

    fn header(&mut self, ui: &mut egui::Ui, p: &Palette, out: &mut Vec<TaskAction>, _wide: bool) {
        ui.horizontal(|ui| {
            ui.label(theme::bold("Tarefas").size(14.0).color(p.text));
            let running = self.tasks.iter().filter(|t| matches!(t.state, TaskState::Running | TaskState::Cancelling)).count();
            let queued = self.tasks.iter().filter(|t| t.state == TaskState::Queued).count();
            if running > 0 {
                count_chip(ui, p, p.accent, &format!("{running} rodando"));
            }
            if queued > 0 {
                count_chip(ui, p, p.subtle, &format!("{queued} na fila"));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.cancel_all_button(ui, out);
            });
        });
    }

    fn cancel_all_button(&mut self, ui: &mut egui::Ui, out: &mut Vec<TaskAction>) {
        if self.active_count() < 2 {
            self.arm_cancel_all = None;
            return;
        }
        let armed = self.arm_cancel_all.is_some_and(|t| t.elapsed() < Duration::from_secs(ARM_SECS));
        let (kind, label) = if armed { (Kind::Danger, "Confirmar: parar todas") } else { (Kind::Ghost, "Parar todas") };
        if theme::chip_button(ui, kind, label).on_hover_text("Cancela todas as tarefas ativas (clique duas vezes)").clicked() {
            if armed {
                self.arm_cancel_all = None;
                self.mark_cancelling(None);
                out.push(TaskAction::CancelAll);
            } else {
                self.arm_cancel_all = Some(Instant::now());
            }
        }
        if armed {
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
    }

    fn stats(&self, ui: &mut egui::Ui, p: &Palette) {
        let running = self.tasks.iter().filter(|t| matches!(t.state, TaskState::Running | TaskState::Cancelling)).count();
        let queued = self.tasks.iter().filter(|t| t.state == TaskState::Queued).count();
        let done = self.tasks.iter().filter(|t| t.state == TaskState::Completed).count();
        let issues = self.tasks.iter().filter(|t| matches!(t.state, TaskState::Partial | TaskState::Failed | TaskState::Stopped)).count();
        let tokens: u64 = self.tasks.iter().map(|t| t.tokens).sum();
        let cost: f64 = self.tasks.iter().filter_map(|t| t.cost).sum();
        let tiles = [
            ("Em execução", running.to_string(), p.accent),
            ("Na fila", queued.to_string(), p.subtle),
            ("Concluídas", done.to_string(), p.ok),
            ("Com problema", issues.to_string(), if issues > 0 { p.warn } else { p.subtle }),
            ("Tokens", fmt_int(tokens), p.muted),
            ("Custo informado", if cost > 0.0 { format!("US$ {cost:.2}") } else { "—".into() }, p.muted),
        ];
        let w = ui.available_width() - 4.0;
        let cols = if w > 900.0 { 6 } else if w > 520.0 { 3 } else { 2 };
        let gap = 10.0;
        let tile_w = (w - gap * (cols as f32 - 1.0)) / cols as f32;
        egui::Grid::new("task-stats").spacing([gap, gap]).show(ui, |ui| {
            for (i, (label, value, color)) in tiles.iter().enumerate() {
                egui::Frame::new()
                    .fill(p.raised)
                    .stroke(Stroke::new(1.0, p.border))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_width((tile_w - 30.0).max(60.0));
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(RichText::new(*label).size(11.5).color(p.muted));
                            ui.label(theme::bold(value.as_str()).size(24.0).color(*color));
                        });
                    });
                if (i + 1) % cols == 0 {
                    ui.end_row();
                }
            }
        });
    }

    /// Cartão de uma tarefa ativa: estado, fase, progresso, workers e ações.
    fn active_card(&mut self, ui: &mut egui::Ui, p: &Palette, i: usize, wide: bool, out: &mut Vec<TaskAction>) {
        let armed = self
            .arm_cancel
            .as_ref()
            .is_some_and(|(id, at)| *id == self.tasks[i].run_id && at.elapsed() < Duration::from_secs(ARM_SECS));
        let t = &self.tasks[i];
        let color = t.state.color(p);
        let mut cancel_clicked = false;
        egui::Frame::new()
            .fill(p.raised)
            .stroke(Stroke::new(1.0, theme::mix(p.border, color, 0.35)))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin { left: 14, right: 12, top: 10, bottom: 10 })
            .shadow(theme::soft_shadow(p))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 4.0;
                // Linha 1: estado + título + tempo.
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    state_pill(ui, p, t.state);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let secs = if t.state == TaskState::Queued { t.queued_at.elapsed().as_secs() } else { t.secs() };
                        ui.label(RichText::new(fmt_secs(secs)).size(12.0).monospace().color(p.subtle))
                            .on_hover_text(format!("Pedida às {}", t.when));
                        ui.add(egui::Label::new(theme::bold(t.title.as_str()).size(13.5).color(p.text)).truncate())
                            .on_hover_text(if t.request.is_empty() { &t.title } else { &t.request });
                    });
                });
                // Linha 2: fase atual.
                ui.label(RichText::new(t.phase()).size(12.0).color(p.muted));
                if let Some(f) = t.progress() {
                    progress_bar(ui, p, f, color);
                }
                // Linha 3: metadados.
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if !t.playbook.is_empty() {
                        theme::badge(ui, p.accent, &t.playbook);
                    }
                    let total = t.units.max(t.workers.len());
                    if total > 0 {
                        meta(ui, p, &format!("{}/{} workers", t.done_workers(), total));
                    }
                    if t.failed_workers() > 0 {
                        meta_color(ui, p.err, &format!("{} com falha", t.failed_workers()));
                    }
                    if t.tokens > 0 {
                        meta(ui, p, &format!("{} tokens", fmt_int(t.tokens)));
                    }
                    if let Some(c) = t.cost {
                        meta(ui, p, &format!("US$ {c:.2}"));
                    }
                });
                if wide && !t.why.is_empty() {
                    ui.label(RichText::new(truncate(&t.why, 240)).size(12.0).italics().color(p.subtle));
                }
                if !t.workers.is_empty() {
                    ui.add_space(2.0);
                    for (id, w) in &t.workers {
                        worker_row(ui, p, &t.run_id, id, w, wide);
                    }
                }
                if !t.live.trim().is_empty() {
                    theme::disclosure(ui, egui::Id::unique(("task-live", &t.run_id)), wide && t.workers.is_empty(), RowStatus::None, "Raciocínio do lead", "ao vivo", false, |ui| {
                        live_box(ui, p, &t.live, if wide { 2400 } else { 900 });
                    });
                }
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let can_cancel = t.state != TaskState::Cancelling;
                    let (kind, label) = if armed { (Kind::Danger, "Confirmar cancelamento") } else { (Kind::Secondary, "Cancelar") };
                    let r = ui.add_enabled_ui(can_cancel, |ui| theme::chip_button(ui, kind, label)).inner;
                    let r = r.on_hover_text("Para esta tarefa e seus workers (clique duas vezes). As outras continuam.");
                    if r.clicked() {
                        cancel_clicked = true;
                    }
                    if armed {
                        ui.label(RichText::new("clique de novo para confirmar").size(11.5).color(p.warn));
                    }
                });
            });
        if cancel_clicked {
            let id = self.tasks[i].run_id.clone();
            if armed {
                self.arm_cancel = None;
                self.mark_cancelling(Some(&id));
                out.push(TaskAction::Cancel(id));
            } else {
                self.arm_cancel = Some((id, Instant::now()));
            }
        }
        if armed {
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
        // O relógio da tarefa anda sozinho.
        ui.ctx().request_repaint_after(Duration::from_secs(1));
    }

    /// Linha de uma tarefa concluída; abre o resultado, os workers e as ações.
    fn finished_row(&mut self, ui: &mut egui::Ui, p: &Palette, i: usize, out: &mut Vec<TaskAction>) {
        let mut dismiss = false;
        let mut copy: Option<String> = None;
        {
            let t = &self.tasks[i];
            let cost = t.cost.map(|c| format!(" · US$ {c:.2}")).unwrap_or_default();
            let meta_txt = format!("{} · {}{cost}", t.state.label(), fmt_secs(t.secs()));
            let copied = self.copied.as_ref().is_some_and(|(id, at)| *id == t.run_id && at.elapsed() < Duration::from_secs(2));
            theme::disclosure(ui, egui::Id::unique(("task-done", &t.run_id)), false, t.state.row(), &t.title, &meta_txt, true, |ui| {
                ui.indent(("task-done-body", &t.run_id), |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        state_pill(ui, p, t.state);
                        if !t.playbook.is_empty() {
                            theme::badge(ui, p.accent, &t.playbook);
                        }
                        meta(ui, p, &format!("{} workers", t.workers.len()));
                        if t.tokens > 0 {
                            meta(ui, p, &format!("{} tokens", fmt_int(t.tokens)));
                        }
                        meta(ui, p, &format!("às {}", t.when));
                    });
                    if !t.summary.trim().is_empty() {
                        ui.label(RichText::new(truncate(&t.summary, 420)).size(12.5).color(p.text));
                    }
                    for (id, w) in &t.workers {
                        worker_row(ui, p, &t.run_id, id, w, true);
                    }
                    if !t.live.trim().is_empty() {
                        theme::disclosure(ui, egui::Id::unique(("task-done-live", &t.run_id)), false, RowStatus::None, "Raciocínio do lead", "", false, |ui| {
                            live_box(ui, p, &t.live, 2400);
                        });
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if !t.request.trim().is_empty()
                            && theme::chip_button(ui, Kind::Primary, "Repetir").on_hover_text("Manda o mesmo pedido de novo para o cérebro").clicked()
                        {
                            out.push(TaskAction::Retry(t.request.clone()));
                        }
                        if !t.summary.trim().is_empty() && theme::chip_button(ui, Kind::Secondary, if copied { "Copiado" } else { "Copiar resumo" }).clicked() {
                            copy = Some(t.summary.clone());
                        }
                        if !t.report_path.is_empty() && theme::chip_button(ui, Kind::Secondary, "Abrir relatório").on_hover_text(&t.report_path).clicked() {
                            let _ = std::process::Command::new("explorer").arg(&t.report_path).spawn();
                        }
                        if theme::chip_button(ui, Kind::Ghost, "Dispensar").on_hover_text("Tira do painel").clicked() {
                            dismiss = true;
                        }
                    });
                    ui.add_space(4.0);
                });
            });
        }
        if let Some(text) = copy {
            ui.ctx().copy_text(text);
            self.copied = Some((self.tasks[i].run_id.clone(), Instant::now()));
        }
        if dismiss {
            self.tasks.remove(i);
        }
    }
}

// ------------------------------------------------------------------ peças

fn worker_row(ui: &mut egui::Ui, p: &Palette, run_id: &str, id: &str, w: &WorkerCard, wide: bool) {
    let status = match w.status {
        None => RowStatus::Busy,
        Some(WorkerStatus::Done) => RowStatus::Ok,
        Some(WorkerStatus::DoneWithConcerns | WorkerStatus::NeedsContext) => RowStatus::Warn,
        Some(_) => RowStatus::Err,
    };
    let model = short_model(&w.model);
    let secs = w.secs.unwrap_or_else(|| w.started.map_or(0, |s| s.elapsed().as_secs()));
    let title = worker_title(id, &w.role);
    let meta_txt = if wide { format!("{model} · {}", fmt_secs(secs)) } else { model.to_string() };
    theme::disclosure(ui, egui::Id::unique(("worker", run_id, id)), false, status, &title, &meta_txt, false, |ui| {
        ui.indent(("worker-body", run_id, id), |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(RichText::new(&w.model).size(11.5).monospace().color(p.subtle));
                if !w.tier.is_empty() {
                    meta(ui, p, &format!("tier {}", w.tier));
                }
                if let Some(s) = w.status {
                    meta_color(ui, worker_color(p, s), worker_label(s));
                }
                if w.tokens > 0 {
                    meta(ui, p, &format!("{} tokens", fmt_int(w.tokens)));
                }
                if let Some(c) = w.cost {
                    meta(ui, p, &format!("US$ {c:.4}"));
                }
            });
            if w.status.is_some() && !w.summary.is_empty() {
                ui.label(RichText::new(&w.summary).size(12.5).color(p.text));
            } else if !w.brief.is_empty() {
                ui.label(RichText::new(truncate(&w.brief, 320)).size(12.0).color(p.muted));
            }
            if let Some((verdict, note)) = &w.gate {
                ui.label(RichText::new(format!("Conferência: {verdict} {}", truncate(note, 200))).size(11.5).color(p.muted));
            }
            for (ok, t) in w.tools.iter().rev().take(6) {
                let c = if *ok { p.ok } else { p.err };
                let mark = if *ok { "✔" } else { "✖" };
                ui.label(RichText::new(format!("{mark} {t}")).size(11.5).monospace().color(c));
            }
            if w.status.is_none() && !w.live.trim().is_empty() {
                live_box(ui, p, &w.live, 900);
            }
            ui.add_space(2.0);
        });
    });
}

fn confirm_card(ui: &mut egui::Ui, p: &Palette, question: &str, out: &mut Vec<TaskAction>) {
    egui::Frame::new()
        .fill(theme::mix(p.raised, p.warn, 0.10))
        .stroke(Stroke::new(1.0, theme::mix(p.border, p.warn, 0.6)))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            theme::overline(ui, "Precisa de você");
            ui.label(RichText::new(question).size(13.0).color(p.text));
            ui.horizontal(|ui| {
                if theme::chip_button(ui, Kind::Primary, "Sim, pode").clicked() {
                    out.push(TaskAction::Confirm(true));
                }
                if theme::chip_button(ui, Kind::Secondary, "Não").clicked() {
                    out.push(TaskAction::Confirm(false));
                }
            });
        });
}

fn empty_state(ui: &mut egui::Ui, p: &Palette) {
    ui.add_space(18.0);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new("Nenhuma tarefa ainda").size(13.5).color(p.muted));
        ui.label(RichText::new("Pedidos grandes aparecem aqui, divididos entre workers. Você pode cancelar cada um sem parar os outros.").size(12.0).color(p.subtle));
    });
}

fn state_pill(ui: &mut egui::Ui, p: &Palette, s: TaskState) {
    let color = s.color(p);
    egui::Frame::new()
        .fill(theme::mix(p.surface_hi, color, 0.14))
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                if s.active() && s != TaskState::Queued {
                    ui.add(egui::Spinner::new().size(10.0).color(color));
                } else {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                    if s == TaskState::Queued {
                        ui.painter().circle_stroke(rect.center(), 3.5, Stroke::new(1.4, color));
                    } else {
                        ui.painter().circle_filled(rect.center(), 3.5, color);
                    }
                }
                ui.label(theme::bold(s.label()).size(11.5).color(color));
            });
        });
}

fn count_chip(ui: &mut egui::Ui, p: &Palette, color: Color32, text: &str) {
    egui::Frame::new()
        .fill(theme::mix(p.surface_hi, color, 0.12))
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(7, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).color(color));
        });
}

fn progress_bar(ui: &mut egui::Ui, p: &Palette, f: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 4.0), egui::Sense::hover());
    let r = CornerRadius::same(2);
    ui.painter().rect_filled(rect, r, p.surface_hi);
    let mut fill = rect;
    fill.set_width(rect.width() * f.clamp(0.0, 1.0));
    if fill.width() > 0.5 {
        ui.painter().rect_filled(fill, r, color);
    }
}

fn meta(ui: &mut egui::Ui, p: &Palette, text: &str) {
    ui.label(RichText::new(text).size(11.5).color(p.subtle));
}

fn meta_color(ui: &mut egui::Ui, color: Color32, text: &str) {
    ui.label(RichText::new(text).size(11.5).color(color));
}

fn live_box(ui: &mut egui::Ui, p: &Palette, text: &str, max: usize) {
    egui::Frame::new()
        .fill(p.bg)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(truncate_tail(text, max)).size(11.5).monospace().color(p.muted));
        });
}

/// Nome legível de um worker: papel em pt-BR + o que ele faz, a partir do id da unidade.
/// "ler-config-voz" + "scout" -> "Explorador · Ler config voz"; "lead-t2" -> "S.A.G.E. · tentativa 2".
pub fn worker_title(id: &str, role: &str) -> String {
    if id == "lead" {
        return "S.A.G.E. · fazendo ele mesmo".into();
    }
    if let Some(n) = id.strip_prefix("lead-t") {
        return format!("S.A.G.E. · tentativa {n}");
    }
    match id {
        "sage" => return "S.A.G.E. · ação direta".into(),
        "module-builder" => return "Construtor de módulos".into(),
        _ => {}
    }
    let what = humanize(id);
    let role = role_pt(role);
    if role.is_empty() || role.eq_ignore_ascii_case(&what) { what } else { format!("{role} · {what}") }
}

/// Papéis dos playbooks (em inglês, vindos do formato alethe) em pt-BR.
pub fn role_pt(role: &str) -> String {
    let r = role.trim();
    let pt = match r.to_lowercase().as_str() {
        "" => "",
        "lead" => "S.A.G.E.",
        "planner" => "Planejador",
        "advisor" => "Conselheiro",
        "attempt" => "Tentativa",
        "bug-hunter" => "Caçador de bugs",
        "builder" => "Construtor",
        "checker" => "Conferente",
        "do it yourself" => "Faz sozinho",
        "executor" => "Executor",
        "extractor" => "Extrator",
        "fixer" => "Corretor",
        "integrator" => "Integrador",
        "judge" => "Juiz",
        "reviewer" => "Revisor",
        "scout" => "Explorador",
        "skeptic" => "Cético",
        "triage" => "Triagem",
        "validator" => "Validador",
        "worker" => "Ajudante",
        "implementer" => "Implementador",
        "researcher" => "Pesquisador",
        "reader" => "Leitor",
        "writer" => "Redator",
        "tester" => "Testador",
        "coder" => "Programador",
        _ => return capitalize(&r.replace(['-', '_'], " ")),
    };
    pt.to_string()
}

/// "ler-config_voz" -> "Ler config voz".
fn humanize(id: &str) -> String {
    capitalize(&id.replace(['-', '_'], " ").split_whitespace().collect::<Vec<_>>().join(" "))
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// "claude:claude-opus-5-5@medium" -> "claude-opus-5-5".
fn short_model(m: &str) -> &str {
    let m = m.split_once(':').map_or(m, |(_, x)| x);
    m.split('@').next().unwrap_or(m)
}

fn worker_label(s: WorkerStatus) -> &'static str {
    match s {
        WorkerStatus::Done => "concluído",
        WorkerStatus::DoneWithConcerns => "com ressalvas",
        WorkerStatus::Blocked => "bloqueado",
        WorkerStatus::NeedsContext => "precisa de contexto",
        WorkerStatus::Failed => "falhou",
    }
}

fn worker_color(p: &Palette, s: WorkerStatus) -> Color32 {
    match s {
        WorkerStatus::Done => p.ok,
        WorkerStatus::DoneWithConcerns | WorkerStatus::NeedsContext => p.warn,
        WorkerStatus::Blocked | WorkerStatus::Failed => p.err,
    }
}

/// Título curto da tarefa a partir do pedido do usuário.
pub fn task_title(request: &str) -> String {
    let one = request.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut t = truncate(&one, 64);
    if let Some(c) = t.chars().next() {
        t = c.to_uppercase().collect::<String>() + &t[c.len_utf8()..];
    }
    if t.is_empty() { "Tarefa".into() } else { t }
}

pub fn fmt_secs(s: u64) -> String {
    if s >= 3600 {
        format!("{}h {:02}min", s / 3600, (s % 3600) / 60)
    } else if s >= 60 {
        format!("{}min {:02}s", s / 60, s % 60)
    } else {
        format!("{s}s")
    }
}

pub fn fmt_int(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}

pub fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { format!("{}…", s.chars().take(n).collect::<String>()) }
}

fn truncate_tail(s: &str, n: usize) -> String {
    let c = s.chars().count();
    if c <= n { s.to_string() } else { format!("…{}", s.chars().skip(c - n).collect::<String>()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sage_core::llm::{Tier, Usage};

    fn ev_queue(board: &mut TaskBoard, id: &str) {
        board.apply(&SageEvent::TaskQueued { run_id: id.into(), title: String::new(), request: "organize meus downloads".into() });
    }

    #[test]
    fn lifecycle_queued_running_done() {
        let mut b = TaskBoard::default();
        ev_queue(&mut b, "r1");
        assert_eq!(b.tasks[0].state, TaskState::Queued);
        assert_eq!(b.tasks[0].title, "Organize meus downloads");
        b.apply(&SageEvent::TaskStarted { run_id: "r1".into() });
        assert_eq!(b.tasks[0].state, TaskState::Running);
        assert!(b.tasks[0].phase().contains("plano"));
        b.apply(&SageEvent::PlanReady { run_id: "r1".into(), title: "Downloads".into(), playbook: "direct".into(), why: String::new(), units: vec!["a".into(), "b".into()] });
        assert_eq!(b.tasks[0].state, TaskState::Running);
        b.apply(&SageEvent::WorkerStart { run_id: "r1".into(), worker: "a".into(), role: "ler".into(), model: "groq:x".into(), tier: Tier::Cheap, brief: String::new() });
        assert_eq!(b.tasks[0].progress(), Some(0.0));
        b.apply(&SageEvent::WorkerEnd { run_id: "r1".into(), worker: "a".into(), status: WorkerStatus::Done, summary: "ok".into(), usage: Usage { input_tokens: 10, output_tokens: 5, ..Default::default() } });
        assert_eq!(b.tasks[0].progress(), Some(0.5));
        assert_eq!(b.tasks[0].tokens, 15);
        b.apply(&SageEvent::RunReport { run_id: "r1".into(), summary: "feito".into(), usage: Usage::default(), path: String::new(), status: "partial".into() });
        assert_eq!(b.tasks[0].state, TaskState::Partial);
        assert_eq!(b.active_count(), 0);
    }

    #[test]
    fn streams_go_to_their_own_task() {
        let mut b = TaskBoard::default();
        ev_queue(&mut b, "r1");
        ev_queue(&mut b, "r2");
        assert!(b.apply(&SageEvent::Stream { source: "lead".into(), text: "um".into(), thought: false, run_id: "r1".into() }));
        assert!(b.apply(&SageEvent::Stream { source: "lead".into(), text: "dois".into(), thought: false, run_id: "r2".into() }));
        assert!(!b.apply(&SageEvent::Stream { source: "chat".into(), text: "oi".into(), thought: false, run_id: String::new() }));
        assert_eq!(b.tasks[0].live, "um");
        assert_eq!(b.tasks[1].live, "dois");
    }

    #[test]
    fn worker_names_are_readable_in_portuguese() {
        assert_eq!(worker_title("ler-config-voz", "scout"), "Explorador · Ler config voz");
        assert_eq!(worker_title("lead-t2", "lead"), "S.A.G.E. · tentativa 2");
        assert_eq!(worker_title("revisar_diff", "reviewer"), "Revisor · Revisar diff");
        assert_eq!(worker_title("pesquisar-ssd", "pesquisador"), "Pesquisador · Pesquisar ssd");
        assert_eq!(worker_title("a", ""), "A");
    }

    #[test]
    fn cancelling_one_task_keeps_the_other() {
        let mut b = TaskBoard::default();
        ev_queue(&mut b, "r1");
        ev_queue(&mut b, "r2");
        b.mark_cancelling(Some("r1"));
        assert_eq!(b.tasks[0].state, TaskState::Cancelling);
        assert_eq!(b.tasks[1].state, TaskState::Queued);
        b.apply(&SageEvent::RunReport { run_id: "r1".into(), summary: String::new(), usage: Usage::default(), path: String::new(), status: "stopped".into() });
        assert_eq!(b.tasks[0].state, TaskState::Stopped);
    }
}
