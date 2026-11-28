# Orquestração do S.A.G.E. (sage-brain)

Este documento detalha o subsistema de orquestração do cérebro do S.A.G.E., baseado no paradigma *"plan big, execute small"* (Anthropic Cookbook e Alethe Orchestrate). O modelo condutor (**lead**, tier forte) não executa trabalho braçal volumoso: ele decompõe pedidos complexos em ondas de **workers** baratos e especializados, supervisiona sua entrega através de **gates**, faz rodízio inteligente de cotas e sintetiza o resultado final.

---

## Quando mexer aqui / Onde editar

| Cenário de Modificação | Arquivo Principal | Ponto de Entrada / Referência |
|---|---|---|
| Alterar o ciclo de vida geral ou o fluxo do orquestrador | `crates/sage-brain/src/brain.rs` | Função `orchestrate` (`brain.rs:1045-1216`) |
| Modificar heurística de escolha de playbooks | `crates/sage-brain/src/brain.rs` | Função `pick_playbook` (`brain.rs:1222-1255`) e `config/playbooks.yaml:112` |
| Ajustar schema de planejamento, limites de ondas ou regras de paths | `crates/sage-brain/src/plan.rs` | Função `validate` (`plan.rs:176-250`) e constante `MAX_UNITS_PER_WAVE` (`plan.rs:13`) |
| Alterar a seleção de modelos para workers (API vs CLI, tiers, regras) | `crates/sage-brain/src/brain.rs` | Função `select_models` (`brain.rs:1481-1589`) |
| Modificar regras de avaliação de gates ou escalada de tiers | `crates/sage-brain/src/gate.rs` | Função `decide` (`gate.rs:72-84`) e `check_gate` (`brain.rs:1645-1681`) |
| Ajustar limites de orçamento da execução (chamadas, tempo, custo) | `crates/sage-brain/src/budget.rs` | `BudgetLimits::merge` (`budget.rs:60-69`) e enum `WhenLow` (`budget.rs:17-35`) |
| Modificar rodízio de cotas, bloqueio ou limiares de migração | `crates/sage-brain/src/quota.rs` | `QuotaLedger::pick` (`quota.rs:180-194`) e `order_by_quota` (`brain.rs:1593-1628`) |
| Adicionar novos playbooks, fases, tiers ou perfis | `config/playbooks.yaml` | `playbooks` (`config/playbooks.yaml:125`) e `tiers` (`config/playbooks.yaml:41`) |
| Ajustar templates de prompt do lead (pick, plan, synth) | `crates/sage-brain/src/templates.rs` | Funções `pick_prompt` (`templates.rs:46`), `plan_prompt` (`templates.rs:56`), `synthesis_prompt` (`templates.rs:95`) |

---

## Ciclo de Vida da Orquestração

Quando a triagem classifica uma entrada como tarefa (`TurnKind::Task`), ou quando a heurística de complexidade do texto atinge o limiar (`TASK_COMPLEXITY = 0.55`, `brain.rs:43`), a execução orquestrada entra em ação via `Brain::start_task` (`brain.rs:625`) e `Brain::orchestrate` (`brain.rs:1045`).

O ciclo é dividido em 8 etapas estritas:

```mermaid
flowchart TD
    A["1. Avaliação de Escopo & Inicialização<br/>(RunCtx, WorkerEnv, Budget)"] --> B["2. Escolha do Playbook<br/>(pick_playbook -> PlaybookChoice)"]
    B --> C["3. Planejamento pelo Lead<br/>(make_plan -> ValidatedPlan)"]
    C --> D{"Plano tem ondas?<br/>(lead_alone?)"}
    D -- "Não (playbook direct)" --> E["Execução Lead Unit<br/>(lead_unit via Toolbox)"]
    D -- "Sim" --> F["4. Execução de Ondas (Waves)<br/>(join_all com Semaphore)"]
    F --> G["5. Inspeção de Gates<br/>(check_gate -> Verdict)"]
    G -- "Retry / Escalate" --> F
    G -- "Accept / GiveUp" --> H{"Próxima Onda ou Orçamento?"}
    H -- "Mais ondas" --> F
    H -- "Fim das ondas" --> I["6. Verificação & Síntese<br/>(synthesize / fallback_synthesis)"]
    E --> I
    I --> J["7. Relatório Final<br/>(RunReport em disk & EventBus)"]
```

