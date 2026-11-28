//! Página "IAs": ranking e administração dos modelos que o cérebro usa.
//!
//! - Cérebro: ranking do lead (planeja, divide e confere), da triagem (classifica cada
//!   pedido) e da revisão (confere o trabalho dos workers), com avisos quando a escolha
//!   contraria as boas práticas (lead no tier barato, triagem lenta, revisão do mesmo
//!   provedor).
//! - Por tarefa: para código, controle do PC, leitura e escrita, a ordem dos provedores,
//!   o tier mínimo e se vai para um agente de CLI ou um modelo de API.
//! - Tiers: o modelo de cada provedor em cada tier (barato, padrão, forte).
//! - Provedores e cota: liga/desliga provedores, ordem global, limites de cota e
//!   workers em paralelo.
//! - Desempenho: o que cada modelo entregou nas execuções dos últimos 30 dias.
//!
//! Grava em `config/ai_routing.yaml` (por cima do `playbooks.yaml`, que não é reescrito).

use crate::tasks::{fmt_int, fmt_secs};
use crate::theme::{self, Kind, Palette};
use egui::{Align, Color32, CornerRadius, Layout, Margin, RichText, Stroke};
use sage_brain::playbooks::{Playbooks, display_name, is_cli_provider};
use sage_brain::routing::{self, AiRouting, EFFORTS, KINDS, KindRoute, ModelStats, RankedModel};
use sage_core::Config;
use sage_core::llm::Tier;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Models,
    Brain,
    Kinds,
    Tiers,
    Providers,
    Stats,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Lead,
    Triage,
    Review,
}

impl Role {
    fn title(self) -> &'static str {
        match self {
            Self::Lead => "Lead — planeja, divide e confere",
            Self::Triage => "Triagem — classifica cada pedido",
            Self::Review => "Revisão — confere o trabalho dos workers",
        }
    }
    fn hint(self) -> &'static str {
        match self {
            Self::Lead => "Use só modelos fortes. O lead escolhe o playbook, escreve o plano e sintetiza: um lead fraco estraga a execução inteira, por mais baratos que sejam os workers.",
            Self::Triage => "Roda em todo pedido, então vale o mais rápido e barato que acerte o tipo (conversa, ação ou tarefa). Evite agentes de CLI aqui: são lentos para isso.",
            Self::Review => "Julgar se o trabalho está certo pede o tier padrão ou acima. O cérebro tenta primeiro um provedor diferente do worker (uma segunda opinião de outra família).",
        }
    }
}

#[derive(Default)]
struct Loaded {
    pb: Playbooks,
    saved: AiRouting,
    draft: AiRouting,
    providers: Vec<String>,
    stats: BTreeMap<String, ModelStats>,
    quota: BTreeMap<String, f32>,
    overlay_exists: bool,
}

pub struct AiPage {
    data: Option<Loaded>,
    tab: Tab,
    error: Option<String>,
    flash: Option<(String, Instant)>,
    arm_reset: Option<Instant>,
    models: crate::models_tab::ModelsTab,
}

impl Default for AiPage {
    fn default() -> Self {
        Self { data: None, tab: Tab::Models, error: None, flash: None, arm_reset: None, models: Default::default() }
    }
}

fn routing_path() -> std::path::PathBuf {
    AiRouting::path_for(&sage_core::paths::playbooks_file())
}

impl AiPage {
    fn load(&mut self, cfg: &Config) {
        let path = sage_core::paths::playbooks_file();
        let pb = match Playbooks::load(&path) {
            Ok(pb) => pb,
            Err(e) => {
                self.error = Some(format!("Não consegui ler o playbooks.yaml: {e:#}"));
                Playbooks::default()
            }
        };
        let draft = AiRouting::from_playbooks(&pb);
        let mut providers: Vec<String> = Vec::new();
        let mut add = |p: &str| {
            if !p.is_empty() && !providers.iter().any(|x| x == p) {
                providers.push(p.to_string());
            }
        };
        for p in &pb.providers {
            add(p);
        }
        for p in &pb.disabled {
            add(p);
        }
        for m in pb.lead.iter().chain(&pb.triage).chain(&pb.review) {
            add(&m.provider);
        }
        for t in pb.tiers.values() {
            for p in t.keys() {
                add(p);
            }
        }
        for p in ["gemini", "groq", "claude", "codex", "agy"] {
            add(p);
        }
        for (id, c) in &cfg.cloud_providers {
            if c.enabled {
                add(id);
            }
        }
        // Cota restante (a menor janela de cada provedor).
        let usage = crate::usage::load(cfg);
        let quota = usage
            .providers
            .iter()
            .filter_map(|u| u.windows.iter().map(|w| w.left_pct).reduce(f32::min).map(|left| (u.id.clone(), left)))
            .collect();
        let stats = routing::observed_stats(&sage_core::paths::runs(), 30);
        self.data = Some(Loaded {
            pb,
            saved: draft.clone(),
            draft,
            providers,
            stats,
            quota,
            overlay_exists: routing_path().exists(),
        });
    }

