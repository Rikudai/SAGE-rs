# Módulo Core: Cérebro Orquestrador (brain)

## Visão Geral
O cérebro do S.A.G.E. implementa a arquitetura "plan big, execute small" inspirada no Alethe e Anthropic:
o modelo Lead (tier forte) decompõe tarefas complexas em planos com ondas de workers baratos e focados.

## Ciclo de Vida da Requisição
1. **Triagem (`triage.rs`)**: Modelo ultrarrápido classifica em `chat` (conversa direta), `action` (ferramenta simples) ou `task` (orquestração).
2. **Escolha de Playbook (`playbooks.rs`)**: Consulta `config/playbooks.yaml` e seleciona a melhor estratégia.
3. **Geração do Plano (`lead.rs`)**: Especifica unidades paralelas com briefs e restrições rígidas.
4. **Ondas Concorrentes (`waves.rs`)**: Executa até 4 workers em paralelo (APIs ou CLIs como Claude, Codex e Antigravity).
5. **Revisão e Gates**: Cada unidade é validada antes da síntese final.
6. **Controle Orçamentário (`quota.rs`)**: Monitora janelas de cota e migra de provedor automaticamente em caso de limite.

## Como Modificar
- Playbooks e perfis são configurados em `config/playbooks.yaml`.
- Ajustes de concorrência e cotas ficam em `config.json`.
