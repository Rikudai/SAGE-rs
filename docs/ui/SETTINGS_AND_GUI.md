# Interface Gráfica, Configurações e Runtime da UI (`app`)

Documentação técnica da interface gráfica nativa em egui/eframe do S.A.G.E., cobrindo a inicialização da janela, fiação assíncrona com o Tokio no `runtime.rs`, ciclo de renderização e componentes de chat no `ui.rs`, abas e mecanismo de salvamento com debounce no `settings.rs`, arquitetura modular de páginas (incluindo `usage.rs` e `modules_page.rs`), kit visual tátil do `theme.rs`, atalhos globais e ícone de bandeja do sistema.

---

## Quando mexer aqui / Onde editar

Tabela de roteamento para desenvolvedores localizarem rapidamente os arquivos e trechos exatos de código na camada de interface e aplicação:

| Necessidade / Funcionalidade | Arquivo Principal | Linhas Relevantes | O que fazer / Cuidados |
|---|---|---|---|
| Adicionar nova aba às Configurações | `app/src/settings.rs` | [settings.rs:7-15](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/settings.rs#L7-L15) | Incluir variante no enum `Tab`, registrar em `theme::segmented` ([L68](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/settings.rs#L68)) e no match do grid ([L100](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/settings.rs#L100)). |
| Adicionar novos campos/controles nas Configurações | `app/src/settings.rs` | [settings.rs:247-404](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/settings.rs#L247-L404) | Conectar campos de `self.draft` usando os helpers `check`, `text`, `secret`, `slider`, `combo`. |
| Ajustar debounce e persistência da UI | `app/src/settings.rs` | [settings.rs:120-177](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/settings.rs#L120-L177) | Lógica de auto-save: 0,5 s digitando, 0,15 s em cliques. Método `apply()` grava `config.json`. |
| Adicionar nova página na barra superior | `app/src/ui.rs` | [ui.rs:16-22](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L16-L22), [412-420](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L412-L420) | Incluir variante no enum `Page`, registrar no `theme::segmented` da `top_bar` e renderizar no match de `ui()` ([L1011](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L1011)). |
| Alterar fiação entre Cérebro, Hub e Ferramentas | `app/src/runtime.rs` | [runtime.rs:89-157](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/runtime.rs#L89-L157) | Construtor `Runtime::start`: monta `SwapHub`, `SwapTools`, `MemoryStore`, `PcToolbox` e `Brain`. |
| Ajustar recarregamento a quente (hot-reload) | `app/src/runtime.rs` | [runtime.rs:160-174](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/runtime.rs#L160-L174) | `Runtime::reload`: atualiza provedores, ferramentas e voz, enviando `Command::ReloadConfig`. |
| Modificar o Composer (campo de texto, Enter, colagem) | `app/src/ui.rs` | [ui.rs:599-730](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L599-L730) | `composer`: TextEdit multiline com anel animado de foco, atalhos Enter/Shift+Enter e botão PTT. |
| Alterar colagem de imagens (Ctrl+V) no chat | `app/src/ui.rs` | [ui.rs:358-386](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L358-L386) | `take_pasted_images`: captura `Event::PasteImage`, salva PNG em `data/attachments` e gera miniatura. |
| Alterar painel lateral expansível do cérebro | `app/src/ui.rs` | [ui.rs:732-777](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L732-L777), [874-960](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L874-L960) | `brain_panel`, `task_body` e `worker_body`: renderiza acordeões de tarefas, tokens e gates. |
| Customizar temas, paletas ou contraste WCAG | `app/src/theme.rs` | [theme.rs:44-84](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/theme.rs#L44-L84) | Paletas `DARK` e `LIGHT` (contraste conferido ≥ 4,5:1). |
| Ajustar animações táteis ou componentes visuais | `app/src/theme.rs` | [theme.rs:341-435](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/theme.rs#L341-L435) | `tactile`, `button`, `pill`, `segmented`, `switch`, `disclosure`. Animações de hover/press. |
| Modificar atalhos globais de teclado do Windows | `app/src/hotkeys.rs` | [hotkeys.rs:18-80](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/hotkeys.rs#L18-L80) | `parse` e `Hotkeys::register` usando `global_hotkey` (`ctrl+shift+space`, `alt+j`). |
| Ajustar comportamento da bandeja do sistema (tray) | `app/src/tray.rs` | [tray.rs:19-54](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/tray.rs#L19-L54) | `Tray::new`, menu de contexto (Abrir, Slime, Sair) e minimização ao fechar a janela. |
| Ajustar métricas de cota e consumo por modelo | `app/src/usage.rs` | [usage.rs:106-253](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/usage.rs#L106-L253), [303-360](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/usage.rs#L303-L360) | Leitura de `alethe-usage.json`, `data/quota.json` e `data/runs/*/report.json`. |

---

## 1. Inicialização da Janela Nativa (`main.rs`)

O arquivo [app/src/main.rs](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/main.rs) é o ponto de entrada da aplicação binária `sage.exe`:

### 1.1 Configuração de Janela e Viewport
Configurado via `egui::ViewportBuilder` e `eframe::NativeOptions` ([app/src/main.rs:51-66](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/main.rs#L51-L66)):
- Título: `"S.A.G.E."`.
- Tamanho padrão inicial: 1280x800 pixels; tamanho mínimo permitido: 560x420 pixels.
- **Abertura Maximizada**: Inicializa com `.with_maximized(true)` ([app/src/main.rs:56](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/main.rs#L56)), ocupando toda a área útil de trabalho do monitor sem sobrepor a barra de tarefas do Windows.
- Ícone nativo: Carregado de `assets/app_icon.png` via `load_icon()` ([app/src/main.rs:35-40](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/main.rs#L35-L40)), decodificado em buffer RGBA puro de 32 bits.

### 1.2 Sistema de Logs
Função `init_logging()` ([app/src/main.rs:16-33](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/main.rs#L16-L33)):
- Criação e rotação em `logs/sage.log` (`sage_core::paths::logs()`).
- Filtro padrão `EnvFilter`: `"info,wgpu=warn,eframe=warn,egui=warn"` para evitar sobrecarga de logs internos do renderizador gráfico.
- Saída formatada sem sequências ANSI para preservar legibilidade em editores de texto no Windows.

---

## 2. Núcleo de Execução da UI (`runtime.rs`)

O módulo [app/src/runtime.rs](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/runtime.rs) estabelece a ponte assíncrona entre o loop síncrono de renderização do egui e as tarefas assíncronas do Tokio.

### 2.1 Concorrência e Runtime Tokio
- O `Runtime::start(cfg)` ([app/src/runtime.rs:90-157](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/runtime.rs#L90-L157)) constrói uma instância de `tokio::runtime::Runtime` multi-thread com 4 threads trabalhadoras nomeadas `"sage-rt"`.
- O canal de comandos principal opera com buffer de 64 mensagens (`mpsc::channel::<Command>(64)`).
- O motor cognitivo `sage_brain::Brain` roda em uma tarefa dedicada (`rt.spawn(brain.run(rx))`).

### 2.2 Hot-Reloading de Modelos e Ferramentas
Para que alterações de chaves de API, modelos e permissões de ferramentas tenham efeito instantâneo sem necessitar reiniciar o executável, o sistema introduz duas structs de troca atômica:
1. **`SwapHub`** ([app/src/runtime.rs:16-37](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/runtime.rs#L16-L37)):
   - Envelopa `RwLock<Arc<dyn ModelHub>>`. O cérebro retém esse ponteiro compartilhado.
   - Ao invocar `Runtime::reload(&self, cfg: &Config)` ([app/src/runtime.rs:160-174](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/runtime.rs#L160-L174)), um novo `sage_providers::Hub` é construído com as credenciais atualizadas e substituído atomicamente no interior do lock.
2. **`SwapTools` e `SageTools`** ([app/src/runtime.rs:39-76](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/runtime.rs#L39-L76)):
   - Envelopa `RwLock<Arc<dyn Toolbox>>`. Agrega as ferramentas Win32 do PC (`PcToolbox`) com as ferramentas auxiliares (`extra`): memória (`MemoryTools`), catálogo de skills (`SkillTools`), atualizador (`UpdateTools`) e auto-edição de código (`SelfEdit`).
   - O reload reconstrói o `PcToolbox` com as novas flags de `enable_actions`, `enable_shell_tools` e `full_access`.

### 2.3 Rotinas Automáticas em Segundo Plano
- `startup_update` ([app/src/runtime.rs:219-259](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/runtime.rs#L219-L259)): Após 20 segundos da abertura da janela, verifica atualizações remotas no repositório GitHub sem travar a interface. Se configurado como `"auto"`, efetua download e compilação em segundo plano.
- `announce_updates` ([app/src/runtime.rs:264-276](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/runtime.rs#L264-L276)): Monitora `data/resultado_atualizacao.json` para anunciar em voz alta quando uma nova versão compilada entrou em vigor.
- `write_health` ([app/src/runtime.rs:306-309](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/runtime.rs#L306-L309)): Escreve `{ "pid": ..., "at": ... }` em `data/saude.json` no primeiro quadro renderizado, confirmando para scripts externos de reinício que a janela subiu com sucesso.

---

## 3. Janela Principal e Componentes (`ui.rs`)

O arquivo [app/src/ui.rs](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs) gerencia o estado da interface `SageApp` e implementa a trait `eframe::App` ([app/src/ui.rs:986-1035](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L986-L1035)).

### 3.1 Navegação por Páginas (`Page`)
O seletor da barra superior alterna entre quatro modos de visualização ([app/src/ui.rs:16-22](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L16-L22)):
- `Page::Chat`: Conversa em tempo real, composer de texto, painel de tarefas orquestradas e controle de áudio.
- `Page::Runs`: Histórico detalhado de relatórios de orquestrações gravados em `data/runs/`.
- `Page::Usage`: Monitoramento de cotas de APIs e consumo de tokens por modelo.
- `Page::Settings`: Painel de ajustes de configuração.

### 3.2 Barra Superior (`top_bar`)
Renderizada em painel superior fixo ([app/src/ui.rs:390-431](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L390-L431)):
- Ícone logo 32x32 com cantos arredondados.
- Título "S.A.G.E." e subtítulo "cérebro orquestrador".
- Controle segmentado tátil (`theme::segmented`) com as 4 páginas.
- Interruptor do Slime Desktop Pet (`theme::switch`), mostrando ou ocultando o avatar na tela.
- Crachá de status da aplicação (`theme::status_badge`) com ponto colorido e pulsação animada quando ocupado.

### 3.3 Página de Conversa e Balões de Mensagem (`chat_page`)
- Layout de leitura centralizado com largura confortável de até 1040 pixels ([app/src/ui.rs:460-480](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L460-L480)).
- Renderização Markdown via `CommonMarkViewer` com cache `md: CommonMarkCache` ([app/src/ui.rs:507](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L507), [531](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L531)).
- Diferenciação de balões (`bubble`, [app/src/ui.rs:494-536](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L494-L536)):
  - Mensagem do Usuário: Alinhada à direita, preenchimento com `p.user_bubble` e curvatura `nw: 18, ne: 6, sw: 18, se: 18`.
  - Mensagem do S.A.G.E.: Alinhada à esquerda com avatar do slime (30x30), fundo elevado `p.raised`, borda suave e sombra difusa.

### 3.4 Área de Digitação (`composer`)
Localizada em painel inferior fixo ([app/src/ui.rs:599-730](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L599-L730)):
- Caixa de texto `TextEdit::multiline` sem moldura tradicional, contida em cartão arredondado com raio `RADIUS_LG + 4` e anel de foco suavemente animado via interpolação de cores (`theme::mix(p.border, p.accent, f)`).
- **Regras de Teclado**: Pressionar `Enter` envia a mensagem; `Shift + Enter` insere nova linha ([app/src/ui.rs:691-695](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L691-L695)).
- **Botão de Microfone Push-to-Talk**: Botão tátil redondo à esquerda. Segurar o clique ativa `rt.ptt_down()` e soltar dispara `rt.ptt_up()`.
- **Colagem de Imagens (Ctrl+V)** (`take_pasted_images`, [app/src/ui.rs:358-386](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L358-L386)): Captura eventos `egui::Event::PasteImage`, salva arquivos PNG com timestamp em `data/attachments/` e exibe miniaturas acima do campo de texto com botão de descarte. As imagens são enviadas juntas no comando `Command::Ask`.
- **Confirmação de Segurança**: Quando o cérebro emite `SageEvent::ConfirmRequest`, um cartão com borda de aviso (`p.warn`) é fixado no topo do composer com botões "Pode seguir" e "Cancelar" ([app/src/ui.rs:601-621](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L601-L621)).

### 3.5 Painel Lateral do Cérebro (`brain_panel`)
Painel expansível e redimensionável à direita (largura padrão: 340 px, ajustável entre 270 px e 560 px) ([app/src/ui.rs:437-450](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L437-L450), [732-777](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L732-L777)):
- Apresenta as tarefas orquestradas em cartões acordeão (`theme::disclosure`).
- Exibe o playbook escolhido, justificativa (`why`), tempo decorrido e contagem de tokens/custo.
- Árvore de subagentes/workers: lista cada worker disparado com linha de conexão vertical ([app/src/ui.rs:913-916](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L913-L916)), modelo utilizado, status de execução, ferramentas invocadas com marcas de sucesso/falha (`✔` / `✖`) e vereditos de gates de qualidade.
- Raciocínio ao vivo (`live_box`, [app/src/ui.rs:861-871](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L861-L871)): Caixa monospace com rolagem que exibe os tokens de pensamento emitidos em tempo real pelo lead e pelos workers.

### 3.6 Notificações Flutuantes (Toasts)
Método `toasts` ([app/src/ui.rs:1041-1085](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L1041-L1085)):
- Renderizadas sobre a camada de primeiro plano (`egui::Order::Foreground`) ancoradas no canto superior direito.
- Temporização: Permanecem por 6 segundos (`TOAST_SECS`), com desvanecimento suave (fade out) nos últimos 600 ms.
- Fechamento interativo: Um clique sobre o toast o descarta imediatamente.

---

## 4. Página de Configurações e Salvamento com Debounce (`settings.rs`)

O arquivo [app/src/settings.rs](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/settings.rs) implementa o formulário de configurações e a edição ao vivo da persona.

### 4.1 Abas de Configuração (`Tab`)
O enum `Tab` ([app/src/settings.rs:7-15](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/settings.rs#L7-L15)) define os grupos temáticos:
```rust
// app/src/settings.rs:7-15
#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Geral,
    Voz,
    Modelos,
    Cerebro,
    Personalidade,
    Slime,
}
```
A seleção é feita via controle segmentado `theme::segmented(ui, "settings-tabs", &mut self.tab, ...)` ([app/src/settings.rs:64-76](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/settings.rs#L64-L76)).

### 4.2 Mecanismo de Salvamento Automático com Debounce
O sistema não exige que o usuário clique em um botão de "Salvar" para aplicar alterações. A edição ocorre em uma cópia de rascunho (`draft: Config`), com mecanismo inteligente de detecção de inatividade ([app/src/settings.rs:120-140](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/settings.rs#L120-L140)):
1. A função auxiliar `same(&self.draft, &self.applied)` ([app/src/settings.rs:407-409](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/settings.rs#L407-L409)) compara as árvores JSON de `draft` e `applied`.
2. Se houver divergência, o timestamp do início da alteração é registrado em `dirty_since`.
3. **Temporização por Contexto**:
   - Se o usuário está com foco em um campo de texto (`typing`), o sistema aguarda **0,5 segundos** sem novas teclas antes de persistir (`now - since >= 0.5`). Cada tecla pressionada reinicia o temporizador (`self.dirty_since = Some(now)`).
   - Se a alteração ocorreu por clique em interruptor, slider ou combobox, o salvamento ocorre após apenas **0,15 segundos**.
4. **Aplicação e Notificação**:
   - `SettingsPage::apply(&mut self) -> Option<Config>` ([app/src/settings.rs:162-177](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/settings.rs#L162-L177)) salva o arquivo atômico `config.json` via `draft.save()`, atualiza `applied` e devolve a nova `Config`.
   - `SageApp::ui` detecta o retorno e executa `self.apply_config(saved)` ([app/src/ui.rs:1028-1030](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L1028-L1030)), disparando o hot-reload da runtime.
5. **Reversão com Snapshot (Desfazer Alterações)**:
   - Ao abrir a página de configurações, `opened()` armazena o estado corrente em `baseline` ([app/src/settings.rs:52-55](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/settings.rs#L52-L55)).
   - O botão "Desfazer alterações" ([app/src/settings.rs:145-154](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/settings.rs#L145-L154)) restaura o `draft` para o `baseline`, gravando e aplicando imediatamente o estado anterior.

### 4.3 Editor de Personalidade Integrado
Na aba *Personalidade* ([app/src/settings.rs:179-245](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/settings.rs#L179-L245)):
- Carrega os blocos editáveis via `sage_core::persona::editable_blocks()`.
- Pílulas selecionáveis (`theme::pill`) para alternar entre os blocos (`Identidade`, `Como pensa`, `Escopos`, `Planejamento`, `Autonomia`, `Emoções`). Blocos com texto customizado exibem um marcador `•`.
- Área de edição monospace com contagem de caracteres em tempo real e botão para restaurar o texto padrão do bloco selecionado.
- Salvamento automático com debounce de 0,6 s gravando em `data/persona.json`.

---

## 5. Arquitetura Modular de Páginas e `modules_page.rs`

### 5.1 O Padrão de Componentização de Páginas
No S.A.G.E., a interface segue uma arquitetura modular onde cada página principal é desacoplada em sua própria estrutura encapsulada:
- `SettingsPage` em [app/src/settings.rs](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/settings.rs) gerencia o formulário de configuração e o editor de persona.
- `UsagePage` em [app/src/usage.rs](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/usage.rs) gerencia a visualização de cotas, limites de provedores e telemetria de consumo.
- `runs_page` em [app/src/ui.rs](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs) gerencia a listagem de relatórios Markdown de orquestrações.
- `PetView` no crate `sage-avatar` gerencia o viewport do slime na tela.

> [!NOTE]
> Em iterações conceituais da interface, páginas adicionais de módulos ou ferramentas (como `modules_page.rs`) foram unificadas no padrão modular demonstrado por `usage.rs` e `settings.rs`. Para adicionar novas páginas especializadas (ex.: gerenciamento de skills, marketplace de módulos ou inspeção de memória), deve-se seguir rigorosamente este mesmo contrato de página isolada.

### 5.2 O Módulo `usage.rs` (Exemplo de Página Modular)
O arquivo [app/src/usage.rs](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/usage.rs) exemplifica como construir uma página complexa e independente:
- Estruturas de dados próprias: `Window` (janelas de cota de 5h, semanal, mensal), `ProviderUsage` (detalhes por provedor) e `ModelUse` (tokens e custo por modelo nos últimos 30 dias).
- Leitura multi-fonte de dados (`load`, [app/src/usage.rs:106-194](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/usage.rs#L106-L194)):
  1. `%APPDATA%\Alethe\alethe-usage.json` (cotas de Claude, Codex e Antigravity lidas diretamente das CLIs).
  2. `data/quota.json` (histórico de limites HTTP 429 registrados pelo próprio S.A.G.E.).
  3. `data/runs/*/report.json` (análise agregada de chamadas, tokens e dólares gastos).
- Elementos gráficos exclusivos: Barras de progresso com hachura diagonal representando cota já consumida ([app/src/usage.rs:430-438](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/usage.rs#L430-L438)), preenchimento animado e traço vertical indicador de ritmo de consumo em relação ao tempo restante na janela.
- Leitura assíncrona sob demanda via botão "Ler cotas agora" disparando worker thread em segundo plano ([app/src/usage.rs:267-301](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/usage.rs#L267-L301)).

---

## 6. Sistema de Temas e Componentes Táteis (`theme.rs`)

O arquivo [app/src/theme.rs](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/theme.rs) estabelece a identidade visual e o comportamento tátil do S.A.G.E.

### 6.1 Paletas e Contraste WCAG 2.2
Duas paletas estritas garantem legibilidade profissional ([app/src/theme.rs:44-84](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/theme.rs#L44-L84)):
- `DARK`: Fundo `#0A0F16`, superfície `#111821`, destaque azul `#4DB2FF`, texto `#E8EEF6`.
- `LIGHT`: Fundo `#F3F6FA`, superfície `#FFFFFF`, destaque azul `#1466BD`, texto `#0F1B2A`.
- Todas as combinações de texto (`text`, `muted`) contra superfícies (`bg`, `surface`, `surface_hi`, `raised`) atendem ao critério de contraste mínimo de 4,5:1 exigido pelas diretrizes WCAG 2.2.

### 6.2 Tipografia de Alta Legibilidade
Fontes embutidas carregadas de `assets/fonts/` ([app/src/theme.rs:130-150](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/theme.rs#L130-L150)):
- **Proporcional**: *Atkinson Hyperlegible* (desenvolvida para máxima distinção entre caracteres como `I`, `l`, `1`, `O`, `0`).
- **Monoespaçada**: *JetBrains Mono* (usada em códigos, logs de raciocínio e IDs de execução).
- Família em negrito dedicada (`bold_family()`, [theme.rs:152-154](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/theme.rs#L152-L154)).

### 6.3 Microanimações e Comportamento Tátil
A struct `Tactile` e a função `tactile` ([app/src/theme.rs:341-353](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/theme.rs#L341-L353)) fornecem sensibilidade física aos componentes:
- **Hover**: Ao passar o cursor, o botão eleva-se suavemente em 1 pixel em 120 ms (`ui.ctx().animate_bool_with_time(..., 0.12)`), clareia o fundo e projeta uma sombra mais difusa.
- **Pressão (Click)**: Ao pressionar o botão, ele encolhe 1 pixel e desloca-se 1 pixel para baixo em 50 ms, dando a sensação real de compressão mecânica.
- **Anel de Foco (`focus_ring`)** ([app/src/theme.rs:356-361](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/theme.rs#L356-L361)): Foco por navegação de teclado renderiza anel externo na cor de destaque (`p.accent`).

### 6.4 Catálogo de Componentes Especiais
- `theme::segmented`: Seletor de abas estilizado em pílula única onde a opção selecionada ganha destaque e fundo contrastante.
- `theme::switch`: Interruptor deslizante animado para campos booleanos.
- `theme::disclosure`: Acordeão com cabeçalho expansível, chevron animado e crachá de status do item.
- `theme::icon_button`: Botão circular otimizado para ícones vetoriais nítidos desenhados pelo pintor (`theme::paint_icon`: Mic, Stop, Send, Refresh, PanelRight, Plus).
- `theme::typing_dots`: Três pontos saltitantes com defasagem de fase senoidal, indicando quando o assistente está pensando.

---

## 7. Atalhos Globais e Bandeja do Sistema (`hotkeys.rs`, `tray.rs`)

### 7.1 Atalhos de Teclado Globais (`hotkeys.rs`)
Baseado no crate `global_hotkey` ([app/src/hotkeys.rs:46-64](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/hotkeys.rs#L46-L64)):
- Parser robusto de combinações (`parse`, [app/src/hotkeys.rs:18-44](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/hotkeys.rs#L18-L44)): Aceita modificadores (`ctrl`, `shift`, `alt`, `win`) combinados com teclas alfanuméricas ou especiais (`space`, `enter`, `f1`..`f12`).
- Ações mapeadas (`HotkeyAction`, [app/src/hotkeys.rs:6-10](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/hotkeys.rs#L6-L10)):
  - `TalkDown` / `TalkUp`: Disparados ao pressionar e soltar o atalho de voz (padrão: `ctrl+shift+space`).
  - `TogglePanel`: Alterna a visibilidade da janela na tela (padrão: `alt+j`).

### 7.2 Ícone na Bandeja do Sistema (`tray.rs`)
Baseado no crate `tray_icon` ([app/src/tray.rs:19-54](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/tray.rs#L19-L54)):
- Menu de contexto: Opções "Abrir o S.A.G.E.", "Mostrar/esconder o slime" e "Sair".
- Duplo clique no ícone da bandeja restaura e foca a janela principal.
- **Minimizar ao Fechar**: Ao clicar no botão de fechar (X) da janela ([app/src/ui.rs:332-336](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/ui.rs#L332-L336)), o evento é cancelado (`CancelClose`) e a janela é apenas escondida (`Visible(false)`), continuando ativa em segundo plano na bandeja.

---

## 8. Tutorial Prático: Como Adicionar uma Nova Aba ou Controle nas Configurações

Guia passo a passo para criar e conectar novos controles nas Configurações do S.A.G.E.

### Cenário Exemplo: Adicionar a Aba "Segurança" com um Controle de Limite de Shell
Suponha que desejamos criar uma nova aba chamada **Segurança** para controlar o tempo limite de comandos (`shell_timeout_seconds`) e uma opção de confirmação estrita.

#### Passo 1: Atualizar o Enum `Tab` em `app/src/settings.rs`
Abra [app/src/settings.rs:7-15](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/settings.rs#L7-L15) e adicione a nova variante `Seguranca`:
```rust
#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Geral,
    Voz,
    Modelos,
    Cerebro,
    Personalidade,
    Slime,
    Seguranca, // Nova aba
}
```

#### Passo 2: Registrar no Seletor Segmentado e no Cabeçalho
No método `SettingsPage::ui` ([app/src/settings.rs:68-87](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/settings.rs#L68-L87)):
```rust
theme::segmented(
    ui,
    "settings-tabs",
    &mut self.tab,
    &[
        (Tab::Geral, "Geral"),
        (Tab::Voz, "Voz"),
        (Tab::Modelos, "Modelos e chaves"),
        (Tab::Cerebro, "Cérebro"),
        (Tab::Personalidade, "Personalidade"),
        (Tab::Slime, "Slime"),
        (Tab::Seguranca, "Segurança"), // Registro visual
    ],
);

let (title, desc) = match self.tab {
    // ...
    Tab::Seguranca => ("Segurança", "Políticas de execução de comandos e confirmações no sistema."),
};
```

#### Passo 3: Criar o Método Renderizador da Nova Aba
No bloco `impl SettingsPage` em [app/src/settings.rs](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/settings.rs):
```rust
fn seguranca(&mut self, ui: &mut egui::Ui) {
    let d = &mut self.draft;

    // Checkbox usando o helper check()
    check(ui, "Acesso total irrestrito", &mut d.full_access);

    // Controle numérico com slider ou drag value
    field_label(ui, "Timeout do Shell (segundos)");
    let mut timeout = d.shell_timeout_seconds.unwrap_or(60) as i64;
    if ui.add(egui::DragValue::new(&mut timeout).range(5..=600)).changed() {
        d.shell_timeout_seconds = Some(timeout as u64);
    }
    ui.end_row();
}
```

#### Passo 4: Conectar o Match do Grid de Configurações
Em [app/src/settings.rs:100-108](file:///C:/SAGE/.alethe/worktrees/skill-7336250b-doc-audio-ui-core/app/src/settings.rs#L100-L108):
```rust
egui::Grid::new("settings").num_columns(2).spacing([28.0, 14.0]).min_col_width(230.0).show(ui, |ui| {
    match self.tab {
        Tab::Geral => self.geral(ui),
        Tab::Voz => self.voz(ui),
        Tab::Modelos => self.modelos(ui),
        Tab::Cerebro => self.cerebro(ui),
        Tab::Personalidade => {}
        Tab::Slime => self.slime(ui),
        Tab::Seguranca => self.seguranca(ui), // Chamada do método
    }
});
```

#### Passo 5: Como o Salvamento e o Reload Acontecem Automaticamente
Não é necessário escrever nenhuma rotina de gravação ou envio de evento.
1. Assim que o usuário alterar o valor do timeout ou o checkbox, `self.draft` será modificado.
2. O método `SettingsPage::ui` detectará a diferença via `same(&self.draft, &self.applied)`.
3. Decorridos 0,15 s (ou 0,5 s se estiver digitando), `apply()` é invocado, gravando atomicamente em `config/config.json`.
4. `SageApp::ui` recebe a `Config` retornada por `self.settings.ui(ui)`, invocando `self.apply_config(saved)`.
5. O `Runtime::reload` é chamado, atualizando instantaneamente as instâncias de `PcToolbox` e emitindo `Command::ReloadConfig` para o cérebro em execução.
