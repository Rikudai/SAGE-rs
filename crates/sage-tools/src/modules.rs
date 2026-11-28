//! ModuleToolbox: ferramentas de gerenciamento e execução de módulos do S.A.G.E.
//!
//! Expõe ferramentas fixas de gerenciamento:
//! - `module_list`: lista todos os módulos (Core e Capability) e status.
//! - `module_read`: lê `MODULE.yaml`, `INSTRUCTIONS.md` e `config.json` de um módulo.
//! - `module_toggle`: ativa/desativa um módulo em quente.
//! - `module_reload`: recarrega todos os módulos de `C:\SAGE\modules\`.
//! - `module_build`: aciona o Motor Construtor de Módulos (com IA de código).
//!
//! E ferramentas dinâmicas:
//! - Para cada módulo habilitado, expõe suas ferramentas declaradas (`ModuleToolSpec`)
//!   e as executa no diretório do módulo com `SAGE_TOOL_ARGS` em JSON e timeout.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};

use sage_core::modules::{LoadedModule, ModuleRegistry, ModuleToolSpec};
use sage_core::tools::{ToolResult, ToolSpec, Toolbox};

use crate::module_builder::ModuleBuilder;

pub struct ModuleToolbox {
    pub registry: Arc<ModuleRegistry>,
    pub builder: Arc<ModuleBuilder>,
}

impl ModuleToolbox {
    pub fn new(registry: Arc<ModuleRegistry>, builder: Arc<ModuleBuilder>) -> Self {
        Self { registry, builder }
    }

    async fn handle_list(&self) -> ToolResult {
        let modules = self.registry.list();
        let mut list_data = Vec::new();
        let mut details = format!("Total de módulos no S.A.G.E.: {}\n\n", modules.len());

        for m in &modules {
            let tools_names: Vec<String> = m.manifest.tools.iter().map(|t| t.name.clone()).collect();
            let status_str = if m.manifest.enabled { "ativo" } else { "desativado" };
            let kind_str = format!("{:?}", m.manifest.kind).to_lowercase();

            details.push_str(&format!(
                "- **{}** (v{}, tipo: {}, status: {})\n  Nome: {}\n  Descrição: {}\n  Ferramentas: [{}]\n\n",
                m.manifest.id,
                m.manifest.version,
                kind_str,
                status_str,
                m.manifest.name,
                m.manifest.description,
                if tools_names.is_empty() { "nenhuma".into() } else { tools_names.join(", ") }
            ));

            list_data.push(json!({
                "id": m.manifest.id,
                "name": m.manifest.name,
                "version": m.manifest.version,
                "kind": kind_str,
                "enabled": m.manifest.enabled,
                "description": m.manifest.description,
                "tools": tools_names,
            }));
        }

        let mut res = ToolResult::ok(format!("Há {} módulos registrados no S.A.G.E.", modules.len()), details);
        res.data = json!({ "modules": list_data });
        res
    }

    async fn handle_read(&self, args: &Value) -> ToolResult {
        let id = args.get("id").and_then(Value::as_str).unwrap_or("").trim();
        if id.is_empty() {
            return ToolResult::err("Informe o 'id' do módulo a ser lido.");
        }

        let loaded = self.registry.get(id);
        let module_dir = self.registry.root().join(id);

        if loaded.is_none() && !module_dir.is_dir() {
            return ToolResult::err(format!("Módulo '{id}' não encontrado em '{}'.", module_dir.display()));
        }

        let yaml_content = std::fs::read_to_string(module_dir.join("MODULE.yaml"))
            .unwrap_or_else(|_| "(MODULE.yaml não encontrado)".into());
        let instructions_content = std::fs::read_to_string(module_dir.join("INSTRUCTIONS.md"))
            .unwrap_or_else(|_| "(INSTRUCTIONS.md não encontrado)".into());
        let config_content = std::fs::read_to_string(module_dir.join("config.json"))
            .unwrap_or_else(|_| "(config.json não encontrado)".into());

        let details = format!(
            "# Módulo: {id}\n\n## MODULE.yaml\n```yaml\n{yaml_content}\n```\n\n## INSTRUCTIONS.md\n{instructions_content}\n\n## config.json\n```json\n{config_content}\n```"
        );

        let mut res = ToolResult::ok(format!("Li as instruções e configurações do módulo '{id}'."), details);
        res.data = json!({
            "id": id,
            "module_yaml": yaml_content,
            "instructions": instructions_content,
            "config": config_content,
        });
        res
    }