    /// Desenha a página. Devolve `true` quando gravou e o cérebro precisa recarregar.
    pub fn ui(&mut self, ui: &mut egui::Ui, cfg: &Config) -> bool {
        if self.data.is_none() {
            self.load(cfg);
        }
        let p = theme::palette(ui);
        let mut reload = false;
        let dirty = self.data.as_ref().is_some_and(|d| d.draft != d.saved);
        // Cabeçalho + ações.
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(theme::bold("IAs do cérebro").size(theme::size::HEADING).color(p.text));
                ui.label(theme::muted(ui, "Quem planeja, quem executa cada tipo de tarefa e quem confere. A ordem de cada lista é a ordem de tentativa."));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let save = ui.add_enabled_ui(dirty, |ui| theme::primary(ui, "Salvar e aplicar")).inner;
                if save.on_disabled_hover_text("Nada mudou").clicked() {
                    reload |= self.save();
                }
                if ui.add_enabled_ui(dirty, |ui| theme::button(ui, Kind::Secondary, "Descartar")).inner.clicked()
                    && let Some(d) = &mut self.data
                {
                    d.draft = d.saved.clone();
                }
                if theme::button(ui, Kind::Secondary, "Aplicar recomendado")
                    .on_hover_text("Monta um roteamento com as boas práticas: lead forte, triagem rápida, revisão de outro provedor, código nas CLIs. Revise e salve.")
                    .clicked()
                    && let Some(d) = &mut self.data
                {
                    d.draft = AiRouting::recommended(&d.pb);
                    self.flash = Some(("Recomendação aplicada no rascunho. Revise e clique em Salvar.".into(), Instant::now()));
                }
                let exists = self.data.as_ref().is_some_and(|d| d.overlay_exists);
                if exists {
                    let armed = self.arm_reset.is_some_and(|t| t.elapsed() < Duration::from_secs(4));
                    let (k, label) = if armed { (Kind::Danger, "Confirmar restauração") } else { (Kind::Ghost, "Restaurar padrão") };
                    if theme::button(ui, k, label).on_hover_text("Apaga o ai_routing.yaml e volta ao que está no playbooks.yaml").clicked() {
                        if armed {
                            self.arm_reset = None;
                            match std::fs::remove_file(routing_path()) {
                                Ok(()) => {
                                    self.data = None;
                                    self.flash = Some(("Voltei ao padrão do playbooks.yaml.".into(), Instant::now()));
                                    reload = true;
                                }
                                Err(e) => self.error = Some(format!("Não consegui apagar o arquivo: {e}")),
                            }
                        } else {
                            self.arm_reset = Some(Instant::now());
                        }
                    }
                    if armed {
                        ui.ctx().request_repaint_after(Duration::from_millis(500));
                    }
                }
            });
        });
        if self.data.is_none() {
            self.load(cfg);
        }
        ui.add_space(8.0);
        if let Some(e) = &self.error {
            notice(ui, &p, p.err, e);
        }
        if let Some((msg, at)) = &self.flash {
            if at.elapsed() < Duration::from_secs(5) {
                notice(ui, &p, p.ok, msg);
                ui.ctx().request_repaint_after(Duration::from_millis(500));
            } else {
                self.flash = None;
            }
        }
        if dirty {
            notice(ui, &p, p.warn, "Alterações não salvas.");
        }
        ui.add_space(4.0);
        theme::segmented(
            ui,
            "ai-tab",
            &mut self.tab,
            &[(Tab::Models, "Modelos"), (Tab::Brain, "Cérebro"), (Tab::Kinds, "Por tarefa"), (Tab::Tiers, "Tiers"), (Tab::Providers, "Provedores e cota"), (Tab::Stats, "Desempenho")],
        );
        ui.add_space(12.0);
        let tab = self.tab;
        let Some(d) = self.data.as_mut() else { return reload };
        let models = &mut self.models;
        egui::ScrollArea::vertical().id_salt("ai-scroll").auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            match tab {
                Tab::Models => models.ui(ui, &p, &d.providers),
                Tab::Brain => brain_tab(ui, &p, d),
                Tab::Kinds => kinds_tab(ui, &p, d),
                Tab::Tiers => tiers_tab(ui, &p, d),
                Tab::Providers => providers_tab(ui, &p, d),
                Tab::Stats => stats_tab(ui, &p, d),
            }
        });
        reload
    }

    fn save(&mut self) -> bool {
        let Some(d) = &mut self.data else { return false };
        match d.draft.save(&routing_path()) {
            Ok(()) => {
                d.saved = d.draft.clone();
                d.overlay_exists = true;
                // Recarrega para os playbooks em vigor refletirem o arquivo novo.
                if let Ok(pb) = Playbooks::load(&sage_core::paths::playbooks_file()) {
                    d.pb = pb;
                }
                self.error = None;
                self.flash = Some(("Salvo. O cérebro já usa o roteamento novo.".into(), Instant::now()));
                true
            }
            Err(e) => {
                self.error = Some(format!("Não consegui salvar: {e:#}"));
                false
            }
        }
    }
}

