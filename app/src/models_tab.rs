//! Aba "Modelos" da página IAs: a tabela do banco interno (`data/modelos.db`) ao vivo.
//!
//! Mostra, para cada IA instalada, se está disponível (ou sem cota e até quando), a última
//! atualização do status, tempos de resposta, acerto e as capacidades (lê imagem, ouve
//! áudio, revisa código, usa ferramentas). Capacidades, ligado/desligado e notas são
//! editadas aqui e valem na hora; "Liberar" devolve um modelo à lista antes do prazo.

use crate::tasks::fmt_secs;
use crate::theme::{self, Kind, Palette};
use chrono::{DateTime, Local, Utc};
use egui::{Color32, CornerRadius, Margin, RichText, Stroke};
use sage_brain::ModelDb;
use sage_brain::models_db::{self, ModelRow};
use sage_brain::playbooks::display_name;
use sage_core::llm::ModelRef;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct ModelsTab {
    db: Option<Arc<ModelDb>>,
    error: Option<String>,
    rows: Vec<ModelRow>,
    loaded: Option<Instant>,
    new_provider: String,
    new_model: String,
    filter: String,
}

impl Default for ModelsTab {
    fn default() -> Self {
        Self {
            db: None,
            error: None,
            rows: Vec::new(),
            loaded: None,
            new_provider: "gemini".into(),
            new_model: String::new(),
            filter: String::new(),
        }
    }
}

const REFRESH: Duration = Duration::from_secs(2);

impl ModelsTab {
    fn db(&mut self) -> Option<Arc<ModelDb>> {
        if self.db.is_none() && self.error.is_none() {
            match ModelDb::open(&sage_core::paths::data().join("modelos.db")) {
                Ok(db) => self.db = Some(Arc::new(db)),
                Err(e) => self.error = Some(format!("Não consegui abrir o banco de modelos: {e:#}")),
            }
        }
        self.db.clone()
    }

