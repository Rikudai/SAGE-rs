# S.A.G.E. — Hub Mestre de Documentação e Roteamento

Bem-vindo ao índice central de documentação e roteamento do **S.A.G.E.** (*Synthetic Autonomous General Entity*).

Este arquivo é a **porta de entrada obrigatória** para o S.A.G.E. ou qualquer agente autônomo de código. Ao receber qualquer solicitação de self-edit, correção de bugs ou adição de funcionalidades, comece sempre por aqui para identificar o documento temático correto e os arquivos que devem ser editados.

---

## 🧭 Como Usar Esta Documentação (Protocolo para o S.A.G.E. e Agentes)

Quando uma tarefa de desenvolvimento ou auto-modificação for iniciada, siga rigorosamente este protocolo passo a passo:

```
[1. Ler INDEX.md] ➡️ [2. Ler Doc Temático] ➡️ [3. Consultar FUNCTION_INDEX.md] ➡️ [4. Editar Arquivos] ➡️ [5. Validar via Cargo] ➡️ [6. Hot-Reload]
```

1. **Passo 1 — Ler este Hub (`docs/INDEX.md`)**:
   - Identifique na tabela do [Mapa de Roteamento por Tarefa](#-mapa-de-roteamento-por-tarefa) a qual área temática a demanda do usuário pertence (UI, Áudio, Cérebro, Provedores, Ferramentas, Core ou Avatar).
2. **Passo 2 — Ler o Documento Temático de Referência**:
   - Abra e leia o documento específico indicado na árvore (por exemplo, [`docs/brain/ORCHESTRATION.md`](docs/brain/ORCHESTRATION.md) para fluxos do orquestrador ou [`docs/ui/SETTINGS_AND_GUI.md`](docs/ui/SETTINGS_AND_GUI.md) para abas de configuração). Entenda a arquitetura, as invariantes e os fluxos de dados do módulo.
3. **Passo 3 — Consultar o Índice Cirúrgico de Símbolos (`docs/FUNCTION_INDEX.md`)**:
   - Abra [`docs/FUNCTION_INDEX.md`](docs/FUNCTION_INDEX.md) para localizar o arquivo e linha exatos (`arquivo.rs:linha`) das structs, traits, enums e funções envolvidas. Evite buscas cegas no repositório.
4. **Passo 4 — Fazer as Edições no Código**:
   - Realize as alterações mantendo o isolamento de crates (cada crate conhece apenas `sage-core` e suas dependências diretas). Nunca viole os limites de mutabilidade nem contorne travas de segurança.
5. **Passo 5 — Executar Verificações e Testes (PowerShell)**:
   - Valide se as modificações compilam e passam nos testes sem quebrar o workspace:
     ```powershell
     cargo check --workspace
     cargo test --workspace
     ```
6. **Passo 6 — Hot-Reload e Reinício Atualizado**:
   - Se o executável do S.A.G.E. estiver em execução, utilize o script de atualização sem travas de arquivo:
     ```powershell
     powershell -ExecutionPolicy Bypass -File scripts/reiniciar-atualizado.ps1
     ```

---

## 🗺️ Mapa de Roteamento por Tarefa

Use a tabela abaixo para mapear imediatamente a intenção do usuário para o documento de design, os arquivos-alvo e o comando de verificação:

| Se o usuário pedir / Área da Tarefa | Documento a Ler | Arquivos Principais a Editar | Comando de Verificação |
|---|---|---|---|
| **UI / Abas de Configurações**<br>Adicionar ou alterar abas (Personalidade, Geral, Voz, Modelos, Provedores, Cérebro, Slime), campos visuais, histórico de chat, cartões de execução ou tema egui. | [`docs/ui/SETTINGS_AND_GUI.md`](docs/ui/SETTINGS_AND_GUI.md)<br>*(ref: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md))* | • [`app/src/settings.rs`](app/src/settings.rs)<br>• [`app/src/ui.rs`](app/src/ui.rs)<br>• [`app/src/theme.rs`](app/src/theme.rs)<br>• [`app/src/usage.rs`](app/src/usage.rs) | `cargo check -p sage` |
| **Áudio / Volume / TTS / SFX / PTT**<br>Ajustes de microfone (cpal), transcrição de fala (STT), síntese de voz (Fish Audio, Edge TTS), playback (rodio), sons de evento (`sounds.json`) ou pausa de mídia SMTC. | [`docs/audio/VOICE_AND_SFX.md`](docs/audio/VOICE_AND_SFX.md) | • [`crates/sage-voice/src/lib.rs`](crates/sage-voice/src/lib.rs)<br>• [`crates/sage-voice/src/tts.rs`](crates/sage-voice/src/tts.rs)<br>• [`crates/sage-voice/src/recorder.rs`](crates/sage-voice/src/recorder.rs)<br>• [`crates/sage-voice/src/player.rs`](crates/sage-voice/src/player.rs)<br>• [`crates/sage-voice/src/sfx.rs`](crates/sage-voice/src/sfx.rs)<br>• [`crates/sage-voice/src/media.rs`](crates/sage-voice/src/media.rs)<br>• [`crates/sage-voice/src/profiles.rs`](crates/sage-voice/src/profiles.rs) | `cargo test -p sage-voice` |
| **Cérebro / Triagem / Orquestração**<br>Lógica de triagem rápida, escolha de playbooks, geração de planos em ondas, limites de orçamento, revisores de gate, ledger de cotas ou síntese final. | [`docs/brain/ORCHESTRATION.md`](docs/brain/ORCHESTRATION.md)<br>[`docs/brain/TRIAGE_AND_LATENCY.md`](docs/brain/TRIAGE_AND_LATENCY.md) | • [`crates/sage-brain/src/brain.rs`](crates/sage-brain/src/brain.rs)<br>• [`crates/sage-brain/src/plan.rs`](crates/sage-brain/src/plan.rs)<br>• [`crates/sage-brain/src/playbooks.rs`](crates/sage-brain/src/playbooks.rs)<br>• [`crates/sage-brain/src/worker.rs`](crates/sage-brain/src/worker.rs)<br>• [`crates/sage-brain/src/gate.rs`](crates/sage-brain/src/gate.rs)<br>• [`crates/sage-brain/src/budget.rs`](crates/sage-brain/src/budget.rs)<br>• [`crates/sage-brain/src/quota.rs`](crates/sage-brain/src/quota.rs)<br>• [`config/playbooks.yaml`](config/playbooks.yaml) | `cargo test -p sage-brain` |
| **Módulos / Habilidades / Superpoderes**<br>Registro de módulos (`modules/*/MODULE.yaml`), construtor automático (`module_build`), hot-reload, página de módulos na UI e skills do usuário. | [`docs/modules/MODULE_SYSTEM.md`](docs/modules/MODULE_SYSTEM.md) | • [`crates/sage-core/src/modules.rs`](crates/sage-core/src/modules.rs)<br>• [`crates/sage-tools/src/modules.rs`](crates/sage-tools/src/modules.rs)<br>• [`crates/sage-tools/src/module_builder.rs`](crates/sage-tools/src/module_builder.rs)<br>• [`app/src/modules_page.rs`](app/src/modules_page.rs)<br>• [`crates/sage-tools/src/skills.rs`](crates/sage-tools/src/skills.rs) | `cargo test -p sage-core -p sage-tools` |
| **Ferramentas / Self-Edit / Controle de PC**<br>Comandos do Windows via PowerShell, controle de mouse/teclado, captura de tela, manipulação de arquivos, memória persistente SQLite ou auto-modificação segura via worktree Git. | [`docs/tools/TOOLS_AND_SELF_EDIT.md`](docs/tools/TOOLS_AND_SELF_EDIT.md) | • [`crates/sage-tools/src/lib.rs`](crates/sage-tools/src/lib.rs)<br>• [`crates/sage-tools/src/selfedit.rs`](crates/sage-tools/src/selfedit.rs)<br>• [`crates/sage-tools/src/update.rs`](crates/sage-tools/src/update.rs)<br>• [`crates/sage-tools/src/win.rs`](crates/sage-tools/src/win.rs)<br>• [`crates/sage-tools/src/keys.rs`](crates/sage-tools/src/keys.rs)<br>• [`crates/sage-tools/src/files.rs`](crates/sage-tools/src/files.rs)<br>• [`crates/sage-tools/src/memory.rs`](crates/sage-tools/src/memory.rs)<br>• [`crates/sage-tools/src/safety.rs`](crates/sage-tools/src/safety.rs) | `cargo test -p sage-tools` |
| **Provedores LLM / Agentes CLI**<br>Clientes REST Gemini SSE, pool OpenAI-compatível (Groq, Cerebras, OpenRouter, Mistral, NVIDIA, SambaNova, Ollama), adaptadores CLI (`claude`, `codex`, `agy`), `ModelHub` e cooldowns de rate-limit. | [`docs/providers/LLM_AND_CLI_AGENTS.md`](docs/providers/LLM_AND_CLI_AGENTS.md) | • [`crates/sage-providers/src/hub.rs`](crates/sage-providers/src/hub.rs)<br>• [`crates/sage-providers/src/gemini.rs`](crates/sage-providers/src/gemini.rs)<br>• [`crates/sage-providers/src/openai.rs`](crates/sage-providers/src/openai.rs)<br>• [`crates/sage-providers/src/cooldown.rs`](crates/sage-providers/src/cooldown.rs)<br>• [`crates/sage-providers/src/agents/mod.rs`](crates/sage-providers/src/agents/mod.rs)<br>• [`crates/sage-providers/src/agents/agy.rs`](crates/sage-providers/src/agents/agy.rs)<br>• [`crates/sage-providers/src/agents/claude.rs`](crates/sage-providers/src/agents/claude.rs)<br>• [`crates/sage-providers/src/agents/codex.rs`](crates/sage-providers/src/agents/codex.rs)<br>• [`crates/sage-providers/src/whisper.rs`](crates/sage-providers/src/whisper.rs) | `cargo test -p sage-providers` |
| **Contratos / Config / Caminhos / Eventos**<br>Estrutura do `config.json`, barramento `EventBus`, eventos `SageEvent`, comandos `Command`, traits fundamentais (`Llm`, `ModelHub`, `Toolbox`), persona e heurísticas textuais. | [`docs/architecture/CORE_AND_CONFIG.md`](docs/architecture/CORE_AND_CONFIG.md) | • [`crates/sage-core/src/config.rs`](crates/sage-core/src/config.rs)<br>• [`crates/sage-core/src/events.rs`](crates/sage-core/src/events.rs)<br>• [`crates/sage-core/src/llm.rs`](crates/sage-core/src/llm.rs)<br>• [`crates/sage-core/src/paths.rs`](crates/sage-core/src/paths.rs)<br>• [`crates/sage-core/src/persona.rs`](crates/sage-core/src/persona.rs)<br>• [`crates/sage-core/src/text.rs`](crates/sage-core/src/text.rs)<br>• [`crates/sage-core/src/tools.rs`](crates/sage-core/src/tools.rs) | `cargo test -p sage-core` |
| **Avatar / Slime / Pet / Animações**<br>Viewport egui transparente sempre no topo, máquina de estados do slime (`Pet`), física de mola gelatinosa, humor e vontades autônomas (`PetBrain`), carregamento de sprites PNG e clones de workers. | [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)<br>*(ref: [`crates/sage-avatar/src/lib.rs`](crates/sage-avatar/src/lib.rs))* | • [`crates/sage-avatar/src/view.rs`](crates/sage-avatar/src/view.rs)<br>• [`crates/sage-avatar/src/state.rs`](crates/sage-avatar/src/state.rs)<br>• [`crates/sage-avatar/src/brain.rs`](crates/sage-avatar/src/brain.rs)<br>• [`crates/sage-avatar/src/anim.rs`](crates/sage-avatar/src/anim.rs)<br>• [`crates/sage-avatar/src/sprites.rs`](crates/sage-avatar/src/sprites.rs)<br>• [`crates/sage-avatar/src/chrome.rs`](crates/sage-avatar/src/chrome.rs) | `cargo test -p sage-avatar` |

