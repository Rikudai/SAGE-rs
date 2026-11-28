//! `config/ai_routing.yaml`: o que a página "IAs" grava por cima do `playbooks.yaml`.
//!
//! O `playbooks.yaml` continua sendo a fonte comentada (playbooks, fases, perfis). Este
//! arquivo guarda só as escolhas de roteamento do usuário: o ranking de modelos de cada
//! papel do cérebro (lead, triagem, revisão), a rota de cada tipo de unidade (provedores
//! em ordem, tier mínimo, CLI ou API), a tabela de tiers, provedores desligados e os
//! limites de cota. Ele é aplicado depois do `playbooks.yaml` ao carregar; apagá-lo volta
//! ao padrão.
//!
//! Regras de roteamento seguidas pelo preset recomendado (ver docs/brain/AI_ROUTING.md):
//! lead forte e workers baratos (o "plan big, execute small" do sistema multiagente da
//! Anthropic), triagem no modelo mais rápido, revisão de correção no tier padrão de outro
//! provedor, código nas CLIs de assinatura e leitura em volume nos modelos baratos de
//! contexto longo.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Context;
use serde::{Deserialize, Serialize};

use sage_core::llm::{ModelRef, Tier};

use crate::playbooks::{Playbooks, TierModel, TierTable, is_cli_provider};

/// Nome do arquivo, ao lado do `playbooks.yaml`.
pub const ROUTING_FILE: &str = "ai_routing.yaml";

/// Tipos de unidade que o plano usa (`UnitKind::as_str`), com nome e descrição para a UI.
pub const KINDS: &[(&str, &str, &str)] = &[
    ("code", "Código", "Editar e testar projetos numa pasta (agentes de CLI: Codex, Claude, Antigravity)."),
    ("pc", "Controle do PC", "Abrir programas, mexer em arquivos e janelas pelas ferramentas do S.A.G.E."),
    ("read", "Leitura e pesquisa", "Ler muitos arquivos ou páginas e devolver um resumo com evidências."),
    ("write-text", "Escrita", "Redigir textos, relatórios e mensagens."),
];

/// Níveis de esforço aceitos pelos provedores.
pub const EFFORTS: &[&str] = &["", "low", "medium", "high", "xhigh"];

fn yes() -> bool {
    true
}

/// Um modelo num ranking (a ordem da lista é a ordem de tentativa).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct RankedModel {
    pub provider: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// Desligado fica na lista (mantém a posição) mas não é tentado.
    #[serde(default = "yes")]
    pub enabled: bool,
}

impl RankedModel {
    pub fn new(provider: &str, model: &str, effort: Option<&str>) -> Self {
        Self { provider: provider.into(), model: model.into(), effort: effort.map(Into::into), enabled: true }
    }

    pub fn to_ref(&self) -> ModelRef {
        ModelRef {
            provider: self.provider.clone(),
            model: self.model.clone(),
            effort: self.effort.clone().filter(|e| !e.trim().is_empty()),
        }
    }

    pub fn from_ref(m: &ModelRef) -> Self {
        Self { provider: m.provider.clone(), model: m.model.clone(), effort: m.effort.clone(), enabled: true }
    }

    /// Rótulo igual ao `ModelRef::label` ("groq:openai/gpt-oss-120b@high").
    pub fn label(&self) -> String {
        self.to_ref().label()
    }
}

/// Rota de um tipo de unidade.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct KindRoute {
    /// Provedores em ordem de preferência; vazio usa a ordem global.
    #[serde(default)]
    pub providers: Vec<String>,
    /// O tier da unidade nunca fica abaixo deste.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_tier: Option<Tier>,
    /// `true`: agente de CLI primeiro; `false`: modelo de API primeiro; vazio: só código usa CLI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefer_cli: Option<bool>,
}

