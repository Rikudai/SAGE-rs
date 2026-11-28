# Roteamento de IAs (página "IAs")

Código: `crates/sage-brain/src/routing.rs` (arquivo, preset, estatísticas),
`crates/sage-brain/src/playbooks.rs` (aplicação), `crates/sage-brain/src/brain.rs` (uso) e
`app/src/ai_page.rs` (UI).

## Como funciona

A página grava `config/ai_routing.yaml`, aplicado **por cima** do `playbooks.yaml` ao carregar
(o `playbooks.yaml` comentado nunca é reescrito). Apagar o arquivo ("Restaurar padrão") volta ao
padrão. Um arquivo inválido é ignorado com aviso no log; o cérebro não para.

| Seção | Efeito no cérebro |
| --- | --- |
| **Lead** | cadeia `lead` (planeja, escolhe playbook, sintetiza) |
| **Triagem** | cadeia `triage` (conversa / ação / tarefa em todo pedido) |
| **Revisão** | cadeia `review` da conferência (gate); outro provedor que o do worker é tentado primeiro. Vazia = tier padrão de outro provedor |
| **Por tarefa** (`kinds`) | para `code`, `pc`, `read`, `write-text`: ordem dos provedores, tier mínimo e CLI x API |
| **Tiers** | modelo de cada provedor em cada tier |
| **Provedores** | `disabled` tira o provedor de todos os papéis; ordem global |
| **Cota** | `criticalThreshold`, `stopAt`, `maxConcurrent`, perfil |
| **Desempenho** | acerto, uso, tempo, tokens e custo por modelo em 30 dias (`data/runs/*/report.json`); "Ordenar pelo desempenho" ranqueia as listas com isso |

## Diagnóstico que motivou a página

Na execução `20261128-153246` o **lead caiu num `gemini-3.1-flash-lite`** (era o 4º da cadeia,
acima de `gemini-4-hydrogen`), e os relatórios dos últimos 30 dias mostram
`gemini-3.6-flash` e `gemini-3.5-flash` com 0% de acerto como workers. A página avisa sobre o
primeiro caso e mostra o segundo.

## Preset recomendado ("Aplicar recomendado")

- **Lead só no tier forte**, assinaturas primeiro. O sistema multiagente da Anthropic usa um lead
  forte com subagentes mais baratos e superou o agente único em 90,2%; um lead fraco estraga a
  execução inteira ([Anthropic](https://www.anthropic.com/engineering/multi-agent-research-system)).
- **Triagem no mais rápido e barato**: roda em todo pedido; a latência soma em cascatas
  ([tianpan.co](https://tianpan.co/blog/2025-11-03-llm-routing-model-cascades)). Sem CLI na triagem.
- **Revisão no tier padrão de outra família**: julgar correção pede tier padrão; o verificador
  define a taxa de escalonamento, que é o custo real da cascata
  ([TrueFoundry](https://truefoundry.com/blog/llm-routing-cost-quality-aware-model-selection)).
- **Código nas CLIs de assinatura (Codex, Claude)** no tier padrão; a cota que sobra na virada se
  perde (alethe-orchestrate).
- **Leitura no tier barato**, PC e escrita no padrão: ação errada no PC custa mais que o token.
- **Medir custo por resultado aceito**, não por token: o barato que repete sai mais caro
  ([techbloat](https://www.techbloat.com/task-based-llm-routing-cut-api-costs-without-sacrificing-answer-quality.html)).
- **Não trocar de modelo no meio da sessão** de um worker: o cache se perde
  ([Towards Data Science](https://towardsdatascience.com/the-hidden-cost-of-llm-routing-why-switching-models-costs-more/)).
- Multiagente gasta ~15x os tokens de um chat; só vale para tarefas paralelizáveis
  ([Anthropic](https://www.anthropic.com/engineering/multi-agent-research-system)).

Rankings públicos de modelos (nov/2026) divergem entre si
([BenchLM](https://benchlm.ai/coding), [LLM Stats](https://llm-stats.com/leaderboards/best-ai-for-tool-calling)),
então o preset usa só modelos já configurados e o ranking fino vem do **desempenho observado**
nas suas execuções.

## Banco de modelos (`data/modelos.db`)

Código: `crates/sage-brain/src/models_db.rs`, ligado ao `SharedQuota` (`quota.rs`) e visto na aba
**IAs › Modelos** (`app/src/models_tab.rs`). SQLite interno, tabela `models` (uma linha por
provedor + modelo) e `model_events` (histórico das últimas 5000 observações).

- **Disponibilidade**: `status` (`disponivel`, `sem_cota`, `erro`, `desconhecido`), `status_note`,
  `status_at` (última atualização) e `unavailable_until`. Erro de cota tira o modelo da lista por
  **30 min (agentes de CLI)** ou **5 min (APIs)**, contados do último teste, mesmo que o leitor de
  cota do provedor não informe nada. Erros que não são de cota só contam como falha.
- **Consulta antes de usar**: lead, triagem, revisão e workers pulam modelos fora da lista ou
  desligados (`SharedQuota::model_available` / `model_resting`).
- **Capacidades**: `vision` (lê imagem), `audio` (ouve áudio), `code_review` (revisa código),
  `tools` (usa ferramentas). Padrões pelo nome; o ajuste na aba vale na hora (`caps_manual`).
  Pedido com imagem vai primeiro para quem lê imagem; conferência de código, para quem revisa
  código; unidades do plano podem exigir `needs` (`imagem`, `audio`, `revisao-codigo`,
  `ferramentas`) e sugerir `provider`.
- **Tempos de resposta**: média, última, mínima e máxima por modelo, mais chamadas, sucessos,
  falhas e limites de cota.
- **Tempo real para o lead**: o prompt do plano recebe a lista de modelos instalados com status,
  capacidades, velocidade e acerto.
- **Dinâmico**: colunas novas entram por migração (`ALTER TABLE ADD COLUMN`) sem perder dados.
