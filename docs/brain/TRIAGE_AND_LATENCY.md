# Triagem e Latência no S.A.G.E. (sage-brain)

Este documento descreve como o S.A.G.E. processa as entradas do usuário com latência mínima, roteia comandos instantâneos, impede alucinações antes de consultas reais e isola tarefas orquestradas longas em segundo plano sem travar a conversa no chat ou na voz.

---

## Quando mexer aqui / Onde editar

| Cenário de Modificação | Arquivo Principal | Ponto de Entrada / Referência |
|---|---|---|
| Modificar o fluxo de entrada e desvio entre Chat, Ação e Tarefa | `crates/sage-brain/src/brain.rs` | Funções `ask_inner` (`brain.rs:563-607`) e `turn` (`brain.rs:852-881`) |
| Alterar o prompt ou o formato JSON da triagem | `crates/sage-brain/src/templates.rs` | Função `triage_instructions` (`templates.rs:17-30`) |
| Modificar o parser de resposta de triagem | `crates/sage-brain/src/brain.rs` | Função `parse_triage` (`brain.rs:135-154`) |
| Ajustar a ordem dos modelos rápidos de triagem | `crates/sage-brain/src/brain.rs` | Função `triage_chain` (`brain.rs:703-708`) e `config/playbooks.yaml:36-39` |
| Ajustar a heurística de complexidade e reforço de tarefa | `crates/sage-brain/src/prompts.rs` | `CorePrompts::looks_like_task` e `complexity` (`prompts.rs:84-90`) e constante `TASK_COMPLEXITY` (`brain.rs:43`) |
| Alterar a execução de ações únicas e o resumo pós-consulta | `crates/sage-brain/src/brain.rs` | Funções `single_action` (`brain.rs:942-1007`) e `summarize_result` (`brain.rs:1010-1041`) |
| Configurar tarefas em segundo plano e limites concorrentes | `crates/sage-brain/src/brain.rs` | `start_task` (`brain.rs:625-654`), `acknowledge` (`brain.rs:885-894`) e `MAX_BACKGROUND_TASKS` (`brain.rs:46`) |
| Alterar a retenção do histórico de conversa | `crates/sage-brain/src/brain.rs` | `push_history` (`brain.rs:724-730`) e `BrainSettings::context_turns` (`brain.rs:54, 65`) |

---

## Arquitetura de Triagem: `ask_inner` → `triage`

Toda mensagem do usuário (seja originada de digitação no chat ou transcrição de voz) ingressa no sistema por `Brain::ask` (`brain.rs:539`) ou `Brain::ask_with_images` (`brain.rs:545`), convergindo para `Brain::ask_inner` (`brain.rs:563`).

```mermaid
flowchart TD
    U["Entrada do Usuário (Texto / Voz / Imagens)"] --> AI["Brain::ask_inner (brain.rs:563)"]
    AI --> TR["Brain::triage (brain.rs:896)<br/>triage_chain (Gemini Flash-Lite / Groq Qwen)"]
    TR --> PARSE{"parse_triage<br/>(brain.rs:135)"}
    
    PARSE -- "kind: 'chat'" --> CHECK_HEUR1{"Heurística de Complexidade?<br/>looks_like_task && >= 0.55"}
    CHECK_HEUR1 -- "Sim" --> BG["start_task (Orquestração)<br/>(brain.rs:625)"]
    CHECK_HEUR1 -- "Não" --> CHAT["chat_reply (brain.rs:913)"]
    
    PARSE -- "kind: 'action'" --> ACT{"action especificada?"}
    ACT -- "Sim" --> SACT["single_action (brain.rs:942)<br/>Executa Toolbox diretamente"]
    ACT -- "Não" --> CHECK_HEUR2{"Heurística de Complexidade?"}
    CHECK_HEUR2 -- "Sim" --> BG
    CHECK_HEUR2 -- "Não" --> CHAT
    
    PARSE -- "kind: 'task'" --> BG
```

### O Protocolo JSON de Triagem
A chamada de triagem utiliza `templates::triage_instructions` (`templates.rs:17-30`), instruindo o modelo rápido a classificar o turno estritamente no seguinte formato:

```json
{
  "kind": "chat" | "action" | "task",
  "reply": "...",
  "action": "<nome_da_ferramenta>" | "none",
  "action_params": {},
  "emotion": "feliz" | "pensando" | "determinado"
}
```

- **`chat`**: Conversas gerais, perguntas conceituais, cumprimentos ou dúvidas que o modelo responde imediatamente. O campo `reply` contém a resposta textual final. Não aciona ferramentas nem orquestração.
- **`action`**: Pedidos que uma única chamada do `Toolbox` resolve de forma imediata (ex.: abrir um programa pelo nome, checar clipboard, obter status da bateria, pausar áudio). O campo `reply` traz uma confirmação concisa da intenção.
- **`task`**: Pedidos que exigem leitura de arquivos, comandos de terminal, código-fonte, múltiplos passos ou orquestração em lote. O campo `reply` fica vazio e a tarefa segue para o orquestrador.