/// O arquivo inteiro. Cada campo vazio (`None`) mantém o valor do `playbooks.yaml`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct AiRouting {
    #[serde(default)]
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead: Option<Vec<RankedModel>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub triage: Option<Vec<RankedModel>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<Vec<RankedModel>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tiers: Option<TierTable>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub kinds: BTreeMap<String, KindRoute>,
    /// Ordem global de provedores.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub providers: Option<Vec<String>>,
    /// Provedores que o cérebro não usa em nenhum papel.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disabled: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub critical_threshold: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_at: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_concurrent: Option<usize>,
}

const HEADER: &str = "# S.A.G.E. — roteamento de IAs (gravado pela página \"IAs\").\n\
# Aplicado por cima do playbooks.yaml; apague este arquivo para voltar ao padrão.\n";

impl AiRouting {
    /// `config/ai_routing.yaml` ao lado do `playbooks.yaml` dado.
    pub fn path_for(playbooks: &Path) -> PathBuf {
        playbooks.with_file_name(ROUTING_FILE)
    }

    /// Lê o arquivo; `Ok(None)` quando ele não existe.
    pub fn load(path: &Path) -> anyhow::Result<Option<Self>> {
        match std::fs::read_to_string(path) {
            Ok(raw) => {
                let r: AiRouting = serde_yaml::from_str(raw.trim_start_matches('\u{feff}'))
                    .with_context(|| format!("{} inválido", path.display()))?;
                Ok(Some(r))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| format!("lendo {}", path.display())),
        }
    }

