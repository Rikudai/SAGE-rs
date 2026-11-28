//! Motor Construtor de Módulos e Superpoderes do S.A.G.E.
//!
//! Constrói ou aprimora módulos declarativos (hot-reload em `C:\SAGE\modules\<id>\`)
//! ou evolui o código nativo em Rust (`scope: "native"`).
//! Usa o melhor agente CLI disponível (Claude -> Codex -> Antigravity) com acesso
//! total ao PC e à internet, emitindo eventos em tempo real no EventBus.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::json;

use sage_core::events::{EventBus, SageEvent};
use sage_core::llm::{AgentCli, AgentMode, AgentTask, DeltaSink, ModelHub, Tier, Usage, WorkerStatus};
use sage_core::modules::ModuleRegistry;
use sage_core::tools::ToolResult;

const AGENT_TIMEOUT_SECS: u64 = 30 * 60; // 30 minutos

pub struct ModuleBuilder {
    root: PathBuf,
    registry: Arc<ModuleRegistry>,
    hub: Arc<dyn ModelHub>,
    bus: EventBus,
}

impl ModuleBuilder {
    pub fn new(root: PathBuf, registry: Arc<ModuleRegistry>, hub: Arc<dyn ModelHub>, bus: EventBus) -> Self {
        Self { root, registry, hub, bus }
    }