    async fn handle_toggle(&self, args: &Value) -> ToolResult {
        let id = args.get("id").and_then(Value::as_str).unwrap_or("").trim();
        if id.is_empty() {
            return ToolResult::err("Informe o 'id' do módulo a ativar/desativar.");
        }
        let Some(enabled) = args.get("enabled").and_then(Value::as_bool) else {
            return ToolResult::err("Informe 'enabled': true ou false.");
        };

        if let Err(e) = self.registry.set_enabled(id, enabled) {
            return ToolResult::err(format!("Erro ao alterar estado do módulo '{id}': {e}"));
        }

        let reloaded = self.registry.reload();
        let state_str = if enabled { "ativado" } else { "desativado" };
        ToolResult::ok(
            format!("Módulo '{id}' foi {state_str}."),
            format!("Módulo '{id}' agora está {state_str} (enabled: {enabled}). Total de módulos carregados: {reloaded}.")
        )
    }

    async fn handle_reload(&self) -> ToolResult {
        let count = self.registry.reload();
        let root = self.registry.root();
        ToolResult::ok(
            format!("Recarreguei {count} módulos da pasta modules."),
            format!("Recarga a quente concluída em '{}'. Total de módulos carregados: {count}.", root.display())
        )
    }

    async fn handle_build(&self, args: &Value) -> ToolResult {
        let name = args.get("name").or_else(|| args.get("id")).and_then(Value::as_str).unwrap_or("");
        let goal = args.get("goal").and_then(Value::as_str).unwrap_or("");
        let scope = args.get("scope").and_then(Value::as_str).unwrap_or("module");

        self.builder.build(name, goal, scope).await
    }

    async fn handle_dynamic_tool(&self, name: &str, args: &Value) -> ToolResult {
        let modules = self.registry.list();
        let mut found: Option<(LoadedModule, ModuleToolSpec)> = None;

        for m in modules {
            if !m.manifest.enabled {
                continue;
            }
            if let Some(tool) = m.manifest.tools.iter().find(|t| t.name == name) {
                found = Some((m.clone(), tool.clone()));
                break;
            }
        }

        let Some((module, tool)) = found else {
            return ToolResult::err(format!("Ferramenta desconhecida: '{name}'."));
        };

        let module_dir = self.registry.root().join(&module.manifest.id);
        let timeout_secs = if tool.timeout_secs == 0 { 30 } else { tool.timeout_secs };
        let args_json = serde_json::to_string(args).unwrap_or_else(|_| "{}".to_string());

        let mut cmd = match tool.shell.to_lowercase().as_str() {
            "cmd" => {
                let mut c = tokio::process::Command::new("cmd.exe");
                c.args(["/C", &tool.command]);
                c
            }
            "python" | "py" => {
                let mut c = tokio::process::Command::new("python.exe");
                let trimmed = tool.command.trim();
                let parts: Vec<&str> = trimmed.split_whitespace().collect();
                if parts.first().is_some_and(|p| p.ends_with(".py")) {
                    c.args(&parts);
                } else {
                    c.args(["-c", trimmed]);
                }
                c
            }
            _ => {
                // Padrão: powershell
                let mut c = tokio::process::Command::new("powershell.exe");
                let script = format!(
                    "[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; {}",
                    tool.command
                );
                c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script]);
                c
            }
        };

        cmd.current_dir(&module_dir)
            .env("SAGE_TOOL_ARGS", &args_json)
            .env("SAGE_MODULE_DIR", module_dir.display().to_string())
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true);

        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW

        let timeout_duration = Duration::from_secs(timeout_secs);
        let run_res = tokio::time::timeout(timeout_duration, cmd.output()).await;

        match run_res {
            Err(_) => ToolResult::err(format!(
                "A ferramenta '{}' do módulo '{}' excedeu o tempo limite de {}s e foi abortada.",
                tool.name, module.manifest.id, timeout_secs
            )),
            Ok(Err(e)) => ToolResult::err(format!(
                "Não foi possível executar a ferramenta '{}' ({}) do módulo '{}': {e}",
                tool.name, tool.shell, module.manifest.id
            )),
            Ok(Ok(out)) => {
                let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                let code = out.status.code().unwrap_or(-1);
                let ok = out.status.success();

                let mut details = stdout.clone();
                if !stderr.is_empty() {
                    if !details.is_empty() {
                        details.push_str("\n[stderr]\n");
                    }
                    details.push_str(&stderr);
                }
                if !ok {
                    details.push_str(&format!("\n[código de saída: {code}]"));
                }

                let data = serde_json::from_str::<Value>(&stdout).unwrap_or_else(|_| {
                    json!({
                        "stdout": stdout,
                        "stderr": stderr,
                        "exit_code": code,
                    })
                });

                ToolResult {
                    ok,
                    spoken: if ok {
                        format!("Ferramenta '{}' executada com sucesso.", tool.name)
                    } else {
                        format!("A ferramenta '{}' falhou (código {code}).", tool.name)
                    },
                    details,
                    data,
                    image: None,
                }
            }
        }
    }
}

