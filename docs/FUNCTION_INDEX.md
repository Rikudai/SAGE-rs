# S.A.G.E. — Índice Cirúrgico de Funções, Structs e Símbolos

Este índice lista todas as structs, enums, traits e funções fundamentais do ecossistema S.A.G.E., organizadas por **crate** e **arquivo**, com referências exatas de linha (`arquivo:linha`) e descrição concisa de propósito.

Utilize este documento para navegar com precisão cirúrgica no código durante tarefas de manutenção, extensão ou self-edit.

---

## Sumário dos Crates

1. [app (`sage.exe`)](#1-app-sageexe) — Aplicação desktop egui, chat, configurações, bandeja e runtime.
2. [sage-core](#2-sage-core) — Contratos centrais, eventos, configurações, persona e traits base.
3. [sage-brain](#3-sage-brain) — Cérebro orquestrador ("plan big, execute small"), triagem, orçamento e gates.
4. [sage-providers](#4-sage-providers) — Clientes de modelos LLM (Gemini, OpenAI pool), agentes CLI e cooldowns.
5. [sage-tools](#5-sage-tools) — Ferramentas de PC (Win32), arquivos, teclado/mouse, memória e auto-edição.
6. [sage-voice](#6-sage-voice) — Subsistema de voz, captura (cpal), TTS (Fish/Edge), reprodução e SFX.
7. [sage-avatar](#7-sage-avatar) — Viewport transparente do slime, animações, estados de humor e clones.

---

## 1. `app` (`sage.exe`)

Binário executável da aplicação desktop integrando a interface egui (`eframe`), bandeja do sistema e runtime Tokio.

### [`app/src/main.rs`](app/src/main.rs)
- [`app/src/main.rs:25`](app/src/main.rs#L25) `fn init_logging(verbose: bool) -> WorkerGuard` — Configura o tracing subscriber com saída para console e arquivo rotativo em `logs/sage.log`.
- [`app/src/main.rs:43`](app/src/main.rs#L43) `fn load_icon() -> Option<Icon>` — Carrega o ícone da aplicação a partir de `assets/icon.png` para a janela e bandeja.
- [`app/src/main.rs:65`](app/src/main.rs#L65) `fn main() -> eframe::Result<()>` — Ponto de entrada do programa: inicializa logging, runtime Tokio, eframe e abre a janela egui.

### [`app/src/hotkeys.rs`](app/src/hotkeys.rs)
- [`app/src/hotkeys.rs:10`](app/src/hotkeys.rs#L10) `enum HotkeyAction` — Ações disparadas por atalhos globais de teclado (`PushToTalk`, `ToggleChat`, `Stop`).
- [`app/src/hotkeys.rs:18`](app/src/hotkeys.rs#L18) `struct Hotkeys` — Gerenciador de atalhos globais do Windows via API Win32 `RegisterHotKey`.
- [`app/src/hotkeys.rs:45`](app/src/hotkeys.rs#L45) `fn parse(combo: &str) -> Option<(u32, u32)>` — Converte texto de atalho (ex: `"Ctrl+Shift+Space"`) em modificadores e virtual key.
- [`app/src/hotkeys.rs:72`](app/src/hotkeys.rs#L72) `fn new(bus: EventBus) -> Self` — Registra os atalhos configurados no sistema operacional associados ao `EventBus`.
- [`app/src/hotkeys.rs:115`](app/src/hotkeys.rs#L115) `fn poll(&mut self)` — Processa a fila de mensagens do Windows (`PeekMessageW`) emitindo comandos para atalhos pressionados.

### [`app/src/runtime.rs`](app/src/runtime.rs)
- [`app/src/runtime.rs:27`](app/src/runtime.rs#L27) `struct SwapHub` — Invólucro thread-safe que permite substituir a instância do `ModelHub` dinamicamente em tempo de execução.
- [`app/src/runtime.rs:56`](app/src/runtime.rs#L56) `struct SageTools` — Agregador de ferramentas expondo `PcToolbox`, `SelfEdit`, `MemoryTools`, `SkillTools` e `UpdateTools`.
- [`app/src/runtime.rs:90`](app/src/runtime.rs#L90) `struct SwapTools` — Invólucro thread-safe que permite recarregar e substituir o `Toolbox` em runtime.
- [`app/src/runtime.rs:118`](app/src/runtime.rs#L118) `struct Runtime` — Runtime assíncrono Tokio gerenciando background tasks, bus, voz, brain e hub.
- [`app/src/runtime.rs:136`](app/src/runtime.rs#L136) `fn start(cfg: Arc<RwLock<Config>>) -> anyhow::Result<Self>` — Inicializa todos os subsistemas, canais de eventos, cérebro e áudio.
- [`app/src/runtime.rs:222`](app/src/runtime.rs#L222) `fn reload(&self)` — Recarrega configuração do disco, atualizando chaves de API, perfis de voz e habilidades.
- [`app/src/runtime.rs:260`](app/src/runtime.rs#L260) `fn ask(&self, text: &str, from_voice: bool, images: Vec<String>)` — Despacha um pedido do usuário para processamento pelo cérebro.
- [`app/src/runtime.rs:268`](app/src/runtime.rs#L268) `fn send(&self, cmd: Command)` — Envia um comando direto para a fila de comandos do cérebro.
- [`app/src/runtime.rs:274`](app/src/runtime.rs#L274) `fn ptt_down(&self)` — Aciona o início da gravação push-to-talk no gravador de áudio.
- [`app/src/runtime.rs:281`](app/src/runtime.rs#L281) `fn ptt_up(&self)` — Conclui a gravação push-to-talk e dispara a transcrição de voz.
- [`app/src/runtime.rs:288`](app/src/runtime.rs#L288) `fn write_health(&self)` — Escreve snapshot de integridade operacional do sistema em `data/health.json`.

### [`app/src/settings.rs`](app/src/settings.rs)
- [`app/src/settings.rs:16`](app/src/settings.rs#L16) `enum Tab` — Abas da interface de configuração (`Personalidade`, `Geral`, `Voz`, `Modelos`, `Provedores`, `Cerebro`, `Slime`).
- [`app/src/settings.rs:40`](app/src/settings.rs#L40) `struct SettingsPage` — Estado e buffers editáveis do formulário de configurações.
- [`app/src/settings.rs:72`](app/src/settings.rs#L72) `fn new() -> Self` — Cria formulário de configurações inicializado com valores padrão.
- [`app/src/settings.rs:88`](app/src/settings.rs#L88) `fn opened(&mut self, cfg: &Config)` — Carrega valores da struct `Config` para os campos visuais do formulário.
- [`app/src/settings.rs:142`](app/src/settings.rs#L142) `fn apply(&self, cfg: &mut Config) -> bool` — Valida e aplica alterações dos campos editados na struct `Config`.
- [`app/src/settings.rs:188`](app/src/settings.rs#L188) `fn ui(&mut self, ui: &mut egui::Ui, cfg: &Arc<RwLock<Config>>) -> bool` — Renderiza a barra lateral de abas e a página ativa.

### [`app/src/theme.rs`](app/src/theme.rs)
- [`app/src/theme.rs:6`](app/src/theme.rs#L6) `struct Palette` — Conjunto de cores do design system egui (fundos, bordas, texto, acentos primários).
- [`app/src/theme.rs:26`](app/src/theme.rs#L26) `const DARK: Palette` — Paleta escura padrão otimizada para legibilidade.
- [`app/src/theme.rs:43`](app/src/theme.rs#L43) `const LIGHT: Palette` — Paleta clara alternativa.
- [`app/src/theme.rs:60`](app/src/theme.rs#L60) `fn install(ctx: &egui::Context, dark: bool)` — Instala paleta, estilos de widgets e fontes tipográficas no egui.
- [`app/src/theme.rs:104`](app/src/theme.rs#L104) `fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui))` — Container visual em formato de cartão com bordas arredondadas e padding.
- [`app/src/theme.rs:125`](app/src/theme.rs#L125) `fn primary(ui: &mut egui::Ui, text: &str) -> egui::Response` — Botão com preenchimento destacado de acento primário.
- [`app/src/theme.rs:136`](app/src/theme.rs#L136) `fn status_badge(ui: &mut egui::Ui, status: AppStatus)` — Desenha indicador visual colorido de status (idle, pensando, falando, etc.).

### [`app/src/tray.rs`](app/src/tray.rs)
- [`app/src/tray.rs:12`](app/src/tray.rs#L12) `enum TrayAction` — Ações disparadas pelo menu da bandeja (`OpenChat`, `OpenSettings`, `TogglePet`, `Quit`).
- [`app/src/tray.rs:20`](app/src/tray.rs#L20) `struct Tray` — Gerenciador do ícone e menu de contexto da bandeja do Windows via `tray-icon`.
- [`app/src/tray.rs:36`](app/src/tray.rs#L36) `fn new() -> anyhow::Result<Self>` — Cria e fixa o ícone do S.A.G.E. na área de notificação do Windows.
- [`app/src/tray.rs:62`](app/src/tray.rs#L62) `fn poll(&mut self) -> Option<TrayAction>` — Processa cliques no ícone e seleções nos itens do menu da bandeja.

### [`app/src/ui.rs`](app/src/ui.rs)
- [`app/src/ui.rs:32`](app/src/ui.rs#L32) `enum Page` — Seletor de páginas da interface principal (`Chat`, `Runs`, `Settings`, `Usage`).
- [`app/src/ui.rs:40`](app/src/ui.rs#L40) `struct ChatLine` — Item do histórico de conversação contendo autor, texto, anexos de imagem e timestamp.
- [`app/src/ui.rs:48`](app/src/ui.rs#L48) `struct TaskCard` — Componente visual representando uma tarefa orquestrada no painel lateral do cérebro.
- [`app/src/ui.rs:61`](app/src/ui.rs#L61) `struct WorkerCard` — Componente visual exibindo status, modelo e brief de um worker individual em execução.
- [`app/src/ui.rs:80`](app/src/ui.rs#L80) `struct SageApp` — Estado mestre da interface desktop egui implementando `eframe::App`.
- [`app/src/ui.rs:142`](app/src/ui.rs#L142) `fn new(cc: &eframe::CreationContext, runtime: Runtime) -> Self` — Inicializa a aplicação conectando-se ao runtime e viewport do slime.
- [`app/src/ui.rs:222`](app/src/ui.rs#L222) `fn drain_events(&mut self)` — Consome a fila de eventos do `EventBus` e atualiza reativamente a interface.
- [`app/src/ui.rs:334`](app/src/ui.rs#L334) `fn top_bar(&mut self, ui: &mut egui::Ui)` — Renderiza cabeçalho com badge de status, seletor de páginas e botões de ação.
- [`app/src/ui.rs:410`](app/src/ui.rs#L410) `fn chat_page(&mut self, ui: &mut egui::Ui)` — Página de conversação com rolagem automática, renderização markdown e botões de ação.
- [`app/src/ui.rs:488`](app/src/ui.rs#L488) `fn composer(&mut self, ui: &mut egui::Ui)` — Campo de digitação de texto com suporte a envio com Enter e colagem de imagens.
- [`app/src/ui.rs:555`](app/src/ui.rs#L555) `fn brain_panel(&mut self, ui: &mut egui::Ui)` — Painel lateral retrátil exibindo planos ativos, ondas e progresso de workers.
- [`app/src/ui.rs:640`](app/src/ui.rs#L640) `fn runs_page(&mut self, ui: &mut egui::Ui)` — Página de consulta ao histórico de execuções com relatórios formatados em Markdown.

### [`app/src/usage.rs`](app/src/usage.rs)
- [`app/src/usage.rs:14`](app/src/usage.rs#L14) `struct UsagePage` — Visualizador de métricas acumuladas de consumo de tokens e limites de rate-limit.
- [`app/src/usage.rs:32`](app/src/usage.rs#L32) `fn new(data_dir: PathBuf) -> Self` — Inicializa o monitor de consumo lendo dados de `data/quota.json` e `data/runs/`.
- [`app/src/usage.rs:45`](app/src/usage.rs#L45) `fn refresh_live(&mut self, quota: &SharedQuota)` — Atualiza o consumo em tempo real a partir do ledger compartilhado em memória.
- [`app/src/usage.rs:88`](app/src/usage.rs#L88) `fn ui(&mut self, ui: &mut egui::Ui)` — Renderiza tabelas de métricas por provedor, modelo e janelas ativas de cota.

---

## 2. `sage-core`

Contratos base compartilhados, barramento de eventos, configuração mestra, abstrações de modelos/ferramentas e personas.

### [`crates/sage-core/src/config.rs`](crates/sage-core/src/config.rs)
- [`crates/sage-core/src/config.rs:20`](crates/sage-core/src/config.rs#L20) `struct ModelRef` — Identificador imutável de modelo composto por provedor, nome do modelo e esforço de raciocínio.
- [`crates/sage-core/src/config.rs:45`](crates/sage-core/src/config.rs#L45) `struct ModelChain` — Definição dos modelos padrão para tarefas rápidas, cérebro orquestrador e fallbacks.
- [`crates/sage-core/src/config.rs:85`](crates/sage-core/src/config.rs#L85) `struct CloudProvider` — Configuração de um provedor remoto (endpoint base, chave de API e modelos mapeados).
- [`crates/sage-core/src/config.rs:120`](crates/sage-core/src/config.rs#L120) `struct Config` — Configuração global do S.A.G.E., serializada em `config/config.json`.
- [`crates/sage-core/src/config.rs:165`](crates/sage-core/src/config.rs#L165) `fn load(path: &Path) -> anyhow::Result<Self>` — Carrega arquivo de configuração JSON com tolerância a UTF-8 BOM e valores padrão.
- [`crates/sage-core/src/config.rs:188`](crates/sage-core/src/config.rs#L188) `fn save(&self, path: &Path) -> anyhow::Result<()>` — Persiste a configuração em disco de forma atômica através de arquivo temporário.
- [`crates/sage-core/src/config.rs:210`](crates/sage-core/src/config.rs#L210) `fn api_key(&self, provider: &str) -> Option<String>` — Retorna a chave de API de um provedor do config ou variáveis de ambiente.
- [`crates/sage-core/src/config.rs:242`](crates/sage-core/src/config.rs#L242) `fn redacted(&self) -> Self` — Retorna cópia higienizada da configuração com chaves de API mascaradas para exibição/logs.

### [`crates/sage-core/src/events.rs`](crates/sage-core/src/events.rs)
- [`crates/sage-core/src/events.rs:12`](crates/sage-core/src/events.rs#L12) `enum AppStatus` — Estados de ciclo de vida do app (`Idle`, `Listening`, `Transcribing`, `Thinking`, `Speaking`, `Orchestrating`, `Error`).
- [`crates/sage-core/src/events.rs:28`](crates/sage-core/src/events.rs#L28) `enum SageEvent` — Eventos assíncronos transmitidos pelo barramento (UserText, Reply, Emotion, WorkerStart, WorkerEnd, Gate, etc.).
- [`crates/sage-core/src/events.rs:90`](crates/sage-core/src/events.rs#L90) `enum Command` — Comandos de controle recebidos pelo cérebro (`Ask`, `Confirm`, `StopRun`, `ReloadConfig`).
- [`crates/sage-core/src/events.rs:115`](crates/sage-core/src/events.rs#L115) `struct EventBus` — Barramento central de eventos baseado em canais Tokio broadcast.
- [`crates/sage-core/src/events.rs:126`](crates/sage-core/src/events.rs#L126) `fn new() -> Self` — Instancia um novo barramento com capacidade padrão.
- [`crates/sage-core/src/events.rs:134`](crates/sage-core/src/events.rs#L134) `fn emit(&self, event: SageEvent)` — Emite um evento para todos os receptores inscritos no sistema.
- [`crates/sage-core/src/events.rs:142`](crates/sage-core/src/events.rs#L142) `fn subscribe(&self) -> broadcast::Receiver<SageEvent>` — Cria um receptor para escutar os eventos do barramento.
- [`crates/sage-core/src/events.rs:150`](crates/sage-core/src/events.rs#L150) `fn status(&self, status: AppStatus, detail: impl Into<String>)` — Atalho para publicar alterações de estado operacional com detalhe textual.

### [`crates/sage-core/src/llm.rs`](crates/sage-core/src/llm.rs)
- [`crates/sage-core/src/llm.rs:15`](crates/sage-core/src/llm.rs#L15) `enum Tier` — Níveis de inteligência/custo dos modelos (`Cheap`, `Standard`, `Strong`).
- [`crates/sage-core/src/llm.rs:42`](crates/sage-core/src/llm.rs#L42) `enum Role` — Papéis semânticos nas conversações com LLMs (`System`, `User`, `Assistant`).
- [`crates/sage-core/src/llm.rs:52`](crates/sage-core/src/llm.rs#L52) `struct Message` — Estrutura de mensagem contendo role, texto e imagens em formato PNG/JPEG.
- [`crates/sage-core/src/llm.rs:70`](crates/sage-core/src/llm.rs#L70) `struct ChatRequest` — Parâmetros para inferência LLM (mensagens, temperatura, formato JSON, esforço de raciocínio).
- [`crates/sage-core/src/llm.rs:88`](crates/sage-core/src/llm.rs#L88) `struct Usage` — Métricas de consumo de tokens (entrada, saída, cache) e custo calculado em USD.
- [`crates/sage-core/src/llm.rs:115`](crates/sage-core/src/llm.rs#L115) `struct ChatResponse` — Resposta gerada pelo modelo com texto e dados de uso de tokens.
- [`crates/sage-core/src/llm.rs:135`](crates/sage-core/src/llm.rs#L135) `trait Llm` — Interface genérica para inferência de chat com suporte a streaming de deltas.
- [`crates/sage-core/src/llm.rs:150`](crates/sage-core/src/llm.rs#L150) `trait ModelHub` — Trait central para resolução de instâncias de LLM, agentes CLI e transcritores STT.
- [`crates/sage-core/src/llm.rs:168`](crates/sage-core/src/llm.rs#L168) `enum AgentMode` — Modos operacionais de agentes de código CLI (`ReadOnly`, `Write`).
- [`crates/sage-core/src/llm.rs:178`](crates/sage-core/src/llm.rs#L178) `struct AgentTask` — Especificação de tarefa delegada a um agente CLI (prompt, cwd, timeout e sessão).
- [`crates/sage-core/src/llm.rs:198`](crates/sage-core/src/llm.rs#L198) `enum WorkerStatus` — Status de término de um worker (`Done`, `DoneWithConcerns`, `Blocked`, `NeedsContext`, `Failed`).
- [`crates/sage-core/src/llm.rs:218`](crates/sage-core/src/llm.rs#L218) `enum FailureKind` — Categorias de falhas durante execução (`RateLimited`, `AuthRequired`, `Timeout`, `Crashed`).
- [`crates/sage-core/src/llm.rs:232`](crates/sage-core/src/llm.rs#L232) `struct AgentOutcome` — Resultado consolidado da execução de um agente CLI ou worker.
- [`crates/sage-core/src/llm.rs:255`](crates/sage-core/src/llm.rs#L255) `trait AgentCli` — Interface para execução de ferramentas CLI de codificação externa.
- [`crates/sage-core/src/llm.rs:270`](crates/sage-core/src/llm.rs#L270) `trait Transcriber` — Interface para conversores de voz para texto (STT).

### [`crates/sage-core/src/paths.rs`](crates/sage-core/src/paths.rs)
- [`crates/sage-core/src/paths.rs:12`](crates/sage-core/src/paths.rs#L12) `fn root() -> &'static Path` — Diretório base raiz da instalação do S.A.G.E.
- [`crates/sage-core/src/paths.rs:22`](crates/sage-core/src/paths.rs#L22) `fn config_file() -> PathBuf` — Caminho para `config/config.json`.
- [`crates/sage-core/src/paths.rs:30`](crates/sage-core/src/paths.rs#L30) `fn playbooks_file() -> PathBuf` — Caminho para `config/playbooks.yaml`.
- [`crates/sage-core/src/paths.rs:38`](crates/sage-core/src/paths.rs#L38) `fn assets() -> PathBuf` — Caminho para a pasta de assets estáticos (`assets/`).
- [`crates/sage-core/src/paths.rs:46`](crates/sage-core/src/paths.rs#L46) `fn data() -> PathBuf` — Caminho para a pasta de dados mutáveis (`data/`).
- [`crates/sage-core/src/paths.rs:54`](crates/sage-core/src/paths.rs#L54) `fn runs() -> PathBuf` — Diretório para armazenamento dos relatórios de execuções (`data/runs/`).
- [`crates/sage-core/src/paths.rs:62`](crates/sage-core/src/paths.rs#L62) `fn logs() -> PathBuf` — Diretório para gravação de logs da aplicação (`logs/`).

### [`crates/sage-core/src/persona.rs`](crates/sage-core/src/persona.rs)
- [`crates/sage-core/src/persona.rs:18`](crates/sage-core/src/persona.rs#L18) `const IDENTITY` — Diretrizes basilares da identidade do assistente S.A.G.E. em pt-BR.
- [`crates/sage-core/src/persona.rs:38`](crates/sage-core/src/persona.rs#L38) `const THINKING` — Diretrizes de raciocínio lógico e decomposição de problemas.
- [`crates/sage-core/src/persona.rs:60`](crates/sage-core/src/persona.rs#L60) `const SCOPES` — Definições de escopos de autonomia e limitações de segurança.
- [`crates/sage-core/src/persona.rs:88`](crates/sage-core/src/persona.rs#L88) `const WINDOWS_RULES` — Regras estritas para execução de scripts PowerShell e ferramentas Win32.
- [`crates/sage-core/src/persona.rs:120`](crates/sage-core/src/persona.rs#L120) `fn core(user_name: Option<&str>) -> String` — Retorna o prompt nuclear básico da persona.
- [`crates/sage-core/src/persona.rs:145`](crates/sage-core/src/persona.rs#L145) `fn lead(user_name: Option<&str>) -> String` — Retorna o prompt de sistema do agente Lead orquestrador.
- [`crates/sage-core/src/persona.rs:170`](crates/sage-core/src/persona.rs#L170) `fn chat(user_name: Option<&str>, long: bool) -> String` — Retorna o prompt para respostas diretas de chat.
- [`crates/sage-core/src/persona.rs:195`](crates/sage-core/src/persona.rs#L195) `fn worker(role: &str) -> String` — Retorna o prompt especializado para workers com escopo circunscrito.
- [`crates/sage-core/src/persona.rs:230`](crates/sage-core/src/persona.rs#L230) `fn access_rules() -> String` — Retorna diretrizes aplicadas quando o modo de acesso total está ativo.
- [`crates/sage-core/src/persona.rs:250`](crates/sage-core/src/persona.rs#L250) `fn editable_blocks() -> Vec<(&'static str, String)>` — Retorna os blocos de prompt customizáveis pelo usuário.
- [`crates/sage-core/src/persona.rs:280`](crates/sage-core/src/persona.rs#L280) `fn save_blocks(blocks: &[(&str, &str)]) -> anyhow::Result<()>` — Persiste personalizações dos blocos de prompt em disco.

### [`crates/sage-core/src/text.rs`](crates/sage-core/src/text.rs)
- [`crates/sage-core/src/text.rs:12`](crates/sage-core/src/text.rs#L12) `fn pronounce_name(text: &str) -> String` — Ajusta fonética de nomes e siglas para leitura natural via sintetizador TTS em português.
- [`crates/sage-core/src/text.rs:36`](crates/sage-core/src/text.rs#L36) `fn simplify_url_for_speech(url: &str) -> String` — Converte URLs técnicas em descrições faladas simplificadas (ex: apenas domínio).
- [`crates/sage-core/src/text.rs:64`](crates/sage-core/src/text.rs#L64) `fn sanitize_for_speech(text: &str) -> String` — Remove markdown, emojis e códigos que poluem a sintetização de voz.
- [`crates/sage-core/src/text.rs:98`](crates/sage-core/src/text.rs#L98) `fn fix_transcription(raw: &str) -> String` — Corrige interpretações fonéticas errôneas de transcrições de áudio.
- [`crates/sage-core/src/text.rs:130`](crates/sage-core/src/text.rs#L130) `fn strip_wake_word(text: &str) -> String` — Remove termos de wake-word ("sage", "seiji") do início de requisições faladas.
- [`crates/sage-core/src/text.rs:155`](crates/sage-core/src/text.rs#L155) `fn looks_like_task(text: &str) -> bool` — Heurística booleana para diferenciar comandos técnicos de conversa informal.
- [`crates/sage-core/src/text.rs:190`](crates/sage-core/src/text.rs#L190) `fn needs_screen_context(text: &str) -> bool` — Identifica se o pedido do usuário faz referência ao que está sendo exibido na tela.
- [`crates/sage-core/src/text.rs:220`](crates/sage-core/src/text.rs#L220) `fn complexity(text: &str) -> f32` — Avalia a complexidade textual do pedido em escala numérica de 0.0 a 1.0.

### [`crates/sage-core/src/tools.rs`](crates/sage-core/src/tools.rs)
- [`crates/sage-core/src/tools.rs:12`](crates/sage-core/src/tools.rs#L12) `struct ToolSpec` — Metadados de ferramenta: nome, descrição, parâmetros JSON e mutabilidade.
- [`crates/sage-core/src/tools.rs:30`](crates/sage-core/src/tools.rs#L30) `struct ToolResult` — Resultado de execução de ferramenta com status, detalhes e imagem opcional.
- [`crates/sage-core/src/tools.rs:55`](crates/sage-core/src/tools.rs#L55) `trait Toolbox` — Trait assíncrona para descoberta e invocação de ferramentas do sistema.
- [`crates/sage-core/src/tools.rs:70`](crates/sage-core/src/tools.rs#L70) `trait MemoryHook` — Interface para consulta e armazenamento de fatos de longo prazo na memória do agente.

---

## 3. `sage-brain`

O cérebro orquestrador: triagem em baixa latência, decomposição de tarefas em playbooks, execução em ondas, gates de qualidade, orçamento e síntese.

### [`crates/sage-brain/src/brain.rs`](crates/sage-brain/src/brain.rs)
- [`crates/sage-brain/src/brain.rs:52`](crates/sage-brain/src/brain.rs#L52) `struct BrainSettings` — Configurações de timeouts, histórico de turnos e limites de passos para workers.
- [`crates/sage-brain/src/brain.rs:70`](crates/sage-brain/src/brain.rs#L70) `struct BrainOptions` — Estrutura de injeção de dependências e arquivos para construção do Brain.
- [`crates/sage-brain/src/brain.rs:100`](crates/sage-brain/src/brain.rs#L100) `enum TurnKind` — Classificação do turno do usuário (`Chat`, `Action`, `Task`).
- [`crates/sage-brain/src/brain.rs:107`](crates/sage-brain/src/brain.rs#L107) `struct TurnOutcome` — Resposta final estruturada contendo fala curta, texto completo, emoção e relatório.
- [`crates/sage-brain/src/brain.rs:368`](crates/sage-brain/src/brain.rs#L368) `struct Brain` — Instância mestre do cérebro orquestrador do S.A.G.E.
- [`crates/sage-brain/src/brain.rs:373`](crates/sage-brain/src/brain.rs#L373) `fn new(...) -> anyhow::Result<Self>` — Construtor principal carregando playbooks e inicializando canais.
- [`crates/sage-brain/src/brain.rs:453`](crates/sage-brain/src/brain.rs#L453) `fn enable_background_tasks(&self)` — Permite que tarefas complexas rodem em segundo plano sem bloquear novas mensagens de chat.
- [`crates/sage-brain/src/brain.rs:464`](crates/sage-brain/src/brain.rs#L464) `fn stop(&self) -> bool` — Interrompe imediatamente a tarefa ativa e todos os workers em execução.
- [`crates/sage-brain/src/brain.rs:478`](crates/sage-brain/src/brain.rs#L478) `fn confirm(&self, id: &str, yes: bool) -> bool` — Fornece a confirmação do usuário para uma ação protegida pendente.
- [`crates/sage-brain/src/brain.rs:483`](crates/sage-brain/src/brain.rs#L483) `fn reload_playbooks(&self) -> anyhow::Result<()>` — Recarrega dinamicamente o arquivo `config/playbooks.yaml`.
- [`crates/sage-brain/src/brain.rs:494`](crates/sage-brain/src/brain.rs#L494) `async fn run(self, mut rx: mpsc::Receiver<Command>)` — Laço assíncrono de eventos recebendo comandos da fila de entrada do aplicativo.
- [`crates/sage-brain/src/brain.rs:539`](crates/sage-brain/src/brain.rs#L539) `async fn ask(&self, text: &str, from_voice: bool) -> TurnOutcome` — Processa o pedido do usuário de ponta a ponta gerando o resultado.
- [`crates/sage-brain/src/brain.rs:852`](crates/sage-brain/src/brain.rs#L852) `async fn turn(&self, text: &str, cancel: &CancellationToken) -> TurnOutcome` — Avalia a triagem e despacha para resposta de chat, ação isolada ou orquestração.
- [`crates/sage-brain/src/brain.rs:896`](crates/sage-brain/src/brain.rs#L896) `async fn triage(&self, text: &str, cfg: &CfgView, cancel: &CancellationToken) -> Option<Triage>` — Executa triagem ultrarrápida via modelo leve respondendo em JSON.
- [`crates/sage-brain/src/brain.rs:1045`](crates/sage-brain/src/brain.rs#L1045) `async fn orchestrate(&self, request: &str, cfg: &CfgView, cancel: &CancellationToken, recall: String) -> TurnOutcome` — Orquestração completa: escolha de playbook, elaboração do plano, ondas concorrentes, gates e síntese.
- [`crates/sage-brain/src/brain.rs:1728`](crates/sage-brain/src/brain.rs#L1728) `fn short_title(request: &str) -> String` — Gera título conciso (2 a 5 palavras) limpando palavras de preenchimento do pedido.

### [`crates/sage-brain/src/budget.rs`](crates/sage-brain/src/budget.rs)
- [`crates/sage-brain/src/budget.rs:17`](crates/sage-brain/src/budget.rs#L17) `enum WhenLow` — Política acionada quando o orçamento fica escasso (`FinishAndReport`, `DowngradeTier`, `Stop`).
- [`crates/sage-brain/src/budget.rs:39`](crates/sage-brain/src/budget.rs#L39) `struct BudgetLimits` — Limites numéricos de chamadas, tempo em segundos, tokens e dólares USD.
- [`crates/sage-brain/src/budget.rs:80`](crates/sage-brain/src/budget.rs#L80) `struct Budget` — Rastreador de consumo em tempo real durante a execução de uma tarefa.
- [`crates/sage-brain/src/budget.rs:101`](crates/sage-brain/src/budget.rs#L101) `fn record(&mut self, usage: &Usage)` — Contabiliza uma chamada de modelo e soma o consumo ao acumulado da tarefa.
- [`crates/sage-brain/src/budget.rs:136`](crates/sage-brain/src/budget.rs#L136) `fn state_at(&self, elapsed: f64) -> BudgetState` — Avalia o status do orçamento (`Healthy`, `Low`, `Exhausted`).

### [`crates/sage-brain/src/confirm.rs`](crates/sage-brain/src/confirm.rs)
- [`crates/sage-brain/src/confirm.rs:17`](crates/sage-brain/src/confirm.rs#L17) `struct Confirmer` — Gerenciador de requisições de confirmação do usuário com controle de timeout e cancelamento.
- [`crates/sage-brain/src/confirm.rs:29`](crates/sage-brain/src/confirm.rs#L29) `async fn ask(&self, question: &str, cancel: &CancellationToken) -> bool` — Dispara evento de confirmação para a UI e aguarda resposta booleana.
- [`crates/sage-brain/src/confirm.rs:43`](crates/sage-brain/src/confirm.rs#L43) `fn answer(&self, id: &str, yes: bool) -> bool` — Entrega a resposta fornecida pelo usuário para a pergunta identificada por ID.

### [`crates/sage-brain/src/gate.rs`](crates/sage-brain/src/gate.rs)
- [`crates/sage-brain/src/gate.rs:16`](crates/sage-brain/src/gate.rs#L16) `enum Verdict` — Veredito do revisor do gate (`Ok`, `Retry`, `Escalate`).
- [`crates/sage-brain/src/gate.rs:47`](crates/sage-brain/src/gate.rs#L47) `fn parse_gate(text: &str) -> Option<GateReply>` — Realiza o parse da resposta JSON emitida pelo revisor de gate.
- [`crates/sage-brain/src/gate.rs:60`](crates/sage-brain/src/gate.rs#L60) `enum NextStep` — Decisão operacional tomada pelo orquestrador (`Accept`, `Retry`, `Escalate(Tier)`, `GiveUp`).
- [`crates/sage-brain/src/gate.rs:72`](crates/sage-brain/src/gate.rs#L72) `fn decide(verdict: Verdict, attempts: Attempts, tier: Tier, can_escalate: bool) -> NextStep` — Aplica regra de 1 retry no mesmo tier e 1 escalada para o tier acima.
- [`crates/sage-brain/src/gate.rs:86`](crates/sage-brain/src/gate.rs#L86) `fn gate_system() -> String` — Retorna prompt especializado instruindo o revisor a julgar unicamente por evidências concretas.

### [`crates/sage-brain/src/jsonx.rs`](crates/sage-brain/src/jsonx.rs)
- [`crates/sage-brain/src/jsonx.rs:7`](crates/sage-brain/src/jsonx.rs#L7) `fn extract_object(text: &str) -> Option<Value>` — Extrai com precisão o primeiro objeto JSON balanceado de uma resposta com texto envolvente.
- [`crates/sage-brain/src/jsonx.rs:73`](crates/sage-brain/src/jsonx.rs#L73) `fn parse<T: DeserializeOwned>(text: &str) -> Result<T, String>` — Faz o parse tipado de JSON com mensagens de erro claras em português para retry.
- [`crates/sage-brain/src/jsonx.rs:95`](crates/sage-brain/src/jsonx.rs#L95) `fn clip(s: &str, max: usize) -> String` — Corta strings longas preservando os limites de caracteres e anexando indicação de corte.
- [`crates/sage-brain/src/jsonx.rs:105`](crates/sage-brain/src/jsonx.rs#L105) `fn first_sentence(s: &str) -> String` — Extrai a primeira frase ou linha de um texto longo para fala rápida por TTS.

### [`crates/sage-brain/src/plan.rs`](crates/sage-brain/src/plan.rs)
- [`crates/sage-brain/src/plan.rs:16`](crates/sage-brain/src/plan.rs#L16) `struct PlaybookChoice` — Decisão do modelo lead contendo o playbook selecionado e a justificativa.
- [`crates/sage-brain/src/plan.rs:28`](crates/sage-brain/src/plan.rs#L28) `enum UnitKind` — Tipo de executor da unidade (`Pc`, `Code`, `Read`, `WriteText`).
- [`crates/sage-brain/src/plan.rs:52`](crates/sage-brain/src/plan.rs#L52) `struct PlanUnit` — Definição de unidade de trabalho planejada pelo lead.
- [`crates/sage-brain/src/plan.rs:77`](crates/sage-brain/src/plan.rs#L77) `struct Plan` — Estrutura de plano bruta contendo resumo, diretório e ondas de execução.
- [`crates/sage-brain/src/plan.rs:92`](crates/sage-brain/src/plan.rs#L92) `struct UnitSpec` — Especificação completa e validada de unidade enriquecida com regras da fase.
- [`crates/sage-brain/src/plan.rs:127`](crates/sage-brain/src/plan.rs#L127) `struct ValidatedPlan` — Plano com garantia estrita de fases válidas, IDs únicos e ausência de disputa de arquivos.
- [`crates/sage-brain/src/plan.rs:150`](crates/sage-brain/src/plan.rs#L150) `fn paths_overlap(a: &str, b: &str) -> bool` — Verifica colisão e aninhamento entre dois caminhos de arquivo.
- [`crates/sage-brain/src/plan.rs:176`](crates/sage-brain/src/plan.rs#L176) `fn validate(plan: &Plan, playbook: &Playbook, max_units: usize) -> Result<ValidatedPlan, Vec<String>>` — Valida o plano contra as regras do playbook devolvendo mensagens amigáveis em caso de erro.

### [`crates/sage-brain/src/playbooks.rs`](crates/sage-brain/src/playbooks.rs)
- [`crates/sage-brain/src/playbooks.rs:16`](crates/sage-brain/src/playbooks.rs#L16) `fn is_cli_provider(provider: &str) -> bool` — Determina se o provedor opera como ferramenta de terminal CLI (`claude`, `codex`, `agy`).
- [`crates/sage-brain/src/playbooks.rs:84`](crates/sage-brain/src/playbooks.rs#L84) `struct QuotaPolicy` — Limiares críticos de saturação e ações de fallback para proteção de cotas.
- [`crates/sage-brain/src/playbooks.rs:145`](crates/sage-brain/src/playbooks.rs#L145) `struct BudgetPolicy` — Políticas de limite de chamadas, segundos e custo padrão por playbook.
- [`crates/sage-brain/src/playbooks.rs:234`](crates/sage-brain/src/playbooks.rs#L234) `struct Phase` — Fase do playbook definindo papel, permissões de escrita, gates e regras condicionais.
- [`crates/sage-brain/src/playbooks.rs:313`](crates/sage-brain/src/playbooks.rs#L313) `struct Playbook` — Definição de estratégia orquestrada contendo objetivo, regras de seleção e sequência de fases.
- [`crates/sage-brain/src/playbooks.rs:335`](crates/sage-brain/src/playbooks.rs#L335) `struct Playbooks` — Modelo mestre carregado de `config/playbooks.yaml`.
- [`crates/sage-brain/src/playbooks.rs:381`](crates/sage-brain/src/playbooks.rs#L381) `fn load(path: &Path) -> anyhow::Result<Self>` — Lê e valida a sintaxe e integridade relacional do arquivo YAML de playbooks.
- [`crates/sage-brain/src/playbooks.rs:425`](crates/sage-brain/src/playbooks.rs#L425) `fn resolve(&self, tier: Tier, provider: &str, profile: &str) -> Option<ModelRef>` — Resolve o modelo configurado para o tier e provedor respeitando o perfil ativo.
- [`crates/sage-brain/src/playbooks.rs:520`](crates/sage-brain/src/playbooks.rs#L520) `fn match_rule(rules: &[Rule], ctx: &RuleContext) -> Option<RuleMatch>` — Avalia regras condicionais de modelo (`use`) com base nas tags da unidade e estado da cota.

### [`crates/sage-brain/src/prompts.rs`](crates/sage-brain/src/prompts.rs)
- [`crates/sage-brain/src/prompts.rs:10`](crates/sage-brain/src/prompts.rs#L10) `trait Prompts` — Abstração para injeção de prompts de persona, diretrizes de sistema e heurísticas de texto.
- [`crates/sage-brain/src/prompts.rs:29`](crates/sage-brain/src/prompts.rs#L29) `struct CorePrompts` — Implementação padrão conectada diretamente aos módulos `persona` e `text` do `sage-core`.

### [`crates/sage-brain/src/quota.rs`](crates/sage-brain/src/quota.rs)
- [`crates/sage-brain/src/quota.rs:29`](crates/sage-brain/src/quota.rs#L29) `struct WindowUsage` — Registro percentual de consumo em janela temporal com timestamp de observação e reset.
- [`crates/sage-brain/src/quota.rs:57`](crates/sage-brain/src/quota.rs#L57) `enum QuotaState` — Classificação do estado de cota de um provedor (`Healthy`, `Critical`, `Blocked`).
- [`crates/sage-brain/src/quota.rs:67`](crates/sage-brain/src/quota.rs#L67) `struct QuotaPick` — Provedor escolhido para a requisição com registro dos provedores preteridos por limite de uso.
- [`crates/sage-brain/src/quota.rs:76`](crates/sage-brain/src/quota.rs#L76) `struct QuotaLedger` — Estrutura serializável persistida em `data/quota.json` monitorando limites de uso.
- [`crates/sage-brain/src/quota.rs:105`](crates/sage-brain/src/quota.rs#L105) `fn record_usage(...)` — Grava uso percentual de um provedor e atualiza a janela temporal correspondente.
- [`crates/sage-brain/src/quota.rs:127`](crates/sage-brain/src/quota.rs#L127) `fn observe_llm_error(...)` — Analisa respostas HTTP 429 de APIs e marca cooldown automático no provedor ou modelo.
- [`crates/sage-brain/src/quota.rs:180`](crates/sage-brain/src/quota.rs#L180) `fn pick(...)` — Seleciona o melhor modelo candidato priorizando provedores saudáveis e rotacionando antes de atingir bloqueios.
- [`crates/sage-brain/src/quota.rs:203`](crates/sage-brain/src/quota.rs#L203) `fn parse_reset_hint(...)` — Parser heurístico para extrair durações e horários de reset de cabeçalhos e mensagens de erro.
- [`crates/sage-brain/src/quota.rs:285`](crates/sage-brain/src/quota.rs#L285) `struct SharedQuota` — Estrutura thread-safe para compartilhamento e persistência imediata do ledger de cotas.

### [`crates/sage-brain/src/report.rs`](crates/sage-brain/src/report.rs)
- [`crates/sage-brain/src/report.rs:12`](crates/sage-brain/src/report.rs#L12) `fn status_label(s: WorkerStatus) -> &'static str` — Converte enum `WorkerStatus` para texto descritivo amigável em português.
- [`crates/sage-brain/src/report.rs:31`](crates/sage-brain/src/report.rs#L31) `struct WorkerReport` — Registro detalhado da execução de um worker com modelo, tokens, status e vereditos de gate.
- [`crates/sage-brain/src/report.rs:55`](crates/sage-brain/src/report.rs#L55) `struct WaveReport` — Conjunto consolidado de relatórios de workers executados numa mesma onda/fase.
- [`crates/sage-brain/src/report.rs:70`](crates/sage-brain/src/report.rs#L70) `enum RunStatus` — Status global da execução orquestrada (`Completed`, `Partial`, `Stopped`, `Failed`).
- [`crates/sage-brain/src/report.rs:106`](crates/sage-brain/src/report.rs#L106) `struct RunReport` — Relatório final estruturado salvo em `report.json` e exportado em Markdown.
- [`crates/sage-brain/src/report.rs:157`](crates/sage-brain/src/report.rs#L157) `fn render_markdown(&self) -> String` — Gera relatório completo formatado em Markdown com tabelas de workers, trocas de provedor e síntese.
- [`crates/sage-brain/src/report.rs:223`](crates/sage-brain/src/report.rs#L223) `fn write(&self, runs_dir: &Path) -> anyhow::Result<PathBuf>` — Escreve atomicamente `report.json` e `report.md` na pasta da execução em `data/runs/<id>/`.

### [`crates/sage-brain/src/templates.rs`](crates/sage-brain/src/templates.rs)
- [`crates/sage-brain/src/templates.rs:17`](crates/sage-brain/src/templates.rs#L17) `fn triage_instructions(...) -> String` — Formata o prompt de sistema para triagem JSON ultrarrápida.
- [`crates/sage-brain/src/templates.rs:33`](crates/sage-brain/src/templates.rs#L33) `fn lead_system(...) -> String` — Monta o prompt do lead combinando a persona e os princípios de orquestração.
- [`crates/sage-brain/src/templates.rs:46`](crates/sage-brain/src/templates.rs#L46) `fn pick_prompt(...) -> String` — Constrói prompt para escolha do playbook mais adequado para a demanda.
- [`crates/sage-brain/src/templates.rs:56`](crates/sage-brain/src/templates.rs#L56) `fn plan_prompt(...) -> String` — Constrói prompt para planejamento e particionamento em ondas com limites estritos de unidades.
- [`crates/sage-brain/src/templates.rs:95`](crates/sage-brain/src/templates.rs#L95) `fn synthesis_prompt(...) -> String` — Constrói prompt para síntese final baseada unicamente nas evidências dos workers.

### [`crates/sage-brain/src/worker.rs`](crates/sage-brain/src/worker.rs)
- [`crates/sage-brain/src/worker.rs:29`](crates/sage-brain/src/worker.rs#L29) `const WORKER_CONTRACT` — Texto do contrato obrigatório do worker: escopo estrito, proibição de subagentes, evidências e linhas STATUS/SUMMARY.
- [`crates/sage-brain/src/worker.rs:76`](crates/sage-brain/src/worker.rs#L76) `struct WorkerEnv` — Ambiente de execução compartilhado fornecendo bus, ferramentas, controle de cota e cancelamento.
- [`crates/sage-brain/src/worker.rs:118`](crates/sage-brain/src/worker.rs#L118) `struct WorkerRun` — Resultado de uma rodada de worker com desfecho, modelo e contagem de ferramentas acionadas.
- [`crates/sage-brain/src/worker.rs:174`](crates/sage-brain/src/worker.rs#L174) `fn parse_status_lines(text: &str) -> (Option<WorkerStatus>, Option<String>)` — Analisa as linhas finais da resposta procurando os marcadores `STATUS:` e `SUMMARY:`.
- [`crates/sage-brain/src/worker.rs:276`](crates/sage-brain/src/worker.rs#L276) `fn api_worker_system(...) -> String` — Monta prompt de sistema para worker de API com laço de ferramentas JSON.
- [`crates/sage-brain/src/worker.rs:293`](crates/sage-brain/src/worker.rs#L293) `fn cli_worker_prompt(...) -> String` — Monta prompt executado por agente de linha de comando CLI.
- [`crates/sage-brain/src/worker.rs:298`](crates/sage-brain/src/worker.rs#L298) `fn build_brief(...) -> String` — Monta o brief de instruções com papel, escopo de arquivos, contexto anterior e feedback de retry.
- [`crates/sage-brain/src/worker.rs:372`](crates/sage-brain/src/worker.rs#L372) `async fn run_api_worker(env: &WorkerEnv, job: ApiJob) -> WorkerRun` — Executa o laço conversacional de chamadas de ferramenta até status `done` ou timeout.
- [`crates/sage-brain/src/worker.rs:545`](crates/sage-brain/src/worker.rs#L545) `async fn run_cli_worker(env: &WorkerEnv, job: CliJob) -> WorkerRun` — Executa agente externo de código CLI (`claude`, `codex`, `agy`) com streaming de tokens.

---

## 4. `sage-providers`

Clientes de modelos de inteligência artificial (Gemini REST, pool OpenAI-compatível), agentes CLI externos e resolução no `ModelHub`.

### [`crates/sage-providers/src/cooldown.rs`](crates/sage-providers/src/cooldown.rs)
- [`crates/sage-providers/src/cooldown.rs:12`](crates/sage-providers/src/cooldown.rs#L12) `struct Cooldowns` — Gerenciador em memória de bloqueios temporários de modelos por rate limit.
- [`crates/sage-providers/src/cooldown.rs:20`](crates/sage-providers/src/cooldown.rs#L20) `fn set(&self, provider: &str, model: &str, secs: u64)` — Registra período de descanso para modelo saturado.
- [`crates/sage-providers/src/cooldown.rs:32`](crates/sage-providers/src/cooldown.rs#L32) `fn is_cooling(&self, provider: &str, model: &str) -> bool` — Verifica se o modelo ainda está no período de espera.

### [`crates/sage-providers/src/gemini.rs`](crates/sage-providers/src/gemini.rs)
- [`crates/sage-providers/src/gemini.rs:27`](crates/sage-providers/src/gemini.rs#L27) `struct GeminiClient` — Cliente HTTP para API Gemini da Google com suporte a Server-Sent Events e imagens.
- [`crates/sage-providers/src/gemini.rs:115`](crates/sage-providers/src/gemini.rs#L115) `struct GeminiTranscriber` — Motor de transcrição de áudio baseado no Gemini Flash processando áudio inline em base64.

### [`crates/sage-providers/src/hub.rs`](crates/sage-providers/src/hub.rs)
- [`crates/sage-providers/src/hub.rs:25`](crates/sage-providers/src/hub.rs#L25) `struct Hub` — Implementação central de `ModelHub` instanciando clientes e gerenciando fallbacks.
- [`crates/sage-providers/src/hub.rs:40`](crates/sage-providers/src/hub.rs#L40) `fn new(cfg: &Config) -> Self` — Inicializa provedores configurados e detecta executáveis CLI instalados.
- [`crates/sage-providers/src/hub.rs:88`](crates/sage-providers/src/hub.rs#L88) `fn available(&self) -> Vec<String>` — Retorna lista de provedores aptos a receber chamadas.
- [`crates/sage-providers/src/hub.rs:105`](crates/sage-providers/src/hub.rs#L105) `fn llm(&self, m: &ModelRef) -> Option<Arc<dyn Llm>>` — Resolve um cliente `Llm` com cooldown para o modelo informado.
- [`crates/sage-providers/src/hub.rs:135`](crates/sage-providers/src/hub.rs#L135) `fn agent(&self, provider: &str) -> Option<Arc<dyn AgentCli>>` — Resolve adaptador de agente CLI (`claude`, `codex`, `agy`).
- [`crates/sage-providers/src/hub.rs:148`](crates/sage-providers/src/hub.rs#L148) `fn transcriber(&self) -> Option<Arc<dyn Transcriber>>` — Resolve o serviço de transcrição configurado.

### [`crates/sage-providers/src/openai.rs`](crates/sage-providers/src/openai.rs)
- [`crates/sage-providers/src/openai.rs:24`](crates/sage-providers/src/openai.rs#L24) `const COMPAT_PROVIDERS` — Relação de provedores compatíveis com a API OpenAI (Groq, Cerebras, OpenRouter, Mistral, NVIDIA, SambaNova, Ollama).
- [`crates/sage-providers/src/openai.rs:38`](crates/sage-providers/src/openai.rs#L38) `struct OpenAiCompatClient` — Cliente universal para APIs compatíveis com `/chat/completions` com streaming SSE.

### [`crates/sage-providers/src/sse.rs`](crates/sage-providers/src/sse.rs)
- [`crates/sage-providers/src/sse.rs:12`](crates/sage-providers/src/sse.rs#L12) `struct SseParser` — Parser de fluxo de eventos SSE decodificando pacotes `data:` de respostas HTTP parciais.

### [`crates/sage-providers/src/whisper.rs`](crates/sage-providers/src/whisper.rs)
- [`crates/sage-providers/src/whisper.rs:20`](crates/sage-providers/src/whisper.rs#L20) `struct WhisperTranscriber` — Transcritor de áudio via API multipart/form-data do Whisper (OpenAI/Groq).
- [`crates/sage-providers/src/whisper.rs:55`](crates/sage-providers/src/whisper.rs#L55) `struct ChainTranscriber` — Transcritor resiliente que tenta o motor primário e recorre ao secundário se houver erro.

### [`crates/sage-providers/src/agents/mod.rs`](crates/sage-providers/src/agents/mod.rs)
- [`crates/sage-providers/src/agents/mod.rs:22`](crates/sage-providers/src/agents/mod.rs#L22) `fn find_exe(name: &str) -> Option<PathBuf>` — Localiza executáveis de ferramentas CLI no PATH do sistema Windows.
- [`crates/sage-providers/src/agents/mod.rs:45`](crates/sage-providers/src/agents/mod.rs#L45) `fn run_process(...) -> anyhow::Result<AgentOutcome>` — Executa processo em background com captura assíncrona de streams e timeout.

### [`crates/sage-providers/src/agents/agy.rs`](crates/sage-providers/src/agents/agy.rs)
- [`crates/sage-providers/src/agents/agy.rs:18`](crates/sage-providers/src/agents/agy.rs#L18) `struct AgyCli` — Adaptador para execução do Antigravity CLI com streaming de respostas.

### [`crates/sage-providers/src/agents/claude.rs`](crates/sage-providers/src/agents/claude.rs)
- [`crates/sage-providers/src/agents/claude.rs:18`](crates/sage-providers/src/agents/claude.rs#L18) `struct ClaudeCli` — Adaptador para o Claude Code CLI gerenciando permissões automáticas e parsing de saídas.

### [`crates/sage-providers/src/agents/codex.rs`](crates/sage-providers/src/agents/codex.rs)
- [`crates/sage-providers/src/agents/codex.rs:18`](crates/sage-providers/src/agents/codex.rs#L18) `struct CodexCli` — Adaptador para o Codex CLI configurando flags de isolamento e leitura/escrita.

---

## 5. `sage-tools`

Ferramentas nativas do PC no Windows (Win32), manipulação de arquivos, teclado e mouse, memória persistente SQLite e auto-modificação segura.

### [`crates/sage-tools/src/lib.rs`](crates/sage-tools/src/lib.rs)
- [`crates/sage-tools/src/lib.rs:28`](crates/sage-tools/src/lib.rs#L28) `struct PcToolbox` — Caixa de ferramentas principal expondo operações locais ao modelo com verificação de segurança.
- [`crates/sage-tools/src/lib.rs:75`](crates/sage-tools/src/lib.rs#L75) `const APP_COMMANDS` — Tabela de mapeamento de nomes de aplicativos conhecidos para comandos executáveis no Windows.
- [`crates/sage-tools/src/lib.rs:105`](crates/sage-tools/src/lib.rs#L105) `fn run_powershell(script: &str) -> ToolResult` — Executa script PowerShell com timeout e captura de saída formatada.
- [`crates/sage-tools/src/lib.rs:135`](crates/sage-tools/src/lib.rs#L135) `fn open_app(target: &str) -> ToolResult` — Abre aplicativo no Windows pelo nome ou comando associado.
- [`crates/sage-tools/src/lib.rs:160`](crates/sage-tools/src/lib.rs#L160) `fn open_url(url: &str) -> ToolResult` — Abre URL no navegador de internet padrão do sistema.
- [`crates/sage-tools/src/lib.rs:180`](crates/sage-tools/src/lib.rs#L180) `fn system_status() -> ToolResult` — Retorna estatísticas de hardware do Windows (uso de CPU, RAM livre, bateria).

### [`crates/sage-tools/src/args.rs`](crates/sage-tools/src/args.rs)
- [`crates/sage-tools/src/args.rs:12`](crates/sage-tools/src/args.rs#L12) `fn req_str<'a>(v: &'a Value, key: &str) -> anyhow::Result<&'a str>` — Extrai parâmetro textual obrigatório do objeto JSON de argumentos.
- [`crates/sage-tools/src/args.rs:25`](crates/sage-tools/src/args.rs#L25) `fn opt_str<'a>(v: &'a Value, key: &str) -> Option<&'a str>` — Extrai parâmetro textual opcional.
- [`crates/sage-tools/src/args.rs:40`](crates/sage-tools/src/args.rs#L40) `fn opt_i64(v: &Value, key: &str) -> Option<i64>` — Extrai número inteiro opcional.
- [`crates/sage-tools/src/args.rs:50`](crates/sage-tools/src/args.rs#L50) `fn opt_bool(v: &Value, key: &str) -> Option<bool>` — Extrai booleano opcional.

### [`crates/sage-tools/src/files.rs`](crates/sage-tools/src/files.rs)
- [`crates/sage-tools/src/files.rs:25`](crates/sage-tools/src/files.rs#L25) `fn read(path: &str, start_line: Option<usize>, end_line: Option<usize>) -> ToolResult` — Lê arquivo de texto com suporte a paginação de intervalos de linhas.
- [`crates/sage-tools/src/files.rs:55`](crates/sage-tools/src/files.rs#L55) `fn write(path: &str, content: &str) -> ToolResult` — Grava arquivo em disco criando diretórios intermediários automaticamente.
- [`crates/sage-tools/src/files.rs:80`](crates/sage-tools/src/files.rs#L80) `fn edit(path: &str, target: &str, replacement: &str) -> ToolResult` — Realiza substituição cirúrgica de trecho textual em arquivo de código.
- [`crates/sage-tools/src/files.rs:110`](crates/sage-tools/src/files.rs#L110) `fn list(dir: &str, max_depth: Option<usize>) -> ToolResult` — Lista pastas e arquivos respeitando profundidade configurada.
- [`crates/sage-tools/src/files.rs:145`](crates/sage-tools/src/files.rs#L145) `fn search(dir: &str, pattern: &str) -> ToolResult` — Procura arquivos por padrão glob ou nomes correspondentes.

### [`crates/sage-tools/src/keys.rs`](crates/sage-tools/src/keys.rs)
- [`crates/sage-tools/src/keys.rs:18`](crates/sage-tools/src/keys.rs#L18) `fn vk_for(name: &str) -> Option<u16>` — Converte nome de tecla legível para código Virtual Key do Windows.
- [`crates/sage-tools/src/keys.rs:65`](crates/sage-tools/src/keys.rs#L65) `fn parse_combo(combo: &str) -> Option<(Vec<u16>, u16)>` — Decompõe combinação de teclas (ex: `"Ctrl+Shift+Esc"`) em modificadores e tecla de ação.
- [`crates/sage-tools/src/keys.rs:95`](crates/sage-tools/src/keys.rs#L95) `fn media_vk(action: &str) -> Option<u16>` — Mapeia teclas de mídia do teclado (Play/Pause, Faixa Anterior/Próxima, Mudo).

### [`crates/sage-tools/src/memory.rs`](crates/sage-tools/src/memory.rs)
- [`crates/sage-tools/src/memory.rs:35`](crates/sage-tools/src/memory.rs#L35) `struct MemoryStore` — Banco de dados SQLite persistente em `data/memory.db` para fatos e histórico.
- [`crates/sage-tools/src/memory.rs:65`](crates/sage-tools/src/memory.rs#L65) `fn open(path: &Path) -> anyhow::Result<Self>` — Abre ou cria a base SQLite local de memória.
- [`crates/sage-tools/src/memory.rs:95`](crates/sage-tools/src/memory.rs#L95) `fn save(&self, topic: &str, fact: &str) -> anyhow::Result<()>` — Armazena fato de longo prazo indexado por tópico.
- [`crates/sage-tools/src/memory.rs:120`](crates/sage-tools/src/memory.rs#L120) `fn search(&self, query: &str) -> anyhow::Result<Vec<String>>` — Busca fatos armazenados relevantes para o texto consultado.
- [`crates/sage-tools/src/memory.rs:150`](crates/sage-tools/src/memory.rs#L150) `fn record_turn(&self, user: &str, reply: &str) -> anyhow::Result<()>` — Salva turno de conversação para enriquecimento de contexto futuro.
- [`crates/sage-tools/src/memory.rs:180`](crates/sage-tools/src/memory.rs#L180) `struct MemoryTools` — Ferramentas expostas aos agentes para consulta e manipulação de memória.

### [`crates/sage-tools/src/safety.rs`](crates/sage-tools/src/safety.rs)
- [`crates/sage-tools/src/safety.rs:12`](crates/sage-tools/src/safety.rs#L12) `const CATASTROPHIC` — Lista de comandos e padrões de exclusão estritamente proibidos no sistema.
- [`crates/sage-tools/src/safety.rs:25`](crates/sage-tools/src/safety.rs#L25) `const GUARDED` — Comandos potencialmente destrutivos que demandam confirmação prévia obrigatória do usuário.
- [`crates/sage-tools/src/safety.rs:40`](crates/sage-tools/src/safety.rs#L40) `fn blocked_reason(action: &str, target: &str) -> Option<&'static str>` — Verifica se uma operação viola diretrizes de segurança e retorna a justificativa.

### [`crates/sage-tools/src/selfedit.rs`](crates/sage-tools/src/selfedit.rs)
- [`crates/sage-tools/src/selfedit.rs:25`](crates/sage-tools/src/selfedit.rs#L25) `struct SelfEdit` — Mecanismo de auto-modificação segura do código-fonte do S.A.G.E.
- [`crates/sage-tools/src/selfedit.rs:45`](crates/sage-tools/src/selfedit.rs#L45) `fn run_job(&self, task: &str) -> ToolResult` — Cria branch isolada em git worktree temporária e despacha o agente para implementar a mudança.
- [`crates/sage-tools/src/selfedit.rs:85`](crates/sage-tools/src/selfedit.rs#L85) `fn apply_worktree(&self, branch: &str) -> ToolResult` — Integra as alterações validadas da worktree na branch principal do projeto.
- [`crates/sage-tools/src/selfedit.rs:110`](crates/sage-tools/src/selfedit.rs#L110) `fn launch_restart(&self) -> ToolResult` — Invoca o script externo PowerShell para recompilar o código e reiniciar o processo.

### [`crates/sage-tools/src/skills.rs`](crates/sage-tools/src/skills.rs)
- [`crates/sage-tools/src/skills.rs:20`](crates/sage-tools/src/skills.rs#L20) `struct SkillInfo` — Metadados de uma habilidade extraídos do cabeçalho YAML de um `SKILL.md`.
- [`crates/sage-tools/src/skills.rs:45`](crates/sage-tools/src/skills.rs#L45) `struct SkillCatalog` — Catálogo em memória indexando habilidades dos diretórios de skills locais.
- [`crates/sage-tools/src/skills.rs:80`](crates/sage-tools/src/skills.rs#L80) `fn list(&self) -> Vec<SkillInfo>` — Retorna a lista de todas as habilidades ativas catalogadas.
- [`crates/sage-tools/src/skills.rs:105`](crates/sage-tools/src/skills.rs#L105) `fn search(&self, query: &str) -> Vec<SkillInfo>` — Localiza habilidades relevantes pela correspondência de termos no título e descrição.
- [`crates/sage-tools/src/skills.rs:130`](crates/sage-tools/src/skills.rs#L130) `struct SkillTools` — Ferramentas expostas ao modelo para consulta e execução de skills do usuário.

### [`crates/sage-tools/src/update.rs`](crates/sage-tools/src/update.rs)
- [`crates/sage-tools/src/update.rs:30`](crates/sage-tools/src/update.rs#L30) `struct UpdateStatus` — Informações sobre commits pendentes e estado da versão compilada em disco.
- [`crates/sage-tools/src/update.rs:65`](crates/sage-tools/src/update.rs#L65) `fn status() -> anyhow::Result<UpdateStatus>` — Checa se o repositório local possui modificações pendentes de compilação.
- [`crates/sage-tools/src/update.rs:95`](crates/sage-tools/src/update.rs#L95) `fn apply(auto_restart: bool) -> anyhow::Result<UpdateResult>` — Executa `cargo build --release -p sage` e prepara a atualização do executável.
- [`crates/sage-tools/src/update.rs:140`](crates/sage-tools/src/update.rs#L140) `fn install_exe(new_exe: &Path) -> anyhow::Result<()>` — Substitui o binário do Windows em execução via técnica de renomeação de arquivos.
- [`crates/sage-tools/src/update.rs:175`](crates/sage-tools/src/update.rs#L175) `struct UpdateTools` — Ferramentas disponibilizadas aos agentes para verificar e aplicar atualizações de compilação.

### [`crates/sage-tools/src/win.rs`](crates/sage-tools/src/win.rs)
- [`crates/sage-tools/src/win.rs:25`](crates/sage-tools/src/win.rs#L25) `struct WindowInfo` — Informações estruturadas de uma janela do Windows (título, identificador HWND e posição).
- [`crates/sage-tools/src/win.rs:55`](crates/sage-tools/src/win.rs#L55) `fn move_mouse(x: i32, y: i32) -> ToolResult` — Move o cursor do mouse para coordenadas físicas na tela.
- [`crates/sage-tools/src/win.rs:75`](crates/sage-tools/src/win.rs#L75) `fn click(button: &str, double: bool) -> ToolResult` — Dispara cliques de mouse (esquerdo, direito, meio, duplo) via Win32 `SendInput`.
- [`crates/sage-tools/src/win.rs:105`](crates/sage-tools/src/win.rs#L105) `fn scroll(delta_y: i32) -> ToolResult` — Aciona a rolagem da roda do mouse na posição atual.
- [`crates/sage-tools/src/win.rs:125`](crates/sage-tools/src/win.rs#L125) `fn type_text(text: &str) -> ToolResult` — Simula digitação de texto via eventos de teclado Unicode.
- [`crates/sage-tools/src/win.rs:155`](crates/sage-tools/src/win.rs#L155) `fn capture_screen(monitor: Option<usize>) -> ToolResult` — Tira print do monitor retornando imagem codificada em PNG.
- [`crates/sage-tools/src/win.rs:190`](crates/sage-tools/src/win.rs#L190) `fn list_windows() -> ToolResult` — Lista todas as janelas ativas visíveis abertas no sistema.
- [`crates/sage-tools/src/win.rs:215`](crates/sage-tools/src/win.rs#L215) `fn focus_window(title: &str) -> ToolResult` — Focaliza e traz uma janela para primeiro plano com base no título.

---

## 6. `sage-voice`

Pipeline de áudio: gravação de microfone (cpal), cancelamento de ruído, síntese TTS (Fish Audio / Edge TTS fallback), reprodução de áudio (rodio), pausa de mídia SMTC e efeitos sonoros (SFX).

### [`crates/sage-voice/src/lib.rs`](crates/sage-voice/src/lib.rs)
- [`crates/sage-voice/src/lib.rs:26`](crates/sage-voice/src/lib.rs#L26) `struct Voice` — Fachada unificada do sistema de áudio gerindo gravação, síntese TTS, reprodução e efeitos.
- [`crates/sage-voice/src/lib.rs:52`](crates/sage-voice/src/lib.rs#L52) `fn new(cfg: &Config, bus: EventBus) -> anyhow::Result<Self>` — Inicializa os streams de áudio e conexões cpal e rodio.
- [`crates/sage-voice/src/lib.rs:88`](crates/sage-voice/src/lib.rs#L88) `fn update_config(&self, cfg: &Config)` — Aplica atualizações de volumes, endpoints e perfis de voz ao vivo.
- [`crates/sage-voice/src/lib.rs:115`](crates/sage-voice/src/lib.rs#L115) `fn speak(&self, text: &str) -> anyhow::Result<()>` — Dispara síntese de voz e enfileira reprodução com silenciamento automático de mídias externas.
- [`crates/sage-voice/src/lib.rs:135`](crates/sage-voice/src/lib.rs#L135) `fn stop_speaking(&self)` — Interrompe imediatamente qualquer saída de áudio de voz em andamento.
- [`crates/sage-voice/src/lib.rs:150`](crates/sage-voice/src/lib.rs#L150) `fn cue(&self, name: &str)` — Dispara um efeito sonoro instantâneo cadastrado em `config/sounds.json`.
- [`crates/sage-voice/src/lib.rs:170`](crates/sage-voice/src/lib.rs#L170) `fn start_listening(&self) -> anyhow::Result<()>` — Inicia a captura de áudio do microfone na thread dedicada.
- [`crates/sage-voice/src/lib.rs:185`](crates/sage-voice/src/lib.rs#L185) `fn finish_listening(&self) -> anyhow::Result<Option<Vec<u8>>>` — Encerra a captura de áudio e devolve o arquivo WAV mono 16 kHz codificado.

### [`crates/sage-voice/src/media.rs`](crates/sage-voice/src/media.rs)
- [`crates/sage-voice/src/media.rs:25`](crates/sage-voice/src/media.rs#L25) `struct MediaFocus` — Controlador de foco de mídia do Windows via System Media Transport Controls (SMTC).
- [`crates/sage-voice/src/media.rs:55`](crates/sage-voice/src/media.rs#L55) `fn hold(&self)` — Pausa reprodutores de mídia ativos no Windows (Spotify, YouTube) antes do assistente falar.
- [`crates/sage-voice/src/media.rs:75`](crates/sage-voice/src/media.rs#L75) `fn release(&self)` — Retoma a reprodução da mídia após o término da fala do assistente.
- [`crates/sage-voice/src/media.rs:90`](crates/sage-voice/src/media.rs#L90) `fn release_with_grace(&self, secs: f32)` — Agenda a retomada da mídia com atraso para garantir suavidade auditiva.

### [`crates/sage-voice/src/player.rs`](crates/sage-voice/src/player.rs)
- [`crates/sage-voice/src/player.rs:20`](crates/sage-voice/src/player.rs#L20) `struct AudioEngine` — Motor de saída de áudio rodio gerenciando sinks independentes para voz e efeitos sonoros.
- [`crates/sage-voice/src/player.rs:55`](crates/sage-voice/src/player.rs#L55) `fn speak_prepared(&self, wav: Vec<u8>, vol: f32) -> anyhow::Result<()>` — Reproduz áudio WAV na sink de fala com controle de volume.
- [`crates/sage-voice/src/player.rs:80`](crates/sage-voice/src/player.rs#L80) `fn play_cue(&self, path: &Path, vol: f32) -> anyhow::Result<()>` — Toca arquivo de efeito sonoro (SFX) na sink correspondente.
- [`crates/sage-voice/src/player.rs:105`](crates/sage-voice/src/player.rs#L105) `fn stop_speaking(&self)` — Limpa a fila da sink de voz pausando imediatamente a reprodução.

### [`crates/sage-voice/src/profiles.rs`](crates/sage-voice/src/profiles.rs)
- [`crates/sage-voice/src/profiles.rs:15`](crates/sage-voice/src/profiles.rs#L15) `struct VoiceProfile` — Especificação de perfil de voz contendo identificador de clonagem e configurações de pitch e velocidade.
- [`crates/sage-voice/src/profiles.rs:35`](crates/sage-voice/src/profiles.rs#L35) `const PROFILES` — Coleção de perfis de voz integrados disponíveis em português do Brasil.
- [`crates/sage-voice/src/profiles.rs:60`](crates/sage-voice/src/profiles.rs#L60) `fn get_profile(name: &str) -> Option<&'static VoiceProfile>` — Obtém perfil de voz cadastrado a partir de seu identificador.

### [`crates/sage-voice/src/recorder.rs`](crates/sage-voice/src/recorder.rs)
- [`crates/sage-voice/src/recorder.rs:25`](crates/sage-voice/src/recorder.rs#L25) `struct Recorder` — Capturador de áudio via cpal com buffer circular e suporte a push-to-talk.
- [`crates/sage-voice/src/recorder.rs:65`](crates/sage-voice/src/recorder.rs#L65) `fn start(&self) -> anyhow::Result<()>` — Inicializa stream de entrada do microfone padrão.
- [`crates/sage-voice/src/recorder.rs:95`](crates/sage-voice/src/recorder.rs#L95) `fn stop(&self) -> anyhow::Result<Vec<u8>>` — Finaliza gravação e entrega os dados em formato WAV 16 kHz 16-bit mono.
- [`crates/sage-voice/src/recorder.rs:135`](crates/sage-voice/src/recorder.rs#L135) `fn resample_mono(...) -> Vec<i16>` — Converte qualquer taxa de amostragem de hardware para os 16 kHz padrão exigidos por modelos STT.

### [`crates/sage-voice/src/sfx.rs`](crates/sage-voice/src/sfx.rs)
- [`crates/sage-voice/src/sfx.rs:20`](crates/sage-voice/src/sfx.rs#L20) `struct SoundConfig` — Tabela de configuração mapeando nomes de eventos para arquivos de som em `config/sounds.json`.
- [`crates/sage-voice/src/sfx.rs:45`](crates/sage-voice/src/sfx.rs#L45) `fn load(path: &Path) -> Self` — Carrega configurações de efeitos sonoros de disco.
- [`crates/sage-voice/src/sfx.rs:75`](crates/sage-voice/src/sfx.rs#L75) `fn resolve_path(&self, cue: &str) -> Option<PathBuf>` — Resolve o caminho físico absoluto do arquivo de áudio para o evento especificado.

### [`crates/sage-voice/src/tts.rs`](crates/sage-voice/src/tts.rs)
- [`crates/sage-voice/src/tts.rs:30`](crates/sage-voice/src/tts.rs#L30) `struct FishTtsRequest` — Estrutura de dados de requisição HTTP para a API Fish Audio.
- [`crates/sage-voice/src/tts.rs:65`](crates/sage-voice/src/tts.rs#L65) `async fn synthesize_fish_audio(...) -> anyhow::Result<Vec<u8>>` — Sintetiza fala através da API de alta qualidade Fish Audio.
- [`crates/sage-voice/src/tts.rs:110`](crates/sage-voice/src/tts.rs#L110) `async fn synthesize_edge_tts(...) -> anyhow::Result<Vec<u8>>` — Síntese gratuita de voz neural via Microsoft Edge TTS (`pt-BR-FranciscaNeural`).
- [`crates/sage-voice/src/tts.rs:160`](crates/sage-voice/src/tts.rs#L160) `async fn synthesize_with_fallback(...) -> anyhow::Result<Vec<u8>>` — Motor resiliente que tenta Fish Audio/Local e recorre automaticamente ao Edge TTS se houver falha.

---

## 7. `sage-avatar`

O pet slime na área de trabalho: viewport transparente egui sempre no topo, animações PNG, máquina de estados, humor autônomo e clones visuais de workers.

### [`crates/sage-avatar/src/anim.rs`](crates/sage-avatar/src/anim.rs)
- [`crates/sage-avatar/src/anim.rs:6`](crates/sage-avatar/src/anim.rs#L6) `const DEFAULT_FRAME_MS: u64` — Duração padrão por quadro de animação (70 ms).
- [`crates/sage-avatar/src/anim.rs:10`](crates/sage-avatar/src/anim.rs#L10) `fn parse_frame_name(file_name: &str) -> Option<(String, usize)>` — Converte nome de arquivo (ex: `"idle_12.png"`) em tupla com nome da animação e índice (`("idle", 12)`).
- [`crates/sage-avatar/src/anim.rs:46`](crates/sage-avatar/src/anim.rs#L46) `struct Timing` — Tabela de tempos por quadro de cada animação, suportando customizações via `sprite_meta.json`.
- [`crates/sage-avatar/src/anim.rs:75`](crates/sage-avatar/src/anim.rs#L75) `fn is_looping(anim: &str) -> bool` — Identifica se uma animação deve rodar em laço contínuo ou apenas uma vez.

### [`crates/sage-avatar/src/brain.rs`](crates/sage-avatar/src/brain.rs)
- [`crates/sage-avatar/src/brain.rs:12`](crates/sage-avatar/src/brain.rs#L12) `struct Mood` — Humor contínuo do slime (`joy`, `affection`, `curiosity`, `boredom`), salvo em `data/pet_mood.json`.
- [`crates/sage-avatar/src/brain.rs:54`](crates/sage-avatar/src/brain.rs#L54) `enum BrainEvent` — Eventos que impactam o humor (`Petted`, `DragStart`, `Drop`, `TaskDone`, `TaskFail`, `Interaction`).
- [`crates/sage-avatar/src/brain.rs:66`](crates/sage-avatar/src/brain.rs#L66) `enum BrainAction` — Ações autônomas solicitadas pelo cérebro do pet (`Anim`, `Walk`).
- [`crates/sage-avatar/src/brain.rs:77`](crates/sage-avatar/src/brain.rs#L77) `struct PetBrain` — Cérebro do slime controlando espontaneidade, carinho, tédio e caminhadas aleatórias.
- [`crates/sage-avatar/src/brain.rs:101`](crates/sage-avatar/src/brain.rs#L101) `fn new(...) -> Self` — Cria o cérebro com valores de personalidade e taxa de atividade.
- [`crates/sage-avatar/src/brain.rs:116`](crates/sage-avatar/src/brain.rs#L116) `fn on_event(&mut self, ev: &BrainEvent)` — Modifica o humor em resposta a interações do usuário ou tarefas do sistema.
- [`crates/sage-avatar/src/brain.rs:147`](crates/sage-avatar/src/brain.rs#L147) `fn tick(&mut self, now: f64, quiet: bool) -> Option<BrainAction>` — Executado a cada frame; decide espontaneamente por animações (fidgets) ou caminhadas na tela.

### [`crates/sage-avatar/src/chrome.rs`](crates/sage-avatar/src/chrome.rs)
- [`crates/sage-avatar/src/chrome.rs:10`](crates/sage-avatar/src/chrome.rs#L10) `fn strip(title: &str) -> bool` — Remove a moldura branca, sombras e cantos arredondados indesejados do DWM do Windows 11 da janela do slime.
- [`crates/sage-avatar/src/chrome.rs:129`](crates/sage-avatar/src/chrome.rs#L129) `fn cursor_px() -> Option<(f32, f32)>` — Retorna posição física atual do cursor do mouse na tela do Windows.
- [`crates/sage-avatar/src/chrome.rs:144`](crates/sage-avatar/src/chrome.rs#L144) `fn left_button_down() -> Option<bool>` — Detecta estado do botão primário do mouse mesmo fora dos limites da janela.
- [`crates/sage-avatar/src/chrome.rs:160`](crates/sage-avatar/src/chrome.rs#L160) `fn work_area_px(x: f32, y: f32) -> Option<[f32; 4]>` — Retorna retângulo útil do monitor sem cobrir a barra de tarefas do Windows.

### [`crates/sage-avatar/src/sprites.rs`](crates/sage-avatar/src/sprites.rs)
- [`crates/sage-avatar/src/sprites.rs:13`](crates/sage-avatar/src/sprites.rs#L13) `struct SpriteLibrary` — Gerenciador de texturas egui para carregamento sob demanda dos arquivos PNG em `assets/sprites`.
- [`crates/sage-avatar/src/sprites.rs:35`](crates/sage-avatar/src/sprites.rs#L35) `fn new(root: impl Into<PathBuf>) -> Self` — Inicializa biblioteca na pasta de sprites.
- [`crates/sage-avatar/src/sprites.rs:72`](crates/sage-avatar/src/sprites.rs#L72) `fn prefetch(&self, scope: &str, anim: &str)` — Dispara decodificação assíncrona em thread secundária para evitar engasgos de FPS ao trocar de animação.
- [`crates/sage-avatar/src/sprites.rs:123`](crates/sage-avatar/src/sprites.rs#L123) `fn texture(...) -> Option<TextureHandle>` — Retorna o identificador de textura da GPU para o quadro da animação solicitado.

### [`crates/sage-avatar/src/state.rs`](crates/sage-avatar/src/state.rs)
- [`crates/sage-avatar/src/state.rs:8`](crates/sage-avatar/src/state.rs#L8) `trait FrameInfo` — Consulta de contagem de quadros existentes para uma dada forma e animação.
- [`crates/sage-avatar/src/state.rs:20`](crates/sage-avatar/src/state.rs#L20) `struct Rng` — Gerador pseudoaleatório xorshift leve para comportamentos determinísticos.
- [`crates/sage-avatar/src/state.rs:58`](crates/sage-avatar/src/state.rs#L58) `enum Presence` — Estados de visibilidade e transição na tela (`Hidden`, `Entering`, `Shown`, `Leaving`).
- [`crates/sage-avatar/src/state.rs:77`](crates/sage-avatar/src/state.rs#L77) `struct Pet` — Máquina de estados principal do slime (forma, sono, emoção ativa, arrasto, avanço de quadros).
- [`crates/sage-avatar/src/state.rs:102`](crates/sage-avatar/src/state.rs#L102) `fn new(...) -> Self` — Instancia o pet com forma inicial e temporizadores de sono.
- [`crates/sage-avatar/src/state.rs:198`](crates/sage-avatar/src/state.rs#L198) `fn on_event(&mut self, ev: &SageEvent, now: f64)` — Atualiza o estado reagindo a eventos de fala, escuta, trabalho ou emoções.
- [`crates/sage-avatar/src/state.rs:290`](crates/sage-avatar/src/state.rs#L290) `fn desired_anim(&self, now: f64) -> String` — Calcula a animação prioritária para o momento atual.
- [`crates/sage-avatar/src/state.rs:335`](crates/sage-avatar/src/state.rs#L335) `fn tick(&mut self, dt: f64, now: f64, info: &dyn FrameInfo)` — Atualiza relógios, avança quadros baseado em tempo decorrido e encerra animações avulsas.
- [`crates/sage-avatar/src/state.rs:469`](crates/sage-avatar/src/state.rs#L469) `struct CloneSprite` — Estado de um clone pequeno acompanhante representando um worker ativo ao lado do slime.

### [`crates/sage-avatar/src/view.rs`](crates/sage-avatar/src/view.rs)
- [`crates/sage-avatar/src/view.rs:49`](crates/sage-avatar/src/view.rs#L49) `struct PetView` — Viewport flutuante transparente desenhando o slime com física de mola gelatinosa e clones.
- [`crates/sage-avatar/src/view.rs:92`](crates/sage-avatar/src/view.rs#L92) `fn new(_ctx: &Context, cfg: &Config) -> Self` — Cria o viewport com dados de configuração ativos.
- [`crates/sage-avatar/src/view.rs:155`](crates/sage-avatar/src/view.rs#L155) `fn apply_config(&mut self, cfg: &Config)` — Aplica mudanças dinâmicas de escala, opacidade, raio de passeio e forma.
- [`crates/sage-avatar/src/view.rs:220`](crates/sage-avatar/src/view.rs#L220) `fn on_event(&mut self, ev: &SageEvent)` — Repassa eventos para o pet e gerencia ciclo de vida dos clones visuais.
- [`crates/sage-avatar/src/view.rs:297`](crates/sage-avatar/src/view.rs#L297) `fn show(&mut self, ctx: &Context)` — Renderiza a janela transparente, calcula física de impacto/esticamento e processa cliques e arrasto.