// ------------------------------------------------------------------ abas

fn brain_tab(ui: &mut egui::Ui, p: &Palette, d: &mut Loaded) {
    for role in [Role::Lead, Role::Triage, Role::Review] {
        let warnings = role_warnings(role, d);
        let Loaded { pb, draft, providers, stats, quota, .. } = d;
        let list = match role {
            Role::Lead => draft.lead.get_or_insert_with(Vec::new),
            Role::Triage => draft.triage.get_or_insert_with(Vec::new),
            Role::Review => draft.review.get_or_insert_with(Vec::new),
        };
        section_card(ui, p, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::bold(role.title()).size(15.0).color(p.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::chip_button(ui, Kind::Secondary, "Adicionar modelo").clicked() {
                        let provider = providers.first().cloned().unwrap_or_else(|| "gemini".into());
                        let tier = match role {
                            Role::Lead => Tier::Strong,
                            Role::Triage => Tier::Cheap,
                            Role::Review => Tier::Standard,
                        };
                        let m = pb.resolve(tier, &provider, "base").map(|m| RankedModel::from_ref(&m)).unwrap_or_else(|| RankedModel::new(&provider, "", None));
                        list.push(m);
                    }
                    if theme::chip_button(ui, Kind::Ghost, "Ordenar pelo desempenho")
                        .on_hover_text("Ordena pelos resultados das execuções dos últimos 30 dias: acerto primeiro, depois velocidade. Modelos sem dados ficam no meio.")
                        .clicked()
                    {
                        list.sort_by(|a, b| {
                            let s = |m: &RankedModel| stats.get(&routing::stats_key(&m.provider, &m.model)).map_or(50.0, ModelStats::score);
                            s(b).partial_cmp(&s(a)).unwrap_or(std::cmp::Ordering::Equal)
                        });
                    }
                });
            });
            ui.label(RichText::new(role.hint()).size(12.5).color(p.muted));
            for w in &warnings {
                notice(ui, p, p.warn, w);
            }
            ranked_list(ui, p, ("rank", role as u8), list, providers, stats, quota);
        });
    }
}