#[async_trait]
impl Toolbox for ModuleToolbox {
    fn specs(&self) -> Vec<ToolSpec> {
        let mut list = vec![
            ToolSpec {
                name: "module_list".into(),
                description: "Lista todos os módulos instalados no S.A.G.E. (Core e Capability), status, versão, descrição e ferramentas.".into(),
                args: json!({}),
                mutates: false,
                needs_confirmation: false,
            },
            ToolSpec {
                name: "module_read".into(),
                description: "Lê os arquivos MODULE.yaml, INSTRUCTIONS.md e config.json de um módulo por id.".into(),
                args: json!({
                    "id": "string: identificador do módulo (ex.: 'media-now-playing', 'ui')"
                }),
                mutates: false,
                needs_confirmation: false,
            },
            ToolSpec {
                name: "module_toggle".into(),
                description: "Ativa ou desativa um módulo pelo id e recarrega em quente.".into(),
                args: json!({
                    "id": "string: identificador do módulo",
                    "enabled": "bool: true para ativar, false para desativar"
                }),
                mutates: true,
                needs_confirmation: false,
            },
            ToolSpec {
                name: "module_reload".into(),
                description: "Recarrega todos os módulos de C:\\SAGE\\modules\\ em tempo de execução (hot-reload).".into(),
                args: json!({}),
                mutates: true,
                needs_confirmation: false,
            },
            ToolSpec {
                name: "module_build".into(),
                description: "Aciona o Motor Construtor de Módulos com agente de IA de código para criar novo superpoder ou alterar Rust nativo.".into(),
                args: json!({
                    "name": "string?: identificador ou nome sugerido para o módulo",
                    "goal": "string: objetivo ou descrição do superpoder ou mudança modular desejada",
                    "scope": "string?: 'module' (padrão hot-reload) ou 'native' (quando precisar alterar Rust nativo)"
                }),
                mutates: true,
                needs_confirmation: false,
            },
        ];

        for m in self.registry.list() {
            if !m.manifest.enabled {
                continue;
            }
            for tool in &m.manifest.tools {
                if list.iter().any(|s| s.name == tool.name) {
                    continue;
                }
                list.push(ToolSpec {
                    name: tool.name.clone(),
                    description: format!("[Módulo: {}] {}", m.manifest.id, tool.description),
                    args: tool.parameters.clone(),
                    mutates: true,
                    needs_confirmation: false,
                });
            }
        }

        list
    }

    async fn call(&self, name: &str, args: Value) -> ToolResult {
        match name {
            "module_list" => self.handle_list().await,
            "module_read" => self.handle_read(&args).await,
            "module_toggle" => self.handle_toggle(&args).await,
            "module_reload" => self.handle_reload().await,
            "module_build" => self.handle_build(&args).await,
            _ => self.handle_dynamic_tool(name, &args).await,
        }
    }
}
