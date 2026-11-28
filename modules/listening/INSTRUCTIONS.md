# Módulo Core: Audição e Transcrição (listening)

## Visão Geral
Responsável pela entrada de voz do usuário. Captura áudio do microfone através de push-to-talk
ou detecção de atividade de voz e converte em texto com baixíssima latência.

## Pipeline de Transcrição
1. **Captura (CPAL)**:
   - Gravação em 16kHz mono (formato padrão para modelos Whisper).
   - Acionamento via atalho global de push-to-talk ou botão no chat.
2. **Transcrição Primária (Groq Whisper)**:
   - Modelo `whisper-large-v3-turbo` rodando na nuvem do Groq com latência ~0.5s.
3. **Fallback (Gemini STT)**:
   - Transcrição multimodal caso o Groq atinja limites ou fique indisponível.

## Como Modificar
- Configurações de modelo, atalho e sensibilidade ficam em `config.json`.
- Para alterações no buffer de áudio e streaming, altere `crates/sage-voice/src/stt.rs`.