fn role_warnings(role: Role, d: &Loaded) -> Vec<String> {
    let list = match role {
        Role::Lead => d.draft.lead.as_deref(),
        Role::Triage => d.draft.triage.as_deref(),
        Role::Review => d.draft.review.as_deref(),
    }
    .unwrap_or(&[]);
    let on: Vec<&RankedModel> = list.iter().filter(|m| m.enabled && !d.draft.disabled.contains(&m.provider)).collect();
    let tier_of = |m: &RankedModel| -> Option<Tier> {
        let tiers = d.draft.tiers.as_ref()?;
        [Tier::Strong, Tier::Standard, Tier::Cheap]
            .into_iter()
            .find(|t| tiers.get(t).and_then(|x| x.get(&m.provider)).is_some_and(|c| c.model == m.model))
    };
    let mut out = Vec::new();
    if on.is_empty() {
        out.push(match role {
            Role::Review => "Lista vazia: a conferência usa o tier padrão de outro provedor e, por último, o lead. Ranquear aqui dá mais controle.".to_string(),
            _ => "Nenhum modelo ligado: o cérebro vai cair nos modelos da Configuração.".to_string(),
        });
        return out;
    }
    match role {
        Role::Lead => {
            let cheap: Vec<String> = on.iter().filter(|m| tier_of(m) == Some(Tier::Cheap)).map(|m| m.model.clone()).collect();
            if !cheap.is_empty() {
                out.push(format!("Modelo do tier barato no lead ({}): quando os de cima falham, a execução inteira fica com um planejador fraco.", cheap.join(", ")));
            }
        }
        Role::Triage => {
            if on.iter().take(2).any(|m| is_cli_provider(&m.provider)) {
                out.push("Agente de CLI no topo da triagem: cada pedido vai esperar o agente abrir. Prefira uma API rápida.".to_string());
            }
            if on.first().is_some_and(|m| tier_of(m) == Some(Tier::Strong)) {
                out.push("O primeiro da triagem é um modelo forte: gasta cota em todo pedido sem necessidade.".to_string());
            }
        }
        Role::Review => {
            let first = on[0].provider.clone();
            if on.iter().all(|m| m.provider == first) {
                out.push("Todos da revisão são do mesmo provedor: quando o worker também for dele, não há segunda opinião.".to_string());
            }
            if on.iter().any(|m| tier_of(m) == Some(Tier::Cheap)) {
                out.push("Modelo barato na revisão: julgar se o trabalho está certo pede o tier padrão ou acima.".to_string());
            }
        }
    }
    out
}

fn kinds_tab(ui: &mut egui::Ui, p: &Palette, d: &mut Loaded) {
    ui.label(RichText::new("Cada unidade do plano tem um tipo. Aqui você diz quem executa cada tipo, em que ordem, e o tier mínimo. Provedores fora da lista entram depois, na ordem global.").size(12.5).color(p.muted));
    let Loaded { draft, providers, quota, stats, .. } = d;
    for (kind, name, desc) in KINDS {
        let route = draft.kinds.entry((*kind).to_string()).or_insert_with(KindRoute::default);
        section_card(ui, p, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::bold(*name).size(15.0).color(p.text));
                let calls: u32 = stats.values().map(|s| s.kinds.get(*kind).copied().unwrap_or(0)).sum();
                if calls > 0 {
                    ui.label(RichText::new(format!("{calls} execuções em 30 dias")).size(11.5).color(p.subtle));
                }
            });
            ui.label(RichText::new(*desc).size(12.5).color(p.muted));
            ui.label(RichText::new(kind_hint(kind)).size(12.0).italics().color(p.subtle));
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.label(RichText::new("Tier mínimo").size(12.5).color(p.text));
                egui::ComboBox::from_id_salt(("min-tier", *kind))
                    .selected_text(tier_label(route.min_tier))
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut route.min_tier, None, tier_label(None));
                        for t in [Tier::Cheap, Tier::Standard, Tier::Strong] {
                            ui.selectable_value(&mut route.min_tier, Some(t), tier_label(Some(t)));
                        }
                    });
                ui.add_space(8.0);
                ui.label(RichText::new("Executor").size(12.5).color(p.text));
                let mut exec = match route.prefer_cli {
                    None => 0u8,
                    Some(true) => 1,
                    Some(false) => 2,
                };
                if theme::segmented(ui, &format!("exec-{kind}"), &mut exec, &[(0, "Automático"), (1, "Agente de CLI"), (2, "Modelo de API")]) {
                    route.prefer_cli = match exec {
                        1 => Some(true),
                        2 => Some(false),
                        _ => None,
                    };
                }
            });
            ui.add_space(4.0);
            ui.label(RichText::new("Ordem dos provedores").size(12.5).color(p.text));
            provider_order(ui, p, ("kind-order", *kind), &mut route.providers, providers, quota, &draft.disabled);
        });
    }
}