    /// Grava de forma atômica (arquivo temporário + rename).
    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        let mut me = self.clone();
        me.version = 1;
        let body = serde_yaml::to_string(&me)?;
        let tmp = path.with_extension("yaml.tmp");
        std::fs::write(&tmp, format!("{HEADER}{body}")).with_context(|| format!("gravando {}", tmp.display()))?;
        std::fs::rename(&tmp, path).with_context(|| format!("gravando {}", path.display()))?;
        Ok(())
    }

    /// O roteamento em vigor nos playbooks dados (já com o arquivo aplicado), para editar.
    pub fn from_playbooks(pb: &Playbooks) -> Self {
        let ranked = |v: &[ModelRef]| v.iter().map(RankedModel::from_ref).collect::<Vec<_>>();
        let mut kinds = pb.kinds.clone();
        for (k, _, _) in KINDS {
            kinds.entry((*k).to_string()).or_default();
        }
        Self {
            version: 1,
            lead: Some(ranked(&pb.lead)),
            triage: Some(ranked(&pb.triage)),
            review: Some(ranked(&pb.review)),
            tiers: Some(pb.tiers.clone()),
            kinds,
            providers: Some(pb.providers.clone()),
            disabled: pb.disabled.clone(),
            profile: pb.profile.clone(),
            critical_threshold: Some(pb.quota.critical_threshold),
            stop_at: Some(pb.quota.stop_at),
            max_concurrent: Some(pb.max_concurrent()),
        }
    }

    /// Aplica por cima dos playbooks. Modelos desligados saem das cadeias; provedores
    /// desligados saem de tudo.
    pub fn apply(&self, pb: &mut Playbooks) {
        let chain = |v: &[RankedModel]| -> Vec<ModelRef> {
            v.iter()
                .filter(|m| m.enabled && !m.provider.trim().is_empty() && !m.model.trim().is_empty())
                .map(RankedModel::to_ref)
                .collect()
        };
        if let Some(v) = &self.lead {
            pb.lead = chain(v);
        }
        if let Some(v) = &self.triage {
            pb.triage = chain(v);
        }
        if let Some(v) = &self.review {
            pb.review = chain(v);
        }
        if let Some(t) = &self.tiers {
            pb.tiers = t.clone();
        }
        for (k, r) in &self.kinds {
            pb.kinds.insert(k.clone(), r.clone());
        }
        if let Some(p) = &self.providers {
            pb.providers = p.clone();
        }
        if let Some(p) = &self.profile {
            pb.profile = Some(p.clone());
        }
        if let Some(c) = self.critical_threshold {
            pb.quota.critical_threshold = c.clamp(1.0, 100.0);
        }
        if let Some(s) = self.stop_at {
            pb.quota.stop_at = s.clamp(1.0, 100.0);
        }
        if let Some(n) = self.max_concurrent {
            pb.max_concurrent = Some(n);
        }
        pb.disabled.clone_from(&self.disabled);
        if !pb.disabled.is_empty() {
            let off = pb.disabled.clone();
            let keep = |p: &String| !off.contains(p);
            pb.lead.retain(|m| keep(&m.provider));
            pb.triage.retain(|m| keep(&m.provider));
            pb.review.retain(|m| keep(&m.provider));
            pb.providers.retain(keep);
            pb.passive.prefer.retain(keep);
            for r in pb.kinds.values_mut() {
                r.providers.retain(keep);
            }
        }
    }

    /// Preset recomendado, montado só com modelos que os playbooks já conhecem.
    ///
    /// - Lead: só modelos fortes (o lead decide tudo; um lead fraco estraga a execução
    ///   inteira, que foi o que aconteceu quando ele caía num "flash-lite").
    /// - Triagem: os mais rápidos e baratos (é chamada em todo pedido).
    /// - Revisão: tier padrão, outro provedor primeiro (julgar código pede tier padrão).
    /// - Código nas CLIs (Codex primeiro: a cota da assinatura que sobra na virada se perde).
    pub fn recommended(pb: &Playbooks) -> Self {
        let mut r = Self::from_playbooks(pb);
        let tier = |t: Tier, p: &str| pb.resolve(t, p, "base").map(|m| RankedModel::from_ref(&m));
        // Lead: tier forte de cada provedor, assinaturas primeiro, nunca o tier barato.
        let lead_order = ["agy", "claude", "codex", "gemini", "groq"];
        let mut lead: Vec<RankedModel> = lead_order.iter().filter_map(|p| tier(Tier::Strong, p)).collect();
        if let Some(std_gemini) = tier(Tier::Standard, "gemini") {
            lead.push(std_gemini);
        }
        dedup(&mut lead);
        // Triagem: o tier barato das APIs rápidas, depois o padrão do Gemini como reserva.
        let mut triage: Vec<RankedModel> = ["groq", "gemini"].iter().filter_map(|p| tier(Tier::Cheap, p)).collect();
        triage.extend(pb.triage.iter().filter(|m| !is_cli_provider(&m.provider)).map(RankedModel::from_ref));
        triage.extend(tier(Tier::Standard, "groq"));
        dedup(&mut triage);
        triage.truncate(5);
        // Revisão: tier padrão, misturando famílias de modelo.
        let mut review: Vec<RankedModel> =
            ["claude", "gemini", "groq", "codex", "agy"].iter().filter_map(|p| tier(Tier::Standard, p)).collect();
        dedup(&mut review);
        r.lead = Some(lead);
        r.triage = Some(triage);
        r.review = Some(review);
        let route = |providers: &[&str], min: Option<Tier>, cli: Option<bool>| KindRoute {
            providers: providers.iter().map(|s| (*s).to_string()).collect(),
            min_tier: min,
            prefer_cli: cli,
        };
        r.kinds = BTreeMap::from([
            ("code".to_string(), route(&["codex", "claude", "agy", "gemini", "groq"], Some(Tier::Standard), Some(true))),
            ("pc".to_string(), route(&["gemini", "groq", "agy", "claude", "codex"], Some(Tier::Standard), Some(false))),
            ("read".to_string(), route(&["gemini", "groq", "agy", "claude", "codex"], None, Some(false))),
            ("write-text".to_string(), route(&["gemini", "claude", "groq", "agy", "codex"], Some(Tier::Standard), Some(false))),
        ]);
        r.critical_threshold = Some(80.0);
        r.stop_at = Some(95.0);
        r.max_concurrent = Some(pb.max_concurrent().min(4));
        r
    }
}