---

## 🌳 Árvore Completa da Documentação

Toda a documentação técnica e de design do repositório está organizada da seguinte forma:

```
docs/
├── INDEX.md                         # [ESTE ARQUIVO] Hub central de roteamento e protocolo operacional
├── FUNCTION_INDEX.md                # Índice exato de structs, traits, enums e funções (arquivo:linha)
├── ARCHITECTURE.md                  # Visão geral da arquitetura Rust, crates e filosofia "plan big, execute small"
├── architecture/
│   └── CORE_AND_CONFIG.md           # Contratos fundamentais, config.json, EventBus, caminhos e personas
├── brain/
│   ├── ORCHESTRATION.md             # Orquestrador: playbooks, decomposição, ondas, workers e relatórios
│   └── TRIAGE_AND_LATENCY.md        # Triagem rápida de intenções, chamadas diretas e otimização de latência
├── audio/
│   └── VOICE_AND_SFX.md             # Pipeline de áudio: gravação cpal, transcrição STT, síntese TTS e SFX
├── modules/
│   └── MODULE_SYSTEM.md             # Superpoderes, habilidades e catálogo de extensões do sistema
├── providers/
│   └── LLM_AND_CLI_AGENTS.md        # Clientes REST (Gemini/OpenAI), agentes CLI (agy/claude/codex) e cooldowns
├── tools/
│   └── TOOLS_AND_SELF_EDIT.md       # PcToolbox Win32, automação de teclado/mouse, memória e auto-modificação segura
├── ui/
│   └── SETTINGS_AND_GUI.md          # Interface egui: chat, abas de configuração, temas e métricas de consumo
└── scout/                           # Relatórios de exploração do código original e referências legadas
```