    /// Constrói ou aprimora um módulo usando o melhor agente de raciocínio disponível.
    ///
    /// - `name`: identificador sugerido ou nome amigável do módulo (se vazio, gerado do goal).
    /// - `goal`: especificação do superpoder, funcionalidade ou alteração desejada.
    /// - `scope`: `"module"` (padrão hot-reload em C:\SAGE\modules\) ou `"native"` (altera Rust nativo + módulo).
    pub async fn build(&self, name: &str, goal: &str, scope: &str) -> ToolResult {
        let goal = goal.trim();
        if goal.is_empty() {
            return ToolResult::err("Informe o objetivo ('goal') do módulo a ser construído.");
        }

        let scope = match scope.trim().to_lowercase().as_str() {
            "native" | "nativo" | "rust" => "native",
            _ => "module",
        };

        // 1. Coleta todos os agentes de código instalados em ordem de prioridade com fallback (agy -> codex -> claude).
        let preferred_providers = ["agy", "codex", "claude"];
        let available_agents: Vec<(String, Arc<dyn AgentCli>)> = preferred_providers
            .iter()
            .filter_map(|&provider| {
                self.hub
                    .agent(provider)
                    .filter(|c| c.installed())
                    .map(|agent| (provider.to_string(), agent))
            })
            .collect();

        if available_agents.is_empty() {
            return ToolResult::err(
                "Nenhum agente de código (Antigravity, Codex ou Claude Code) está instalado e disponível no ModelHub."
            );
        }

        // 2. Determina o identificador canônico (slug) do módulo.
        let id_slug = if name.trim().is_empty() {
            slugify(goal)
        } else {
            slugify(name)
        };

        let run_id = format!("build-{}", chrono::Local::now().format("%Y%m%d-%H%M%S"));
        let title = format!("Construção do Módulo: {}", id_slug);
        let modules_root = self.registry.root();
        let target_module_dir = modules_root.join(&id_slug);
        let alethe_orchestrator = std::env::var("USERPROFILE")
            .or_else(|_| std::env::var("HOME"))
            .map(|h| PathBuf::from(h).join(".gemini").join("config").join("skills").join("alethe").join("scripts").join("orchestrate.py"))
            .unwrap_or_else(|_| PathBuf::from("orchestrate.py"));
        let alethe_orchestrator_str = alethe_orchestrator.display().to_string();

        // 3. Emite eventos no EventBus para o painel lateral da UI e os workers do slime.
        self.bus.emit(SageEvent::PlanReady {
            run_id: run_id.clone(),
            title: title.clone(),
            playbook: "module-builder".into(),
            why: format!("Construir módulo '{id_slug}' (escopo: {scope}): {}", short(goal, 120)),
            units: vec![
                "especificacao_arquitetura".into(),
                "implementacao_scripts".into(),
                "validacao_registro".into(),
            ],
        });

        // 4. Monta o prompt de engenharia completo (com roteamento para docs/INDEX.md e docs/FUNCTION_INDEX.md).
        let base_prompt = self.build_engineering_prompt(
            &id_slug,
            goal,
            scope,
            &target_module_dir,
            &alethe_orchestrator_str,
        );

        // 5. Dispara o agente CLI com fallback automático entre provedores caso algum falhe ou esteja sem cota.
        let mut chosen_provider = String::new();
        let mut chosen_cli: Option<Arc<dyn AgentCli>> = None;
        let mut final_ok = false;
        let mut final_summary = String::new();
        let mut last_session: Option<String> = None;

        for (agent_provider, agent_cli) in &available_agents {
            let source_worker = format!("{agent_provider}-builder");
            self.bus.emit(SageEvent::WorkerStart {
                run_id: run_id.clone(),
                worker: source_worker.clone(),
                role: "Module Engineer".into(),
                model: agent_provider.clone(),
                tier: Tier::Strong,
                brief: format!("Construir módulo '{id_slug}' ({scope}): {}", short(goal, 200)),
            });

            let bus_clone = self.bus.clone();
            let sw = source_worker.clone();
            let sink: DeltaSink = Arc::new(move |delta: &str, thought: bool| {
                bus_clone.emit(SageEvent::Stream {
                    source: sw.clone(),
                    text: delta.to_string(),
                    thought,
                    run_id: String::new(),
                });
            });

            let (pinned_model, pinned_effort) = match agent_provider.as_str() {
                "agy" => ("gemini-4-neon-medium".to_string(), Some("medium".into())),
                "claude" => ("claude-opus-5-5".to_string(), Some("medium".into())),
                "codex" => ("gpt-6-luna".to_string(), Some("high".into())),
                _ => (String::new(), Some("high".into())),
            };
            let task = AgentTask {
                id: run_id.clone(),
                prompt: base_prompt.clone(),
                model: pinned_model,
                effort: pinned_effort,
                mode: AgentMode::Write,
                cwd: self.root.clone(),
                timeout_secs: AGENT_TIMEOUT_SECS,
                resume_session: None,
            };

            let outcome = agent_cli.run(task, Some(sink)).await;
            let (ok, summary, usage, sess) = match &outcome {
                Ok(out) => {
                    let success = matches!(out.status, WorkerStatus::Done | WorkerStatus::DoneWithConcerns);
                    (success, out.summary.clone(), out.usage.clone(), out.session_id.clone())
                }
                Err(e) => (false, format!("Erro ao executar {agent_provider}: {e}"), Usage::default(), None),
            };

            self.bus.emit(SageEvent::WorkerEnd {
                run_id: run_id.clone(),
                worker: source_worker,
                status: if ok { WorkerStatus::Done } else { WorkerStatus::Failed },
                summary: summary.clone(),
                usage,
            });

            chosen_provider = agent_provider.clone();
            final_summary = summary;
            if ok {
                final_ok = true;
                chosen_cli = Some(agent_cli.clone());
                last_session = sess;
                break;
            }
        }

        if !final_ok {
            return ToolResult::err(format!(
                "Nenhum agente construtor concluiu o módulo com sucesso (último: {chosen_provider}): {final_summary}"
            ));
        }
        let agent_provider = chosen_provider;
        let summary = final_summary;

        // 6. Se escopo == "native", valida compilação com `cargo check --workspace` (com 1 tentativa de reparo).
        let mut cargo_note = String::new();
        if scope == "native" {
            let mut check = run_cargo_check(&self.root).await;
            if !check.0 {
                if let Some(cli) = chosen_cli.as_ref() {
                    let fix_prompt = format!(
                        "O `cargo check --workspace` falhou após sua implementação do módulo '{id_slug}'. \
                         Corrija TODOS os erros abaixo sem desfazer a funcionalidade pedida e garanta que `cargo check --workspace` passa:\n\n{}",
                        check.1.chars().take(4000).collect::<String>()
                    );
                    let fix_task = AgentTask {
                        id: format!("{run_id}-fix"),
                        prompt: fix_prompt,
                        model: String::new(),
                        effort: Some("high".into()),
                        mode: AgentMode::Write,
                        cwd: self.root.clone(),
                        timeout_secs: AGENT_TIMEOUT_SECS,
                        resume_session: last_session,
                    };
                    let _ = cli.run(fix_task, None).await;
                    check = run_cargo_check(&self.root).await;
                }
            }
            if !check.0 {
                return ToolResult::err(format!(
                    "O módulo '{id_slug}' (escopo native) foi editado, mas `cargo check --workspace` falhou:\n{}",
                    check.1.chars().take(2000).collect::<String>()
                ));
            }
            cargo_note = "\nValidação Rust: `cargo check --workspace` passou sem erros.".to_string();
        }

        // 7. Recarrega a pasta de módulos e valida sintaxe real do MODULE.yaml (nunca finge sucesso!).
        let reloaded_count = self.registry.reload();
        let loaded_opt = self.registry.get(&id_slug).or_else(|| self.registry.get(name.trim()));
        let yaml_file = target_module_dir.join("MODULE.yaml");

        if yaml_file.is_file() {
            if let Ok(raw) = std::fs::read_to_string(&yaml_file) {
                if let Err(e) = serde_yaml::from_str::<sage_core::modules::ModuleManifest>(&raw) {
                    return ToolResult::err(format!(
                        "O arquivo '{}' foi criado, mas contém YAML inválido para ModuleManifest: {e}",
                        yaml_file.display()
                    ));
                }
            }
        }
        if !yaml_file.is_file() && loaded_opt.is_none() {
            return ToolResult::err(format!(
                "O agente informou conclusão, mas o arquivo '{}' não foi criado e o módulo não apareceu no ModuleRegistry.",
                yaml_file.display()
            ));
        }

        // Coleta evidência real dos arquivos criados na pasta do módulo.
        let mut evidence_files = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&target_module_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                let file_name = entry.file_name().to_string_lossy().to_string();
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                evidence_files.push(format!("{file_name} ({size} bytes)"));
                // Se houver subpasta scripts/, lista seus conteúdos também
                if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    if let Ok(sub_entries) = std::fs::read_dir(&p) {
                        for sub in sub_entries.flatten() {
                            let sub_name = sub.file_name().to_string_lossy().to_string();
                            let sub_size = sub.metadata().map(|m| m.len()).unwrap_or(0);
                            evidence_files.push(format!("{file_name}/{sub_name} ({sub_size} bytes)"));
                        }
                    }
                }
            }
        }

        let is_registered = loaded_opt.is_some();
        let spoken = format!("Módulo '{id_slug}' construído com sucesso e pronto para uso.");
        let details = format!(
            "Módulo: {id_slug}\nEscopo: {scope}\nDiretório: {dir}\nRegistrado no S.A.G.E.: {registered}\nTotal de módulos ativos: {reloaded_count}{cargo_note}\n\nArquivos criados/atualizados:\n- {files}\n\nResumo da construção ({agent_provider}):\n{summary}",
            dir = target_module_dir.display(),
            registered = if is_registered { "Sim (carregado via hot-reload)" } else { "Salvo em disco" },
            files = if evidence_files.is_empty() { "Nenhum arquivo detectado".to_string() } else { evidence_files.join("\n- ") },
        );

        let mut res = ToolResult::ok(spoken, details);
        res.data = json!({
            "id": id_slug,
            "scope": scope,
            "path": target_module_dir.display().to_string(),
            "registered": is_registered,
            "reloaded_modules": reloaded_count,
            "evidence_files": evidence_files,
            "summary": summary,
        });
        res
    }

    /// Monta o prompt detalhado de engenharia para o agente construtor.
    fn build_engineering_prompt(
        &self,
        id_slug: &str,
        goal: &str,
        scope: &str,
        target_dir: &Path,
        alethe_script: &str,
    ) -> String {
        let mut prompt = format!(
            "Você é o Engenheiro Especialista de Módulos e Superpoderes do S.A.G.E. (assistente desktop em Rust no Windows 11).\n\
            Sua missão é desenvolver o módulo de extensão '{id_slug}' com excelência, seguindo os padrões do sistema.\n\n\
            OBJETIVO DO SUPERPODER:\n\
            {goal}\n\n\
            DADOS DO MÓDULO:\n\
            - ID / Slug: {id_slug}\n\
            - Diretório de Destino: {target_dir}\n\
            - Raiz do Código S.A.G.E.: {root_dir}\n\
            - Escopo: {scope}\n\n\
            DIRETRIZES FUNDAMENTAIS:\n\
            0. LEITURA OBRIGATÓRIA DA DOCUMENTAÇÃO DO S.A.G.E.: Antes de criar ou editar qualquer código, SEMPRE leia `docs/INDEX.md` para rotear até a subdocumentação temática correta e consulte `docs/FUNCTION_INDEX.md` para localizar exatamente os arquivos, structs e funções que precisam ser alterados.\n\
            1. ACESSO TOTAL AO PC E À INTERNET: Você tem acesso irrestrito para pesquisar APIs, documentações do Windows (Win32, WinRT, PowerShell), bibliotecas e ferramentas de linha de comando.\n\
            2. ORQUESTRADOR ALETHE: Caso este superpoder seja complexo e se beneficie de execução paralela ou decomposição, utilize o orquestrador Alethe em '{alethe_script}' (via Python) para coordenar sub-workers.\n\
            3. ESTRUTURA OBRIGATÓRIA DO MÓDULO (crie em {target_dir}):\n\
               - MODULE.yaml: manifesto declarativo (veja modelo abaixo).\n\
               - INSTRUCTIONS.md: documentação clara para o cérebro do S.A.G.E. saber quando e como acionar este superpoder, explicando cada ferramenta e exemplos de saída esperada.\n\
               - config.json: configurações editáveis em JSON limpo (ex.: timeouts, preferências, filtros).\n\
               - scripts/*: scripts executáveis em PowerShell (.ps1), Python (.py) ou Batch (.cmd).\n\n\
            4. FORMATO DO MODULE.yaml:\n\
            ```yaml\n\
            id: {id_slug}\n\
            name: <Nome Legível do Módulo>\n\
            version: 0.1.0\n\
            kind: {kind}\n\
            description: <O que o módulo faz e quando deve ser acionado>\n\
            enabled: true\n\
            triggers:\n\
              - <palavra_chave_1>\n\
              - <palavra_chave_2>\n\
            tools:\n\
              - name: <nome_da_ferramenta_snake_case>\n\
                description: <descrição em português de uma linha para a LLM>\n\
                parameters:\n\
                  type: object\n\
                  properties:\n\
                    parametro1:\n\
                      type: string\n\
                      description: o que o parâmetro representa\n\
                command: powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/<script>.ps1\n\
                shell: powershell # ou cmd ou python\n\
                timeout_secs: 30\n\
            ```\n\n\
            5. CONTRATO DE FERRAMENTAS EXECUTÁVEIS (TOOLS):\n\
               - Quando o S.A.G.E. invoca a ferramenta, os argumentos JSON fornecidos pela LLM chegam na variável de ambiente `SAGE_TOOL_ARGS`.\n\
               - A pasta do módulo chega na variável `SAGE_MODULE_DIR` e também é o CWD (diretório de trabalho atual).\n\
               - No PowerShell, leia os argumentos assim:\n\
                 [Console]::OutputEncoding = [System.Text.Encoding]::UTF8\n\
                 $args = if ($env:SAGE_TOOL_ARGS) {{ $env:SAGE_TOOL_ARGS | ConvertFrom-Json }} else {{ @{{}} }}\n\
               - Retorne saída no stdout em UTF-8 e garanta código de saída 0 para sucesso.\n",
            id_slug = id_slug,
            goal = goal,
            scope = scope,
            target_dir = target_dir.display(),
            root_dir = self.root.display(),
            alethe_script = alethe_script,
            kind = if scope == "native" { "core" } else { "capability" },
        );

        if scope == "native" {
            prompt.push_str(
                "\n6. ESCOPO NATIVO ('native'):\n\
                Além de criar a pasta e manifesto declarativo em modules/, você DEVE evoluir o código nativo Rust nos crates correspondentes (`crates/sage-*/` ou `app/`).\n\
                Respeite os contratos existentes, certifique-se de que `cargo check` ou `cargo test --workspace` compila sem erros antes de concluir.\n"
            );
        }

        prompt.push_str(
            "\nFINALIZAÇÃO:\n\
            Finalize com uma linha explícita:\n\
            SUMMARY: <resumo conciso do que foi construído ou alterado>\n"
        );

        prompt
    }
}