### 1. Avaliação de Escopo e Inicialização
- Criação de identificador único de execução `new_run_id()` no formato `YYYYMMDD-HHMMSS-<uuid8>` (`brain.rs:202-205`).
- Instanciação de `WorkerEnv` (`brain.rs:1052-1063`), encapsulando canais de eventos (`EventBus`), barramento de ferramentas (`Toolbox`), estado compartilhado de cota (`SharedQuota`), controle de orçamento (`Budget`) e token de cancelamento cooperativo (`CancellationToken`).
- Contexto de execução `RunCtx` (`brain.rs:208-220`), unindo as configurações ativas (`CfgView`), perfil de playbooks (`Profile`) e a política de cotas (`QuotaPolicy`).

### 2. Escolha do Playbook (`pick_playbook`)
- O lead recebe a lista ordenada de regras de seleção `pickOrder` e os resumos de cada playbook disponível definidos em `config/playbooks.yaml` (`playbooks.rs:481-498`).
- O lead avalia o pedido em JSON através do prompt formatado por `templates::pick_prompt` (`templates.rs:46-54`).
- O JSON retornado (`PlaybookChoice`, `plan.rs:15-23`) contém:
  - `playbook`: Identificador exato (ex.: `complete`, `direct`, `scout-then-build`, `parallel-worktrees`).
  - `why`: Justificativa em português da escolha.
  - `title`: Título conciso (2 a 5 palavras) para exibição na interface egui.
- Se a resposta do lead falhar ou for inválida, é adotado o playbook padrão configurado via `default_playbook` (`playbooks.rs:466-474`).

### 3. Planejamento (`make_plan` e `plan::validate`)
- Se o playbook não possui fases marcadas como onda (`Phase::is_wave`, `playbooks.rs:285-287`), a execução é considerada `direct` e o plano gerado é vazio (`ValidatedPlan::default()`).
- Caso contrário, o lead é invocado com `templates::plan_prompt` (`templates.rs:56-93`) contendo as fases que viram ondas, o número máximo de unidades (`DEFAULT_MAX_UNITS = 12`, limitado por `cfg.brain_max_workers`), e as regras mandatórias do contrato.
- **Validação estrita (`plan::validate`, `plan.rs:176-250`)**:
  - Unidades por onda: limitado a `MAX_UNITS_PER_WAVE = 8` (`plan.rs:13, 202-208`).
  - Proibição de fases do lead (`is_lead`) ou de acompanhamento (`is_follow_up`, que rodam apenas sob disparo de gate).
  - IDs curtos e sem espaços em branco.
  - Brief não vazio.
  - **Disjunção de caminhos (`paths_overlap`, `plan.rs:149-172`)**: se a fase não for `read_only`, duas unidades na mesma onda **jamais** podem ter `owned_paths` concorrentes ou sobrepostos (ex.: `src/` e `src/main.rs`). O validador rejeita e devolve o erro em português ao lead, que possui 1 tentativa de correção (`brain.rs:823-846`).

### 4. Execução de Ondas (`waves`)
- As fases planejadas são executadas sequencialmente em ondas (`brain.rs:1107-1160`).
- Dentro de cada onda, as unidades são disparadas em paralelo via `futures::future::join_all`, reguladas por um semáforo de concorrência tokio baseado em `Playbooks::max_concurrent()` (padrão 4, `playbooks.rs:476-478`).
- Conforme os workers concluem, seus resumos são acumulados na variável `prior` (`brain.rs:1151-1158`) e injetados nos briefs das ondas subsequentes via `worker::build_brief` (`worker.rs:298-320`), garantindo contexto cross-wave sem transferir transcrições brutas.