### Links Diretos:
- 📖 [`docs/INDEX.md`](docs/INDEX.md) — Hub central de roteamento.
- 🔍 [`docs/FUNCTION_INDEX.md`](docs/FUNCTION_INDEX.md) — Índice exaustivo de funções, structs e símbolos do workspace.
- 🏛️ [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — Arquitetura de alto nível do S.A.G.E. em Rust.
- ⚙️ [`docs/architecture/CORE_AND_CONFIG.md`](docs/architecture/CORE_AND_CONFIG.md) — Núcleo de contratos, barramento e configurações.
- 🧠 [`docs/brain/ORCHESTRATION.md`](docs/brain/ORCHESTRATION.md) — Arquitetura do cérebro orquestrador.
- ⚡ [`docs/brain/TRIAGE_AND_LATENCY.md`](docs/brain/TRIAGE_AND_LATENCY.md) — Triagem rápida e otimização de latência.
- 🎙️ [`docs/audio/VOICE_AND_SFX.md`](docs/audio/VOICE_AND_SFX.md) — Subsistema de voz, transcrição e efeitos sonoros.
- 🧩 [`docs/modules/MODULE_SYSTEM.md`](docs/modules/MODULE_SYSTEM.md) — Sistema de módulos e habilidades (skills).
- 🤖 [`docs/providers/LLM_AND_CLI_AGENTS.md`](docs/providers/LLM_AND_CLI_AGENTS.md) — Provedores de LLM e agentes de terminal CLI.
- 🛠️ [`docs/tools/TOOLS_AND_SELF_EDIT.md`](docs/tools/TOOLS_AND_SELF_EDIT.md) — Ferramentas de PC, automação Win32 e auto-edição segura.
- 🖥️ [`docs/ui/SETTINGS_AND_GUI.md`](docs/ui/SETTINGS_AND_GUI.md) — Interface gráfica em egui, chat e configurações.
- 🔭 [`docs/scout/`](docs/scout/) — Diretório de exploração e mapeamento do repositório legado.

---

## ⚡ Comandos Essenciais (Windows PowerShell)

Comandos práticos para verificação, compilação e teste no terminal Windows PowerShell:

### 1. Checagem Rápida e Compilação
```powershell
# Checagem sintática e de tipos no workspace inteiro (rápido):
cargo check --workspace

# Compilação do binário da aplicação (Release):
cargo build --release -p sage

# Execução do S.A.G.E. em modo de desenvolvimento:
cargo run -p sage
```

### 2. Execução de Testes
```powershell
# Todos os testes unitários e de integração do workspace:
cargo test --workspace

# Testes de um crate específico:
cargo test -p sage-core
cargo test -p sage-brain
cargo test -p sage-providers
cargo test -p sage-tools
cargo test -p sage-voice
cargo test -p sage-avatar
cargo test -p sage
```

### 3. Hot-Reload e Reinício em Produção
```powershell
# Script de auto-atualização que contorna locks de executáveis no Windows:
powershell -ExecutionPolicy Bypass -File scripts/reiniciar-atualizado.ps1
```
