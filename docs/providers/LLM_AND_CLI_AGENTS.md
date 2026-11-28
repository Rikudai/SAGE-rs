# Provedores LLM e Agentes CLI (sage-providers)

Este documento detalha o subsistema `sage-providers`, responsável pela abstração e integração dos modelos de linguagem via API HTTP (Gemini e pool OpenAI-compatível) e dos agentes de programação executados como subprocessos no Windows (`claude`, `codex`, `agy`), além do gerenciamento de *cooldowns* e streaming em tempo real.

---

## Quando mexer aqui / Onde editar

| Cenário de Modificação | Arquivo Principal | Ponto de Entrada / Referência |
|---|---|---|
| Modificar o hub central, resolução de clientes ou wrappers de guarda | `crates/sage-providers/src/hub.rs` | `Hub: ModelHub` (`hub.rs:20-149`), `GuardedLlm` (`hub.rs:152-180`) e `GuardedAgent` (`hub.rs:182-222`) |
| Ajustar a lógica do mapa de descansos e cooldowns em memória | `crates/sage-providers/src/cooldown.rs` | `Cooldowns` (`cooldown.rs:12-52`) e constantes `DEFAULT_COOLDOWN_SECS` / `MAX_COOLDOWN_SECS` (`cooldown.rs:8-10`) |
| Adicionar provedores OpenAI-compatíveis ou ajustar SSE/streaming | `crates/sage-providers/src/openai.rs` | `OpenAiCompatClient` (`openai.rs:35-111`), `COMPAT_PROVIDERS` (`openai.rs:15-16`) e `build_body` (`openai.rs:114-162`) |
| Modificar parâmetros da API REST v1beta do Google Gemini | `crates/sage-providers/src/gemini.rs` | `GeminiClient` (`gemini.rs:191-221`), `thinking_config` (`gemini.rs:33-53`) e `build_request` (`gemini.rs:60-128`) |
| Alterar a execução de subprocessos no Windows ou leitura de stdout/stderr | `crates/sage-providers/src/agents/mod.rs` | `run_process` (`agents/mod.rs:123-192`), `CREATE_NO_WINDOW` (`agents/mod.rs:139`) e `find_exe` (`agents/mod.rs:50-62`) |
| Ajustar argumentos, ferramentas permitidas ou parser do Claude Code CLI | `crates/sage-providers/src/agents/claude.rs` | `ClaudeCli` (`claude.rs:26-53`), `build_args` (`claude.rs:56-91`), `VERIFY_TOOLS` (`claude.rs:94-101`) e `ClaudeParser` (`claude.rs:103-201`) |
| Ajustar argumentos, sandboxing ou parser do Codex CLI | `crates/sage-providers/src/agents/codex.rs` | `CodexCli` (`codex.rs:23-46`), `build_args` (`codex.rs:49-76`) e `CodexParser` (`codex.rs:79-167`) |
| Ajustar argumentos, limite de caracteres no Windows ou parser do Antigravity CLI | `crates/sage-providers/src/agents/agy.rs` | `AgyCli` (`agy.rs:29-57`), `build_args` (`agy.rs:71-85`), `cap_prompt` (`agy.rs:59-68`) e `AgyParser` (`agy.rs:107-156`) |

---

## O Hub Central (`Hub: ModelHub`)

O `Hub` (`crates/sage-providers/src/hub.rs:20-149`) atua como fábrica e registro unificado de recursos cognitivos da aplicação, implementando o trait `ModelHub` definido em `sage-core`:

```mermaid
classDiagram
    class ModelHub {
        <<trait>>
        +llm(m: ModelRef) Option~Arc~dyn Llm~~
        +agent(provider: str) Option~Arc~dyn AgentCli~~
        +available() Vec~String~
        +transcriber() Option~Arc~dyn Transcriber~~
    }
    class Hub {
        -cfg: Config
        -http: reqwest::Client
        -cooldowns: Arc~Cooldowns~
        -claude: Arc~dyn AgentCli~
        -codex: Arc~dyn AgentCli~
        -agy: Arc~dyn AgentCli~
        +new(cfg: Config) Result~Self~
        +with_cooldowns(cfg: Config, cooldowns: Arc~Cooldowns~) Result~Self~
    }
    class GuardedLlm {
        -key: String
        -inner: Arc~dyn Llm~
        -cooldowns: Arc~Cooldowns~
        +chat(req, sink) Result~ChatResponse, LlmError~
    }
    class GuardedAgent {
        -inner: Arc~dyn AgentCli~
        -cooldowns: Arc~Cooldowns~
        +run(task, sink) Result~AgentOutcome~
    }
    ModelHub <|.. Hub
    Hub --> GuardedLlm : envolve Llm
    Hub --> GuardedAgent : envolve AgentCli
```

