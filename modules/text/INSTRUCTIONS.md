# Módulo Core: Processamento de Texto (text)

## Visão Geral
Executa rotinas rápidas e síncronas de análise textual antes e depois das chamadas de LLM.
Garante que comandos simples não acionem orquestrações desnecessárias e formata as respostas.

## Funções Centrais (`crates/sage-core/src/text.rs`)
- `looks_like_task(text)`: Heurística que identifica verbos de ação e solicitações multi-passos.
- `complexity(text)`: Pontuação de 0.0 a 1.0 baseada em extensões, palavras-chave e escopo.
- `clean_spoken_text(text)`: Remove blocos de código markdown, tabelas e links para que o áudio seja natural.
- `short_title(text, max)`: Gera títulos concisos para as execuções de workers.

## Como Modificar
- Ajuste o limite de complexidade em `config.json`.
- Novas heurísticas de linguagem devem ser adicionadas em `crates/sage-core/src/text.rs`.
