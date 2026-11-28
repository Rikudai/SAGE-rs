//! Página de configurações nativa. Edita um rascunho e grava no config/config.json.

use sage_core::config::{CloudProvider, ModelRef};
use crate::theme;
use sage_core::{paths, Config};

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Geral,
    Voz,
    Volume,
    Modelos,
    Cerebro,
    Personalidade,
    Slime,
}

#[derive(PartialEq, Clone, Copy)]
enum HotkeyTarget {
    Listen,
    Panel,
}

pub struct SettingsPage {
    draft: Config,
    /// O que está valendo agora (o último aplicado) e o estado ao abrir a página.
    applied: Config,
    baseline: Config,
    /// Hora da última edição ainda não aplicada (espera o usuário parar de digitar).
    dirty_since: Option<f64>,
    last_apply: f64,
    tab: Tab,
    msg: String,
    show_keys: bool,
    new_provider: String,
    /// Blocos do prompt de personalidade (id, rótulo, padrão, texto) e o selecionado.
    persona: Vec<(String, String, String, String)>,
    persona_saved: Vec<String>,
    persona_sel: usize,
    persona_dirty: Option<f64>,
    recording: Option<HotkeyTarget>,
}

impl SettingsPage {
    pub fn new(cfg: &Config) -> Self {
        Self {
            draft: cfg.clone(),
            applied: cfg.clone(),
            baseline: cfg.clone(),
            dirty_since: None,
            last_apply: 0.0,
            persona: Vec::new(),
            persona_saved: Vec::new(),
            persona_sel: 0,
            persona_dirty: None,
            tab: Tab::Geral,
            msg: String::new(),
            show_keys: false,
            new_provider: String::new(),
            recording: None,
        }
    }

    /// Chamado ao entrar na página: "Desfazer" volta para o que estava agora.
    pub fn opened(&mut self) {
        self.baseline = self.applied.clone();
        self.msg.clear();
        self.recording = None;
    }

    pub fn is_recording_hotkey(&self) -> bool {
        self.recording.is_some()
    }