### 1. Construção de Clientes LLM (`build_llm`, `hub.rs:61-68`)
- Se `m.provider == "gemini"`: Constrói um `GeminiClient` (`gemini.rs:191`), conectando-se diretamente ao endpoint Google AI Studio REST v1beta.
- Se pertencer a `COMPAT_PROVIDERS` (`groq`, `cerebras`, `openrouter`, `mistral`, `nvidia`, `sambanova`, `ollama`) ou possuir uma `base_url` própria em `Config::cloud_providers`: Constrói um `OpenAiCompatClient` (`openai.rs:35`).

### 2. Construção de Agentes CLI (`agent`, `hub.rs:104-110`)
- Roteia os provedores `claude`, `codex` e `agy` (ou `antigravity`) para suas implementações correspondentes (`ClaudeCli`, `CodexCli`, `AgyCli`), garantindo que o executável esteja de fato instalado na máquina do usuário via `agent.installed()`.

### 3. Detecção de Provedores Disponíveis (`available`, `hub.rs:112-131`)
- O método `available()` lista todos os provedores aptos para uso em tempo real:
  - Exige a presença de chaves de API (`api_key`) para provedores de nuvem (com exceção do `ollama`, que funciona localmente sem chave).
  - Exige a instalação válida do executável local para os agentes CLI.
  - **Filtro de Cooldown**: Exclui imediatamente qualquer provedor ou agente que esteja atualmente sob descanso (`self.cooldowns.is_cooling(id)`).

### 4. Transcritor de Áudio em Cadeia (`transcriber`, `hub.rs:134-148`)
- Constrói uma cadeia de fallback: `WhisperTranscriber` (via Groq Whisper, de altíssima velocidade) em primeiro lugar; caso falhe ou não tenha chave, recorre ao `GeminiTranscriber` (`gemini-3.5-transcribe`).

---

## Guardas e Gerenciamento de Cooldown

O S.A.G.E. possui dois níveis complementares de cooldown:
1. **`Cooldowns` em memória (`sage-providers/src/cooldown.rs`)**: Usado internamente no crate de provedores para rejeitar invocações com zero latência (evitando chamadas HTTP desnecessárias).
2. **`QuotaLedger` persistente (`sage-brain/src/quota.rs`)**: Gravado em disco em `data/quota.json` para orquestração de cotas entre sessões.

### Guardas Transparentes: `GuardedLlm` e `GuardedAgent` (`hub.rs:152-222`)
Tanto chamadas de modelo quanto de CLI são envelopadas por guardas:
- **`GuardedLlm`**:
  - Antes de disparar a requisição HTTP, consulta `self.cooldowns.remaining(&self.key)` (`hub.rs:165`). Se o provedor ou modelo estiver em descanso, retorna imediatamente `LlmError::RateLimited` sem consumir rede.
  - Ao receber um erro da API: se for `LlmError::RateLimited`, registra a chave no mapa de cooldown pelo tempo sugerido no header `retry-after` (ou o padrão de 30s). Se for `LlmError::Auth`, registra descanso de 30 minutos (`AUTH_COOLDOWN_SECS = 1800s`, `hub.rs:16`).
- **`GuardedAgent`**:
  - Antes de spawnar o processo, checa `self.cooldowns.remaining(key)` (`hub.rs:199`). Se estiver em cooldown, retorna imediatamente um `AgentOutcome` com status `WorkerStatus::Failed` e falha `FailureKind::RateLimited`.
  - Ao término do processo: se `out.failure == Some(FailureKind::RateLimited)`, calcula o tempo de espera via `hint_to_secs` a partir da saída e define o cooldown correspondente (`AGENT_DEFAULT_COOLDOWN_SECS = 1800s` caso a dica não seja reconhecida).

### Chave de Cooldown: Provedor vs Modelo (`hub.rs:82-85`)
- **Gemini**: A cota do Google AI Studio é segmentada por modelo (`gemini:<model>`, ex.: `gemini:gemini-4-hydrogen`). Assim, esgotar a cota de um modelo forte não impede o uso do `gemini-3.6-flash`.
- **Demais provedores (Groq, Cerebras, Claude, Codex, Agy)**: O cooldown é aplicado por **provedor** (`<provider>`), bloqueando todo o endpoint correspondente.

---

## Invocação de Agentes CLI no Windows

A execução de agentes CLI no Windows é tratada com extremo cuidado em `crates/sage-providers/src/agents/mod.rs` para garantir estabilidade, segurança e isolamento de processos:

