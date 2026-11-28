# Arquitetura do Núcleo e Configuração (`sage-core`)

Documentação técnica aprofundada do subsistema central do S.A.G.E., cobrindo a organização do workspace Cargo, gerenciamento e persistência atômica de configuração, barramento de eventos assíncrono, resolução de caminhos, engenharia de prompts da persona e heurísticas de processamento de texto.

---

## Quando mexer aqui / Onde editar

Tabela de roteamento para desenvolvedores localizarem rapidamente os arquivos e trechos exatos de código ao implementar novas funcionalidades ou corrigir problemas:

| Necessidade / Funcionalidade | Arquivo Principal | Linhas Relevantes | O que fazer / Cuidados |
|---|---|---|---|
| Adicionar novo campo de configuração | `crates/sage-core/src/config.rs` | [config.rs:69-205](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/config.rs#L69-L205) | Adicionar o campo com `#[serde(default)]` na struct `Config`. Campos extras são mantidos em `extra`. |
| Ajustar persistência atômica ou backup de configuração | `crates/sage-core/src/config.rs` | [config.rs:231-240](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/config.rs#L231-L240) | Método `Config::save`: grava `.json.tmp`, copia `.json.bak` e faz `rename`. Não quebrar essa atomicidade. |
| Alterar regras de ofuscação de segredos | `crates/sage-core/src/config.rs` | [config.rs:271-289](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/config.rs#L271-L289) | Função `redact`: mascara chaves, tokens e segredos em JSON, ignorando atalhos (`hotkey`). |
| Adicionar novo evento no sistema | `crates/sage-core/src/events.rs` | [events.rs:21-47](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/events.rs#L21-L47) | Adicionar variante no enum `SageEvent`. Atualizar assinantes em `app/src/ui.rs` e `crates/sage-avatar`. |
| Adicionar novo comando para o cérebro | `crates/sage-core/src/events.rs` | [events.rs:49-63](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/events.rs#L49-L63) | Adicionar variante no enum `Command`. Processado pelo canal mpsc em `sage-brain`. |
| Alterar diretórios base (`data`, `logs`, `runs`, `assets`) | `crates/sage-core/src/paths.rs` | [paths.rs:8-47](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/paths.rs#L8-L47) | Centralizado em `paths::root()` (`OnceLock`). Suporta variável de ambiente `SAGE_HOME`. |
| Ajustar blocos da persona ou regras do Windows | `crates/sage-core/src/persona.rs` | [persona.rs:33-175](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/persona.rs#L33-L175) | Constantes `IDENTITY`, `THINKING`, `SCOPES`, `PLANNING`, `AUTONOMY`, `WINDOWS_RULES`, `NAME`. |
| Gerenciar sobrescritas em tempo de execução da persona | `crates/sage-core/src/persona.rs` | [persona.rs:283-361](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/persona.rs#L283-L361) | `editable_blocks()`, `save_blocks()`, salvamento e leitura dinâmica em `data/persona.json`. |
| Ajustar frases dinâmicas e anti-repetição | `crates/sage-core/src/persona.rs` | [persona.rs:468-563](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/persona.rs#L468-L563) | `welcome`, `farewell`, `clone_ok`, `clone_fail` com fila `RECENT` para não repetir as últimas 3 frases. |
| Alterar regras de pronúncia do nome ("Seije") | `crates/sage-core/src/text.rs` | [text.rs:230-261](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/text.rs#L230-L261) | `pronounce_name`: substitui `S.A.G.E.` por `Seije`, mantendo extensões como `sage.py` e `sage.exe`. |
| Higienização de texto para TTS (Markdown, links, paths) | `crates/sage-core/src/text.rs` | [text.rs:333-390](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/text.rs#L333-L390) | `sanitize_for_speech`: converte código em aviso, URLs em nomes amigáveis, caminhos em nomes de arquivo. |
| Corrigir erros comuns do reconhecimento de fala (STT) | `crates/sage-core/src/text.rs` | [text.rs:57-73](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/text.rs#L57-L73) | Vetor `TRANSCRIPTION_FIXES` ("Beach Hub" -> "GitHub", "cloud" -> "Claude", etc.). |
| Ajustar remoção de wake words | `crates/sage-core/src/text.rs` | [text.rs:403-435](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/text.rs#L403-L435) | `strip_wake_word`: remove "CG", "Seije", "Sajé" e palavras configuradas pelo usuário no início da frase. |
| Modificar heurísticas de tarefa ou complexidade | `crates/sage-core/src/text.rs` | [text.rs:439-504](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/text.rs#L439-L504) | `looks_like_task`, `needs_screen_context`, `is_empty_promise`, `complexity` (score de 0.0 a 1.0). |
| Alterar traits de modelos e agentes | `crates/sage-core/src/llm.rs` | [llm.rs:123-204](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/llm.rs#L123-L204) | Traits `Llm`, `ModelHub`, `AgentCli`, `Transcriber` e tipos `Tier`, `Usage`, `AgentTask`. |
| Alterar contratos de ferramentas do PC | `crates/sage-core/src/tools.rs` | [tools.rs:46-58](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/tools.rs#L46-L58) | Traits `Toolbox` (`specs()`, `call()`) e `MemoryHook` (`recall()`, `observe()`). |

---

## 1. Visão Geral do Workspace Cargo

O S.A.G.E. é organizado como um workspace Cargo modular em Rust 2024 (`Cargo.toml:1-11`), separando contratos, provedores de infraestrutura, controle de hardware e interface gráfica em crates isolados:

```
SAGE/
├── Cargo.toml                  # Workspace raiz com profile.release e dependências globais
├── config/
│   ├── config.json             # Configuração principal (legada e moderna)
│   └── playbooks.yaml          # Definições de fluxos do cérebro orquestrador
├── crates/
│   ├── sage-core/              # Contratos fundamentais, configuração, persona, caminhos e texto
│   ├── sage-providers/         # Implementação de LLMs (Gemini REST, pool OpenAI) e agentes CLI
│   ├── sage-tools/             # Caixa de ferramentas Win32 (PowerShell, teclado, mouse, janelas)
│   ├── sage-voice/             # Áudio: captura cpal, reprodução rodio, TTS Fish/Edge/Local, SMTC
│   ├── sage-avatar/            # Janela transparente e lógica de animação do slime desktop pet
│   └── sage-brain/             # Cérebro orquestrador ("plan big, execute small"), triagem e síntese
└── app/                        # Binário final (sage.exe), interface egui/eframe, bandeja e atalhos
```

### Regras de Dependência
Conforme definido em `docs/ARCHITECTURE.md:19`, os crates de domínio (`sage-providers`, `sage-tools`, `sage-voice`, `sage-avatar`, `sage-brain`) dependem exclusivamente de `sage-core` e de suas próprias bibliotecas externas. Nenhuma dependência cruzada entre crates de domínio é permitida; toda a composição e fiação das estruturas ocorre na camada de aplicação (`app`).

---

## 2. Configuração do Sistema (`config.rs`)

O arquivo [crates/sage-core/src/config.rs](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/config.rs) gerencia a estrutura e a persistência de `config/config.json`. Este arquivo mantém compatibilidade binária e semântica com o formato utilizado pelo S.A.G.E. original em Python.

### 2.1 A Estrutura `Config`
Definida em [crates/sage-core/src/config.rs:69-205](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/config.rs#L69-L205), ela é dividida nos seguintes blocos funcionais:

- **Identidade (`config.rs:71-73`)**:
  - `user_name: Option<String>`: Nome do usuário para tratamento personalizado.
- **Voz e Áudio (`config.rs:75-111`)**:
  - `voice_enabled: bool`: Liga/desliga síntese e fala (padrão: `true`).
  - `speak_greetings: bool`: Se deve falar saudação ao iniciar (padrão: `true`).
  - `pause_media_while_speaking: bool`: Pausa mídia do Windows (SMTC) durante fala/captura.
  - `tts_provider: String`: `"fish_audio"`, `"edge"` ou `"local"`.
  - `fish_audio_api_key`, `fish_audio_reference_id`, `fish_audio_model`: Credenciais e parâmetros da Fish Audio.
  - `voice_name`, `voice_rate`, `voice_pitch`, `voice_volume`: Parâmetros de voz do Edge TTS.
  - `voice_profile: String`: Perfil ativo (`"rimuru"`, `"sabio"`, `"classica"`).
  - `hotkey_listen`, `hotkey_panel`: Strings dos atalhos globais (ex.: `"ctrl+shift+space"`, `"alt+j"`).
  - `wake_words: Vec<String>`: Palavras de ativação adicionais.
  - `play_audio_cues: bool`: Efeitos sonoros de eventos ligados/desligados.
  - `max_speech_sentences: Option<u32>`: Limite de frases lidas em voz alta.
  - `transcribe_models: Vec<String>`: Modelos de transcrição aceitos.
- **Modelos e APIs de Nuvem (`config.rs:113-131`)**:
  - `gemini_api_key`, `gemini_model`, `vision_model`, `code_model`, `balanced_model`, `brain_thinking`.
  - `model_config: ModelChain` (`config.rs:39-47`): Cadeia composta por `brain`, `fallbacks` e `fast` usando `ModelRef` (`config.rs:16-37`).
  - `cloud_providers: BTreeMap<String, CloudProvider>` (`config.rs:50-66`): Provedores compatíveis com OpenAI (`api_key`, `model`, `enabled`, `fallback_models`, `priority`, `base_url`, `extra`).
  - `model_timeout_seconds: Option<f64>`.
- **Agentes CLI (`config.rs:133-151`)**:
  - `claude_enabled`, `claude_model`, `claude_agent_model`, `claude_brain_model`, `claude_agent_dirs`.
  - `antigravity_enabled`, `agy_path`, `antigravity_model`.
  - `cli_timeout_seconds: Option<u64>`.
- **Controle do Computador (`config.rs:153-167`)**:
  - `enable_actions: bool`: Habilita ferramentas Win32.
  - `enable_shell_tools: bool`: Libera comandos PowerShell.
  - `shell_timeout_seconds: Option<u64>`.
  - `full_access: bool`: Modo de acesso total sem pedidos de confirmação para ações reversíveis.
  - `update_on_start: String`: `"auto"`, `"check"` ou `"off"`.
- **Desktop Pet / Slime (`config.rs:169-191`)**:
  - `enable_desktop_pet`, `pet_form` (`"slime"`, `"humano"`, `"alado"`), `enable_pet_walking`, `pet_leash_radius`, `pet_scale`, `pet_opacity`, `pet_sleep_after_seconds`, `pet_personality`, `pet_activity`, `pet_free_will`, `enable_sfx`.
- **Cérebro Orquestrador (`config.rs:193-201`)**:
  - `brain_profile: Option<String>`: Perfil ativo em `config/playbooks.yaml` (`"base"`, `"savings"`, `"aggressive"`).
  - `brain_max_workers: Option<u32>`, `brain_max_cost_usd: Option<f64>`.
- **Preservação de Campos Desconhecidos (`config.rs:203-204`)**:
  - `#[serde(flatten)] pub extra: Map<String, Value>`: Todas as chaves do `config.json` antigo que não possuem campo tipado direto no Rust são mantidas intactas ao salvar.

### 2.2 Persistência Atômica e Tratamento de Falhas
O salvamento em disco implementa atomicidade rigorosa para evitar corrupção em caso de desligamento abrupto ou falha de disco ([crates/sage-core/src/config.rs:231-240](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/config.rs#L231-L240)):
1. O JSON formatado é gravado em um arquivo temporário com extensão `.json.tmp`.
2. Se o arquivo alvo `config.json` existir, uma cópia de segurança é criada como `.json.bak`.
3. O arquivo temporário é renomeado atomicamente para `config.json` via `std::fs::rename`.
4. Durante a leitura ([crates/sage-core/src/config.rs:223](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/config.rs#L223)), qualquer caractere BOM UTF-8 (`\u{feff}`) gerado por editores do Windows é removido antes do parser do serde.

### 2.3 Resolução de Chaves e Ofuscação de Segredos
- `Config::api_key(&self, provider: &str) -> Option<String>` ([crates/sage-core/src/config.rs:243-261](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/config.rs#L243-L261)): Busca a chave configurada no objeto correspondente; se vazia, consulta a variável de ambiente equivalente (`GEMINI_API_KEY`, `GROQ_API_KEY`, etc.).
- `Config::redacted(&self) -> Value` ([crates/sage-core/src/config.rs:264-289](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/config.rs#L264-L289)): Converte a configuração em JSON e percorre recursivamente chaves que contenham `key`, `token` ou `secret` (ignorando prefixos como `hotkey`), substituindo seus valores por `"<redacted>"`. Garante que logs e briefings enviados a workers nunca vazem credenciais.

---

## 3. Barramento de Eventos e Comandos (`events.rs`)

O arquivo [crates/sage-core/src/events.rs](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/events.rs) define o barramento assíncrono que interliga o cérebro, ferramentas, subsistema de voz, pet e UI.

### 3.1 EventBus
Construído sobre `tokio::sync::broadcast::channel(4096)` ([crates/sage-core/src/events.rs:65-90](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/events.rs#L65-L90)):
- `EventBus::emit(&self, e: SageEvent)`: Envia evento de forma não-bloqueante a todos os assinantes ativos.
- `EventBus::subscribe(&self) -> Receiver<SageEvent>`: Cria novo canal receptor para componentes interessados.
- `EventBus::status(&self, status: AppStatus, detail: impl Into<String>)`: Helper para emitir atualizações de estado do sistema.

### 3.2 O Enum `SageEvent`
Eventos publicados no barramento ([crates/sage-core/src/events.rs:21-47](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/events.rs#L21-L47)):
- `Status { status: AppStatus, detail: String }`: Estado atual do ciclo de vida (`Idle`, `Listening`, `Transcribing`, `Thinking`, `Orchestrating`, `Speaking`, `Error`).
- `UserText { text: String, from_voice: bool }`: Texto emitido pelo usuário (digitado ou transcrito).
- `Reply { spoken: String, full: String, emotion: Option<String> }`: Resposta final do turno (frase curta para voz e texto completo para chat).
- `Stream { source: String, text: String, thought: bool }`: Tokens ao vivo emitidos pelo lead ou workers.
- `PlanReady { run_id, title, playbook, why, units }`: Notifica plano construído pelo orquestrador.
- `WorkerStart`, `WorkerTool`, `WorkerEnd`: Ciclo de vida dos subagentes/workers e chamadas a ferramentas.
- `Gate { run_id, worker, verdict, note }`: Veredito de validação sobre entregas de unidades.
- `ProviderSwitch { from, to, reason }`: Notificação de chaveamento de provedor por esgotamento de cota.
- `RunReport { run_id, summary, usage, path }`: Conclusão de uma execução orquestrada.
- `ConfirmRequest { id: String, question: String }`: Solicitação de confirmação para ações destrutivas ou de risco.
- `Notice { text: String }`: Aviso global apresentado em toasts na UI.

### 3.3 O Enum `Command`
Comandos que fluem da UI, atalhos de teclado e voz para dentro do cérebro ([crates/sage-core/src/events.rs:50-63](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/events.rs#L50-L63)):
- `Ask { text: String, from_voice: bool, images: Vec<String> }`: Pedido do usuário, podendo incluir caminhos de capturas de tela/PNGs anexados.
- `Confirm { id: String, yes: bool }`: Resposta do usuário a um pedido de confirmação.
- `StopRun`: Interrupção imediata da orquestração ativa.
- `ReloadConfig`: Instrução para recarregar arquivos de configuração e playbooks sem reiniciar.

---

## 4. Resolução de Caminhos do Sistema (`paths.rs`)

O arquivo [crates/sage-core/src/paths.rs](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/paths.rs) gerencia a localização das pastas do projeto usando inicialização única com `std::sync::OnceLock`:

- `root() -> &'static Path` ([crates/sage-core/src/paths.rs:10-28](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/paths.rs#L10-L28)):
  1. Verifica se a variável de ambiente `SAGE_HOME` está definida e usa seu caminho.
  2. Caso contrário, obtém o diretório do binário atual (`std::env::current_exe()`) e sobe na árvore de diretórios até encontrar uma pasta que contenha simultaneamente `config` e `assets`. Isso garante funcionamento idêntico durante desenvolvimento (`target/debug/sage.exe` ou `target/release/sage.exe`) e em produção.
  3. Se não encontrar, recorre a `std::env::current_dir()`.
- Demais diretórios padronizados:
  - `config_file()`: `<root>/config/config.json` ([paths.rs:30-32](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/paths.rs#L30-L32))
  - `playbooks_file()`: `<root>/config/playbooks.yaml` ([paths.rs:33-35](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/paths.rs#L33-L35))
  - `assets()`: `<root>/assets` ([paths.rs:36-38](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/paths.rs#L36-L38))
  - `data()`: `<root>/data` ([paths.rs:39-41](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/paths.rs#L39-L41))
  - `runs()`: `<root>/data/runs` ([paths.rs:42-44](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/paths.rs#L42-L44))
  - `logs()`: `<root>/logs` ([paths.rs:45-47](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/paths.rs#L45-L47))

---

## 5. Persona, Engenharia de Prompts e Sobrescritas (`persona.rs`)

O arquivo [crates/sage-core/src/persona.rs](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/persona.rs) porta integralmente os blocos de prompt originais do S.A.G.E., garantindo consistência tonal independente do modelo ou fornecedor utilizado.

### 5.1 Blocos de Prompt Editáveis e Fixos
- **Editáveis pelo Usuário (`persona.rs:265-272`)**:
  - `IDENTITY` (`persona.rs:33-55`): Slime azul, sócio técnico, comunicação de igual para igual, sem bajulação, sarcástico e preciso.
  - `THINKING` (`persona.rs:60-69`): 6 etapas do pensamento interno antes de emitir resposta.
  - `SCOPES` (`persona.rs:74-91`): Classificação entre conversa, sistema, arquivos, código, pesquisa, etc.
  - `PLANNING` (`persona.rs:96-108`): Quebra de tarefas por entregável, concorrência e síntese.
  - `AUTONOMY` (`persona.rs:113-124`): Ação sem permissão prévia para tarefas reversíveis de baixo risco.
  - `EMOTIONS_BLOCK` (`persona.rs:168-175`): Catálogo de 18 emoções suportadas (`EMOTIONS`, `persona.rs:24-28`).
- **Fixos (Imutáveis)**:
  - `NAME` (`persona.rs:129-137`): Explicação do nome "Slime Assistant for Git & Engineering" e pronúncia "Seije".
  - `WINDOWS_RULES` (`persona.rs:142-163`): Regras obrigatórias de PowerShell no Windows 11 (bloqueio de sintaxe bash como `rm -rf`, `mkdir -p`, etc.).
  - `access_rules()` (`persona.rs:443-445`): Injetado quando `full_access` está ativado.

### 5.2 Sobrescritas Dinâmicas em `data/persona.json`
- O usuário pode modificar qualquer um dos 6 blocos editáveis pela aba *Personalidade* das Configurações.
- `save_blocks(blocks: &[(String, String)])` ([crates/sage-core/src/persona.rs:305-322](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/persona.rs#L305-L322)): Grava apenas os blocos que divergirem do padrão em `data/persona.json`.
- `load_overrides()` ([crates/sage-core/src/persona.rs:325-335](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/persona.rs#L325-L335)): Chamado a cada construção de prompt (`core()`, `lead()`, `chat()`), aplicando alterações na hora sem reiniciar o aplicativo.

### 5.3 Frases de Saudação, Despedida e Anti-Repetição
- As frases de boas-vindas variam conforme a hora local ([crates/sage-core/src/persona.rs:458-465](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/persona.rs#L458-L465)):
  - Manhã (5h às 11h), Tarde (12h às 17h), Noite (18h às 23h), Madrugada (0h às 4h).
- Sistema anti-repetição (`pick_line`, [crates/sage-core/src/persona.rs:482-500](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/persona.rs#L482-L500)): Memória estática `RECENT` que guarda as últimas 3 frases sorteadas para evitar repetição consecutiva em `welcome()`, `farewell()`, `clone_ok()` e `clone_fail()`.

---

## 6. Heurísticas e Processamento de Texto (`text.rs`)

O arquivo [crates/sage-core/src/text.rs](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/text.rs) implementa rotinas críticas de higienização de fala, reparo de STT e análise heurística de intenção.

### 6.1 Emulação de Lookaround Regex
Como o crate `regex` em Rust não suporta lookahead e lookbehind nativos, o helper `replace_checked` ([crates/sage-core/src/text.rs:162-192](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/text.rs#L162-L192)) analisa manualmente os caracteres antes (`prev_char`) e depois do casamento, permitindo validações contextuais seguras.

### 6.2 Higienização Fonética e Sanitização para Fala
- `pronounce_name(text: &str) -> String` ([crates/sage-core/src/text.rs:230-261](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/text.rs#L230-L261)): Substitui ocorrências da sigla "S.A.G.E." e da palavra isolada "sage" por "Seije". Nomes de arquivos como `sage.py`, `sage.exe`, `sage.json` e identificadores com sublinhado são rigorosamente preservados.
- `simplify_url_for_speech(url: &str) -> String` ([crates/sage-core/src/text.rs:265-308](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/text.rs#L265-L308)): Transforma URLs brutas em nomes compreensíveis em voz alta (`FRIENDLY_DOMAINS`: YouTube, GitHub, Stack Overflow, etc.).
- `sanitize_for_speech(text: &str, max_sentences: usize) -> String` ([crates/sage-core/src/text.rs:333-390](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/text.rs#L333-L390)):
  - Blocos de código Markdown viram o aviso: `"[O código detalhado foi disponibilizado no seu painel.]"`.
  - Caminhos de arquivo do Windows tornam-se `"na pasta do sistema, arquivo <nome>"`.
  - Hashes git viram `"código identificador"`.
  - Tags HTML, negrito, itálico e marcadores de lista são removidos.
  - A resposta é truncada em `max_sentences` com indicação de que o restante está salvo no painel.

### 6.3 Reparo Fonético e Remoção de Wake Words
- `fix_transcription(text: &str) -> String` ([crates/sage-core/src/text.rs:393-398](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/text.rs#L393-L398)): Corrige falhas comuns dos motores STT em português técnico via `TRANSCRIPTION_FIXES` (`text.rs:57-73`):
  - `"Beach Hub"`, `"git rub"` -> `"GitHub"`
  - `"pai ton"`, `"paiton"` -> `"Python"`
  - `"power shell"` -> `"PowerShell"`
  - `"vs code"`, `"visual code"` -> `"VS Code"`
  - `"cloud code"`, `"claud code"` -> `"Claude Code"`
  - `"cloud"` antes de verbos como assume/pensa/faz -> `"Claude"`
- `strip_wake_word(text: &str, wake_words: &[String]) -> String` ([crates/sage-core/src/text.rs:403-435](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/text.rs#L403-L435)): Remove palavras de ativação no início da fala usando normalização Unicode NFKD sem marcas de combinação (`fold`). Trata variantes como "CG", "c g", "seige", "saige", "sajé", "saje", "ceagê", além das palavras configuradas pelo usuário.

### 6.4 Classificadores Heurísticos de Intenção
- `looks_like_task(text: &str) -> bool` ([crates/sage-core/src/text.rs:439-450](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/text.rs#L439-L450)): Detecta se um pedido requer orquestração completa em vez de resposta direta de chat. Avalia se o texto contém "tarefa complexa", possui 2 ou mais verbos de ação (`TASK_VERBS`), 1 verbo em frase de 14+ palavras, ou contagem total de 40+ palavras.
- `needs_screen_context(text: &str) -> bool` ([crates/sage-core/src/text.rs:453-462](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/text.rs#L453-L462)): Detecta menções à tela atual ("o que estou vendo", "janela aberta", demonstrativos seguidos de substantivos que não sejam de conversa).
- `is_empty_promise(text: &str) -> bool` ([crates/sage-core/src/text.rs:465-468](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/text.rs#L465-L468)): Detecta respostas curtas em que o modelo promete ação ("vou fazer", "deixa comigo") sem efetivamente realizar nada.
- `complexity(text: &str) -> f32` ([crates/sage-core/src/text.rs:471-504](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/text.rs#L471-L504)): Calcula um índice numérico de complexidade entre `0.0` e `1.0` considerando contagem de palavras, número de sentenças, pistas de código (`CODE_HINTS`), raciocínio (`REASONING_HINTS`) e pesquisa (`RESEARCH_HINTS`). Pedidos com complexidade `>= 0.55` são direcionados ao cérebro orquestrador.

---

## 7. Contratos de Ferramentas e Modelos (`tools.rs`, `llm.rs`)

### 7.1 Ferramentas e Memória (`tools.rs`)
- `ToolSpec` ([crates/sage-core/src/tools.rs:8-20](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/tools.rs#L8-L20)): Especificação de ferramenta para modelos de linguagem contendo `name`, `description`, `args` (JSON Schema simplificado), booleano `mutates` e `needs_confirmation`.
- `ToolResult` ([crates/sage-core/src/tools.rs:22-44](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/tools.rs#L22-L44)): Retorno padronizado com `ok`, `spoken` (frase curta falável), `details` (conteúdo integral para o chat/modelo) e bytes de imagem opcionais (screenshots).
- `Toolbox` Trait ([crates/sage-core/src/tools.rs:46-50](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/tools.rs#L46-L50)): Trait assíncrona implementada por `sage-tools::PcToolbox`.
- `MemoryHook` Trait ([crates/sage-core/src/tools.rs:55-58](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/tools.rs#L55-L58)): Interface de memória de longo prazo (`recall` e `observe`).

### 7.2 Modelos e Agentes CLI (`llm.rs`)
- `Tier` ([crates/sage-core/src/llm.rs:10-26](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/llm.rs#L10-L26)): Níveis de capacidade dos modelos: `Cheap`, `Standard` e `Strong`, com progressão via método `Tier::up()`.
- `Llm` Trait ([crates/sage-core/src/llm.rs:123-127](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/llm.rs#L123-L127)): Execução de chat assíncrono com suporte opcional a streaming de tokens via `DeltaSink`.
- `ModelHub` Trait ([crates/sage-core/src/llm.rs:129-136](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/llm.rs#L129-L136)): Fábrica e orquestrador de instâncias `Llm`, `AgentCli` e `Transcriber`.
- `AgentCli` Trait ([crates/sage-core/src/llm.rs:192-198](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/llm.rs#L192-L198)): Integração com agentes de linha de comando (`claude`, `codex`, `agy`) recebendo `AgentTask` e retornando `AgentOutcome`.
- `Transcriber` Trait ([crates/sage-core/src/llm.rs:200-204](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-core/src/llm.rs#L200-L204)): Conversão de bytes WAV em texto em linguagem especificada (`"pt-BR"`).