### 5. Gates de Fase e Escalada (`check_gate` e `gate::decide`)
- Ao final de cada unidade, se a fase definir um critério de gate (`unit.gate`, `playbooks.rs:256`), o orquestrador aciona um **revisor independente** (`brain.rs:1645-1681`).
- O revisor roda em um modelo de tier `Standard` pertencente a um provedor **diferente** do worker avaliado (ou no lead como fallback), eliminando auto-aprovação enviesada.
- O revisor analisa apenas as evidências (`gate.rs:86-96`) e responde com um `Verdict` (`gate.rs:16-21`):
  - `Ok`: Trabalho aceito com evidências confirmadas.
  - `Retry`: Critério não cumprido, mas corrigível pelo mesmo worker (fornecendo feedback pontual).
  - `Escalate`: Exige um modelo mais capaz (subida de tier).
- **Máquina de Estados de Decisão (`gate::decide`, `gate.rs:72-84`)**:
  - `Retry`: Máximo de 1 retry no mesmo tier. Se falhar novamente, tenta escalar 1 tier acima. Se já escalou ou não houver tier superior, finaliza com `NextStep::GiveUp`.
  - `Escalate`: Sobe imediatamente 1 tier (`Tier::Cheap -> Tier::Standard -> Tier::Strong`). Se já estiver no tier máximo, tenta 1 retry e encerra.

### 6. Verificação de Infraestrutura e Falhas Transitórias
- Se o worker falhar por infraestrutura (código 503, erro de rede ou rate limit, `brain.rs:1362-1379`), o orquestrador não consome a tentativa de gate pedagógico. Em vez disso:
  - Aplica espera exponencial (`Duration::from_secs(4 * (tries.retries + 1))`).
  - Alterna a flag `flip = !flip` (`brain.rs:1411`), invertendo a via de execução (ex.: alternando entre chamada de API e CLI) para não insistir no endpoint saturado.

### 7. Síntese do Resultado (`synthesize`)
- O lead é invocado com `templates::synthesis_prompt` (`templates.rs:95-117`).
- Recebe os relatórios de todas as ondas marcados explicitamente como `usado` (status `Done` ou `DoneWithConcerns`) ou `descartado` (falhas, rejeições de gate), além dos itens faltantes (`missing`).
- Gera um objeto JSON com `spoken` (1 ou 2 frases para fala via TTS), `full` (documento estruturado em markdown para a interface de chat) e `emotion` (emoção do avatar).
- **Fallback resiliente (`fallback_synthesis`, `brain.rs:323-337`)**: se a chamada LLM de síntese falhar, o S.A.G.E. monta deterministicamente a resposta a partir dos resumos dos workers, sem travar o aplicativo.

### 8. Relatório da Execução (`RunReport`)
- Emissão do evento `SageEvent::RunReport` e gravação em disco (`brain.rs:1201-1214`) em `data/runs/<run_id>/report.json` e `report.md`.
- Contabiliza métricas de duração, contagem de chamadas, tokens consumidos, custos em USD e histórico de `switches` entre provedores.

---

## Seleção de Workers: CLI vs API (`select_models`)

A lógica de resolução de modelos ocorre em `Brain::select_models` (`brain.rs:1481-1589`) e segue critérios determinísticos:

```mermaid
flowchart TD
    A["UnitSpec (id, phase, role, kind, tier, tags)"] --> B{"unit.phase == 'lead'?"}
    B -- "Sim" --> C["Selection::Api(lead_chain)"]
    B -- "Não" --> D["Avaliação de Regras de Fase<br/>(match_rule com tags e estado de cota)"]
    D --> E["Resolução de Modelos por Tier<br/>(playbooks.resolve para CLI e API)"]
    E --> F["Ordenação por Cota<br/>(order_by_quota: saudáveis primeiro)"]
    F --> G{"unit.kind == UnitKind::Code<br/>e CLI disponível?"}
    G -- "Sim" --> H["Selection::Cli (Claude, Codex ou Agy)"]
    G -- "Não" --> I["Selection::Api (Gemini, Groq, OpenRouter...)"]
    H --> J{"Infra fail prévio?<br/>(flip == true)"}
    I --> J
    J -- "flip ativado" --> K["Inverte via (CLI <-> API)"]
    J -- "normal" --> L["Retorna (Selection, Tier)"]
    K --> L
```

