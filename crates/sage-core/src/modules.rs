//! Module registry and runtime manifests for S.A.G.E.
//!
//! Modules extend S.A.G.E. with subsystems (Core) or capabilities/superpowers (Capability).
//! Manifests are loaded from `MODULE.yaml` or `MODULE.json` in subdirectories of `paths::modules()`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

fn default_shell() -> String {
    "powershell".to_string()
}

fn default_timeout() -> u64 {
    30
}

fn default_version() -> String {
    "0.1.0".to_string()
}

fn default_kind() -> ModuleKind {
    ModuleKind::Capability
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModuleKind {
    Core,
    Capability,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleToolSpec {
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub parameters: serde_json::Value,
    pub command: String,
    #[serde(default = "default_shell")]
    pub shell: String,
    #[serde(default = "default_timeout")]
    pub timeout_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleManifest {
    pub id: String,
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default = "default_kind")]
    pub kind: ModuleKind,
    #[serde(default)]
    pub subsystem: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub triggers: Vec<String>,
    #[serde(default)]
    pub tools: Vec<ModuleToolSpec>,
    #[serde(default)]
    pub config_file: Option<String>,
    #[serde(default)]
    pub instructions_file: Option<String>,
    #[serde(default)]
    pub code_paths: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct LoadedModule {
    pub manifest: ModuleManifest,
    pub dir: PathBuf,
    pub instructions: String,
    pub config: serde_json::Value,
}

pub struct ModuleRegistry {
    root: PathBuf,
    inner: RwLock<Vec<LoadedModule>>,
}

fn scan(root: &Path) -> Vec<LoadedModule> {
    if !root.is_dir() {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut modules = Vec::new();
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let yaml_path = dir.join("MODULE.yaml");
        let yml_path = dir.join("MODULE.yml");
        let json_path = dir.join("MODULE.json");

        let manifest: Option<ModuleManifest> = if yaml_path.exists() {
            std::fs::read_to_string(&yaml_path)
                .ok()
                .and_then(|raw| serde_yaml::from_str(&raw).ok())
        } else if yml_path.exists() {
            std::fs::read_to_string(&yml_path)
                .ok()
                .and_then(|raw| serde_yaml::from_str(&raw).ok())
        } else if json_path.exists() {
            std::fs::read_to_string(&json_path)
                .ok()
                .and_then(|raw| serde_json::from_str(&raw).ok())
        } else {
            None
        };

        if let Some(manifest) = manifest {
            let inst_name = manifest.instructions_file.as_deref().unwrap_or("INSTRUCTIONS.md");
            let instructions = std::fs::read_to_string(dir.join(inst_name)).unwrap_or_default();

            let cfg_name = manifest.config_file.as_deref().unwrap_or("config.json");
            let config = std::fs::read_to_string(dir.join(cfg_name))
                .ok()
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_else(|| serde_json::json!({}));

            modules.push(LoadedModule {
                manifest,
                dir,
                instructions,
                config,
            });
        }
    }

    modules.sort_by(|a, b| {
        let kind_a = match a.manifest.kind {
            ModuleKind::Core => 0,
            ModuleKind::Capability => 1,
        };
        let kind_b = match b.manifest.kind {
            ModuleKind::Core => 0,
            ModuleKind::Capability => 1,
        };
        kind_a.cmp(&kind_b).then_with(|| a.manifest.id.cmp(&b.manifest.id))
    });

    modules
}

fn merge_json(target: &mut serde_json::Value, source: &serde_json::Value) {
    if let (serde_json::Value::Object(t_map), serde_json::Value::Object(s_map)) = (target, source) {
        for (k, v) in s_map {
            if let Some(t_val) = t_map.get_mut(k) {
                if t_val.is_object() && v.is_object() {
                    merge_json(t_val, v);
                } else {
                    *t_val = v.clone();
                }
            } else {
                t_map.insert(k.clone(), v.clone());
            }
        }
    }
}

impl ModuleRegistry {
    pub fn open(root: impl Into<PathBuf>) -> Arc<Self> {
        let root = root.into();
        let modules = scan(&root);
        Arc::new(Self {
            root,
            inner: RwLock::new(modules),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn reload(&self) -> usize {
        let modules = scan(&self.root);
        let count = modules.len();
        *self.inner.write().unwrap_or_else(PoisonError::into_inner) = modules;
        count
    }

    pub fn list(&self) -> Vec<LoadedModule> {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn get(&self, id: &str) -> Option<LoadedModule> {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|m| m.manifest.id == id)
            .cloned()
    }

    pub fn subsystem(&self, name: &str) -> Option<LoadedModule> {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|m| {
                m.manifest.kind == ModuleKind::Core
                    && m.manifest.enabled
                    && m.manifest.subsystem.as_deref() == Some(name)
            })
            .cloned()
    }

    pub fn set_enabled(&self, id: &str, enabled: bool) -> Result<()> {
        let (dir, _manifest) = {
            let modules = self.inner.read().unwrap_or_else(PoisonError::into_inner);
            let m = modules
                .iter()
                .find(|m| m.manifest.id == id)
                .ok_or_else(|| anyhow::anyhow!("módulo '{id}' não encontrado"))?;
            (m.dir.clone(), m.manifest.clone())
        };

        let yaml_path = dir.join("MODULE.yaml");
        let yml_path = dir.join("MODULE.yml");
        let json_path = dir.join("MODULE.json");

        if yaml_path.exists() {
            let content = std::fs::read_to_string(&yaml_path)?;
            let mut val: serde_yaml::Value = serde_yaml::from_str(&content)?;
            if let serde_yaml::Value::Mapping(ref mut map) = val {
                map.insert(
                    serde_yaml::Value::String("enabled".to_string()),
                    serde_yaml::Value::Bool(enabled),
                );
            }
            std::fs::write(&yaml_path, serde_yaml::to_string(&val)?)?;
        } else if yml_path.exists() {
            let content = std::fs::read_to_string(&yml_path)?;
            let mut val: serde_yaml::Value = serde_yaml::from_str(&content)?;
            if let serde_yaml::Value::Mapping(ref mut map) = val {
                map.insert(
                    serde_yaml::Value::String("enabled".to_string()),
                    serde_yaml::Value::Bool(enabled),
                );
            }
            std::fs::write(&yml_path, serde_yaml::to_string(&val)?)?;
        } else if json_path.exists() {
            let content = std::fs::read_to_string(&json_path)?;
            let mut val: serde_json::Value = serde_json::from_str(&content)?;
            if let serde_json::Value::Object(ref mut map) = val {
                map.insert("enabled".to_string(), serde_json::Value::Bool(enabled));
            }
            std::fs::write(&json_path, serde_json::to_string_pretty(&val)?)?;
        } else {
            anyhow::bail!(
                "arquivo de manifesto (MODULE.yaml ou MODULE.json) não encontrado em {}",
                dir.display()
            );
        }

        self.reload();
        Ok(())
    }

    pub fn save_instructions(&self, id: &str, content: &str) -> Result<()> {
        let (dir, inst_name) = {
            let modules = self.inner.read().unwrap_or_else(PoisonError::into_inner);
            let m = modules
                .iter()
                .find(|m| m.manifest.id == id)
                .ok_or_else(|| anyhow::anyhow!("módulo '{id}' não encontrado"))?;
            (
                m.dir.clone(),
                m.manifest
                    .instructions_file
                    .clone()
                    .unwrap_or_else(|| "INSTRUCTIONS.md".to_string()),
            )
        };
        std::fs::write(dir.join(inst_name), content)?;
        self.reload();
        Ok(())
    }

    pub fn save_config(&self, id: &str, content: &str) -> Result<()> {
        let val: serde_json::Value =
            serde_json::from_str(content).context("JSON inválido para configuração do módulo")?;
        let (dir, cfg_name) = {
            let modules = self.inner.read().unwrap_or_else(PoisonError::into_inner);
            let m = modules
                .iter()
                .find(|m| m.manifest.id == id)
                .ok_or_else(|| anyhow::anyhow!("módulo '{id}' não encontrado"))?;
            (
                m.dir.clone(),
                m.manifest
                    .config_file
                    .clone()
                    .unwrap_or_else(|| "config.json".to_string()),
            )
        };
        std::fs::write(dir.join(cfg_name), serde_json::to_string_pretty(&val)?)?;
        self.reload();
        Ok(())
    }

    pub fn apply_to_config(&self, cfg: &mut crate::Config) {
        let modules = self.inner.read().unwrap_or_else(PoisonError::into_inner);
        let target_subsystems = ["voice", "listening", "avatar", "brain"];
        let mut cfg_val = match serde_json::to_value(&*cfg) {
            Ok(v) => v,
            Err(_) => return,
        };

        for m in modules.iter() {
            if m.manifest.kind == ModuleKind::Core && m.manifest.enabled {
                let matches = m
                    .manifest
                    .subsystem
                    .as_deref()
                    .map_or(false, |s| target_subsystems.contains(&s))
                    || target_subsystems.contains(&m.manifest.id.as_str());

                if matches && m.config.is_object() {
                    merge_json(&mut cfg_val, &m.config);
                }
            }
        }

        if let Ok(updated) = serde_json::from_value::<crate::Config>(cfg_val) {
            *cfg = updated;
        }
    }

    pub fn catalog_prompt(&self) -> String {
        let modules = self.inner.read().unwrap_or_else(PoisonError::into_inner);
        let active: Vec<_> = modules.iter().filter(|m| m.manifest.enabled).collect();
        if active.is_empty() {
            return String::new();
        }

        let mut out = String::from("MÓDULOS E CAPACIDADES ATIVAS:\n");
        let core_mods: Vec<_> = active
            .iter()
            .filter(|m| m.manifest.kind == ModuleKind::Core)
            .collect();
        let cap_mods: Vec<_> = active
            .iter()
            .filter(|m| m.manifest.kind == ModuleKind::Capability)
            .collect();

        if !core_mods.is_empty() {
            out.push_str("Módulos Core:\n");
            for m in core_mods {
                let mut line = format!("- {} (v{})", m.manifest.id, m.manifest.version);
                if !m.manifest.description.is_empty() {
                    line.push_str(&format!(": {}", m.manifest.description));
                }
                if !m.manifest.triggers.is_empty() {
                    line.push_str(&format!(" | gatilhos: [{}]", m.manifest.triggers.join(", ")));
                }
                if !m.manifest.tools.is_empty() {
                    let tool_names: Vec<&str> =
                        m.manifest.tools.iter().map(|t| t.name.as_str()).collect();
                    line.push_str(&format!(" | tools: [{}]", tool_names.join(", ")));
                }
                line.push('\n');
                out.push_str(&line);
            }
        }

        if !cap_mods.is_empty() {
            out.push_str("Superpoderes / Extensões:\n");
            for m in cap_mods {
                let mut line = format!("- {} (v{})", m.manifest.id, m.manifest.version);
                if !m.manifest.description.is_empty() {
                    line.push_str(&format!(": {}", m.manifest.description));
                }
                if !m.manifest.triggers.is_empty() {
                    line.push_str(&format!(" | gatilhos: [{}]", m.manifest.triggers.join(", ")));
                }
                if !m.manifest.tools.is_empty() {
                    let tool_names: Vec<&str> =
                        m.manifest.tools.iter().map(|t| t.name.as_str()).collect();
                    line.push_str(&format!(" | tools: [{}]", tool_names.join(", ")));
                }
                line.push('\n');
                out.push_str(&line);
            }
        }

        out.push_str(
            "\nPara consultar instruções detalhadas de um módulo, use `module_read` informando o id. Se o usuário pedir uma capacidade nova ou ferramenta que o S.A.G.E. ainda não tem, chame `module_build` para criá-la (ou `sage_self_edit` para ajustes pontuais)."
        );
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sage_mod_test_{}_{}",
            name,
            uuid::Uuid::new_v4().simple()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_loading_core_and_capability_sorted() {
        let root = temp_test_dir("sorted");
        // Create capability 'bravo'
        let cap_dir = root.join("bravo");
        std::fs::create_dir_all(&cap_dir).unwrap();
        std::fs::write(
            cap_dir.join("MODULE.yaml"),
            r#"
id: bravo
name: Bravo Cap
kind: capability
description: Bravo extension
triggers: ["bravo", "test"]
tools:
  - name: bravo_tool
    description: Bravo tool description
    command: echo bravo
"#,
        )
        .unwrap();
        std::fs::write(cap_dir.join("INSTRUCTIONS.md"), "# Bravo Instructions").unwrap();
        std::fs::write(cap_dir.join("config.json"), r#"{"opt": 1}"#).unwrap();

        // Create core 'alpha'
        let core_dir = root.join("alpha");
        std::fs::create_dir_all(&core_dir).unwrap();
        std::fs::write(
            core_dir.join("MODULE.json"),
            r#"{
  "id": "alpha",
  "name": "Alpha Core",
  "kind": "core",
  "subsystem": "voice",
  "description": "Alpha voice subsystem"
}"#,
        )
        .unwrap();

        let registry = ModuleRegistry::open(&root);
        let list = registry.list();
        assert_eq!(list.len(), 2);
        // Core comes first even though 'b' > 'a'
        assert_eq!(list[0].manifest.id, "alpha");
        assert_eq!(list[0].manifest.kind, ModuleKind::Core);
        assert_eq!(list[1].manifest.id, "bravo");
        assert_eq!(list[1].manifest.kind, ModuleKind::Capability);
        assert_eq!(list[1].instructions, "# Bravo Instructions");
        assert_eq!(list[1].config["opt"], 1);

        assert_eq!(registry.subsystem("voice").unwrap().manifest.id, "alpha");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_set_enabled() {
        let root = temp_test_dir("set_enabled");
        let mod_dir = root.join("my_mod");
        std::fs::create_dir_all(&mod_dir).unwrap();
        std::fs::write(
            mod_dir.join("MODULE.yaml"),
            r#"
id: my_mod
name: My Mod
enabled: true
"#,
        )
        .unwrap();

        let registry = ModuleRegistry::open(&root);
        assert!(registry.get("my_mod").unwrap().manifest.enabled);

        registry.set_enabled("my_mod", false).unwrap();
        assert!(!registry.get("my_mod").unwrap().manifest.enabled);

        registry.set_enabled("my_mod", true).unwrap();
        assert!(registry.get("my_mod").unwrap().manifest.enabled);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_apply_to_config() {
        let root = temp_test_dir("apply_config");
        let voice_dir = root.join("voice_mod");
        std::fs::create_dir_all(&voice_dir).unwrap();
        std::fs::write(
            voice_dir.join("MODULE.yaml"),
            r#"
id: voice_mod
name: Voice Core
kind: core
subsystem: voice
enabled: true
"#,
        )
        .unwrap();
        std::fs::write(
            voice_dir.join("config.json"),
            r#"{"voice_name": "pt-BR-TestVoice", "voice_volume": "+10%"}"#,
        )
        .unwrap();

        let registry = ModuleRegistry::open(&root);
        let mut cfg = crate::Config::default();
        cfg.voice_name = "default_voice".to_string();
        cfg.user_name = Some("Tester".to_string());

        registry.apply_to_config(&mut cfg);
        assert_eq!(cfg.voice_name, "pt-BR-TestVoice");
        assert_eq!(cfg.voice_volume, "+10%");
        // Untouched fields remain intact
        assert_eq!(cfg.user_name, Some("Tester".to_string()));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_catalog_prompt() {
        let root = temp_test_dir("catalog");
        let cap_dir = root.join("power");
        std::fs::create_dir_all(&cap_dir).unwrap();
        std::fs::write(
            cap_dir.join("MODULE.yaml"),
            r#"
id: power
name: Power Module
kind: capability
description: Gives superpowers
triggers: ["activate_power"]
tools:
  - name: run_power
    description: Runs the power
    command: powershell -c "echo 1"
"#,
        )
        .unwrap();

        let registry = ModuleRegistry::open(&root);
        let prompt = registry.catalog_prompt();
        assert!(prompt.contains("power"));
        assert!(prompt.contains("Gives superpowers"));
        assert!(prompt.contains("activate_power"));
        assert!(prompt.contains("run_power"));
        assert!(prompt.contains("module_read"));
        assert!(prompt.contains("module_build"));

        let _ = std::fs::remove_dir_all(&root);
    }
}
