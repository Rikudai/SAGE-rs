# Módulo Core: Avatar Slime (avatar)

## Visão Geral
Gerencia a representação visual do S.A.G.E. na área de trabalho: um slime azul transparente que reage
às interações do usuário, fala, ouve e se divide em clones durante tarefas complexas.

## Recursos
- **Janela Transparente**: Viewport `egui` flutuante com suporte a arrastar com o mouse e sempre visível (`always_on_top`).
- **Máquina de Estados de Animação**:
  - `Idle`: respiração e pulos suaves.
  - `Listening`: antena erguida ou brilho suave.
  - `Thinking`: rotação ou olhar pensativo.
  - `Speaking`: boca animada sincronizada com o TTS.
  - `Clones`: spawn de mini-slimes quando workers paralelos são disparados.

## Como Modificar
- Novos sprites e quadros de animação devem ser colocados em `assets/sprites/`.
- Configurações de escala, opacidade e física estão em `config.json`.