fn kind_hint(kind: &str) -> &'static str {
    match kind {
        "code" => "Boa prática: agentes de CLI de assinatura (Codex, Claude) no tier padrão; a cota que sobra na virada da janela se perde, então gaste-a primeiro.",
        "pc" => "Boa prática: modelos de API bons em chamar ferramentas, no tier padrão; ações no PC erradas custam mais que o token economizado.",
        "read" => "Boa prática: volume no tier barato com contexto longo (Gemini Flash); o lead confere o resumo.",
        "write-text" => "Boa prática: tier padrão; texto final para pessoas merece um modelo bom de escrita.",
        _ => "",
    }
}

fn tiers_tab(ui: &mut egui::Ui, p: &Palette, d: &mut Loaded) {
    ui.label(RichText::new("O modelo que cada provedor usa em cada tier. O plano marca cada unidade com um tier; o cérebro escala um tier quando a conferência falha.").size(12.5).color(p.muted));
    let Loaded { draft, providers, .. } = d;
    let tiers = draft.tiers.get_or_insert_with(Default::default);
    section_card(ui, p, |ui| {
        egui::Grid::new("tiers-grid").num_columns(4).spacing([14.0, 8.0]).striped(true).show(ui, |ui| {
            ui.label(theme::bold("Provedor").size(12.5).color(p.muted));
            for t in [Tier::Cheap, Tier::Standard, Tier::Strong] {
                ui.label(theme::bold(tier_label(Some(t))).size(12.5).color(p.muted));
            }
            ui.end_row();
            for prov in providers.iter() {
                ui.label(RichText::new(display_name(prov)).size(13.0).color(p.text));
                for t in [Tier::Cheap, Tier::Standard, Tier::Strong] {
                    let cell = routing::tier_cell(tiers, t, prov);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.add(egui::TextEdit::singleline(&mut cell.model).hint_text("modelo").desired_width(170.0));
                        effort_combo(ui, ("tier-effort", prov.as_str(), t as u8), &mut cell.effort);
                    });
                }
                ui.end_row();
            }
        });
    });
    // Células vazias não vão para o arquivo.
    for m in tiers.values_mut() {
        m.retain(|_, c| !c.model.trim().is_empty());
    }
}