### 1. Descoberta de Executáveis (`find_exe`, `agents/mod.rs:50-62`)
No Windows, os executáveis CLI frequentemente residem em diretórios de perfil de usuário ou pacotes npm/cargo fora do PATH global:
- Ordem de busca:
  1. Caminho explicitamente configurado no `config.json`.
  2. Candidatos padrão conhecidos:
     - **Claude**: `%USERPROFILE%\.local\bin\claude.exe` (`claude.rs:49`).
     - **Codex**: `%APPDATA%\npm\codex.cmd` (`codex.rs:33`).
     - **Agy**: `%LOCALAPPDATA%\agy\bin\agy.exe` e `%LOCALAPPDATA%\Programs\Antigravity\bin\antigravity.cmd` (`agy.rs:52-53`).
  3. Varredura via `which::which` no `PATH` do sistema (`claude`, `codex`, `agy`, com e sem extensões `.exe`/`.cmd`).

### 2. Execução de Processo: `run_process` (`agents/mod.rs:123-192`)
O subprocesso é configurado e lançado via `tokio::process::Command` com parâmetros vitais para o ambiente Windows:
- **`creation_flags(0x0800_0000)` (`CREATE_NO_WINDOW`, `agents/mod.rs:139`)**: Previne que janelas pretas de console pisquem na tela do usuário a cada inicialização de worker.
- **`kill_on_drop(true)` (`agents/mod.rs:131`)**: Se a tarefa tokio for abortada (por cancelamento ou timeout), o processo filho no Windows é finalizado de forma limpa, sem deixar processos zumbis de background consumindo CPU.
- **Pipes e Tasks Assíncronas**: `stdin`, `stdout` e `stderr` são canalizados via `Stdio::piped()`. Uma tarefa em background consome `stderr` concorrentemente, enquanto o `stdout` é lido linha por linha através de `BufReader` para alimentar o parser de eventos.

---

## Configuração e Flags Específicas de Cada CLI