### A Cadeia Rápida (`triage_chain`, `brain.rs:703-708`)
A triagem precisa responder em poucos milissegundos para não engasgar a interface de voz. A cadeia de modelos é resolvida de forma determinística:
1. Modelos dedicados da lista `triage` em `config/playbooks.yaml:36-39`:
   - `gemini:gemini-3.1-flash-lite` (prioridade máxima por velocidade e alta cota).
   - `gemini:gemini-3.5-flash` (reserva imediata).
   - `groq:qwen/qwen3.8-27b` (reserva de baixíssima latência via inferência Groq LPU).
2. Modelo `fast` configurado em `Config::model_config.fast`.
3. Modelos do condutor (`lead_chain`) como último fallback.
4. Parâmetros de chamada otimizados (`brain.rs:907`): `temperature: Some(0.2)`, `max_tokens: Some(1024)`, `json: true`.

### Heurística de Reforço Anti-Falso-Chat (`TASK_COMPLEXITY`, `brain.rs:43, 859`)
Modelos de triagem rápidos podem ocasionalmente classificar um comando de código como conversa comum ("chat"). Para neutralizar isso, o S.A.G.E. aplica uma validação por heurística de texto:
- `prompts.looks_like_task(text)`: Detecta verbos imperativos e padrões de engenharia de software / administração do sistema (`prompts.rs:84-86`).
- `prompts.complexity(text)`: Retorna uma pontuação de 0.0 a 1.0 calculada sobre tamanho, densidade estrutural e tokens técnicos (`prompts.rs:88-90`).
- Se `t.kind == TurnKind::Chat`, mas `looks_like_task == true` e `complexity >= 0.55`, o cérebro **sobrescreve** a triagem e desvia o pedido para orquestração como `Task` (`brain.rs:861`), garantindo que trabalho complexo nunca receba uma resposta rasa de chatbot.

---

## Guarda Anti-Alucinação (Anti-Hallucination Guard)

Um dos pontos críticos de assistentes de desktop é prometer ações que não ocorreram ou "inventar" dados antes de consultar ferramentas. O S.A.G.E. combate a alucinação em quatro frentes estruturais:

### 1. Ações Únicas de Consulta (`single_action` e `summarize_result`, `brain.rs:975-1041`)
Quando a triagem detecta uma ação de consulta (uma ferramenta com `!spec.mutates`, como leitura de arquivo ou busca de janelas):
- O modelo de triagem tenta, por reflexo, colocar no campo `reply`: *"Vou verificar o arquivo para você..."*.
- O S.A.G.E. intercepta essa tendência: **executa a ferramenta primeiro** via `Toolbox::call` (`brain.rs:967`).
- Se a ferramenta retornar sucesso (`result.ok`) e contiver dados (`!result.details.is_empty()`), o cérebro **descarta** o `reply` especulativo do triage e invoca `Brain::summarize_result` (`brain.rs:1010-1041`).
- `summarize_result` alimenta o modelo com o resultado **concreto e real** retornado pelo sistema operacional, com prompt restritivo:
  > *"Você acabou de executar a ferramenta '{tool}' para atender o pedido. Responda ao usuário com o resultado concreto, em 1 ou 2 frases curtas para serem faladas, sem markdown, sem dizer que vai checar (já checou) e sem repetir a pergunta."*
- A chamada usa `temperature: 0.3` e `max_tokens: 300`, garantindo fala ancorada na evidência física.

### 2. O Contrato Rígido do Worker (`WORKER_CONTRACT`, `worker.rs:29-36`)
Workers não têm permissão para conversar ou enrolar. Todo worker recebe em seu system prompt:
```
CONTRATO DO WORKER
- Você é um worker com escopo limitado. Não delegue, não crie subagentes e não chame outros agentes.
- Faça só o que o brief pede, dentro do escopo; não invente trabalho extra.
- Devolva um resultado conciso com evidências (arquivo:linha, URL ou trecho de saída), nunca a transcrição inteira.
- Diga o que ficou incerto ou faltando.
- Termine com exatamente estas duas linhas:
STATUS: DONE | DONE_WITH_CONCERNS | BLOCKED | NEEDS_CONTEXT
SUMMARY: <uma frase>
```
Sem citações de `arquivo:linha` ou saída literal de comando, o trabalho é rejeitado.

### 3. Revisão Cega por Evidência nos Gates (`gate_system`, `gate.rs:86-96`)
O revisor de gate recebe a instrução imperativa:
> *"Você confere se o trabalho de um worker cumpre o critério do gate. Julgue só pela evidência do relatório (arquivos e linhas, saídas de comando, URLs), nunca pela palavra do worker."*
Se o worker declara "STATUS: DONE", mas não anexa a linha alterada ou o comando de teste, o revisor emite veredito `retry` ou `escalate`.

