# Módulo Capability: Mídia em Reprodução (media-now-playing)

## Objetivo
Permitir ao S.A.G.E. responder com precisão quando o usuário perguntar o que está tocando no computador
(ex.: "que música é essa?", "o que está tocando agora?", "qual o nome da música no Spotify?").

## Ferramenta Disponível
### `media_now_playing`
- **Descrição**: Coleta metadados da mídia em reprodução no Windows 11.
- **Parâmetros**: Nenhum (chamada direta `{}`).
- **Retorno JSON**:
  ```json
  {
    "is_playing": true,
    "title": "Nome da Música",
    "artist": "Nome do Artista",
    "album": "Nome do Álbum",
    "app": "Spotify",
    "status": "Playing",
    "spoken": "Está tocando 'Nome da Música' de Nome do Artista no Spotify."
  }
  ```

## Método de Coleta
1. **WinRT GSMTC**: Consulta direta à API oficial do Windows 11 `GlobalSystemMediaTransportControlsSessionManager`.
2. **Fallback Spotify**: Inspeção da janela principal do processo `Spotify.exe`.
3. **Fallback Navegadores**: Detecção de abas de mídia ativas (YouTube, SoundCloud, Deezer, etc.).