### Critérios de Escolha
1. **Papel por `UnitKind` (`plan.rs:28-49`)**:
   - `UnitKind::Code`: Destinado a manipulação de bases de código em diretórios locais. Tem preferência automática por **agentes CLI** (`claude`, `codex`, `agy`), desde que instalados e com executáveis válidos no PATH ou diretórios de sistema.
   - `UnitKind::Pc`, `UnitKind::Read`, `UnitKind::WriteText`: Destinados a tarefas de controle de interface desktop via `Toolbox`, pesquisa ou redação textual. São roteados obrigatoriamente para **workers de API**.
2. **Reserva entre Tiers para APIs (`brain.rs:1553-1569`)**:
   - Para workers de API, a lista de candidatos inclui o modelo do tier especificado e, como contingência, os modelos dos tiers vizinhos (`tier.up()` e `tier_down()`). Se um modelo retornar `HTTP 503` ou sobrecarga transitória, o worker salta para o próximo modelo sem abortar a tarefa.
3. **Alternância Forçada (`flip`, `brain.rs:1580-1582`)**:
   - Se um worker falha em uma tentativa por erro de infraestrutura do provedor, na tentativa seguinte a flag `flip` é acionada, tentando usar API se era CLI, ou CLI se era API, contanto que haja provedor alternativo registrado.

---

## Regras de Cota e Fallback (`QuotaPolicy` e `QuotaLedger`)

O gerenciamento de capacidade do S.A.G.E. é dividido entre o registro persistente (`QuotaLedger`, em `data/quota.json`) e a estrutura em memória com lock (`SharedQuota`, `quota.rs:285-363`).

### 1. Limiares de Cota (`config/playbooks.yaml:61-70` e `playbooks.rs:84-118`)
- **`criticalThreshold` (Padrão 80%)**: Ao atingir este percentual em qualquer janela de tempo observada (`5h`, `day`, `week`), o estado do provedor passa para `QuotaState::Critical` (`quota.rs:60`). O orquestrador busca migrar o trabalho para outro provedor saudável no mesmo tier.
- **`stopAt` (Padrão 95%)**: O provedor entra em `QuotaState::Blocked` (`quota.rs:62`) e é imediatamente excluído das listas de candidatos de novos workers.
- **`onBothCritical: "ask"`**: Quando todos os provedores candidatos de um tier estão acima do limiar crítico, o sistema emite uma confirmação ao usuário via `confirm_low_quota` (`brain.rs:1630-1642`), perguntando se deseja prosseguir mesmo com alto risco de esgotamento.

### 2. Ordenação por Cota (`order_by_quota`, `brain.rs:1593-1628`)
- O método `QuotaLedger::pick` (`quota.rs:180-194`) reorganiza os candidatos:
  1. Primeiro candidato saudável (`Healthy`).
  2. Candidatos saudáveis subsequentes.
  3. Candidatos críticos (`Critical`) posicionados após os saudáveis.
  4. Candidatos bloqueados (`Blocked`) são descartados da lista.
- Quando um provedor preferencial é preterido devido à cota, o orquestrador emite o evento `SageEvent::ProviderSwitch` (`worker.rs:65-72`), exibindo na UI mensagens claras como:
  > *"Movendo os workers para o Groq: Gemini em 86%."*

### 3. Modelo de API vs Provedor CLI
- **Modelos de API (`SharedQuota::observe_model_error`, `quota.rs:301-316`)**: As cotas de Gemini, Groq e OpenRouter são aplicadas por **modelo individual**. Um erro `429` em `gemini-4-hydrogen` coloca em descanso apenas este modelo (`SharedQuota::model_resting`), mantendo o provedor `gemini` elegível para chamadas em `gemini-3.6-flash`.
- **Provedores CLI**: O esgotamento bloqueia a ferramenta CLI inteira (`claude`, `codex`, `agy`), pois a autenticação e cota são compartilhadas globalmente na conta do usuário no CLI.

