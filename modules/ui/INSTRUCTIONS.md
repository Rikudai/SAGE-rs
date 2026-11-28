# Módulo Core: Interface do Usuário (ui)

## Visão Geral
Este módulo gerencia toda a interface gráfica de usuário (GUI) nativa do S.A.G.E. no Windows 11.
Construída com `egui` e `eframe`, a interface é leve, rápida e renderizada via hardware com DirectX/OpenGL.

## Componentes Principais
1. **Chat (`app/src/chat.rs`)**:
   - Histórico de mensagens com suporte a Markdown limpo.
   - Streaming de tokens e raciocínio ao vivo (lead e workers).
   - Suporte a arrastar e colar imagens (Ctrl+V) com pré-visualização.
2. **Configurações (`app/src/config_ui.rs`)**:
   - Abas: Geral, Voz, Modelos, Cérebro e Slime.
   - Persistência e recarga dinâmica em `config/config.json`.
3. **Bandeja e Atalhos (`app/src/tray.rs`)**:
   - Ícone na bandeja do sistema para ocultar/exibir janela principal e avatar.
   - Registro de atalhos globais de teclado (push-to-talk e abrir chat).
4. **Tarefas e Execuções (`app/src/tasks.rs` e `app/src/usage.rs`)**:
   - Painel lateral de acompanhamento de workers em tempo real.
   - Histórico de execuções com relatório de custos, tokens e tempo.

## Como Modificar
- Edite os arquivos nativos em `app/src/`.
- Após alterações em escopo nativo, execute `cargo build -p sage` e `cargo test --workspace`.
- As opções visuais podem ser ajustadas em tempo de execução via `config.json`.
