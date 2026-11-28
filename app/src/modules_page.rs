//! Página de Módulos e Superpoderes do S.A.G.E.
//!
//! Permite visualizar, ativar/desativar e editar ao vivo os Módulos do Núcleo
//! (Core) e os Superpoderes (Capabilities), além de solicitar a construção
//! de novos módulos com o Alethe.

use crate::theme::{self, Icon, Kind};
use egui::{Align, CornerRadius, Layout, Margin, RichText, Stroke, TextStyle};
use sage_core::{LoadedModule, ModuleKind};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Ação disparada pela interface da Página de Módulos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModulePageAction {
    /// Solicita recarregar todos os módulos do disco/registro.
    Reload,
    /// Solicita ao Alethe construir um novo módulo ou evolução.
    Build {
        /// Descrição do objetivo ou superpoder desejado.
        goal: String,
        /// Se deve incluir evolução nativa (código Rust) no workspace.
        native: bool,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EditorTab {
    Instructions,
    Config,
}

/// Estado persistente da Página de Módulos na interface gráfica.
pub struct ModulesPage {
    /// Texto digitado no campo do Construtor de Módulos.
    pub build_goal: String,
    /// Interruptor para incluir evolução nativa (Rust).
    pub build_native: bool,
    /// Rascunhos em edição ao vivo de INSTRUCTIONS.md (chave: id do módulo).
    pub instructions_drafts: HashMap<String, String>,
    /// Rascunhos em edição ao vivo de config.json (chave: id do módulo).
    pub config_drafts: HashMap<String, String>,
    /// Aba ativa no editor de cada módulo (Instructions vs Config).
    pub editor_tabs: HashMap<String, EditorTab>,
    /// Conjunto de IDs dos módulos cujos editores estão expandidos.
    pub expanded_modules: HashSet<String>,
    /// Aviso temporário de feedback (ex.: "Salvo com sucesso").
    pub status_feedback: Option<(String, std::time::Instant)>,
}

impl Default for ModulesPage {
    fn default() -> Self {
        Self {
            build_goal: String::new(),
            build_native: false,
            instructions_drafts: HashMap::new(),
            config_drafts: HashMap::new(),
            editor_tabs: HashMap::new(),
            expanded_modules: HashSet::new(),
            status_feedback: None,
        }
    }
}

const CORE_MODULE_IDS: &[&str] = &["ui", "voice", "listening", "text", "persona", "avatar", "brain"];

impl ModulesPage {
    pub fn new() -> Self {
        Self::default()
    }

    /// Renderiza a página de módulos e superpoderes.
    pub fn ui(&mut self, ui: &mut egui::Ui, registry: &Arc<sage_core::ModuleRegistry>) -> Option<ModulePageAction> {
        let p = theme::palette(ui);
        let mut action: Option<ModulePageAction> = None;

        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 14.0;

            // ------------------------------------------------------------------ Cabeçalho
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(theme::bold("Módulos e Superpoderes").size(theme::size::HEADING).color(p.text));
                    ui.label(theme::muted(
                        ui,
                        "Controle os módulos fundamentais do núcleo e adicione novas capacidades ao S.A.G.E.",
                    ));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;

                    // Botão tátil: Abrir pasta modules/
                    if theme::icon_text_button(ui, Kind::Secondary, Icon::PanelRight, "Abrir pasta modules/").clicked() {
                        let dir = sage_core::paths::root().join("modules");
                        let _ = std::fs::create_dir_all(&dir);
                        #[cfg(windows)]
                        let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                    }

                    // Botão tátil: Recarregar módulos
                    if theme::icon_text_button(ui, Kind::Secondary, Icon::Refresh, "Recarregar módulos").clicked() {
                        action = Some(ModulePageAction::Reload);
                        self.status_feedback = Some(("Módulos recarregados do disco.".into(), std::time::Instant::now()));
                    }
                });
            });

            // Feedback flutuante / inline de status se houver
            if let Some((msg, at)) = &self.status_feedback {
                if at.elapsed().as_secs_f32() < 3.5 {
                    ui.horizontal(|ui| {
                        theme::badge(ui, p.ok, msg);
                    });
                }
            }

            ui.add_space(4.0);

            // ------------------------------------------------------------------ Cartão do Construtor de Módulos
            theme::card(ui).inner_margin(Margin::same(18)).show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ui.horizontal(|ui| {
                        theme::badge(ui, p.accent, "Alethe AI");
                        ui.label(theme::bold("Construtor de Módulos (Alethe + melhor modelo de raciocínio)").size(theme::size::TITLE).color(p.text));
                    });
                    ui.label(theme::muted(
                        ui,
                        "Descreva um novo superpoder, integração ou melhoria desejada. O Alethe orquestrará a criação da skill e seus testes.",
                    ));

                    let edit = egui::TextEdit::multiline(&mut self.build_goal)
                        .desired_rows(2)
                        .hint_text("Descreva o novo superpoder ou ferramenta... (Ex.: 'Pesquisar e interagir com repositórios GitHub via API')")
                        .desired_width(ui.available_width());
                    ui.add(edit);

                    ui.horizontal(|ui| {
                        theme::switch(ui, &mut self.build_native, "Incluir evolução nativa (Rust)")
                            .on_hover_text("Quando ativado, o Alethe também implementa ou altera crates nativas Rust no workspace.");

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let can_build = !self.build_goal.trim().is_empty();
                            let btn = ui.add_enabled_ui(can_build, |ui| {
                                theme::primary(ui, "Construir módulo")
                            }).inner;

                            if btn.clicked() {
                                let goal = self.build_goal.trim().to_string();
                                self.build_goal.clear();
                                action = Some(ModulePageAction::Build {
                                    goal,
                                    native: self.build_native,
                                });
                                self.status_feedback = Some(("Orquestração do novo módulo iniciada!".into(), std::time::Instant::now()));
                            }
                        });
                    });
                });
            });

            ui.add_space(8.0);

            // ------------------------------------------------------------------ Lista de Módulos
            let modules = registry.list();

            // Módulos do Núcleo (Core)
            theme::section(
                ui,
                "Módulos do Núcleo (Core)",
                "Subcomponentes vitais do S.A.G.E. (ui, voice, listening, text, persona, avatar, brain).",
            );

            let core_modules: Vec<&LoadedModule> = modules
                .iter()
                .filter(|m| m.manifest.kind == ModuleKind::Core || CORE_MODULE_IDS.contains(&m.manifest.id.as_str()))
                .collect();

            if core_modules.is_empty() {
                ui.label(theme::muted(ui, "Nenhum módulo de núcleo registrado."));
            } else {
                for m in core_modules {
                    self.render_module_item(ui, registry, m, true);
                    ui.add_space(8.0);
                }
            }

            ui.add_space(14.0);

            // Superpoderes (Capabilities)
            theme::section(
                ui,
                "Superpoderes (Capabilities)",
                "Ferramentas e extensões adicionais carregadas a partir da pasta modules/.",
            );

            let cap_modules: Vec<&LoadedModule> = modules
                .iter()
                .filter(|m| m.manifest.kind != ModuleKind::Core && !CORE_MODULE_IDS.contains(&m.manifest.id.as_str()))
                .collect();

            if cap_modules.is_empty() {
                theme::card(ui).inner_margin(Margin::same(20)).show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(theme::bold("Nenhum superpoder instalado ainda").size(theme::size::TITLE).color(p.text));
                        ui.label(theme::muted(
                            ui,
                            "Use o Construtor de Módulos acima para criar um superpoder ou adicione pastas de skills em modules/.",
                        ));
                    });
                });
            } else {
                for m in cap_modules {
                    self.render_module_item(ui, registry, m, false);
                    ui.add_space(8.0);
                }
            }
        });

        action
    }

    /// Renderiza um cartão de módulo (do núcleo ou superpoder) com switch, badge,
    /// ferramentas e editor expansível de INSTRUCTIONS.md e config.json.
    fn render_module_item(
        &mut self,
        ui: &mut egui::Ui,
        registry: &Arc<sage_core::ModuleRegistry>,
        m: &LoadedModule,
        is_core: bool,
    ) {
        let p = theme::palette(ui);
        let mod_id = m.manifest.id.clone();
        let is_expanded = self.expanded_modules.contains(&mod_id);
        let cfg_pretty = || serde_json::to_string_pretty(&m.config).unwrap_or_else(|_| "{}".into());

        theme::card(ui).inner_margin(Margin::same(14)).show(ui, |ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;

                    // Ícone identificador
                    let icon = if is_core { Icon::PanelRight } else { Icon::Puzzle };
                    let (icon_rect, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
                    ui.painter().rect_filled(icon_rect, CornerRadius::same(6), p.surface_hi);
                    theme::paint_icon(ui.painter(), icon, icon_rect.center(), 16.0, p.accent);

                    // Nome e ID
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.horizontal(|ui| {
                            ui.label(theme::bold(&m.manifest.name).size(14.5).color(p.text));
                            ui.label(RichText::new(format!("({})", m.manifest.id)).size(11.5).monospace().color(p.subtle));
                        });
                        if !m.manifest.description.is_empty() {
                            ui.label(RichText::new(&m.manifest.description).size(12.5).color(p.muted));
                        }
                    });

                    // Lado direito: Tools count, Status badge, Switch liga/desliga
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;

                        // Switch tátil liga/desliga
                        let mut enabled = m.manifest.enabled;
                        if theme::switch(ui, &mut enabled, "").changed() {
                            let _ = registry.set_enabled(&m.manifest.id, enabled);
                        }

                        // Badge de status
                        let status_col = if m.manifest.enabled { p.ok } else { p.muted };
                        let status_text = if m.manifest.enabled { "Ativo" } else { "Desativado" };
                        theme::badge(ui, status_col, status_text);

                        // Contagem de tools
                        let tools_str = match m.manifest.tools.len() {
                            0 => "0 tools".to_string(),
                            1 => "1 tool".to_string(),
                            n => format!("{n} tools"),
                        };
                        theme::badge(ui, p.accent_soft, &tools_str);
                    });
                });

                ui.add_space(4.0);

                // Linha de controle para expandir o editor ao vivo
                let exp_label = if is_expanded {
                    "Recolher editor de instruções e configuração ▲"
                } else {
                    "Editar INSTRUCTIONS.md e config.json ▼"
                };

                let exp_resp = ui.horizontal(|ui| {
                    ui.link(RichText::new(exp_label).size(12.0).color(p.accent))
                }).inner;

                if exp_resp.clicked() {
                    if is_expanded {
                        self.expanded_modules.remove(&mod_id);
                    } else {
                        self.expanded_modules.insert(mod_id.clone());
                        // Inicializa rascunhos se ainda não existirem
                        self.instructions_drafts.entry(mod_id.clone()).or_insert_with(|| m.instructions.clone());
                        self.config_drafts.entry(mod_id.clone()).or_insert_with(&cfg_pretty);
                    }
                }

                // Editor Expansível ao vivo
                if is_expanded {
                    ui.add_space(6.0);
                    egui::Frame::new()
                        .fill(p.bg)
                        .stroke(Stroke::new(1.0, p.border))
                        .corner_radius(CornerRadius::same(theme::RADIUS))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            let cur_tab = *self.editor_tabs.entry(mod_id.clone()).or_insert(EditorTab::Instructions);

                            ui.horizontal(|ui| {
                                let mut tab = cur_tab;
                                if theme::segmented(
                                    ui,
                                    &format!("mod_tab_{}", mod_id),
                                    &mut tab,
                                    &[
                                        (EditorTab::Instructions, "INSTRUCTIONS.md"),
                                        (EditorTab::Config, "config.json"),
                                    ],
                                ) {
                                    self.editor_tabs.insert(mod_id.clone(), tab);
                                }

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if theme::primary(ui, "Salvar e aplicar").clicked() {
                                        let inst_content = self.instructions_drafts.entry(mod_id.clone()).or_insert_with(|| m.instructions.clone()).clone();
                                        let cfg_content = self.config_drafts.entry(mod_id.clone()).or_insert_with(&cfg_pretty).clone();

                                        let res_inst = registry.save_instructions(&mod_id, &inst_content);
                                        let res_cfg = registry.save_config(&mod_id, &cfg_content);

                                        if res_inst.is_ok() && res_cfg.is_ok() {
                                            self.status_feedback = Some((
                                                format!("Módulo '{}' salvo e aplicado com sucesso!", mod_id),
                                                std::time::Instant::now(),
                                            ));
                                        } else {
                                            self.status_feedback = Some((
                                                format!("Erro ao salvar alterações no módulo '{}'", mod_id),
                                                std::time::Instant::now(),
                                            ));
                                        }
                                    }
                                });
                            });

                            ui.add_space(8.0);

                            match cur_tab {
                                EditorTab::Instructions => {
                                    let draft = self.instructions_drafts.entry(mod_id.clone()).or_insert_with(|| m.instructions.clone());
                                    let edit = egui::TextEdit::multiline(draft)
                                        .font(TextStyle::Monospace)
                                        .desired_rows(8)
                                        .desired_width(ui.available_width());
                                    ui.add(edit);
                                }
                                EditorTab::Config => {
                                    let draft = self.config_drafts.entry(mod_id.clone()).or_insert_with(&cfg_pretty);
                                    let edit = egui::TextEdit::multiline(draft)
                                        .font(TextStyle::Monospace)
                                        .desired_rows(6)
                                        .desired_width(ui.available_width());
                                    ui.add(edit);
                                }
                            }
                        });
                }
            });
        });
    }
}
