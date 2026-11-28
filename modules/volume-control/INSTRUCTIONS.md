# Controle de Volume (`volume-control`)

Este módulo documenta e registra o controle de volume separado do S.A.G.E., disponível na aba **Volume** das Configurações nativas (`app/src/settings.rs`).

## Controles disponíveis

1. **Volume principal (`master_volume`)**: slider de `0%` a `100%` (`0.0..=1.0`), aplicado como multiplicador global sobre a voz e os efeitos sonoros.
2. **Voz ligada (`voice_enabled`)**: switch que liga ou desliga a síntese e reprodução de fala (TTS). Ao desligar, a fala em andamento é interrompida imediatamente.
3. **Volume da voz (`tts_volume`)**: slider de `0%` a `100%` (`0.0..=1.0`). O volume efetivo enviado ao `rodio::Player` é `master_volume * tts_volume` (ou `0.0` se `voice_enabled` estiver desligado).
4. **Efeitos sonoros ligados (`enable_sfx`)**: switch que liga ou desliga os sons de evento (cues).
5. **Volume dos efeitos (`effects_volume`)**: slider de `0%` a `100%` (`0.0..=1.0`). O volume efetivo aplicado aos cues é `cue_volume * master_volume * effects_volume` (ou `0.0` se `enable_sfx` estiver desligado).

## Persistência e aplicação em tempo real

Todas as alterações feitas na aba **Volume** são salvas automaticamente em `config/config.json` e propagadas em tempo real para o motor de áudio `rodio` via `Voice::update_config`.