fn providers_tab(ui: &mut egui::Ui, p: &Palette, d: &mut Loaded) {
    let Loaded { draft, providers, quota, pb, .. } = d;
    section_card(ui, p, |ui| {
        ui.label(theme::bold("Provedores").size(15.0).color(p.text));
        ui.label(RichText::new("Desligue um provedor para o cérebro nunca usá-lo (em nenhum papel). A ordem global vale para os tipos de tarefa sem ordem própria.").size(12.5).color(p.muted));
        let order = draft.providers.get_or_insert_with(Vec::new);
        for prov in providers.iter() {
            if !order.contains(prov) && !draft.disabled.contains(prov) {
                order.push(prov.clone());
            }
        }
        let mut toggles: Vec<(String, bool)> = Vec::new();
        let n = order.len();
        let mut swap: Option<(usize, usize)> = None;
        for (i, prov) in order.iter().enumerate() {
            row_frame(ui, p, |ui| {
                ui.label(RichText::new(format!("{}", i + 1)).size(12.0).monospace().color(p.subtle));
                let mut on = !draft.disabled.contains(prov);
                if theme::switch(ui, &mut on, "").changed() {
                    toggles.push((prov.clone(), on));
                }
                ui.label(theme::bold(display_name(prov)).size(13.0).color(if on { p.text } else { p.subtle }));
                ui.label(RichText::new(if is_cli_provider(prov) { "agente de CLI" } else { "API" }).size(11.5).color(p.subtle));
                quota_chip(ui, p, quota.get(prov).copied());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add_enabled_ui(i + 1 < n, |ui| theme::chip_button(ui, Kind::Ghost, "▼")).inner.on_hover_text("Descer").clicked() {
                        swap = Some((i, i + 1));
                    }
                    if ui.add_enabled_ui(i > 0, |ui| theme::chip_button(ui, Kind::Ghost, "▲")).inner.on_hover_text("Subir").clicked() {
                        swap = Some((i, i - 1));
                    }
                });
            });
        }
        if let Some((a, b)) = swap {
            order.swap(a, b);
        }
        for (prov, on) in toggles {
            draft.disabled.retain(|x| *x != prov);
            if !on {
                draft.disabled.push(prov);
            }
        }
    });
    section_card(ui, p, |ui| {
        ui.label(theme::bold("Cota e paralelismo").size(15.0).color(p.text));
        ui.label(RichText::new("Acima do limite crítico o trabalho muda para outro provedor do mesmo tier; acima do limite de parada o provedor não é usado. Mais workers em paralelo terminam antes, mas gastam mais cota ao mesmo tempo.").size(12.5).color(p.muted));
        let crit = draft.critical_threshold.get_or_insert(80.0);
        ui.add(egui::Slider::new(crit, 50.0..=99.0).suffix("%").text("limite crítico (trocar de provedor)"));
        let crit_v = *crit;
        let stop = draft.stop_at.get_or_insert(95.0);
        ui.add(egui::Slider::new(stop, 60.0..=100.0).suffix("%").text("limite de parada (não usar)"));
        if *stop <= crit_v {
            *stop = (crit_v + 1.0).min(100.0);
        }
        let mc = draft.max_concurrent.get_or_insert(4);
        ui.add(egui::Slider::new(mc, 1..=8).text("workers em paralelo por onda"));
        ui.horizontal(|ui| {
            ui.label(RichText::new("Perfil").size(12.5).color(p.text));
            let current = draft.profile.clone().unwrap_or_else(|| "base".into());
            egui::ComboBox::from_id_salt("ai-profile").selected_text(profile_name(pb, &current)).width(220.0).show_ui(ui, |ui| {
                let mut ids: Vec<String> = vec!["base".into()];
                ids.extend(pb.profiles.keys().filter(|k| k.as_str() != "base").cloned());
                for id in ids {
                    let label = profile_name(pb, &id);
                    if ui.selectable_label(current == id, label).clicked() {
                        draft.profile = Some(id);
                    }
                }
            });
            if let Some(s) = pb.profiles.get(&current).map(|x| x.summary.clone()).filter(|s| !s.is_empty()) {
                ui.label(RichText::new(s).size(12.0).color(p.subtle));
            }
        });
    });
}

fn profile_name(pb: &Playbooks, id: &str) -> String {
    pb.profiles.get(id).map(|x| x.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| id.to_string())
}

fn stats_tab(ui: &mut egui::Ui, p: &Palette, d: &mut Loaded) {
    section_card(ui, p, |ui| {
        ui.label(theme::bold("Desempenho observado (30 dias)").size(15.0).color(p.text));
        ui.label(RichText::new("Calculado dos relatórios em data/runs. \"Acerto\" é o worker terminar como concluído; \"usado\" é o resultado entrar na resposta final. Use para ranquear: o que mais custa não é o token caro, é o worker barato que falha e precisa repetir.").size(12.5).color(p.muted));
        if d.stats.is_empty() {
            ui.label(RichText::new("Ainda não há execuções nos últimos 30 dias.").size(13.0).color(p.subtle));
            return;
        }
        let mut rows: Vec<(&String, &ModelStats)> = d.stats.iter().collect();
        rows.sort_by(|a, b| b.1.score().partial_cmp(&a.1.score()).unwrap_or(std::cmp::Ordering::Equal));
        egui::Grid::new("stats-grid").num_columns(7).spacing([16.0, 6.0]).striped(true).show(ui, |ui| {
            for h in ["Modelo", "Chamadas", "Acerto", "Usado", "Tempo médio", "Tokens médios", "Custo"] {
                ui.label(theme::bold(h).size(12.0).color(p.muted));
            }
            ui.end_row();
            for (key, s) in rows {
                ui.label(RichText::new(key.as_str()).size(12.5).monospace().color(p.text));
                ui.label(RichText::new(s.calls.to_string()).size(12.5).color(p.text));
                let pct = s.success_pct();
                ui.label(RichText::new(format!("{pct:.0}%")).size(12.5).color(score_color(p, pct)));
                ui.label(RichText::new(format!("{}/{}", s.used, s.calls)).size(12.5).color(p.muted));
                ui.label(RichText::new(fmt_secs(s.avg_secs().round() as u64)).size(12.5).color(p.muted));
                ui.label(RichText::new(fmt_int(s.avg_tokens())).size(12.5).color(p.muted));
                ui.label(RichText::new(if s.cost > 0.0 { format!("US$ {:.2}", s.cost) } else { "—".into() }).size(12.5).color(p.muted));
                ui.end_row();
            }
        });
    });
    section_card(ui, p, |ui| {
        ui.label(theme::bold("Como o cérebro economiza cota").size(15.0).color(p.text));
        for line in [
            "Planeje grande, execute pequeno: um lead forte divide; workers baratos fazem o volume.",
            "Delegar tem custo fixo: tarefa estreita (até ~3 arquivos) o lead faz sozinho.",
            "Divida por unidade independente e não mais fino que isso; briefs demais aumentam a conta.",
            "Escale um tier só quando uma conferência falha, nunca pela palavra do próprio worker.",
            "Não troque o modelo de um worker no meio da sessão: o cache do prompt se perde.",
            "Gaste primeiro a cota de assinatura que expira na virada da janela; API paga por último.",
            "Meça custo por resultado aceito, não por token: o barato que repete sai caro.",
        ] {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("•").color(p.accent));
                ui.label(RichText::new(line).size(12.5).color(p.text));
            });
        }
    });
}

