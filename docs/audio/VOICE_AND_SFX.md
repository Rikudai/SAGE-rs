# Subsistema de Áudio, Voz e Efeitos Sonoros (`sage-voice`)

Documentação técnica do subsistema de voz e som do S.A.G.E., detalhando a captura de microfone com detecção de silêncio (`cpal`), reprodução de som não-bloqueante (`rodio 0.23`), síntese de fala com múltiplos provedores (Fish Audio, Edge TTS e voz local), catálogo de perfis, banco de efeitos sonoros (SFX) e controle de foco de mídia do sistema operacional (Windows SMTC).

---

## Quando mexer aqui / Onde editar

Tabela de roteamento para desenvolvedores localizarem rapidamente os arquivos e trechos exatos de código no subsistema de áudio:

| Necessidade / Funcionalidade | Arquivo Principal | Linhas Relevantes | O que fazer / Cuidados |
|---|---|---|---|
| Adicionar novo método de voz ou alterar ciclo de escuta | `crates/sage-voice/src/lib.rs` | [lib.rs:42-287](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/lib.rs#L42-L287) | Métodos `start_listening`, `finish_listening`, `listen_once`, `speak`, `cue`. Manter `Send + Sync`. |
| Ajustar motor de reprodução ou threads de áudio | `crates/sage-voice/src/player.rs` | [player.rs:41-142](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/player.rs#L41-L142) | `AudioEngine`: gerencia canais mpsc para a thread `"sage-audio"` e a fila assíncrona `"sage-tts"`. |
| Ajustar descarte de fala cancelada / stop | `crates/sage-voice/src/player.rs` | [player.rs:123-126](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/player.rs#L123-L126) | `stop_speaking`: incrementa `speech_generation` (`AtomicU64`), invalidando jobs pendentes. |
| Alterar decodificação ou reprodução no hardware | `crates/sage-voice/src/player.rs` | [player.rs:210-349](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/player.rs#L210-L349) | `run_audio_thread`: manuseio exclusivo de `rodio::OutputStream` (`!Send`), `Player` e `sfx_cache`. |
| Adicionar ou alterar efeitos sonoros de eventos | `crates/sage-voice/src/sfx.rs` | [sfx.rs:13-72](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/sfx.rs#L13-L72) | Constantes `EVENTS`, `DEFAULTS` e normalizador de apelidos `normalize_cue_name`. |
| Ajustar resolução de caminhos de arquivos de som | `crates/sage-voice/src/sfx.rs` | [sfx.rs:189-230](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/sfx.rs#L189-L230) | `resolve_path` (library -> direto -> fallback wav) e `sanitize_relative_sfx_path` (anti-traversal). |
| Ajustar integração com API da Fish Audio | `crates/sage-voice/src/tts.rs` | [tts.rs:22-160](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/tts.rs#L22-L160) | `FishTtsRequest`, `build_fish_request_body`, `post_fish_tts` e fallback em HTTP 402 para o modelo free. |
| Modificar fallback neural do Edge TTS | `crates/sage-voice/src/tts.rs` | [tts.rs:163-200](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/tts.rs#L163-L200) | `synthesize_edge_tts`: executado em `tokio::task::spawn_blocking` com `msedge-tts`. |
| Configurar servidor e inicialização da Voz Local | `crates/sage-voice/src/tts.rs` | [tts.rs:202-284](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/tts.rs#L202-L284) | `LOCAL_TTS_PORT` (5123), `start_local_server` (`.venv-voz`), `synthesize_local`. |
| Modificar ordem de cascata dos provedores TTS | `crates/sage-voice/src/tts.rs` | [tts.rs:289-345](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/tts.rs#L289-L345) | `synthesize_with_fallback`: cascata Local -> Fish Audio -> Local -> Edge TTS. |
| Cadastrar novo perfil de voz no sistema | `crates/sage-voice/src/profiles.rs` | [profiles.rs:35-72](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/profiles.rs#L35-L72) | Tabela `PROFILES` (`rimuru`, `sabio`, `classica`) e catálogo `JARVIS_FISH_MODELS`. |
| Ajustar parâmetros do microfone e detecção de silêncio | `crates/sage-voice/src/recorder.rs` | [recorder.rs:14-128](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/recorder.rs#L14-L128) | `SilenceDetector`, limiar RMS (250.0), silêncio pós-fala (2,5 s) e teto máximo (120 s). |
| Ajustar captura de áudio `cpal`, downmix ou reamostragem | `crates/sage-voice/src/recorder.rs` | [recorder.rs:131-218](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/recorder.rs#L131-L218) | `downmix_*`, `resample_mono` para 16 kHz e codificação WAV 16-bit com `hound`. |
| Modificar pausa de mídia do sistema (Windows SMTC) | `crates/sage-voice/src/media.rs` | [media.rs:40-116](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/media.rs#L40-L116) | `WinRtMediaBackend`: `GlobalSystemMediaTransportControlsSessionManager` da WinRT. |
| Ajustar tolerância de retomada de mídia (grace) | `crates/sage-voice/src/media.rs` | [media.rs:14](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/media.rs#L14), [270-315](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/media.rs#L270-L315) | `DEFAULT_GRACE_DURATION` (1,2 s) e método `release_with_grace`. |

---

## 1. Arquitetura do Subsistema de Voz (`Voice`)

O ponto de entrada de áudio do sistema é a struct `Voice` ([crates/sage-voice/src/lib.rs:42-78](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/lib.rs#L42-L78)). Ela encapsula todos os componentes de captura, síntese, reprodução e controle de mídia, garantindo compatibilidade `Send + Sync`:

```
                 +-------------------------------------------------+
                 |            crates/sage-voice::Voice             |
                 +-------------------------------------------------+
                    |          |             |                 |
       +------------+          |             |                 +-----------+
       v                       v             v                             v
+--------------+     +--------------+  +---------------+           +---------------+
|   Recorder   |     | AudioEngine  |  |  MediaFocus   |           |  SoundConfig  |
|  (cpal STT)  |     | (rodio 0.23) |  | (WinRT SMTC)  |           | (banco sons)  |
+--------------+     +--------------+  +---------------+           +---------------+
       |                    |                 |                            |
       v                    v                 v                            v
Microfone PTT        sage-audio thread     Pausa Spotify/Chrome     assets/sfx/library
ou Modo Toque        + sage-tts worker     Retoma c/ 1.2s grace     assets/sfx/*.wav
```

### 1.1 Construtor e Inicialização
- `Voice::new(cfg: impl Borrow<Config>, transcriber: Option<Arc<dyn Transcriber>>, bus: EventBus) -> Self` ([crates/sage-voice/src/lib.rs:57-78](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/lib.rs#L57-L78)):
  - Aceita a configuração por referência ou valor próprio (`Borrow<Config>`).
  - Inicializa o coordenador de mídia `MediaFocus` com a opção `pause_media_while_speaking`.
  - Instancia o `AudioEngine`, disparando as threads de reprodução e de requisições TTS.
  - Carrega a configuração de efeitos `SoundConfig` de `data/sound_config.json`.
  - Configura o diretório padrão de SFX em `<assets>/sfx`.

### 1.2 Atualizações em Tempo de Execução
- `Voice::update_config(&self, cfg: &Config)` ([crates/sage-voice/src/lib.rs:81-86](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/lib.rs#L81-L86)): Atualiza parâmetros sem reiniciar a aplicação (propagado pelo `Runtime::reload`).
- `Voice::set_transcriber(&self, transcriber: Option<Arc<dyn Transcriber>>)` ([crates/sage-voice/src/lib.rs:89-93](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/lib.rs#L89-L93)): Atualiza o transdutor STT quando o hub de modelos é recarregado.
- `Voice::reload_sfx(&self)` ([crates/sage-voice/src/lib.rs:96-101](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/lib.rs#L96-L101)): Recarrega o mapeamento JSON e limpa o cache de buffers em memória do `AudioEngine`.

---

## 2. Motor de Áudio Não-Bloqueante (`player.rs`)

O módulo [crates/sage-voice/src/player.rs](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/player.rs) isola toda a comunicação com o hardware de áudio.

### 2.1 Confinamento de Thread devido a `!Send` do Rodio
No `rodio 0.23`, a estrutura `MixerDeviceSink` (`rodio::OutputStream`) não implementa a trait `Send`. Qualquer tentativa de movimentá-la entre threads resulta em erro de compilação.
- **Solução implementada**: O `AudioEngine` ([crates/sage-voice/src/player.rs:41-100](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/player.rs#L41-L100)) delega toda a posse do hardware para uma thread dedicada nomeada `"sage-audio"`.
- A comunicação com a thread de áudio é feita via canal `std::sync::mpsc::channel<AudioCommand>` ([crates/sage-voice/src/player.rs:20-32](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/player.rs#L20-L32)):
  - `EnqueueSpeech { mp3_bytes, generation }`: Adiciona áudio sintetizado na fila de fala.
  - `StopSpeech`: Limpa e para a reprodução de fala imediatamente.
  - `CheckIdle`: Notifica término de síntese para reavaliação de estado.
  - `PlayCue { path, volume }`: Reproduz efeito sonoro concorrente.
  - `ReloadSfx`: Esvazia o cache `sfx_cache`.

### 2.2 Thread de Síntese Assíncrona (`"sage-tts"`)
- Para evitar gargalos e manter a ordem FIFO das frases sintetizadas, o `AudioEngine` inicia a thread `"sage-tts"` ([crates/sage-voice/src/player.rs:81-91](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/player.rs#L81-L91), [144-188](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/player.rs#L144-L188)).
- Ela opera um runtime Tokio monociclo (`tokio::runtime::Builder::new_current_thread()`) com cliente `reqwest` dedicado (timeout de 30 s).
- Chamadas para `synthesize_with_fallback` ocorrem em ordem, enviando os bytes resultantes para a thread `"sage-audio"` apenas se a geração do job ainda for a corrente.

### 2.3 Mecanismo de Invalidação por Geração (`speech_generation`)
Quando o usuário interrompe a fala do assistente (pressionando o botão de microfone, atalho de voz ou clicando em "Parar"):
1. `AudioEngine::stop_speaking()` ([crates/sage-voice/src/player.rs:123-126](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/player.rs#L123-L126)) incrementa atomicamente o contador `speech_generation: Arc<AtomicU64>`.
2. O comando `AudioCommand::StopSpeech` é despachado para a thread `"sage-audio"`, que invoca `player.stop()` e `player.clear()` no reprodutor de fala ([crates/sage-voice/src/player.rs:269-283](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/player.rs#L269-L283)).
3. Quaisquer requisições TTS ainda em trânsito na thread `"sage-tts"` comparam a geração do job com `speech_generation.load(Ordering::SeqCst)` ([crates/sage-voice/src/player.rs:164](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/player.rs#L164)). Se a geração divergir, a síntese é descartada instantaneamente.

### 2.4 Inicialização Sob Demanda e Decodificação
- `ensure_output_stream` ([crates/sage-voice/src/player.rs:190-208](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/player.rs#L190-L208)): O dispositivo de saída padrão só é aberto (`DeviceSinkBuilder::open_default_sink()`) no primeiro comando que de fato precise emitir som.
- Decodificação universal via `rodio::Decoder::try_from(Cursor::new(bytes))` ([crates/sage-voice/src/player.rs:253](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/player.rs#L253), [311](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/player.rs#L311)), aceitando tanto fluxos MP3 (de Fish Audio e Edge TTS) quanto arquivos WAV PCM (de efeitos sonoros e voz local).

---

## 3. Síntese de Fala (TTS) e Fallbacks em Cascata (`tts.rs`)

O módulo [crates/sage-voice/src/tts.rs](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/tts.rs) implementa os clientes de síntese e a cascata de contingência.

### 3.1 Preparação do Texto (`prepare_speech_text`)
Antes de ser enviado a qualquer sintetizador, o texto bruto passa pela função `prepare_speech_text` ([crates/sage-voice/src/tts.rs:56-64](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/tts.rs#L56-L64)):
1. Converte referências nominais para a pronúncia correta via `sage_core::text::pronounce_name` ("S.A.G.E." -> "Seije").
2. Higieniza Markdown, links e caminhos de arquivo via `sage_core::text::sanitize_for_speech`, limitando a leitura a `max_speech_sentences` frases (padrão: 4 frases, `DEFAULT_MAX_SPEECH_SENTENCES`).
3. Reavalia pronúncia no texto final higienizado.

### 3.2 Provedor Principal: Fish Audio
- Endpoint: `POST https://api.fish.audio/v1/tts` ([crates/sage-voice/src/tts.rs:12](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/tts.rs#L12)).
- Corpo da requisição: `FishTtsRequest` serializado em JSON `{ "text": "...", "reference_id": "...", "format": "mp3" }` ([crates/sage-voice/src/tts.rs:22-52](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/tts.rs#L22-L52)).
- Cabeçalhos:
  - `Authorization: Bearer <fish_audio_api_key>`
  - `model: <fish_model>` (padrão: `"s2.1-pro-free"`, `DEFAULT_FISH_MODEL`)
  - `User-Agent: S.A.G.E./2.0`
- **Fallback Automático de Cota (HTTP 402)** ([crates/sage-voice/src/tts.rs:153-157](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/tts.rs#L153-L157)): Se uma requisição com modelo premium falhar por falta de créditos (código 402 Payment Required), o cliente reenvia a requisição automaticamente usando o modelo gratuito `s2.1-pro-free`.

### 3.3 Fallback Neural: Edge TTS
- Implementado via biblioteca `msedge-tts` encapsulada em `tokio::task::spawn_blocking` ([crates/sage-voice/src/tts.rs:163-200](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/tts.rs#L163-L200)).
- Formato de áudio configurado: `audio-24khz-48kbitrate-mono-mp3` (`EDGE_TTS_AUDIO_FORMAT`, [tts.rs:18](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/tts.rs#L18)).
- Parser numérico: `parse_edge_param` ([crates/sage-voice/src/tts.rs:67-77](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/tts.rs#L67-L77)) converte strings como `"+6%"`, `"-2Hz"` ou `"+0%"` para inteiros com sinal esperados pela API.

### 3.4 Provedor Local (Zero Latência de API)
- Servidor Python local: `tools/voz_local/servidor.py` na porta TCP 5123 (`LOCAL_TTS_PORT`, [crates/sage-voice/src/tts.rs:203](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/tts.rs#L203)).
- Detecção e inicialização:
  - `local_installed()` ([crates/sage-voice/src/tts.rs:213-217](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/tts.rs#L213-L217)): Verifica se o ambiente virtual `.venv-voz` e o script existem.
  - `start_local_server()` ([crates/sage-voice/src/tts.rs:221-251](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/tts.rs#L221-L251)): Inicializa o processo Python com flag `CREATE_NO_WINDOW` (0x08000000) e redireciona saída para `logs/voz_local.log`.
  - `synthesize_local(client, text)` ([crates/sage-voice/src/tts.rs:255-284](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/tts.rs#L255-L284)): Efetua requisição `POST /tts` e aguarda até 40 segundos na primeira inicialização enquanto o modelo neural carrega em memória.

### 3.5 Fluxo Completo de Decisão (`synthesize_with_fallback`)
O algoritmo em [crates/sage-voice/src/tts.rs:289-345](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/tts.rs#L289-L345) segue estritamente a seguinte ordem:
1. Se `tts_provider == "local"`, tenta sintetizar via voz local em 127.0.0.1. Se falhar, segue para a nuvem.
2. Se o provedor for compatível com Fish Audio e houver chave configurada (`fish_audio_api_key` ou `FISH_AUDIO_API_KEY`), tenta a Fish Audio.
3. Se a Fish Audio falhar ou não tiver chave, e a voz local estiver instalada (e o provedor não for explicitamente `"edge"`), tenta a voz local.
4. Por fim, recorre ao Edge TTS da Microsoft como fallback final universal garantido.

---

## 4. Perfis de Voz (`profiles.rs`)

O arquivo [crates/sage-voice/src/profiles.rs](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/profiles.rs) mapeia perfis conceituais, emparelhando um timbre na Fish Audio com uma voz neural equivalente no Edge TTS:

```rust
// crates/sage-voice/src/profiles.rs:20-33
pub struct VoiceProfile {
    pub key: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub provider: &'static str,
    pub fish_model_id: &'static str,
    pub fish_tier: &'static str,
    pub edge_voice: &'static str,
    pub rate: &'static str,
    pub pitch: &'static str,
    pub volume: &'static str,
}
```

### Catálogo de Perfis Integrados (`PROFILES`, `profiles.rs:35-72`)
1. **`rimuru` (Padrão do Sistema)**:
   - Fish Model ID: `9dfb8ae2b936473d892167cc3f3a7233` (Rimuru Tempest PT-BR).
   - Fallback Edge: `pt-BR-ThalitaMultilingualNeural` (`rate: "+6%"`, `pitch: "+10Hz"`).
   - Timbre: Jovem, leve, ágil e animado.
2. **`sabio` (Grande Sábio)**:
   - Fish Model ID: `e4b076f01a4442eeb91d026393bc21ce`.
   - Fallback Edge: `pt-BR-FranciscaNeural` (`rate: "+3%"`, `pitch: "+2Hz"`).
   - Timbre: Calmo, analítico, formal e preciso.
3. **`classica` (S.A.G.E. Clássico)**:
   - Fish Model ID: `a5b93aeddcc948c19ea04f0afe9d178c` (`DEFAULT_FISH_REFERENCE_ID`, Jarvis UCM PT-BR).
   - Fallback Edge: `pt-BR-AntonioNeural` (`rate: "+0%"`, `pitch: "-2Hz"`).
   - Timbre: Grave, robótico, formal e seguro.

A struct `ResolvedVoiceSettings::from_config(cfg)` ([crates/sage-voice/src/profiles.rs:155-216](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/profiles.rs#L155-L216)) resolve parâmetros mesclando o perfil ativo com quaisquer sobrescritas explícitas configuradas pelo usuário.

---

## 5. Banco de Efeitos Sonoros (SFX) (`sfx.rs`)

O módulo [crates/sage-voice/src/sfx.rs](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/sfx.rs) gerencia as pistas de áudio curtas reproduzidas em resposta a eventos do sistema.

### 5.1 Catálogo de Eventos Canônicos e Apelidos
Definidos em `EVENTS` ([crates/sage-voice/src/sfx.rs:13-29](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/sfx.rs#L13-L29)) e `DEFAULTS` ([crates/sage-voice/src/sfx.rs:32-48](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/sfx.rs#L32-L48)):

| Evento Canônico | Arquivo em `assets/sfx/library/` | Vol. Padrão | Apelidos Aceitos (`normalize_cue_name`) | Significado |
|---|---|---|---|---|
| `ready` | `slime/sparkle_rise.wav` | 0.7 | `start`, `boot`, `init` | S.A.G.E. inicializou |
| `listen_start` | `kenney/drop_002.wav` | 0.8 | `listen`, `mic_on`, `record_start` | Começou a ouvir microfone |
| `listen_stop` | `kenney/drop_003.wav` | 0.7 | `stop`, `stop_listening`, `mic_off` | Parou de capturar microfone |
| `queued` | `slime/bloop_small.wav` | 0.6 | `queue` | Mensagem entrou na fila |
| `thinking` | `kenney/pluck_001.wav` | 0.5 | `think`, `plan` | Pensando / planejando |
| `success` | `kenney/confirmation_002.wav` | 0.7 | `done`, `ok`, `complete` | Ação ou resposta concluída |
| `error` | `kenney/error_004.wav` | 0.7 | `err`, `fail` | Erro em operação ou microfone |
| `notify` | `kenney/glass_002.wav` | 0.75 | `notice`, `warn` | Aviso ou notificação |
| `question` | `kenney/question_001.wav` | 0.75 | `ask`, `confirm` | Pergunta para o usuário |
| `transform` | `slime/squish_morph.wav` | 0.8 | `morph`, `form` | Mudança de forma do slime |
| `teleport` | `kenney/maximize_006.wav` | 0.7 | `teleport` | Teleporte / fechamento |
| `clone_spawn` | `slime/bloop_up.wav` | 0.75 | `spawn`, `worker_start` | Worker iniciado |
| `clone_done` | `slime/bubbles_pop.wav` | 0.7 | `worker_done`, `worker_end` | Worker concluído |
| `screenshot` | `kenney/click_003.wav` | 0.7 | `print` | Captura de tela realizada |
| `click` | `kenney/click_002.wav` | 0.5 | `click` | Clique do mouse simulado |

### 5.2 Resolução Hierárquica de Arquivos
A busca do arquivo físico em `SoundConfig::resolve_path` ([crates/sage-voice/src/sfx.rs:189-212](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/sfx.rs#L189-L212)) segue 3 níveis:
1. `assets/sfx/library/<arquivo_relativo>` (biblioteca Kenney/Slime).
2. `assets/sfx/<arquivo_relativo>` (subdiretório direto).
3. `assets/sfx/<evento_canonico>.wav` (fallback legado procedural).

### 5.3 Prevenção contra Path Traversal
A função `sanitize_relative_sfx_path` ([crates/sage-voice/src/sfx.rs:215-230](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/sfx.rs#L215-L230)) bloqueia qualquer tentativa de escape de diretório:
- Rejeita ocorrências de `..`, caminhos absolutos com dois pontos (`C:`) e barras iniciais.
- Devolve `None` para caminhos inseguros, impedindo a reprodução de arquivos externos ao repositório.

---

## 6. Captura de Microfone e Detecção de Silêncio (`recorder.rs`)

O módulo [crates/sage-voice/src/recorder.rs](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/recorder.rs) implementa a ingestão de áudio via microfone padrão.

### 6.1 Algoritmo do `SilenceDetector`
Projetado para o modo toque (onde o usuário aperta uma vez e o sistema encerra sozinho quando ele para de falar) ([crates/sage-voice/src/recorder.rs:32-128](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/recorder.rs#L32-L128)):
- **Cálculo de Energia RMS**: `SilenceDetector::compute_rms(samples: &[i16]) -> f32` ([recorder.rs:66-78](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/recorder.rs#L66-L78)), computando $\sqrt{\frac{1}{N}\sum s_i^2}$.
- **Limiar de Voz Ativa**: `DEFAULT_RMS_THRESHOLD = 250.0` ([recorder.rs:23](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/recorder.rs#L23)). Amostras acima do limiar ativam `speech_detected = true` e resetam o cronômetro de silêncio (`silence_elapsed = 0`).
- **Critérios de Parada**:
  1. `silence_elapsed >= DEFAULT_SILENCE_TIMEOUT` (2,5 segundos contínuos de silêncio **após** haver detecção prévia de fala). Silêncio antes do início da fala não interrompe a gravação.
  2. `total_elapsed >= MAX_RECORD_DURATION` (teto rígido de segurança de 120 segundos).

### 6.2 Pipeline de Downmix e Reamostragem
Como diferentes microfones operam em taxas nativas distintas (44.1 kHz, 48 kHz, etc.) e em estéreo/mono com formatos variados (`F32`, `I16`, `U16`):
1. **Downmix para Mono `i16`** ([crates/sage-voice/src/recorder.rs:131-166](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/recorder.rs#L131-L166)): As funções `downmix_f32_to_mono_i16`, `downmix_i16_to_mono` e `downmix_u16_to_mono_i16` calculam a média dos canais e normalizam o sinal para a faixa de 16 bits (`-32768..=32767`).
2. **Reamostragem Linear** ([crates/sage-voice/src/recorder.rs:169-194](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/recorder.rs#L169-L194)): `resample_mono(samples, src_rate, 16_000)` reamostra o vetor para a taxa alvo de 16 kHz (`TARGET_SAMPLE_RATE`) usando interpolação linear determinística.
3. **Codificação WAV** ([crates/sage-voice/src/recorder.rs:197-218](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/recorder.rs#L197-L218)): `encode_wav_16k_mono` encapsula as amostras com cabeçalho RIFF/WAVE de 44 bytes via crate `hound`, produzindo o payload consumido pelo `Transcriber`.

---

## 7. Controle de Foco de Mídia do Sistema (`media.rs`)

O módulo [crates/sage-voice/src/media.rs](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/media.rs) integra o S.A.G.E. com o subsistema multimídia do Windows (SMTC).

### 7.1 Backend Windows SMTC (`WinRtMediaBackend`)
- Conecta-se à API nativa `GlobalSystemMediaTransportControlsSessionManager` da WinRT ([crates/sage-voice/src/media.rs:40-116](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/media.rs#L40-L116)).
- Ao pausar (`pause_playing`): Interroga todas as sessões do sistema e pausa **apenas** aquelas cujo `PlaybackStatus` for `Playing`. Armazena os identificadores (`SourceAppUserModelId`) das aplicações afetadas (ex.: `"Spotify.exe"`, `"chrome.exe"`).
- Ao retomar (`resume`): Dispara `TryPlayAsync` **exclusivamente** para as aplicações que o S.A.G.E. pausou. Sessões que já estavam pausadas antes pelo próprio usuário não são despausadas.

### 7.2 Coordenação de Detentores e Tolerância de Retomada (`grace`)
A struct `MediaFocus` ([crates/sage-voice/src/media.rs:143-331](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/media.rs#L143-L331)) implementa contagem de referência com proteção contra "gagueira" de reprodução:
- `hold("listen")` e `hold("speak")`: Registram detentores no conjunto `holders`.
- Apenas a transição de vazio para 1 detentor dispara a pausa no backend.
- Ao liberar (`release_with_grace`): Quando o último detentor solta o foco, o comando de retomada não é disparado imediatamente. Uma folga de 1,2 segundos (`DEFAULT_GRACE_DURATION`, [crates/sage-voice/src/media.rs:14](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/media.rs#L14)) é aguardada. Se o S.A.G.E. começar a responder logo após o usuário terminar de falar, a mídia permanece em silêncio contínuo sem solavancos desagradáveis.

---

## 8. Pipeline e Controles de Volume

O sistema opera com três camadas de atenuação e controle de volume:

```
[ Master Volume ] (SoundConfig.master: 0.0 .. 1.0)
       |
       +---> [ SFX Pipeline ] : volume = (entry.volume * master).clamp(0.0, 1.0)
       |                            |
       |                            v
       |                     Player::set_volume(volume)
       |
       +---> [ Voice Pipeline ]: Config.voice_volume ("+0%", "-10%", etc.)
                                    |
                                    v
                             Edge TTS / Fish Audio / Mixer Output
```

### 8.1 Cálculo do Volume Efetivo de Efeitos Sonoros
Definido em [crates/sage-voice/src/sfx.rs:185](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/sfx.rs#L185):
$$\text{Volume Efetivo} = \text{clamp}\left(\text{entry.volume} \times \text{SoundConfig.master},\, 0.0,\, 1.0\right)$$
Na thread `"sage-audio"`, cada reprodutor individual de pista de áudio (`Player`) recebe esse valor diretamente via `player.set_volume(volume)` ([crates/sage-voice/src/player.rs:314](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/player.rs#L314)).

### 8.2 Como Adicionar um Novo Efeito Sonoro ou Controle de Áudio
Para adicionar um novo som de evento no S.A.G.E.:
1. **Colocar o arquivo WAV** em `assets/sfx/library/<categoria>/<arquivo>.wav` ou diretamente em `assets/sfx/<nome>.wav`.
2. **Registrar no catálogo** em [crates/sage-voice/src/sfx.rs:13](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/sfx.rs#L13):
   ```rust
   // Em sfx.rs::EVENTS
   ("meu_evento", "Descrição em português do evento"),
   ```
3. **Definir o padrão** em `DEFAULTS` ([crates/sage-voice/src/sfx.rs:32](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/sfx.rs#L32)):
   ```rust
   ("meu_evento", "categoria/meu_arquivo.wav", 0.75),
   ```
4. **Mapear apelidos** em `normalize_cue_name` ([crates/sage-voice/src/sfx.rs:51](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/crates/sage-voice/src/sfx.rs#L51)):
   ```rust
   "meu_evento" | "apelido_curto" => "meu_evento",
   ```
5. **Disparar o som no código**:
   ```rust
   voice.cue("meu_evento");
   ```
O som será imediatamente carregado, normalizado pelo volume master e reproduzido de forma não-bloqueante na thread dedicada de áudio.
