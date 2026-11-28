# Painel de tarefas

Código: `app/src/tasks.rs` (modelo + desenho), integrado em `app/src/ui.rs` (painel lateral da
Conversa e página **Tarefas**). Eventos e comandos em `crates/sage-core/src/events.rs`.

## O que mudou

| Antes | Agora |
| --- | --- |
| Só "Parar" (cancela tudo) | **Cancelar por tarefa** (`Command::CancelRun`), com confirmação em dois cliques; "Parar todas" só com 2+ ativas |
| Tarefa só aparecia depois do plano | Aparece na hora como **Na fila** (`SageEvent::TaskQueued`) |
| Texto ao vivo ia para "a última tarefa aberta" | `Stream` e `WorkerTool` carregam `run_id`: cada tarefa recebe o seu, mesmo com várias em paralelo |
| Fim sem estado | `RunReport.status`: Concluída, Parcial, Interrompida, Falhou |
| Sem progresso | Fase atual, barra de workers concluídos/total, tempo correndo, tokens e custo |
| Concluídas misturadas | Ativas no topo, abertas; concluídas em lista com **Repetir**, **Copiar resumo**, **Abrir relatório**, **Dispensar** |
| Confirmações só no rodapé do chat | Cartão **Precisa de você** no topo do painel |
| Página "Execuções" só com relatórios | Página **Tarefas**: indicadores da sessão, filtros (Ativas/Concluídas/Todas), busca e aba Histórico |

## Princípios aplicados (pesquisa)

- **Controle humano primeiro**: o usuário quer poder intervir, sobrepor ou desligar o agente a
  qualquer momento ([arXiv 2606.18716](https://arxiv.org/pdf/2606.18716)); controles diretos e
  visíveis ([Smashing Magazine, 2026](https://smashingmagazine.com/2026/02/designing-agentic-ai-practical-ux-patterns/)).
- **Controle proporcional ao risco**: cancelar é irreversível para a tarefa, então pede um segundo
  clique; o resto é imediato ([Dataiku](https://www.dataiku.com/blog/human-in-the-loop-ai-agents)).
- **Estado e intervenções à vista**: estado do ciclo de vida, progresso e pedidos de confirmação no
  topo ([arXiv 2607.19941](https://arxiv.org/pdf/2607.19941)).
- **Intervir rápido**: a confirmação pendente aparece no painel, não só no chat
  ([Cresta](https://cresta.com/blog/designing-the-ai-agent-supervision-experience)).
- **Cor nunca sozinha**: cada estado tem ícone + rótulo + cor (skill `egui-ui-design`).
- **Detalhe sob demanda**: raciocínio do lead, brief, ferramentas e conferência ficam em acordeões.