// ------------------------------------------------------------------ peças

fn section_card(ui: &mut egui::Ui, p: &Palette, body: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(p.raised)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(theme::RADIUS_CARD))
        .inner_margin(Margin::symmetric(18, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            body(ui);
        });
}

fn row_frame(ui: &mut egui::Ui, p: &Palette, body: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                body(ui);
            });
        });
}

fn notice(ui: &mut egui::Ui, p: &Palette, color: Color32, text: &str) {
    egui::Frame::new()
        .fill(theme::mix(p.surface, color, 0.10))
        .stroke(Stroke::new(1.0, theme::mix(p.border, color, 0.5)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(text).size(12.5).color(p.text));
        });
}

fn ranked_list(
    ui: &mut egui::Ui,
    p: &Palette,
    id: impl std::hash::Hash + Copy + std::fmt::Debug,
    list: &mut Vec<RankedModel>,
    providers: &[String],
    stats: &BTreeMap<String, ModelStats>,
    quota: &BTreeMap<String, f32>,
) {
    if list.is_empty() {
        ui.label(RichText::new("Lista vazia.").size(12.5).color(p.subtle));
        return;
    }
    let n = list.len();
    let mut swap: Option<(usize, usize)> = None;
    let mut remove: Option<usize> = None;
    for (i, m) in list.iter_mut().enumerate() {
        row_frame(ui, p, |ui| {
            ui.label(RichText::new(format!("{}", i + 1)).size(12.0).monospace().color(p.subtle));
            theme::switch(ui, &mut m.enabled, "").on_hover_text("Ligado: o cérebro tenta este modelo nesta posição");
            egui::ComboBox::from_id_salt((id, i, "prov")).selected_text(display_name(&m.provider)).width(118.0).show_ui(ui, |ui| {
                for prov in providers {
                    ui.selectable_value(&mut m.provider, prov.clone(), display_name(prov));
                }
            });
            ui.add(egui::TextEdit::singleline(&mut m.model).hint_text("modelo").desired_width(200.0));
            effort_combo(ui, (id, i, "effort"), &mut m.effort);
            quota_chip(ui, p, quota.get(&m.provider).copied());
            if let Some(s) = stats.get(&routing::stats_key(&m.provider, &m.model)).filter(|s| s.calls > 0) {
                let pct = s.success_pct();
                ui.label(RichText::new(format!("{pct:.0}% · {}x · {}", s.calls, fmt_secs(s.avg_secs().round() as u64))).size(11.5).color(score_color(p, pct)))
                    .on_hover_text("Acerto, chamadas e tempo médio nos últimos 30 dias");
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if theme::chip_button(ui, Kind::Ghost, "✖").on_hover_text("Remover").clicked() {
                    remove = Some(i);
                }
                if ui.add_enabled_ui(i + 1 < n, |ui| theme::chip_button(ui, Kind::Ghost, "▼")).inner.on_hover_text("Descer").clicked() {
                    swap = Some((i, i + 1));
                }
                if ui.add_enabled_ui(i > 0, |ui| theme::chip_button(ui, Kind::Ghost, "▲")).inner.on_hover_text("Subir").clicked() {
                    swap = Some((i, i - 1));
                }
            });
        });
    }
    if let Some((a, b)) = swap {
        list.swap(a, b);
    }
    if let Some(i) = remove {
        list.remove(i);
    }
}

