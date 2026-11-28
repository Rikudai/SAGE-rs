# Manual Operacional — `pc-game-macro` (Macro Verificado PC & Jogos 3D)

Este módulo dá ao S.A.G.E. controle confiável e **econômico em tokens** sobre jogos 3D DirectX/Vulkan (Red Dead Redemption 2, Minecraft, etc.) e aplicativos Windows 11.

Ele combina quatro padrões de pesquisa em agentes multimodais (Cradle, Voyager, SIMA, Set-of-Mark e TokenGate):
1. **DirectInput via Hardware Scan Codes** (`input_driver.py`): usa `SendInput` + `KEYEVENTF_SCANCODE` e deltas relativos de mouse (`MOUSEEVENTF_MOVE`), funcionando em jogos 3D onde `pyautogui` falha.
2. **TokenGate (0 tokens de visão)**: compara hashes/quadros `before` e `after` localmente para confirmar se o comando surtiu efeito (`screen_changed`, `diff_score`) sem gastar chamadas de VLM.
3. **Grade Set-of-Mark (SoM) + ROI**: captura apenas a região necessária (`map`, `minimap`, `center`, `hud` ou `full`), reduz a largura para `1024px` e desenha células rotuladas `A1..H6`. Você nunca precisa adivinhar coordenadas `(x, y)` em pixels!
4. **Biblioteca Voyager (`macros/*.json`) + Navegação Local por Minimapa**: transforma sequências verificadas em presets reutilizáveis e executa longos trajetos (como cavalgar até outra cidade no RDR2) em loop local com **0 tokens de LLM**.

---

## Regra de Ouro para Economizar Tokens (Hierarquia de 3 Camadas)

Sempre prefira a camada mais barata possível:
- **Camada 0 (0 tokens de visão)**: use `macro_run_preset` ou `macro_navigate_minimap` quando a ação já for conhecida ou tiver trilha de GPS no minimapa.
- **Camada 1 (0 tokens de visão — verificação)**: deixe `verify_changed: true` em `macro_execute_verified` / `macro_run_preset`. Se `screen_changed: true`, siga em frente sem tirar screenshot! Só capture a tela se `screen_changed: false` ou se precisar ler texto/mapa.
- **Camada 2 (visão sob demanda com SoM + ROI)**: use `macro_capture_grid(roi=..., overlay_grid=true)` apenas nos pontos de decisão (ex.: localizar uma cidade no mapa ou ler um menu) e clique usando `click_grid: "E3"` (com sub-quadrante opcional `"E3:tl"`, `"E3:tr"`, `"E3:bl"`, `"E3:br"` para precisão extra).

---

## Exemplo Completo Passo a Passo: *"Vá até Valentine no Red Dead Redemption 2"*

Este é o fluxo exato que gasta apenas **1 a 2 capturas de visão** para toda a viagem:

1. **Abrir o mapa (0 tokens de visão)**
   Chame:
   ```json
   macro_run_preset({ "preset": "rdr2_open_map" })
   ```
   Verifique no JSON retornado se `"screen_changed": true`. Se for `false`, confirme se o jogo está em foco (ex.: clique no centro ou use `desktop_focus_window`) e tente novamente.

2. **Capturar o mapa com grade Set-of-Mark (1 chamada de visão, ROI `map`, 1024px)**
   Chame:
   ```json
   macro_capture_grid({ "roi": "map", "overlay_grid": true, "grid_cols": 8, "grid_rows": 6 })
   ```
   Inspecione a imagem salva em `path` e identifique em qual célula da grade `A1..H6` está o rótulo **"Valentine"** (por exemplo, `"E3"` ou `"E3:tr"`).

3. **Marcar o waypoint vermelho de GPS e fechar o mapa (0 tokens de visão)**
   Chame:
   ```json
   macro_run_preset({ "preset": "rdr2_mark_waypoint", "params": { "target_cell": "E3" } })
   macro_run_preset({ "preset": "rdr2_close_map" })
   ```
   *(Alternativa em 1 chamada: `macro_run_preset({ "preset": "rdr2_set_waypoint_and_ride", "params": { "target_cell": "E3" } })`.)*

4. **Cavalgar automaticamente até Valentine com 0 tokens de LLM**
   Chame o loop local de navegação por minimapa:
   ```json
   macro_navigate_minimap({
     "mode": "cinematic_autopilot",
     "color_profile": "rdr2_red_gps",
     "roi": "minimap",
     "max_duration_secs": 90,
     "check_interval_ms": 800,
     "arrival_confirm_checks": 3
   })
   ```
   O script acelera o cavalo (`W` + `Shift`), segura `V` para ativar a câmera cinematográfica do RDR2 (que segue automaticamente a linha vermelha de GPS nas estradas) e monitora a ROI `minimap` localmente com **0 tokens** até a trilha vermelha desaparecer por 3 verificações seguidas (`arrived: true`), saindo da câmera cinematográfica automaticamente.