fn dedup(v: &mut Vec<RankedModel>) {
    let mut seen = Vec::new();
    v.retain(|m| {
        let k = (m.provider.clone(), m.model.clone());
        if seen.contains(&k) {
            false
        } else {
            seen.push(k);
            true
        }
    });
}

/// Uma linha da tabela de tiers, para a UI: `tiers[tier][provider]`.
pub fn tier_cell<'a>(t: &'a mut TierTable, tier: Tier, provider: &str) -> &'a mut TierModel {
    t.entry(tier).or_default().entry(provider.to_string()).or_default()
}

// ------------------------------------------------------------------ desempenho observado

/// Desempenho de um modelo nas execuções anteriores (de `data/runs/*/report.json`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModelStats {
    pub calls: u32,
    /// Terminou com DONE ou DONE_WITH_CONCERNS.
    pub done: u32,
    /// O resultado entrou na resposta final.
    pub used: u32,
    pub secs: f64,
    pub tokens: u64,
    pub cost: f64,
    /// Chamadas por tipo de unidade ("code", "pc"...).
    pub kinds: BTreeMap<String, u32>,
}

impl ModelStats {
    pub fn success_pct(&self) -> f64 {
        if self.calls == 0 { 0.0 } else { 100.0 * self.done as f64 / self.calls as f64 }
    }
    pub fn avg_secs(&self) -> f64 {
        if self.calls == 0 { 0.0 } else { self.secs / self.calls as f64 }
    }
    pub fn avg_tokens(&self) -> u64 {
        if self.calls == 0 { 0 } else { self.tokens / self.calls as u64 }
    }
    /// Nota para ordenar: acerto primeiro, depois velocidade (com poucos dados, neutra).
    pub fn score(&self) -> f64 {
        if self.calls == 0 {
            return 50.0;
        }
        // Suaviza com 2 chamadas "neutras" para um acerto isolado não virar 100%.
        let success = 100.0 * (self.done as f64 + 1.0) / (self.calls as f64 + 2.0);
        let speed = 10.0 / (1.0 + self.avg_secs() / 60.0);
        success + speed
    }
}

/// Chave de um modelo nas estatísticas: "provedor:modelo" (sem o esforço).
pub fn stats_key(provider: &str, model: &str) -> String {
    format!("{provider}:{model}")
}