### 4. Síntese Ancorada Exclusivamente nos Relatórios (`SYNTH_MARKER`, `templates.rs:95-108`)
Na síntese da orquestração:
- O prompt carrega a diretiva estrita: `RELATÓRIOS DOS WORKERS (responda só a partir deles)`.
- Workers descartados por falha ou gate são explicitamente identificados com a marcação `[descartado]`, impedindo que o lead assuma que uma tentativa rejeitada produziu resultados válidos.

---

## Tarefas em Segundo Plano (Background Tasks)

Tarefas orquestradas completas podem demorar minutos. Se o S.A.G.E. bloqueasse a thread de diálogo, o usuário não conseguiria fazer perguntas triviais nem interagir por voz enquanto uma compilação ou varredura acontece.

### Como Funciona (`Brain::start_task`, `brain.rs:625-654`)
1. **Ativação**: O aplicativo ativa as tarefas em segundo plano chamando `Brain::enable_background_tasks` (`brain.rs:453`), que altera a flag atômica `self.inner.background.store(true, Ordering::Relaxed)`.
2. **Confirmação Imediata (`acknowledge`, `brain.rs:885-894`)**:
   - Assim que uma `Task` é identificada, o S.A.G.E. emite imediatamente um evento `SageEvent::Reply` com uma frase de reconhecimento via `ack_text` (`brain.rs:1685-1694`), como:
     > *"Entendido. Já comecei: vou dividir o trabalho em partes e te aviso quando terminar."*
   - O avatar transiciona seu estado visual para `determinado` e o status da interface passa para `AppStatus::Orchestrating ("Planejando...")`.
3. **Despacho Assíncrono com Semáforo**:
   - A tarefa gera uma chave única `key = new_run_id()` e um `CancellationToken` próprio (`brain.rs:630-633`), sendo registrada no mapa `bg_runs`.
   - Um novo `tokio::spawn` é disparado (`brain.rs:635`).
   - A concorrência de tarefas em segundo plano é limitada pelo semáforo `bg_slots` com `MAX_BACKGROUND_TASKS = 3` (`brain.rs:46, 428`). Novas tarefas além desse teto aguardam a liberação de um slot.
4. **Chat Livre e Concorrente**:
   - `start_task` retorna instantaneamente um `TurnOutcome` com `background: true` (`brain.rs:652`).
   - O lock em `self.inner.current` é liberado (`brain.rs:587`). O chat fica 100% liberado para novas mensagens do usuário.
5. **Consciência de Tarefas Ativas (`with_memory`, `brain.rs:661-669`)**:
   - Se o usuário perguntar no chat: *"Como estão as coisas?"*, a função `with_memory` injeta automaticamente no prompt do chat:
     > *"TAREFAS RODANDO EM SEGUNDO PLANO AGORA: <título das tarefas>. Se o usuário perguntar delas, diga que estão em andamento. Você segue livre para conversar e aceitar novas tarefas."*
6. **Finalização e Notificação Assíncrona**:
   - Quando o `tokio::spawn` conclui a orquestração (`brain.rs:645-650`), o resultado final é registrado no histórico de conversa com o marcador `(resultado da tarefa)` e um `SageEvent::Reply` independente é emitido no `EventBus`, acompanhado pela fala (TTS) e pela emoção correspondente.

---

## Como Manter Prompts Simples Ultrarrápidos

Para manter a experiência conversacional instantânea (latência < 600ms para turnos de conversa), o S.A.G.E. adota práticas rigorosas de engenharia:

1. **Bypass Completo do Orquestrador (`chat_reply`, `brain.rs:913-938`)**:
   - Pedidos conversacionais não instanciam `WorkerEnv`, não consultam `Playbooks`, não geram arquivos JSON em disco e não criam subprocessos.
   - O texto vai direto para o modelo com streaming ativado (`stream: Some("chat")`), exibindo os primeiros tokens em tempo real na interface egui e disparando o sintetizador de voz (TTS).
2. **Histórico Enxuto e Bounded (`BrainSettings::context_turns = 8`, `brain.rs:54, 724-730`)**:
   - O histórico de conversação mantido em memória usa uma `VecDeque` (`inner.history`).
   - Quando o número de mensagens atinge `context_turns` (8 turnos), as mensagens mais antigas sofrem descarte imediato (`pop_front`).
   - As respostas gravadas no histórico são truncadas preventivamente com `clip(reply, 2000)`, evitando que prompts inflem o consumo de contexto e a latência de processamento de tokens.
3. **Temperatura Baixa e Tokens Controlados na Triagem**:
   - A triagem opera com `temperature: 0.2` e `max_tokens: 1024`. Isso evita divagações e reduz o tempo de geração do primeiro token (Time to First Token - TTFT).
4. **Sem Alocação de Subprocessos para Ações Simples**:
   - Comandos como pausar música ou abrir programas ocorrem na thread assíncrona do Rust chamando APIs nativas do Windows (`sage-tools`) em microssegundos, sem invocar shells externos pesados.