    /// Desenha a página; devolve a config nova assim que uma mudança deve valer
    /// (na hora para chaves e listas, 0,5 s depois da última tecla nos campos de texto).
    pub fn ui(&mut self, ui: &mut egui::Ui) -> Option<Config> {
        let p = theme::palette(ui);
        ui.label(theme::bold("Configurações").size(theme::size::HEADING).color(p.text));
        ui.label(theme::muted(ui, "Tudo fica no config/config.json, o mesmo arquivo do SAGE antigo."));
        ui.add_space(14.0);
        theme::segmented(
            ui,
            "settings-tabs",
            &mut self.tab,
            &[
                (Tab::Geral, "Geral"),
                (Tab::Voz, "Voz"),
                (Tab::Volume, "Volume"),
                (Tab::Modelos, "Modelos e chaves"),
                (Tab::Cerebro, "Cérebro"),
                (Tab::Personalidade, "Personalidade"),
                (Tab::Slime, "Slime"),
            ],
        );
        ui.add_space(14.0);
        let (title, desc) = match self.tab {
            Tab::Geral => ("Geral", "Seu nome, atalhos globais e o que o S.A.G.E. pode fazer no PC."),
            Tab::Voz => ("Voz", "Como ele fala (Fish Audio, com Edge TTS de reserva) e como ele ouve você."),
            Tab::Volume => ("Volume", "Controle o volume principal, da voz e dos efeitos sonoros, ou desligue cada canal."),
            Tab::Modelos => ("Modelos e chaves", "Chaves de API e modelos por papel. As chaves ficam só neste PC."),
            Tab::Cerebro => ("Cérebro", "O lead planeja e workers mais baratos executam. Ajuste perfil e limites."),
            Tab::Personalidade => (
                "Personalidade",
                "O prompt que define quem o S.A.G.E. é, como pensa e até onde age sozinho. Salva sozinho e vale no próximo pedido.",
            ),
            Tab::Slime => ("Slime", "O avatar na área de trabalho."),
        };
        let footer_h = 64.0;
        egui::ScrollArea::vertical().max_height(ui.available_height() - footer_h).auto_shrink(false).show(ui, |ui| {
            ui.set_max_width(860.0);
            theme::card(ui).inner_margin(egui::Margin::same(22)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                theme::section(ui, title, desc);
                if self.tab == Tab::Personalidade {
                    self.personalidade(ui);
                    return;
                }
                egui::Grid::new("settings").num_columns(2).spacing([28.0, 14.0]).min_col_width(230.0).show(ui, |ui| {
                    match self.tab {
                        Tab::Geral => self.geral(ui),
                        Tab::Voz => self.voz(ui),
                        Tab::Volume => self.volume(ui),
                        Tab::Modelos => self.modelos(ui),
                        Tab::Cerebro => self.cerebro(ui),
                        Tab::Personalidade => {}
                        Tab::Slime => self.slime(ui),
                    }
                });
            });
            if self.tab == Tab::Modelos {
                ui.add_space(12.0);
                theme::card(ui).inner_margin(egui::Margin::same(22)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    self.providers(ui);
                });
            }
            ui.add_space(8.0);
        });
        ui.add_space(6.0);
        let mut saved = None;
        let now = ui.input(|i| i.time);
        if !same(&self.draft, &self.applied) {
            let since = *self.dirty_since.get_or_insert(now);
            let typing = ui.ctx().memory(|m| m.focused().is_some());
            let ready = if typing { now - since >= 0.5 } else { now - self.last_apply >= 0.15 };
            if ready {
                self.last_apply = now;
                saved = self.apply();
            } else {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
            }
        } else {
            self.dirty_since = None;
        }
        // Digitando: reinicia a espera a cada tecla.
        if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Text(_) | egui::Event::Key { .. }))) {
            if self.dirty_since.is_some() && self.dirty_since.map_or(false, |t| now - t < 5.0) {
                self.dirty_since = Some(now);
            }
        }
        ui.separator();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let changed = !same(&self.baseline, &self.applied);
            if ui
                .add_enabled_ui(changed, |ui| theme::button(ui, theme::Kind::Secondary, "Desfazer alterações"))
                .inner
                .clicked()
            {
                self.draft = self.baseline.clone();
                saved = self.apply();
                self.msg = "Voltei para como estava ao abrir as configurações.".into();
            }
            let msg = if self.msg.is_empty() { "As mudanças valem na hora e ficam salvas sozinhas." } else { &self.msg };
            let color = if msg.starts_with("Não") { p.err } else { p.muted };
            ui.label(egui::RichText::new(msg).size(13.0).color(color));
        });
        saved
    }

    fn apply(&mut self) -> Option<Config> {
        self.dirty_since = None;
        match self.draft.save(&paths::config_file()) {
            Ok(()) => {
                self.applied = self.draft.clone();
                self.msg = "Aplicado e salvo.".into();
                Some(self.draft.clone())
            }
            Err(e) => {
                // Mesmo sem gravar, a mudança vale nesta sessão.
                self.applied = self.draft.clone();
                self.msg = format!("Não consegui salvar o config.json ({e}); a mudança vale só até fechar o S.A.G.E.");
                Some(self.draft.clone())
            }
        }
    }

    fn personalidade(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette(ui);
        if self.persona.is_empty() {
            self.persona = sage_core::persona::editable_blocks()
                .into_iter()
                .map(|b| (b.id.to_string(), b.label.to_string(), b.default.to_string(), b.text))
                .collect();
            self.persona_saved = self.persona.iter().map(|b| b.3.clone()).collect();
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            for i in 0..self.persona.len() {
                let kind = if i == self.persona_sel { theme::Kind::Primary } else { theme::Kind::Secondary };
                let changed = self.persona[i].3.trim() != self.persona[i].2.trim();
                let label = if changed { format!("{} •", self.persona[i].1) } else { self.persona[i].1.clone() };
                if theme::pill(ui, kind, &label).clicked() {
                    self.persona_sel = i;
                }
            }
        });
        ui.add_space(10.0);
        let sel = self.persona_sel.min(self.persona.len().saturating_sub(1));
        let Some(block) = self.persona.get_mut(sel) else { return };
        let resp = ui.add(
            egui::TextEdit::multiline(&mut block.3)
                .font(egui::TextStyle::Monospace)
                .desired_rows(18)
                .desired_width(f32::INFINITY)
                .margin(egui::Margin::same(12)),
        );
        let now = ui.input(|i| i.time);
        if resp.changed() {
            self.persona_dirty = Some(now);
        }
        ui.add_space(8.0);
        let mut msg = String::new();
        ui.horizontal(|ui| {
            let is_default = block.3.trim() == block.2.trim();
            if ui
                .add_enabled_ui(!is_default, |ui| theme::button(ui, theme::Kind::Secondary, "Restaurar o padrão deste bloco"))
                .inner
                .clicked()
            {
                block.3 = block.2.clone();
                self.persona_dirty = Some(now - 10.0);
            }
            ui.label(egui::RichText::new(format!("{} caracteres", block.3.chars().count())).size(12.0).color(p.subtle));
        });
        if let Some(t) = self.persona_dirty {
            if now - t >= 0.6 {
                self.persona_dirty = None;
                let blocks: Vec<(String, String)> = self.persona.iter().map(|b| (b.0.clone(), b.3.clone())).collect();
                msg = match sage_core::persona::save_blocks(&blocks) {
                    Ok(()) => {
                        self.persona_saved = self.persona.iter().map(|b| b.3.clone()).collect();
                        "Personalidade salva. Vale a partir do próximo pedido.".into()
                    }
                    Err(e) => format!("Não consegui salvar data/persona.json ({e})."),
                };
            } else {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
            }
        }
        if !msg.is_empty() {
            self.msg = msg;
        }
    }

    fn geral(&mut self, ui: &mut egui::Ui) {
        let mut name = self.draft.user_name.clone().unwrap_or_default();
        field_label(ui, "Seu nome");
        if ui.text_edit_singleline(&mut name).changed() {
            self.draft.user_name = Some(name).filter(|n| !n.trim().is_empty());
        }
        ui.end_row();
        check(ui, "Ações no PC (ferramentas)", &mut self.draft.enable_actions);
        check(ui, "PowerShell liberado", &mut self.draft.enable_shell_tools);
        check(ui, "Acesso total ao PC (sem pedir aprovação)", &mut self.draft.full_access);
        combo(ui, "Atualizar ao abrir (auto, check, off)", &mut self.draft.update_on_start, &["auto", "check", "off"]);
        field_label(ui, "Atalho: segurar para falar");
        self.hotkey_field(ui, HotkeyTarget::Listen, "ctrl+shift+space");
        ui.end_row();
        field_label(ui, "Atalho: abrir o chat");
        self.hotkey_field(ui, HotkeyTarget::Panel, "alt+j");
        ui.end_row();
        check(ui, "Sons de evento", &mut self.draft.enable_sfx);
    }

    fn hotkey_field(&mut self, ui: &mut egui::Ui, target: HotkeyTarget, default: &str) {
        if self.recording == Some(target) {
            ui.ctx().request_repaint();
            let events = ui.input(|i| i.events.clone());
            for event in events {
                if let egui::Event::Key { key, pressed: true, modifiers, .. } = event {
                    if key == egui::Key::Escape {
                        self.recording = None;
                        self.msg = "Gravação de atalho cancelada.".into();
                        break;
                    }
                    if let Some(spec) = crate::hotkeys::from_egui_key(modifiers, key) {
                        if crate::hotkeys::parse(&spec).is_some() {
                            match target {
                                HotkeyTarget::Listen => self.draft.hotkey_listen = spec.clone(),
                                HotkeyTarget::Panel => self.draft.hotkey_panel = spec.clone(),
                            }
                            self.recording = None;
                            self.msg = format!("Atalho gravado: {spec}");
                            let now = ui.input(|i| i.time);
                            self.dirty_since = Some(now - 10.0);
                            break;
                        }
                    }
                }
            }
        }

        let p = theme::palette(ui);
        let (spec_str, is_default) = match target {
            HotkeyTarget::Listen => (self.draft.hotkey_listen.clone(), self.draft.hotkey_listen == default),
            HotkeyTarget::Panel => (self.draft.hotkey_panel.clone(), self.draft.hotkey_panel == default),
        };
        let parts = crate::hotkeys::display_parts(&spec_str);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if parts.is_empty() {
                    ui.label(theme::muted(ui, "(nenhum)"));
                } else {
                    for part in &parts {
                        egui::Frame::new()
                            .fill(p.surface_hi)
                            .stroke(egui::Stroke::new(1.0, p.border_strong))
                            .corner_radius(egui::CornerRadius::same(6))
                            .inner_margin(egui::Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.label(theme::bold(part).size(12.5).color(p.text));
                            });
                    }
                }
            });

            if self.recording == Some(target) {
                if theme::button(ui, theme::Kind::Danger, "Pressione as teclas… (Esc cancela)").clicked() {
                    self.recording = None;
                    self.msg = "Gravação de atalho cancelada.".into();
                }
            } else if theme::button(ui, theme::Kind::Secondary, "Gravar atalho").clicked() {
                self.recording = Some(target);
            }

            if ui
                .add_enabled_ui(!is_default, |ui| theme::button(ui, theme::Kind::Ghost, "Padrão"))
                .inner
                .clicked()
            {
                match target {
                    HotkeyTarget::Listen => self.draft.hotkey_listen = default.to_string(),
                    HotkeyTarget::Panel => self.draft.hotkey_panel = default.to_string(),
                }
                self.recording = None;
                self.msg = format!("Atalho restaurado para o padrão: {default}");
                let now = ui.input(|i| i.time);
                self.dirty_since = Some(now - 10.0);
            }
        });
    }

    fn voz(&mut self, ui: &mut egui::Ui) {
        let show = self.show_keys;
        let d = &mut self.draft;
        check(ui, "Voz ligada", &mut d.voice_enabled);
        check(ui, "Cumprimentar ao iniciar", &mut d.speak_greetings);
        check(ui, "Pausar música/vídeo enquanto falo ou ouço", &mut d.pause_media_while_speaking);
        combo(ui, "Provedor de voz (local = no PC, sem API)", &mut d.tts_provider, &["local", "fish_audio", "edge"]);
        secret(ui, "Fish Audio: chave", &mut d.fish_audio_api_key, show);
        text(ui, "Fish Audio: voz (reference_id)", &mut d.fish_audio_reference_id);
        text(ui, "Fish Audio: modelo", &mut d.fish_audio_model);
        text(ui, "Edge TTS: voz", &mut d.voice_name);
        text(ui, "Edge TTS: velocidade", &mut d.voice_rate);
        text(ui, "Edge TTS: tom", &mut d.voice_pitch);
        field_label(ui, "Volume dos efeitos");
        ui.add(egui::Slider::new(&mut d.effects_volume, 0.0..=1.0).text("volume"));
        ui.end_row();
        let before = d.voice_profile.clone();
        combo(ui, "Perfil de voz", &mut d.voice_profile, &["rimuru", "sabio", "classica"]);
        if d.voice_profile != before {
            // Trocar de perfil troca a voz da Fish Audio junto.
            d.fish_audio_reference_id = sage_voice::get_profile(Some(&d.voice_profile)).fish_model_id.to_string();
        }
        let mut wake = d.wake_words.join(", ");
        field_label(ui, "Palavras de ativação");
        if ui.text_edit_singleline(&mut wake).changed() {
            d.wake_words = wake.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        }
        ui.end_row();
        list(ui, "Modelos de transcrição", &mut d.transcribe_models);
    }

    fn volume(&mut self, ui: &mut egui::Ui) {
        let d = &mut self.draft;
        volume_slider(ui, "Volume principal", &mut d.master_volume, true);
        check(ui, "Voz ligada", &mut d.voice_enabled);
        let voice_on = d.voice_enabled;
        volume_slider(ui, "Volume da voz", &mut d.tts_volume, voice_on);
        check(ui, "Efeitos sonoros ligados", &mut d.enable_sfx);
        let sfx_on = d.enable_sfx;
        volume_slider(ui, "Volume dos efeitos", &mut d.effects_volume, sfx_on);
    }

    fn modelos(&mut self, ui: &mut egui::Ui) {
        check(ui, "Mostrar chaves", &mut self.show_keys);
        let show = self.show_keys;
        let d = &mut self.draft;
        secret(ui, "Gemini (AI Studio): chave", &mut d.gemini_api_key, show);
        text(ui, "Gemini: modelo rápido", &mut d.gemini_model);
        text(ui, "Gemini: visão", &mut d.vision_model);
        text(ui, "Gemini: código", &mut d.code_model);
        model_ref(ui, "Cadeia: modelo rápido", &mut d.model_config.fast);
        model_ref(ui, "Cadeia: cérebro", &mut d.model_config.brain);
        check(ui, "Claude Code como worker", &mut d.claude_enabled);
        text(ui, "Claude: modelo de agente", &mut d.claude_agent_model);
        check(ui, "Antigravity (agy) como worker", &mut d.antigravity_enabled);
        text(ui, "agy: caminho do executável", &mut d.agy_path);
        text(ui, "agy: modelo", &mut d.antigravity_model);
    }

    fn providers(&mut self, ui: &mut egui::Ui) {
        theme::section(ui, "Provedores de nuvem", "Groq, OpenRouter, Cerebras e outros compatíveis com a API da OpenAI.");
        let show = self.show_keys;
        let mut remove = None;
        for (id, p) in self.draft.cloud_providers.iter_mut() {
            let status = if p.enabled { theme::RowStatus::Ok } else { theme::RowStatus::None };
            let meta = if p.enabled { "ligado" } else { "desligado" };
            let title = if p.model.is_empty() { id.clone() } else { format!("{id} · {}", p.model) };
            theme::disclosure(ui, egui::Id::unique(("prov", id.as_str())), false, status, &title, meta, true, |ui| {
                ui.add_space(4.0);
                ui.indent(("prov-body", id.as_str()), |ui| {
                    egui::Grid::new(format!("prov-{id}")).num_columns(2).spacing([20.0, 10.0]).show(ui, |ui| {
                        check(ui, "Ligado", &mut p.enabled);
                        secret(ui, "Chave", &mut p.api_key, show);
                        text(ui, "Modelo", &mut p.model);
                        list(ui, "Modelos reserva", &mut p.fallback_models);
                        let mut url = p.base_url.clone().unwrap_or_default();
                        field_label(ui, "Base URL (opcional)");
                        if ui.text_edit_singleline(&mut url).changed() {
                            p.base_url = Some(url).filter(|u| !u.trim().is_empty());
                        }
                        ui.end_row();
                    });
                    ui.add_space(6.0);
                    if theme::button(ui, theme::Kind::Danger, "Remover provedor").clicked() {
                        remove = Some(id.clone());
                    }
                });
                ui.add_space(8.0);
            });
            ui.add_space(2.0);
        }
        if let Some(id) = remove {
            self.draft.cloud_providers.remove(&id);
        }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.new_provider).hint_text("id do provedor, ex.: groq").desired_width(220.0));
            if theme::icon_text_button(ui, theme::Kind::Secondary, theme::Icon::Plus, "Adicionar provedor").clicked() && !self.new_provider.trim().is_empty() {
                self.draft
                    .cloud_providers
                    .insert(self.new_provider.trim().to_lowercase(), CloudProvider { enabled: true, ..Default::default() });
                self.new_provider.clear();
            }
        });
    }

    fn cerebro(&mut self, ui: &mut egui::Ui) {
        let d = &mut self.draft;
        let mut profile = d.brain_profile.clone().unwrap_or_else(|| "base".into());
        combo(ui, "Perfil", &mut profile, &["base", "savings", "aggressive"]);
        d.brain_profile = Some(profile);
        let mut max_workers = d.brain_max_workers.unwrap_or(6);
        field_label(ui, "Máximo de workers por execução");
        ui.add(egui::DragValue::new(&mut max_workers).range(1..=12));
        d.brain_max_workers = Some(max_workers);
        ui.end_row();
        let mut cost = d.brain_max_cost_usd.unwrap_or(0.0);
        field_label(ui, "Teto de custo por execução (US$, 0 = sem teto)");
        ui.add(egui::DragValue::new(&mut cost).range(0.0..=50.0).speed(0.05));
        d.brain_max_cost_usd = Some(cost).filter(|c| *c > 0.0);
        ui.end_row();
        field_label(ui, "Memória e skills");
        ui.horizontal(|ui| {
            if theme::button(ui, theme::Kind::Secondary, "Abrir a memória").clicked() {
                let _ = std::process::Command::new("explorer").arg(paths::data().join("memory")).spawn();
            }
            if theme::button(ui, theme::Kind::Secondary, "Abrir as skills do S.A.G.E.").clicked() {
                let _ = std::process::Command::new("explorer").arg(paths::root().join("skills")).spawn();
            }
        });
        ui.end_row();
        field_label(ui, "Playbooks");
        if theme::button(ui, theme::Kind::Secondary, "Abrir playbooks.yaml").clicked() {
            let _ = std::process::Command::new("cmd")
                .args(["/c", "start", "", &paths::playbooks_file().to_string_lossy()])
                .spawn();
        }
        ui.end_row();
    }

    fn slime(&mut self, ui: &mut egui::Ui) {
        let d = &mut self.draft;
        check(ui, "Mostrar o slime na tela", &mut d.enable_desktop_pet);
        check(ui, "Andar pela tela", &mut d.enable_pet_walking);
        check(ui, "Vontade própria", &mut d.pet_free_will);
        combo(ui, "Forma", &mut d.pet_form, &["slime", "humano", "alado"]);
        combo(ui, "Personalidade", &mut d.pet_personality, &["brincalhao", "calmo", "curioso", "dorminhoco", "serio"]);
        slider(ui, "Tamanho", &mut d.pet_scale, 0.5..=2.0, 1.0);
        slider(ui, "Opacidade", &mut d.pet_opacity, 0.1..=1.0, 1.0);
        slider(ui, "Atividade", &mut d.pet_activity, 0.0..=1.0, 0.6);
        slider(ui, "Raio da coleira (px)", &mut d.pet_leash_radius, 0.0..=800.0, 260.0);
    }
}