---

## Controle de Orçamento da Execução (`Budget`)

Definido em `crates/sage-brain/src/budget.rs`, o `Budget` impõe tetos rígidos a cada execução para prevenir consumo descontrolado:

- **Limites monitorados (`BudgetLimits`, `budget.rs:39-48`)**:
  - `max_calls`: Limite de invocações totais a modelos LLM ou execuções de CLI (padrão: 80, `DEFAULT_MAX_CALLS`).
  - `max_wall_seconds`: Tempo total de relógio permitido para a tarefa (padrão: 1800s / 30 min, `DEFAULT_MAX_WALL_SECONDS`).
  - `max_reported_tokens`: Teto de tokens acumulados informados pelas respostas.
  - `max_reported_cost_usd`: Teto financeiro em dólares, herdado da configuração global `Config::brain_max_cost_usd`.
- **Ações ao atingir `warn_at` (padrão 80%, `budget.rs:17-35`)**:
  - `finish-and-report`: Conclui a onda que estiver em andamento, não dispara novas ondas e pula diretamente para a síntese final.
  - `downgrade-tier`: Reduz o tier das próximas unidades em um nível (`Tier::Strong -> Tier::Standard -> Tier::Cheap`) para economizar recursos.
  - `stop`: Interrompe a orquestração imediatamente antes de abrir a próxima fase.
- **Esgotamento Total (`BudgetState::Exhausted`)**: Se qualquer limite bater 100%, novas ações de workers são abortadas e o lead compõe o relatório com o que foi concluído até o ponto de parada.

---

## Pontos de Entrada Exatos no Código

Para manutenção e extensão do orquestrador, os principais pontos no código Rust são:

```
crates/sage-brain/src/
├── brain.rs
│   ├── fn ask_inner            (L563-607)  : Ponto de entrada que despacha entre Chat, Ação e Tarefa
│   ├── fn orchestrate          (L1045-1216): Loop principal de orquestração do início ao relatório
│   ├── fn pick_playbook        (L1222-1255): Consulta ao lead para escolha do playbook
│   ├── fn make_plan            (L1257-1284): Consulta ao lead e validação do plano
│   ├── fn run_unit             (L1326-1427): Laço de execução de uma unidade com gates e retries
│   ├── fn execute              (L1429-1466): Encapsulamento de ApiJob ou CliJob
│   ├── fn select_models        (L1481-1589): Resolução de provedores, tiers e regras de substituição
│   ├── fn order_by_quota       (L1593-1628): Reordenação de candidatos com base no QuotaLedger
│   ├── fn check_gate           (L1645-1681): Despacho da revisão do gate para revisor neutro
│   └── fn synthesize           (L1286-1323): Geração do resultado final para o usuário
├── plan.rs
│   ├── struct UnitSpec         (L92-119)   : Definição normalizada da unidade de trabalho
│   ├── fn paths_overlap        (L149-156)  : Verificação geométrica de conflito de caminhos
│   └── fn validate             (L176-250)  : Validação de conformidade entre plano e playbook
├── gate.rs
│   ├── enum Verdict            (L16-39)    : Veredito do revisor (Ok, Retry, Escalate)
│   └── fn decide               (L72-84)    : Tabela de decisão e escalonamento de tiers
├── quota.rs
│   ├── struct QuotaLedger      (L76-195)   : Registro de janelas de uso e taxa de rate limit
│   ├── fn pick                 (L180-194)  : Seleção do melhor candidato baseado em cota
│   └── struct SharedQuota      (L285-363)  : Sincronização e persistência atômica do ledger
└── budget.rs
    ├── struct Budget           (L81-165)   : Contador de chamadas, tempo, tokens e custos
    └── fn merge                (L60-69)    : Unificação restritiva de limites de orçamento
```
