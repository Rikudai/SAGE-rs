# Módulo Core: Voz e Síntese (voice)

## Visão Geral
Responsável pela voz falada do S.A.G.E. e pela reprodução de áudio. Suporta múltiplos provedores
de Text-to-Speech (TTS) com fallback automático e pausamento inteligente de mídias externas.

## Provedores Suportados
1. **Fish Audio**: voz principal de alta expressividade (voz personalizada do Rimuru Tempest).
2. **Edge TTS**: fallback gratuito de alta qualidade (ex.: `pt-BR-AntonioNeural` ou `pt-BR-FranciscaNeural`).
3. **Voz Local**: Kokoro/Piper + RVC via servidor HTTP local em `http://127.0.0.1:5123` sem consumo de cota ou API externa.

## Recursos de Áudio
- **Pausa de Mídia (SMTC)**: Pausa automaticamente Spotify, YouTube ou players do Windows enquanto o S.A.G.E. fala e retoma ao terminar.
- **Reprodução assíncrona**: Usando o crate `rodio` em thread dedicada para não travar a UI ou o cérebro.

## Como Modificar
- Ajuste os parâmetros de reprodução e chaves no `config.json`.
- Modificações no pipeline de áudio nativo devem ser feitas em `crates/sage-voice/src/`.