fn same(a: &Config, b: &Config) -> bool {
    serde_json::to_value(a).ok() == serde_json::to_value(b).ok()
}

fn field_label(ui: &mut egui::Ui, text: &str) {
    let p = theme::palette(ui);
    ui.label(egui::RichText::new(text).color(p.muted));
}

fn check(ui: &mut egui::Ui, text: &str, v: &mut bool) {
    field_label(ui, text);
    theme::switch(ui, v, "").widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *v, text));
    ui.end_row();
}

fn text(ui: &mut egui::Ui, label: &str, v: &mut String) {
    field_label(ui, label);
    ui.add(egui::TextEdit::singleline(v).desired_width(360.0));
    ui.end_row();
}

fn secret(ui: &mut egui::Ui, label: &str, v: &mut String, show: bool) {
    field_label(ui, label);
    ui.add(egui::TextEdit::singleline(v).password(!show).desired_width(360.0));
    ui.end_row();
}

fn list(ui: &mut egui::Ui, label: &str, v: &mut Vec<String>) {
    let mut s = v.join(", ");
    field_label(ui, label);
    if ui.add(egui::TextEdit::singleline(&mut s).desired_width(360.0)).changed() {
        *v = s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
    }
    ui.end_row();
}

fn combo(ui: &mut egui::Ui, label: &str, v: &mut String, options: &[&str]) {
    field_label(ui, label);
    egui::ComboBox::from_id_salt(label).selected_text(v.clone()).show_ui(ui, |ui| {
        for o in options {
            ui.selectable_value(v, o.to_string(), *o);
        }
    });
    ui.end_row();
}

fn slider(ui: &mut egui::Ui, label: &str, v: &mut Option<f32>, range: std::ops::RangeInclusive<f32>, default: f32) {
    let mut x = v.unwrap_or(default);
    field_label(ui, label);
    if ui.add(egui::Slider::new(&mut x, range)).changed() {
        *v = Some(x);
    }
    ui.end_row();
}

fn volume_slider(ui: &mut egui::Ui, label: &str, v: &mut f32, enabled: bool) {
    field_label(ui, label);
    let mut pct = (v.clamp(0.0, 1.0) * 100.0).round();
    let resp = ui.add_enabled(
        enabled,
        egui::Slider::new(&mut pct, 0.0..=100.0)
            .step_by(1.0)
            .suffix("%"),
    );
    if resp.changed() {
        *v = (pct / 100.0).clamp(0.0, 1.0);
    }
    ui.end_row();
}

fn model_ref(ui: &mut egui::Ui, label: &str, m: &mut ModelRef) {
    field_label(ui, label);
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut m.provider).desired_width(90.0).hint_text("provedor"));
        ui.add(egui::TextEdit::singleline(&mut m.model).desired_width(260.0).hint_text("modelo"));
    });
    ui.end_row();
}