### Claude Code CLI (`crates/sage-providers/src/agents/claude.rs`)
- **Flags construídas (`build_args`, `claude.rs:56-91`)**:
  - `-p`: Executa no modo *print* (não-interativo). O prompt do worker é injetado via **`stdin`** (`claude.rs:233`).
  - `--output-format stream-json --verbose --include-partial-messages`: Ativa a transmissão de eventos JSON estruturados em tempo real.
  - `--no-session-persistence` ou `--resume <session_id>`: Controla a restauração de sessões anteriores em retries.
  - `--model <model>` e `--effort <effort>`: Fixa o modelo e esforço de raciocínio conforme o tier.
  - `--permission-mode`:
    - `plan`: Para workers de leitura (`AgentMode::ReadOnly`).
    - `acceptEdits`: Para workers de escrita comuns (`AgentMode::Write`).
    - `bypassPermissions`: Ativado quando `full_access == true` (`claude.rs:73`).
  - `--allowedTools` (`VERIFY_TOOLS`, `claude.rs:94-101`): Em modo `-p`, como não há usuário humano para aprovar comandos no terminal, são liberadas antecipadamente ferramentas de build e checagem essenciais no Windows (`PowerShell(cargo:*)`, `PowerShell(node:*)`, `Bash(git status:*)`, `Bash(cargo:*)`).
  - `--add-dir`: No modo de acesso total (`full_access`), adiciona as raízes de todas as unidades de disco detectadas (`C:\`, `D:\`, via `drive_roots()`, `claude.rs:79-83`).
  - **Limpeza de Ambiente**: Remove explicitamente `ANTHROPIC_API_KEY` do ambiente (`env_remove`, `claude.rs:232`) para que a cobrança siga a assinatura do CLI configurada na máquina.

### Codex CLI (`crates/sage-providers/src/agents/codex.rs`)
- **Flags construídas (`build_args`, `codex.rs:49-76`)**:
  - `exec --json`: Dispara execução estruturada com saída JSON linha a linha.
  - `resume <session_id>`: Restaura um thread existente.
  - `--model <model>`: Modelo fixado pelo tier.
  - `-c model_reasoning_effort=<effort>`: Passa o nível de esforço via parâmetro de configuração do Codex.
  - `--sandbox`:
    - `read-only`: Para workers de leitura (`AgentMode::ReadOnly`).
    - `workspace-write`: Para escrita contida no diretório do projeto.
    - `danger-full-access`: Para escrita com acesso total ao sistema.
  - `--skip-git-repo-check`: Permite operar em pastas que não são repositórios Git.
  - `-C <cwd>`: Define o diretório de trabalho.
  - `-`: O prompt do worker é lido a partir do **`stdin`** (`codex.rs:74, 194`).

### Antigravity CLI (`crates/sage-providers/src/agents/agy.rs`)
- **Flags construídas (`build_args`, `agy.rs:71-85`)**:
  - `--output-format json`: Resposta estruturada em JSON.
  - `--mode`: `plan` (somente leitura) ou `accept-edits` (escrita).
  - `--dangerously-skip-permissions`: Ativado quando `full_access == true` e `mode == Write`.
  - `--model <model>`: Modelo definido no tier (ex.: `gemini-3.8-flash-high`).
  - **Teto de Caracteres no Windows (`cap_prompt`, `agy.rs:59-68`)**:
    - O CLI `agy` recebe o prompt através do argumento `--print=<prompt>`.
    - No Windows, a linha de comando do sistema possui um teto máximo de tamanho de buffer (32.767 caracteres para `CreateProcess`).
    - Para evitar que o processo quebre silenciosamente, o S.A.G.E. trunca preventivamente o prompt em `MAX_PROMPT_CHARS = 18_000` caracteres (`agy.rs:17`), adicionando o sufixo `\n\n[prompt truncado]`.

---

## Streaming de Tokens e Raciocínio (`DeltaSink`)

O streaming em tempo real permite que a interface egui exiba pensamentos (*thinking*) e respostas parciais conforme são gerados pelos modelos:

```mermaid
sequenceDiagram
    participant LLM as Modelo LLM / Agente CLI
    participant Parser as SseParser / ClaudeParser / CodexParser
    participant Sink as DeltaSink (closure Arc)
    participant Bus as EventBus
    participant UI as Interface egui (Live Reasoning)

    LLM->>Parser: Linha de saída / Chunk SSE
    alt Claude stream_event (thinking)
        Parser->>Sink: s(text, thought = true)
    else Claude stream_event (text)
        Parser->>Sink: s(text, thought = false)
    else Codex reasoning / agent_message
        Parser->>Sink: s(text, thought = true/false)
    else Gemini SSE candidate parts
        Parser->>Sink: s(text, thought = true/false)
    end
    Sink->>Bus: emit(SageEvent::Stream { source, text, thought })
    Bus->>UI: Renderiza no painel lateral
```

- **DeltaSink (`sage_core::llm::DeltaSink`)**: `Arc<dyn Fn(&str, bool) + Send + Sync>`, onde o booleano indica se o texto pertence ao bloco de raciocínio (*thought*) ou à resposta final.
- **Claude Parser (`claude.rs:122-140`)**: Trata `type: "stream_event"` inspecionando `/event/delta/text` (saída) e `/event/delta/thinking` (raciocínio). Avisa o uso de ferramentas via `type: "assistant"` e bloco `tool_use`.
- **Codex Parser (`codex.rs:90-117`)**: Trata `type: "item.completed"`, identificando `type: "reasoning"` (pensamento) e `type: "agent_message"` (resposta).
- **Gemini / OpenAI SSE (`gemini.rs:140-164`, `openai.rs:202-218`)**: Acumula `candidates/0/content/parts` e campos `reasoning_content` / `reasoning`, propagando imediatamente os deltas ao `sink`.

---

## Detecção de Rate Limits e Parsing de Resets

Cada fornecedor de IA expressa limites de cota em formatos textuais e códigos HTTP distintos. O subsistema `sage-providers` unifica essa detecção:

### 1. Códigos HTTP e Headers
- Erros `HTTP 429` ou mensagens contendo `RESOURCE_EXHAUSTED` geram `LlmError::RateLimited` (`util.rs`).
- O header `retry-after` é inspecionado e convertido em segundos para preenchimento de `retry_after_secs`.

### 2. Expressões Regulares de CLI
- **Claude (`claude.rs:14-25`)**:
  - `LIMIT_RE`: Detecta `usage limit`, `rate limit`, `quota` ou `out of extra usage`.
  - `RESET_RE`: Captura expressões como `resets at <data>` ou `resets in <tempo>`.
  - Evento nativo `rate_limit_event`: Lê diretamente o timestamp Unix em `/rate_limit_info/resetsAt` (`claude.rs:148-156`).
- **Codex (`codex.rs:14-22`)**:
  - `LIMIT_RE`: Captura `usage limit.*try again (at|in) (.+)`.
  - `LIMIT_NO_HINT_RE`: Detecta limites sem horário especificado.
- **Antigravity (`agy.rs:19-27`)**:
  - `QUOTA_RE`: Captura `quota`, `rate limit`, `resource exhausted`, `exhausted your capacity`.
  - `RESET_RE`: Captura `resets in ((?:\d+\s*[dhms]\s*)+)`.

### 3. Resolução de Tempo de Reset (`hint_to_secs`, `agents/mod.rs:257-283`)
A função `hint_to_secs` converte dinamicamente formatos heterogêneos de tempo em segundos inteiros:
- Timestamp RFC 3339 / ISO 8601 (ex.: `2026-11-21T14:30:00Z`).
- Intervalos de duração (ex.: `"em 1h20m"`, `"in 45 minutes"`, `"30s"`).
- Horários de relógio com fuso horário local (ex.: `"3:05 PM"`, `"15:05"`): calcula a diferença até o próximo horário equivalente no relógio do sistema operacional (se o horário já passou hoje, assume o dia seguinte).