/// Ordem de provedores de um tipo de tarefa: incluídos em ordem, depois os de fora.
fn provider_order(
    ui: &mut egui::Ui,
    p: &Palette,
    _id: impl std::hash::Hash + Copy + std::fmt::Debug,
    order: &mut Vec<String>,
    providers: &[String],
    quota: &BTreeMap<String, f32>,
    disabled: &[String],
) {
    let n = order.len();
    let mut swap: Option<(usize, usize)> = None;
    let mut remove: Option<usize> = None;
    for (i, prov) in order.iter().enumerate() {
        row_frame(ui, p, |ui| {
            ui.label(RichText::new(format!("{}", i + 1)).size(12.0).monospace().color(p.subtle));
            let off = disabled.contains(prov);
            ui.label(theme::bold(display_name(prov)).size(13.0).color(if off { p.subtle } else { p.text }));
            ui.label(RichText::new(if is_cli_provider(prov) { "CLI" } else { "API" }).size(11.5).color(p.subtle));
            if off {
                ui.label(RichText::new("desligado em Provedores").size(11.5).color(p.warn));
            }
            quota_chip(ui, p, quota.get(prov).copied());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if theme::chip_button(ui, Kind::Ghost, "✖").on_hover_text("Tirar da lista").clicked() {
                    remove = Some(i);
                }
                if ui.add_enabled_ui(i + 1 < n, |ui| theme::chip_button(ui, Kind::Ghost, "▼")).inner.clicked() {
                    swap = Some((i, i + 1));
                }
                if ui.add_enabled_ui(i > 0, |ui| theme::chip_button(ui, Kind::Ghost, "▲")).inner.clicked() {
                    swap = Some((i, i - 1));
                }
            });
        });
    }
    if let Some((a, b)) = swap {
        order.swap(a, b);
    }
    if let Some(i) = remove {
        order.remove(i);
    }
    let missing: Vec<&String> = providers.iter().filter(|x| !order.contains(x)).collect();
    if !missing.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(RichText::new(if order.is_empty() { "Sem ordem própria (usa a global). Adicionar:" } else { "Adicionar:" }).size(12.0).color(p.subtle));
            for prov in missing {
                if theme::chip_button(ui, Kind::Secondary, &format!("+ {}", display_name(prov))).clicked() {
                    order.push(prov.clone());
                }
            }
        });
    }
}

fn effort_combo(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, effort: &mut Option<String>) {
    let label = |e: &str| if e.is_empty() { "esforço padrão".to_string() } else { format!("esforço {e}") };
    let current = effort.clone().unwrap_or_default();
    egui::ComboBox::from_id_salt(id).selected_text(label(&current)).width(120.0).show_ui(ui, |ui| {
        for e in EFFORTS {
            if ui.selectable_label(current == *e, label(e)).clicked() {
                *effort = if e.is_empty() { None } else { Some((*e).to_string()) };
            }
        }
    });
}

fn quota_chip(ui: &mut egui::Ui, p: &Palette, left: Option<f32>) {
    let Some(left) = left else { return };
    let color = if left < 10.0 {
        p.err
    } else if left < 25.0 {
        p.warn
    } else {
        p.ok
    };
    ui.label(RichText::new(format!("{left:.0}% livre")).size(11.5).color(color)).on_hover_text("Cota restante na janela mais apertada do provedor (página Uso)");
}

fn score_color(p: &Palette, pct: f64) -> Color32 {
    if pct >= 80.0 {
        p.ok
    } else if pct >= 50.0 {
        p.warn
    } else {
        p.err
    }
}

fn tier_label(t: Option<Tier>) -> &'static str {
    match t {
        None => "Sem mínimo",
        Some(Tier::Cheap) => "Barato",
        Some(Tier::Standard) => "Padrão",
        Some(Tier::Strong) => "Forte",
    }
}
