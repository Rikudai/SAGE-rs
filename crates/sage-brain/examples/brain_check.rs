//! Teste real do cérebro com a stack completa do S.A.G.E. (módulos, ModuleBuilder, SelfEdit).
use async_trait::async_trait;
use sage_core::events::{AppStatus, Command};
use sage_core::tools::{ToolResult, ToolSpec};
use sage_core::{Config, EventBus, ModelHub, SageEvent, Toolbox};
use serde_json::Value;
use std::sync::{Arc, RwLock};
use std::time::Duration;

struct FullTools {
    pc: Arc<dyn Toolbox>,
    extra: Vec<Arc<dyn Toolbox>>,
}

#[async_trait]
impl Toolbox for FullTools {
    fn specs(&self) -> Vec<ToolSpec> {
        let mut v = self.pc.specs();
        for t in &self.extra {
            v.extend(t.specs());
        }
        v
    }
    async fn call(&self, name: &str, args: Value) -> ToolResult {
        for t in &self.extra {
            if t.specs().iter().any(|s| s.name == name) {
                return t.call(name, args).await;
            }
        }
        self.pc.call(name, args).await
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut cfg = Config::load_default()?;
    let modules = sage_core::ModuleRegistry::open(sage_core::paths::modules());
    modules.apply_to_config(&mut cfg);
    let hub: Arc<dyn ModelHub> = Arc::new(sage_providers::Hub::new(&cfg)?);
    println!("provedores disponíveis: {:?}", hub.available());
    let bus = EventBus::new();
    let mut sub = bus.subscribe();
    let root = sage_core::paths::root().to_path_buf();
    let builder = Arc::new(sage_tools::module_builder::ModuleBuilder::new(
        root.clone(),
        modules.clone(),
        hub.clone(),
        bus.clone(),
    ));
    let extra: Vec<Arc<dyn Toolbox>> = vec![
        Arc::new(sage_tools::modules::ModuleToolbox::new(modules.clone(), builder)),
        Arc::new(sage_tools::selfedit::SelfEdit::new(root, hub.clone(), bus.clone())),
    ];
    let tools: Arc<dyn Toolbox> = Arc::new(FullTools {
        pc: Arc::new(sage_tools::PcToolbox::new(&cfg)),
        extra,
    });
    let brain = sage_brain::Brain::new(Arc::new(RwLock::new(cfg)), hub, tools, bus.clone())?;
    brain.set_modules(modules);
    let (tx, rx) = tokio::sync::mpsc::channel(8);
    tokio::spawn(brain.run(rx));

    let pedidos: Vec<String> = std::env::args().skip(1).collect();
    for p in pedidos {
        let started = std::time::Instant::now();
        println!("\n=== PEDIDO: {p}");
        tx.send(Command::Ask { text: p, from_voice: false, images: vec![] }).await?;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(900);
        let mut saw_reply = false;
        loop {
            let ev = match tokio::time::timeout_at(deadline, sub.recv()).await {
                Ok(Ok(ev)) => ev,
                Ok(Err(_)) => continue,
                Err(_) => {
                    println!("!! TIMEOUT ({:.2}s)", started.elapsed().as_secs_f64());
                    break;
                }
            };
            match ev {
                SageEvent::Stream { .. } => {}
                SageEvent::ConfirmRequest { id, question } => {
                    println!("CONFIRM? {question} -> sim");
                    tx.send(Command::Confirm { id, yes: true }).await?;
                }
                SageEvent::Reply { spoken, full, emotion } => {
                    saw_reply = true;
                    println!(
                        "REPLY [{:.2}s] [{emotion:?}] falado: {spoken}\nCOMPLETO: {}",
                        started.elapsed().as_secs_f64(),
                        full.chars().take(1200).collect::<String>()
                    );
                }
                SageEvent::Status { status: AppStatus::Idle, .. } if saw_reply => {
                    println!("DONE [{:.2}s]", started.elapsed().as_secs_f64());
                    break;
                }
                other => println!(
                    "EV [{:.2}s] {}",
                    started.elapsed().as_secs_f64(),
                    serde_json::to_string(&other).unwrap_or_default().chars().take(260).collect::<String>()
                ),
            }
        }
    }
    Ok(())
}