/// Agrega os relatórios dos últimos `days` dias por "provedor:modelo".
pub fn observed_stats(runs_dir: &Path, days: i64) -> BTreeMap<String, ModelStats> {
    let mut out: BTreeMap<String, ModelStats> = BTreeMap::new();
    let cutoff = chrono::Utc::now() - chrono::Duration::days(days);
    let Ok(rd) = std::fs::read_dir(runs_dir) else { return out };
    for e in rd.flatten() {
        let Ok(raw) = std::fs::read_to_string(e.path().join("report.json")) else { continue };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else { continue };
        let started = v
            .get("started_at")
            .and_then(|s| s.as_str())
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok());
        if started.is_some_and(|t| t < cutoff) {
            continue;
        }
        let waves = v.get("waves").and_then(|w| w.as_array()).cloned().unwrap_or_default();
        for w in waves.iter().filter_map(|w| w.get("workers").and_then(|x| x.as_array())).flatten() {
            let s = |k: &str| w.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
            let provider = s("provider");
            // "gemini:gemini-3.1-flash-lite@high" -> "gemini-3.1-flash-lite".
            let label = s("model");
            let model = label.split_once(':').map_or(label.as_str(), |(_, m)| m);
            let model = model.split('@').next().unwrap_or(model);
            if provider.is_empty() || model.is_empty() {
                continue;
            }
            let st = out.entry(stats_key(&provider, model)).or_default();
            st.calls += 1;
            let status = s("status").to_lowercase();
            if status == "done" || status == "done_with_concerns" {
                st.done += 1;
            }
            if w.get("used").and_then(|x| x.as_bool()).unwrap_or(false) {
                st.used += 1;
            }
            st.secs += w.get("duration_secs").and_then(|x| x.as_f64()).unwrap_or(0.0);
            if let Some(u) = w.get("usage") {
                let n = |k: &str| u.get(k).and_then(|x| x.as_u64()).unwrap_or(0);
                st.tokens += n("input_tokens") + n("output_tokens");
                st.cost += u.get("cost_usd").and_then(|x| x.as_f64()).unwrap_or(0.0);
            }
            *st.kinds.entry(s("kind")).or_default() += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pb() -> Playbooks {
        Playbooks::parse(
            r#"
providers: [gemini, groq, claude]
lead:
  - { provider: gemini, model: gemini-3.1-flash-lite }
  - { provider: claude, model: opus, effort: medium }
triage:
  - { provider: groq, model: fast }
tiers:
  cheap:
    gemini: { model: lite }
    groq: { model: fast }
  standard:
    gemini: { model: flash }
    claude: { model: sonnet }
  strong:
    gemini: { model: pro, effort: high }
    claude: { model: opus, effort: medium }
"#,
        )
        .expect("yaml")
    }

    #[test]
    fn apply_replaces_chains_and_drops_disabled() {
        let mut p = pb();
        let mut r = AiRouting::from_playbooks(&p);
        let lead = r.lead.as_mut().unwrap();
        lead[0].enabled = false;
        r.disabled = vec!["groq".into()];
        r.kinds.get_mut("code").unwrap().providers = vec!["claude".into(), "groq".into()];
        r.apply(&mut p);
        assert_eq!(p.lead.len(), 1);
        assert_eq!(p.lead[0].model, "opus");
        assert!(p.triage.is_empty(), "groq desligado sai da triagem");
        assert!(!p.providers.contains(&"groq".to_string()));
        assert_eq!(p.kinds["code"].providers, vec!["claude".to_string()]);
    }

    #[test]
    fn recommended_lead_never_uses_the_cheap_tier() {
        let p = pb();
        let r = AiRouting::recommended(&p);
        let lead = r.lead.unwrap();
        assert!(!lead.is_empty());
        assert!(lead.iter().all(|m| m.model != "lite" && m.model != "gemini-3.1-flash-lite"));
        assert_eq!(lead[0].model, "opus", "assinatura forte primeiro (claude antes do gemini)");
        assert!(r.review.unwrap().iter().all(|m| m.model == "sonnet" || m.model == "flash"));
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = std::env::temp_dir().join(format!("sage-routing-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(ROUTING_FILE);
        assert!(AiRouting::load(&path).unwrap().is_none());
        let r = AiRouting::recommended(&pb());
        r.save(&path).unwrap();
        let back = AiRouting::load(&path).unwrap().unwrap();
        assert_eq!(back.lead, r.lead);
        assert_eq!(back.kinds, r.kinds);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stats_read_reports() {
        let dir = std::env::temp_dir().join(format!("sage-stats-{}", uuid::Uuid::new_v4().simple()));
        let run = dir.join("20261128-000000-aaaa");
        std::fs::create_dir_all(&run).unwrap();
        let now = chrono::Utc::now().to_rfc3339();
        std::fs::write(
            run.join("report.json"),
            format!(
                r#"{{"started_at":"{now}","waves":[{{"workers":[
                {{"provider":"groq","model":"groq:fast@low","kind":"read","status":"done","used":true,"duration_secs":10.0,"usage":{{"input_tokens":100,"output_tokens":50}}}},
                {{"provider":"groq","model":"groq:fast","kind":"pc","status":"failed","used":false,"duration_secs":30.0,"usage":{{"input_tokens":10,"output_tokens":0}}}}
                ]}}]}}"#
            ),
        )
        .unwrap();
        let s = observed_stats(&dir, 30);
        let g = &s["groq:fast"];
        assert_eq!((g.calls, g.done, g.used, g.tokens), (2, 1, 1, 160));
        assert!((g.success_pct() - 50.0).abs() < 0.01);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