    fn refresh(&mut self, force: bool) {
        if !force && self.loaded.is_some_and(|t| t.elapsed() < REFRESH) {
            return;
        }
        if let Some(db) = self.db() {
            self.rows = db.list();
            self.loaded = Some(Instant::now());
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, p: &Palette, providers: &[String]) {
        self.refresh(false);
        // Atualiza sozinho: os status mudam enquanto o cérebro trabalha.
        ui.ctx().request_repaint_after(REFRESH);
        let now = Utc::now();
        card(ui, p, |ui| {
            ui.label(theme::bold("Banco de modelos").size(15.0).color(p.text));
            ui.label(
                RichText::new(
                    "O S.A.G.E. consulta esta tabela antes de usar cada IA e a atualiza a cada resposta. \
Erro de cota tira o modelo da lista por 30 min (agentes de CLI) ou 5 min (APIs), contados do último teste, \
mesmo quando o provedor não informa a cota. As capacidades decidem quem recebe imagem, áudio ou revisão de código.",
                )
                .size(12.5)
                .color(p.muted),
            );
            if let Some(e) = &self.error {
                ui.label(RichText::new(e).size(12.5).color(p.err));
                return;
            }
            let total = self.rows.len();
            let off = self.rows.iter().filter(|r| !r.available_at(now)).count();
            ui.horizontal(|ui| {
                chip(ui, p, p.ok, &format!("{} disponíveis", total - off));
                if off > 0 {
                    chip(ui, p, p.err, &format!("{off} fora da lista"));
                }
                ui.add_space(8.0);
                ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Filtrar modelo…").desired_width(200.0));
            });
        });
        if self.error.is_some() {
            return;
        }
        let Some(db) = self.db() else { return };
        let needle = self.filter.trim().to_lowercase();
        let mut changed = false;
        card(ui, p, |ui| {
            egui::ScrollArea::horizontal().id_salt("models-h").show(ui, |ui| {
                egui::Grid::new("models-grid").num_columns(11).spacing([14.0, 8.0]).striped(true).show(ui, |ui| {
                    for h in ["Modelo", "Status", "Atualizado", "Resposta (média · última)", "Acerto", "Imagem", "Áudio", "Revisa código", "Ferramentas", "Ligado", ""] {
                        ui.label(theme::bold(h).size(12.0).color(p.muted));
                    }
                    ui.end_row();
                    for r in self.rows.iter_mut() {
                        if !needle.is_empty() && !format!("{}:{}", r.provider, r.model).to_lowercase().contains(&needle) {
                            continue;
                        }
                        ui.vertical(|ui| {
                            ui.set_min_width(240.0);
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.add(egui::Label::new(RichText::new(&r.model).size(12.5).monospace().color(p.text)).extend());
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("{} · {}", display_name(&r.provider), if r.kind == "cli" { "agente de CLI" } else { "API" }))
                                        .size(11.0)
                                        .color(p.subtle),
                                )
                                .extend(),
                            );
                        });
                        status_cell(ui, p, r, now);
                        let upd = r.status_at.map(|t| ago(now, t)).unwrap_or_else(|| "nunca testado".into());
                        ui.label(RichText::new(upd).size(12.0).color(p.muted)).on_hover_text(
                            r.status_at.map(|t| t.with_timezone(&Local).format("%d/%m %H:%M:%S").to_string()).unwrap_or_default(),
                        );
                        let lat = match (r.avg_ms, r.last_ms) {
                            (Some(a), Some(l)) => format!("{} · {}", ms(a as i64), ms(l)),
                            (None, Some(l)) => format!("— · {}", ms(l)),
                            _ => "—".into(),
                        };
                        ui.label(RichText::new(lat).size(12.0).color(p.muted)).on_hover_text(match (r.min_ms, r.max_ms) {
                            (Some(a), Some(b)) => format!("mais rápida {} · mais lenta {}", ms(a), ms(b)),
                            _ => "sem respostas ainda".into(),
                        });
                        let acc = r.success_pct().map(|x| format!("{x:.0}% de {}", r.calls)).unwrap_or_else(|| "—".into());
                        let acc_col = match r.success_pct() {
                            Some(x) if x >= 80.0 => p.ok,
                            Some(x) if x >= 50.0 => p.warn,
                            Some(_) => p.err,
                            None => p.subtle,
                        };
                        ui.label(RichText::new(acc).size(12.0).color(acc_col))
                            .on_hover_text(format!("{} falhas, {} por cota", r.fail_calls, r.quota_hits));
                        let mut edit = false;
                        edit |= ui.checkbox(&mut r.vision, "").on_hover_text("Lê imagem").changed();
                        edit |= ui.checkbox(&mut r.audio, "").on_hover_text("Ouve áudio").changed();
                        edit |= ui.checkbox(&mut r.code_review, "").on_hover_text("Consegue revisar código").changed();
                        edit |= ui.checkbox(&mut r.tools, "").on_hover_text("Chama ferramentas (controle do PC)").changed();
                        edit |= theme::switch(ui, &mut r.enabled, "").on_hover_text("Desligado: o S.A.G.E. nunca usa").changed();
                        ui.horizontal(|ui| {
                            if !r.available_at(now)
                                && r.enabled
                                && theme::chip_button(ui, Kind::Secondary, "Liberar").on_hover_text("Volta para a lista agora").clicked()
                            {
                                db.release(&r.provider, &r.model);
                                changed = true;
                            }
                            if theme::chip_button(ui, Kind::Ghost, "✖").on_hover_text("Apagar do banco (volta se for usado de novo)").clicked() {
                                db.remove(&r.provider, &r.model);
                                changed = true;
                            }
                        });
                        if edit {
                            db.set_caps(&r.provider, &r.model, r.vision, r.audio, r.code_review, r.tools, r.enabled, &r.notes);
                            changed = true;
                        }
                        ui.end_row();
                    }
                });
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Adicionar").size(12.5).color(p.text));
                egui::ComboBox::from_id_salt("models-new-prov").selected_text(display_name(&self.new_provider)).width(120.0).show_ui(ui, |ui| {
                    for prov in providers {
                        ui.selectable_value(&mut self.new_provider, prov.clone(), display_name(prov));
                    }
                });
                ui.add(egui::TextEdit::singleline(&mut self.new_model).hint_text("nome do modelo").desired_width(220.0));
                let ok = !self.new_model.trim().is_empty();
                if ui.add_enabled_ui(ok, |ui| theme::chip_button(ui, Kind::Primary, "Adicionar")).inner.clicked() {
                    db.ensure(&ModelRef::new(&self.new_provider, self.new_model.trim()));
                    self.new_model.clear();
                    changed = true;
                }
            });
        });
        if changed {
            self.refresh(true);
        }
        card(ui, p, |ui| {
            theme::disclosure(ui, egui::Id::unique("models-events"), false, theme::RowStatus::None, "Últimos eventos", "", false, |ui| {
                for (at, prov, model, ev, lat, note) in db.recent_events(40) {
                    let col = match ev.as_str() {
                        "ok" => p.ok,
                        "sem_cota" => p.err,
                        _ => p.warn,
                    };
                    let lat = lat.map(|l| format!(" · {}", ms(l))).unwrap_or_default();
                    let note = if note.is_empty() { String::new() } else { format!(" · {}", truncate(&note, 110)) };
                    ui.label(
                        RichText::new(format!("{} {prov}:{model} {ev}{lat}{note}", at.with_timezone(&Local).format("%H:%M:%S")))
                            .size(11.5)
                            .monospace()
                            .color(col),
                    );
                }
            });
        });
    }
}