/// Executa `cargo check --workspace` no diretório raiz do S.A.G.E. para validar alterações nativas.
async fn run_cargo_check(root: &Path) -> (bool, String) {
    let Some((exe, extra)) = crate::update::cargo_env() else {
        return (false, "cargo não encontrado no ambiente".to_string());
    };
    let mut cmd = tokio::process::Command::new(exe);
    cmd.args(["check", "--workspace"])
        .current_dir(root)
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    let mut paths = extra;
    if let Some(p) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&p));
    }
    if let Ok(joined) = std::env::join_paths(paths) {
        cmd.env("PATH", joined);
    }
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    match tokio::time::timeout(std::time::Duration::from_secs(300), cmd.output()).await {
        Err(_) => (false, "cargo check excedeu 300s".to_string()),
        Ok(Err(e)) => (false, format!("erro ao executar cargo check: {e}")),
        Ok(Ok(o)) => (
            o.status.success(),
            format!("{}\n{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)),
        ),
    }
}

/// Converte um texto arbitrário em slug kebab-case limpo para pasta e ID.
pub fn slugify(input: &str) -> String {
    let clean: String = input
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();

    let slug = clean
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");

    if slug.is_empty() {
        format!("mod-{}", chrono::Local::now().format("%Y%m%d-%H%M%S"))
    } else if slug.len() > 48 {
        slug.chars().take(48).collect()
    } else {
        slug
    }
}

fn short(s: &str, max: usize) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() <= max {
        one
    } else {
        format!("{}…", one.chars().take(max).collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_slugify() {
        assert_eq!(slugify("Media Now Playing"), "media-now-playing");
        assert_eq!(slugify("Controle_De_Luzes!"), "controle-de-luzes");
        assert_eq!(slugify("som e musica"), "som-e-musica");
        assert!(!slugify("").is_empty());
    }
}