5. **Confirmar chegada (opcional — 1 captura leve de ROI `minimap` ou `full`)**
   ```json
   macro_capture_grid({ "roi": "minimap", "overlay_grid": false })
   ```
   Se `arrived` foi `false` por `timeout`, basta chamar `macro_navigate_minimap` novamente para continuar o trajeto restante.

---

## Contrato das Ferramentas

### 1. `macro_list_presets`
Lista todos os presets reutilizáveis em `macros/*.json`.
- Parâmetros: `{ "game": "rdr2" | "minecraft" | "desktop" }` (opcional).
- Saída: `{ "status": "ok", "count": 13, "presets": [...] }`.

### 2. `macro_capture_grid`
Captura tela ou ROI (`full`, `minimap`, `map`, `center`, `top_hud`, `hud` ou `[x, y, w, h]`), redimensiona para `max_width` (padrão `1024`) e desenha grade Set-of-Mark `A1..H6`.
- Saída:
  ```json
  {
    "status": "ok",
    "spoken": "Tela capturada (map, 1024x538).",
    "path": "C:\\SAGE\\modules\\pc-game-macro\\captures\\cap_20261121_093500_120_map.png",
    "width": 1024,
    "height": 538,
    "roi": "map",
    "roi_box": [0.05, 0.08, 0.9, 0.84],
    "overlay_grid": true,
    "grid_cols": 8,
    "grid_rows": 6,
    "frame_hash": "a1b2c3d4e5f60708",
    "capture_backend": "win32_gdi"
  }
  ```

### 3. `macro_execute_verified`
Executa uma lista de passos DirectInput com verificação TokenGate antes/depois e liberação garantida de teclas em `finally`.
- Passos suportados em `steps`:
  - `{"action": "key_tap", "key": "e", "hold_ms": 60}`
  - `{"action": "key_hold", "key": "m", "duration_ms": 750}`
  - `{"action": "key_down", "key": "w"}` / `{"action": "key_up", "key": "w"}`
  - `{"action": "key_combo", "keys": ["alt", "tab"], "hold_ms": 80}`
  - `{"action": "click_grid", "cell": "D3", "roi": "map", "button": "left", "clicks": 1}`
  - `{"action": "click_xy", "x": 0.5, "y": 0.5, "normalized": true, "button": "left"}`
  - `{"action": "mouse_hold", "button": "left", "duration_ms": 1200}`
  - `{"action": "mouse_move_abs", "x": 960, "y": 540}`
  - `{"action": "mouse_move_rel", "dx": 360, "dy": 0, "steps": 16, "duration_ms": 240}`
  - `{"action": "mouse_scroll", "delta": -3}`
  - `{"action": "type_text", "text": "Notepad", "interval_ms": 20}`
  - `{"action": "wait_ms", "ms": 500}`
  - `{"action": "verify_changed", "roi": "full", "threshold": 0.015}`

### 4. `macro_run_preset`
Executa qualquer preset listado por `macro_list_presets`, substituindo placeholders `{{param}}` com o objeto `params`.

### 5. `macro_save_preset` (Biblioteca Voyager)
Sempre que você descobrir e verificar uma nova sequência útil (ex.: abrir mapa de outro jogo, craftar item no Minecraft, rotina de interface no Windows), salve-a em `macros/` com `macro_save_preset` para executá-la no futuro com **0 planejamento**.

### 6. `macro_navigate_minimap`
Executa navegação local contínua por cor no minimapa (`cinematic_autopilot` para RDR2 ou `active_steer` para correção ativa de câmera 3D) com `tokens_used: 0`.

---

## Segurança e Kill-Switch de Emergência

- **Kill-Switch imediato**: se o usuário pressionar **`Pause`** ou **`F12`** a qualquer momento, o driver aborta imediatamente, libera todas as teclas/botões pressionados e retorna `"status": "aborted_kill_switch"`, `"killed_by_user": true`.
- **Nenhuma tecla presa**: toda execução roda dentro de `with DirectInputDriver()` + `finally: release_all_keys()`.
- Se `killed_by_user: true`, **pare imediatamente** e informe o usuário que a automação foi interrompida com segurança — não tente retomar sem novo pedido explícito.