fn status_cell(ui: &mut egui::Ui, p: &Palette, r: &ModelRow, now: DateTime<Utc>) {
    let (color, text) = if !r.enabled {
        (p.subtle, "Desligado".to_string())
    } else if let Some(until) = r.unavailable_until.filter(|u| *u > now) {
        let left = (until - now).num_seconds().max(0) as u64;
        (p.err, format!("Sem cota · volta em {}", fmt_secs(left)))
    } else {
        match r.status.as_str() {
            models_db::STATUS_OK => (p.ok, "Disponível".to_string()),
            models_db::STATUS_ERROR => (p.warn, "Disponível · último erro".to_string()),
            models_db::STATUS_NO_QUOTA => (p.ok, "Disponível · prazo vencido".to_string()),
            _ => (p.subtle, "Não testado".to_string()),
        }
    };
    let resp = chip(ui, p, color, &text);
    if !r.status_note.is_empty() {
        resp.on_hover_text(&r.status_note);
    }
}

fn chip(ui: &mut egui::Ui, p: &Palette, color: Color32, text: &str) -> egui::Response {
    egui::Frame::new()
        .fill(theme::mix(p.surface_hi, color, 0.14))
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let (rect, _) = ui.allocate_exact_size(egui::vec2(7.0, 7.0), egui::Sense::hover());
                ui.painter().circle_filled(rect.center(), 3.5, color);
                ui.label(RichText::new(text).size(11.5).color(p.text));
            });
        })
        .response
}

fn card(ui: &mut egui::Ui, p: &Palette, body: impl FnOnce(&mut egui::Ui)) {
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

fn ms(v: i64) -> String {
    if v >= 1000 { format!("{:.1}s", v as f64 / 1000.0) } else { format!("{v}ms") }
}

fn ago(now: DateTime<Utc>, t: DateTime<Utc>) -> String {
    let s = (now - t).num_seconds().max(0) as u64;
    if s < 5 { "agora".into() } else { format!("há {}", fmt_secs(s)) }
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { s.chars().take(n).collect::<String>() + "…" }
}
