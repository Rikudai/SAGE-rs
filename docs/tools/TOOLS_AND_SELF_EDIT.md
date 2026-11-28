# S.A.G.E. — Sistema de Ferramentas (Toolbox) e Pipeline de Auto-Edição (`sage_self_edit`)

Este documento descreve a arquitetura completa do sistema de ferramentas (`Toolbox`) e o pipeline de auto-modificação e construção de superpoderes do S.A.G.E. no Windows 11. O sistema é fundamentado em contratos no crate `sage-core`, composto no `app/src/runtime.rs` e implementado nos módulos de `crates/sage-tools`.

---

## 1. Roteamento: Quando mexer aqui / Onde editar

Antes de realizar alterações no código, consulte esta tabela de roteamento para localizar exatamente os arquivos responsáveis por cada comportamento do sistema de ferramentas e auto-edição:

| Cenário / Necessidade | Arquivo(s) a Editar | O que Fazer / Impacto |
| :--- | :--- | :--- |
| **Adicionar nova ferramenta Win32 / PC** (mouse, teclado, janelas, controle de apps) | [`crates/sage-tools/src/lib.rs`](file:///C:/SAGE/crates/sage-tools/src/lib.rs)<br>[`crates/sage-tools/src/win.rs`](file:///C:/SAGE/crates/sage-tools/src/win.rs) | Declarar `ToolSpec` em `all_specs()`, tratar permissões em `is_allowed()`, despachar em `dispatch()` ou `dispatch_win()` e implementar chamadas Win32 nativas. |
| **Alterar regras de segurança do PowerShell** (bloqueio de comandos catastróficos / guardados) | [`crates/sage-tools/src/safety.rs`](file:///C:/SAGE/crates/sage-tools/src/safety.rs) | Atualizar regexes em `CATASTROPHIC` (bloqueio incondicional de deleção de disco) ou `GUARDED` (bloqueados apenas se `full_access == false`). |
| **Ajustar limites e comportamento de arquivos** (leitura, escrita, busca, backups `.bak`) | [`crates/sage-tools/src/files.rs`](file:///C:/SAGE/crates/sage-tools/src/files.rs) | Modificar constantes `MAX_READ`, `MAX_WRITE`, `MAX_LIST`, pastas ignoradas em `SKIP_DIRS` ou lógica de substituição atômica com cópia de segurança. |
| **Modificar ferramentas ou armazenamento da memória** (`memory_*`) | [`crates/sage-tools/src/memory.rs`](file:///C:/SAGE/crates/sage-tools/src/memory.rs) | Modificar `MemoryTools` (specs/dispatch), algoritmo BM25 de `MemoryStore::search`, extração de fatos explícitos ou sanitização em `redact()`. |
| **Alterar descoberta e criação de skills** (`SKILL.md`) | [`crates/sage-tools/src/skills.rs`](file:///C:/SAGE/crates/sage-tools/src/skills.rs) | Modificar pastas de busca em `roots()`, validação em `SkillCatalog::create()` ou especificações em `SkillTools::specs_with()`. |
| **Alterar auto-atualização via GitHub** (`sage_update`, `sage_publish`) | [`crates/sage-tools/src/update.rs`](file:///C:/SAGE/crates/sage-tools/src/update.rs) | Ajustar lógica de `git pull --ff-only`, compilação/download do binário em `apply()`, detecção de vazamentos em `leaked_files()` ou renomeação do exe em `install_exe()`. |
| **Modificar pipeline de auto-edição isolada** (`sage_self_edit`) | [`crates/sage-tools/src/selfedit.rs`](file:///C:/SAGE/crates/sage-tools/src/selfedit.rs)<br>[`scripts/reiniciar-atualizado.ps1`](file:///C:/SAGE/scripts/reiniciar-atualizado.ps1) | Alterar passos do pipeline em `SelfEdit::run_job` (`copia`, `codigo`, `compilar`, `testes`, `aplicar`), prompt do agente, rodada de conserto ou script de hot-swap. |
| **Ajustar ferramentas de módulos ou motor construtor** (`module_*`) | [`crates/sage-tools/src/modules.rs`](file:///C:/SAGE/crates/sage-tools/src/modules.rs)<br>[`crates/sage-tools/src/module_builder.rs`](file:///C:/SAGE/crates/sage-tools/src/module_builder.rs) | Alterar ferramentas de gerenciamento de módulos, execução dinâmica via variáveis `SAGE_TOOL_ARGS`/`SAGE_MODULE_DIR` ou prompt de engenharia do `ModuleBuilder`. |
| **Modificar composição ou ordem de despacho de ferramentas** | [`app/src/runtime.rs`](file:///C:/SAGE/app/src/runtime.rs) | Alterar a montagem de `SageTools`, injeção no `SwapTools` ou despacho hierárquico em `SageTools::call()`. |

---

## 2. Contratos Fundamentais: O Trait `Toolbox` (`sage-core`)

Toda ferramenta invocável no S.A.G.E. obedece ao contrato formal definido em [`crates/sage-core/src/tools.rs`](file:///C:/SAGE/crates/sage-core/src/tools.rs#L8-L58):

```rust
// crates/sage-core/src/tools.rs:46-50
#[async_trait]
pub trait Toolbox: Send + Sync {
    fn specs(&self) -> Vec<ToolSpec>;
    async fn call(&self, name: &str, args: Value) -> ToolResult;
}
```

### 2.1. Estrutura `ToolSpec`
Definida em [`crates/sage-core/src/tools.rs:8-20`](file:///C:/SAGE/crates/sage-core/src/tools.rs#L8-L20), representa a declaração da ferramenta exportada para as LLMs (via prompt ou chamadas JSON):
- `name: String`: Identificador snake_case único (ex.: `"run_powershell"`, `"sage_self_edit"`).
- `description: String`: Explicação concisa em português (pt-BR) informando o que a ferramenta faz e quando deve ser usada.
- `args: serde_json::Value`: Esquema descritivo dos parâmetros esperados (ex.: `json!({"command": "string", "timeout": "int? segundos"})`).
- `mutates: bool`: Indica se a ferramenta altera estado do sistema (arquivos, processos, teclado/mouse). Workers somente leitura (`readOnly`) têm acesso restrito a ferramentas com `mutates == false`.
- `needs_confirmation: bool`: Define se a execução exige consentimento prévio do usuário na interface gráfica antes de rodar. Com `full_access = true` no [`crates/sage-core/src/config.rs`](file:///C:/SAGE/crates/sage-core/src/config.rs#L162-L163), este flag é sobrescrito para `false` em tempo de execução para garantir automação contínua.

### 2.2. Estrutura `ToolResult`
Definida em [`crates/sage-core/src/tools.rs:22-44`](file:///C:/SAGE/crates/sage-core/src/tools.rs#L22-L44), padroniza o retorno:
- `ok: bool`: `true` se a execução ocorreu com sucesso; `false` em caso de erro ou timeout.
- `spoken: String`: Frase curta e natural sintetizada por voz pelo S.A.G.E. (ex.: `"Comando executado."`).
- `details: String`: Conteúdo textual detalhado entregue ao cérebro e exibido no painel de chat (stdout, stderr, saídas completas).
- `data: serde_json::Value`: Objeto JSON estruturado para consumo programático por workers subsequentes.
- `image: Option<Vec<u8>>`: Bytes codificados em PNG quando a ferramenta captura a tela (ex.: `screenshot`).

---

## 3. Composição e Roteamento no Runtime (`app/src/runtime.rs`)

O S.A.G.E. adota uma arquitetura modular de caixas de ferramentas unificadas sob uma única interface. O componente responsável por essa junção é o `SageTools`, configurado em [`app/src/runtime.rs:39-62`](file:///C:/SAGE/app/src/runtime.rs#L39-L62).

```mermaid
flowchart TD
    LLM[Cérebro / Worker LLM] -->|call(name, args)| ST[SwapTools - RwLock]
    ST --> SageTools[SageTools Composite]
    SageTools --> Check{Ferramenta está em extra?}
    Check -->|Sim| Extra[Varre lista extra em ordem]
    Check -->|Não| PC[PcToolbox - Win32 / Shell]
    
    subgraph extra [Lista de Toolboxes Especializadas]
        MT[MemoryTools]
        SK[SkillTools]
        MOD[ModuleToolbox]
        UT[UpdateTools]
        SE[SelfEdit]
    end
    Extra --> extra
```

### 3.1. Estrutura `SageTools` e Despacho Hierárquico
A struct `SageTools` implementa `Toolbox` agregando o controle de baixo nível do PC (`pc: Arc<dyn Toolbox>`) com uma lista de extensões (`extra: Vec<Arc<dyn Toolbox>>`):
1. **`specs(&self)`** ([`app/src/runtime.rs:47-53`](file:///C:/SAGE/app/src/runtime.rs#L47-L53)): Concatena as especificações de `pc.specs()` com todas as ferramentas declaradas nos elementos de `self.extra`.
2. **`call(&self, name, args)`** ([`app/src/runtime.rs:54-61`](file:///C:/SAGE/app/src/runtime.rs#L54-L61)): Realiza o despacho em duas etapas:
   - Itera sobre cada toolbox presente em `self.extra`. Se a toolbox declarar a ferramenta em seus `specs()`, a chamada é imediatamente delegada a ela.
   - Caso nenhuma toolbox em `self.extra` reconheça o nome, a chamada é enviada como fallback para `self.pc.call(name, args)`.

### 3.2. Troca a Quente com `SwapTools`
Em [`app/src/runtime.rs:65-76`](file:///C:/SAGE/app/src/runtime.rs#L65-L76), `SwapTools` envolve `SageTools` em um `RwLock<Arc<dyn Toolbox>>`. Quando o usuário altera configurações na interface gráfica (por exemplo, ligando/desligando ferramentas de shell ou ações do PC), o método `Runtime::reload` ([`app/src/runtime.rs:199-213`](file:///C:/SAGE/app/src/runtime.rs#L199-L213)) instancia um novo `PcToolbox` e reconstrói o `SageTools` atômica e imediatamente, sem necessidade de reiniciar o processo.

### 3.3. Montagem das Toolboxes em `Runtime::start`
Em [`app/src/runtime.rs:100-129`](file:///C:/SAGE/app/src/runtime.rs#L100-L129), as 6 toolboxes são conectadas:
```rust
// app/src/runtime.rs:116-127
let extra: Vec<Arc<dyn Toolbox>> = vec![
    Arc::new(sage_tools::memory::MemoryTools(memory.clone())),
    Arc::new(sage_tools::skills::SkillTools(skills)),
    Arc::new(sage_tools::modules::ModuleToolbox::new(modules.clone(), module_builder.clone())),
    Arc::new(sage_tools::update::UpdateTools { root: sage_core::paths::root().to_path_buf() }),
    Arc::new(sage_tools::selfedit::SelfEdit::new(
        sage_core::paths::root().to_path_buf(),
        swap_hub.clone() as Arc<dyn ModelHub>,
        bus.clone(),
    )),
];
let pc: Arc<dyn Toolbox> = Arc::new(sage_tools::PcToolbox::new(&snapshot));
let swap_tools = Arc::new(SwapTools(RwLock::new(Arc::new(SageTools { pc, extra: extra.clone() }))));
```

---

## 4. Implementações de `Toolbox` no S.A.G.E.

O ecossistema é formado por 6 implementações de `Toolbox`:

### 4.1. `PcToolbox` (Controle do Computador via Win32 e Shell)
Arquivo: [`crates/sage-tools/src/lib.rs:58-285`](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L58-L285)

Gerencia a interação com o sistema operacional Windows 11.
- **Campos**: `enable_actions` (ações de UI/mouse/teclado), `enable_shell` (execução PowerShell), `shell_timeout` (tempo limite de 1 a 600 segundos, padrão 60s), `full_access` (acesso total sem confirmações).
- **Catálogo de Ferramentas (23 ferramentas)**:
  1. `run_powershell`: Executa scripts PowerShell com UTF-8 forçado ([`crates/sage-tools/src/lib.rs:365-405`](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L365-L405)).
  2. `open_app`: Abre aplicativos por apelido ou comando via `cmd /c start` ([`crates/sage-tools/src/lib.rs:419-432`](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L419-L432)). Apelidos mapeados em `APP_COMMANDS` ([linhas 26-50](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L26-L50)).
  3. `open_url`: Abre endereços HTTP/HTTPS no navegador padrão via `rundll32 url.dll,FileProtocolHandler` ([linhas 438-446](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L438-L446)).
  4. `move_mouse`: Move o cursor para coordenada (x, y) na tela ([linha 172](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L172)).
  5. `click`: Clica nas posições (x, y) com botões left, right ou middle ([linha 176](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L176)).
  6. `scroll`: Rola a roda do mouse ([linha 185](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L185)).
  7. `type_text`: Digita texto puro na janela ativa em foco ([linha 189](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L189)).
  8. `press_keys`: Envia atalhos como `ctrl+s`, `win+d`, `alt+f4` via Win32 Virtual Keys ([linhas 157-161](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L157-L161)).
  9. `list_windows`: Lista todas as janelas ativas visíveis com HWND, título e dimensões ([linha 196](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L196)).
  10. `focus_window`: Traz para o primeiro plano a janela cujo título case com a busca ([linha 209](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L209)).
  11. `minimize_all`: Minimiza todas as janelas via atalho Win+D ([linha 216](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L216)).
  12. `screenshot`: Captura a tela inteira em buffer RGBA e codifica em PNG ([linhas 217-228](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L217-L228)).
  13. `clipboard_get`: Lê texto bruto da área de transferência ([linha 229](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L229)).
  14. `clipboard_set`: Grava texto na área de transferência ([linha 237](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L237)).
  15. `file_read`: Lê arquivos de texto (até 400 KB) com expansão de `%VAR%` e `~` ([`crates/sage-tools/src/files.rs:97-110`](file:///C:/SAGE/crates/sage-tools/src/files.rs#L97-L110)).
  16. `file_write`: Grava arquivo de texto mantendo backup `.bak` automático ([`crates/sage-tools/src/files.rs:112-135`](file:///C:/SAGE/crates/sage-tools/src/files.rs#L112-L135)). Limite: 4 MB.
  17. `file_edit`: Substitui a primeira ocorrência de texto dentro do arquivo, com backup `.bak` ([`crates/sage-tools/src/files.rs:137-160`](file:///C:/SAGE/crates/sage-tools/src/files.rs#L137-L160)).
  18. `file_list`: Lista arquivos de uma pasta com filtros de curinga (`*`, `?`), ignorando pastas do sistema ([`crates/sage-tools/src/files.rs:162-197`](file:///C:/SAGE/crates/sage-tools/src/files.rs#L162-L197)). Limite: 200 itens.
  19. `file_search`: Varre arquivos por texto ou regex recursivamente ([`crates/sage-tools/src/files.rs:199-252`](file:///C:/SAGE/crates/sage-tools/src/files.rs#L199-L252)). Limite: 60 matches em até 4000 arquivos.
  20. `system_status`: Consulta uso de CPU, memória RAM e espaço em disco via `sysinfo` ([`crates/sage-tools/src/lib.rs:448-476`](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L448-L476)).
  21. `media_key`: Controla reprodução de mídia global (`play_pause`, `next`, `prev`, `volume_up`, `volume_down`, `mute`) ([linhas 152-156](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L152-L156)).
  22. `lock_pc`: Bloqueia o computador via Win32 `LockWorkStation` ([linha 241](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L241)).
  23. `power`: Desliga, reinicia, suspende ou cancela desligamento via `shutdown.exe` e `rundll32.exe` ([linhas 329-363](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L329-L363)).

- **Filtros de Segurança (`safety.rs`)**:
  Em [`crates/sage-tools/src/safety.rs:7-59`](file:///C:/SAGE/crates/sage-tools/src/safety.rs#L7-59), `blocked_reason(command, full_access)` intercepta comandos antes do PowerShell:
  - `CATASTROPHIC` (linhas 7-19): Sempre barrados, mesmo com `full_access = true`. Ex.: `format C:`, `diskpart`, `rm -rf /`, `rmdir /s /q C:\`, `cipher /w`, `clear-disk`, `remove-partition`.
  - `GUARDED` (linhas 22-37): Barrados apenas quando `full_access = false`. Ex.: `rmdir /s`, `del C:\`, `bcdedit`, `shutdown`, `reg delete`, `vssadmin delete`.

### 4.2. `ModuleToolbox` (Módulos e Superpoderes Dinâmicos)
Arquivo: [`crates/sage-tools/src/modules.rs:25-338`](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L25-L338)

Conecta o registro de módulos (`ModuleRegistry`) e o motor construtor (`ModuleBuilder`):
- **Ferramentas Fixas de Gerenciamento**:
  - `module_list`: Lista todos os módulos registrados (Core e Capability), status, versão e ferramentas ([linhas 35-70](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L35-L70)).
  - `module_read`: Lê o manifesto `MODULE.yaml`, manual `INSTRUCTIONS.md` e configuração `config.json` de um módulo ([linhas 72-104](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L72-L104)).
  - `module_toggle`: Ativa ou desativa um módulo em quente, gravando no disco e recarregando o registro ([linhas 106-125](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L106-L125)).
  - `module_reload`: Varre a pasta `modules/` e atualiza todos os módulos carregados ([linhas 127-134](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L127-L134)).
  - `module_build`: Aciona o `ModuleBuilder` com um agente CLI para gerar ou expandir capacidades ([linhas 136-142](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L136-L142)).
- **Ferramentas Dinâmicas de Módulos**:
  Para cada módulo habilitado em `registry.list()`, todas as ferramentas declaradas em `tools` são exportadas em `specs()` ([linhas 307-325](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L307-L325)) e executadas via `handle_dynamic_tool` ([linhas 144-254](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L144-L254)).

### 4.3. `SelfEdit` (Auto-Edição e Modificação Nativa)
Arquivo: [`crates/sage-tools/src/selfedit.rs:155-543`](file:///C:/SAGE/crates/sage-tools/src/selfedit.rs#L155-L543)

Responsável pelo pipeline autônomo de auto-edição do código Rust em worktrees isoladas:
- `sage_self_edit`: Cria uma cópia isolada (`git worktree`), aciona um agente de código, compila (`cargo build --release -p sage`), roda os testes (`cargo test --workspace`), executa rodada de conserto se falhar, faz merge fast-forward no `main`, exporta `sage.new.exe` e agenda o reinício seguro.
- `sage_rebuild_restart`: Recompila o código atual da raiz e reinicia diretamente.
- `sage_self_edit_apply`: Aplica manualmente uma atualização que permaneceu em `C:\SAGE-dev\<id>` (por exemplo, após testes reprovados quando o usuário ordena forçar).

### 4.4. `MemoryTools` (Memória Durável e Wiki Markdown)
Arquivo: [`crates/sage-tools/src/memory.rs:329-397`](file:///C:/SAGE/crates/sage-tools/src/memory.rs#L329-L397)

Implementa a persistência inspirada no *ai-memory*:
- **Ferramentas**:
  - `memory_save`: Armazena fato, preferência, decisão ou nota em `data/memory/wiki/<tipo>/<slug>.md` ([linhas 371-377](file:///C:/SAGE/crates/sage-tools/src/memory.rs#L371-L377)). Usa Jaccard >= 0.75 para atualizar páginas quase-duplicadas ([linhas 118-128](file:///C:/SAGE/crates/sage-tools/src/memory.rs#L118-L128)).
  - `memory_search`: Busca nas memórias via BM25 com bônus para fatos duráveis e frequência de uso ([linhas 378-389](file:///C:/SAGE/crates/sage-tools/src/memory.rs#L378-L389)).
  - `memory_forget`: Move uma página para `data/memory/archive/` sem exclusão destrutiva ([linhas 390-393](file:///C:/SAGE/crates/sage-tools/src/memory.rs#L390-L393)).
- **`MemoryHook`**: Implementa `recall` (injeta contexto no prompt) e `observe` (grava observações silenciosas em `data/memory/raw/AAAA-MM-DD.jsonl` e diário de sessão) ([linhas 308-324](file:///C:/SAGE/crates/sage-tools/src/memory.rs#L308-L324)).
- **Segurança**: Função `redact()` ([linhas 550-558](file:///C:/SAGE/crates/sage-tools/src/memory.rs#L550-L558)) remove chaves de API, senhas e tokens antes de gravar em disco.

### 4.5. `SkillTools` (Catálogo e Criação de Skills)
Arquivo: [`crates/sage-tools/src/skills.rs:212-331`](file:///C:/SAGE/crates/sage-tools/src/skills.rs#L212-L331)

Permite ao assistente carregar procedimentos operacionais e criar novas skills padronizadas:
- **Origens Varridas (`roots`)** ([linhas 29-42](file:///C:/SAGE/crates/sage-tools/src/skills.rs#L29-L42)): Varre `C:\SAGE\skills`, `~/.claude/skills`, `~/.gemini/antigravity/skills`, `~/.agents/skills` e `~/.codex/skills`.
- **Ferramentas**:
  - `skills_search`: Busca por palavras-chave em nome e descrição de todas as skills ([linhas 292-303](file:///C:/SAGE/crates/sage-tools/src/skills.rs#L292-L303)).
  - `skill_read`: Carrega o `SKILL.md` completo e a lista de arquivos da pasta da skill ([linhas 304-315](file:///C:/SAGE/crates/sage-tools/src/skills.rs#L304-L315)).
  - `skill_create`: Escreve uma nova skill em `C:\SAGE\skills\<nome>` (e replica opcionalmente para Claude e Antigravity), impedindo sobrescrita acidental ([linhas 316-325](file:///C:/SAGE/crates/sage-tools/src/skills.rs#L316-L325)).

### 4.6. `UpdateTools` (Atualização e Publicação no GitHub)
Arquivo: [`crates/sage-tools/src/update.rs:446-514`](file:///C:/SAGE/crates/sage-tools/src/update.rs#L446-L514)

Gerencia a sincronização do S.A.G.E. com o repositório oficial:
- `sage_update`: Executa `git fetch`, `git pull --ff-only`, compila localmente via `cargo build --release -p sage` (ou baixa binário pré-compilado do release `sage-latest` caso não haja toolchain Rust) e instala em `sage.exe` ([linhas 202-248](file:///C:/SAGE/crates/sage-tools/src/update.rs#L202-L248)). Em caso de falha de build, faz rollback atômico com `git reset --keep`.
- `sage_restart`: Agenda o reinício do processo após delay de 6 segundos ([linhas 499-502](file:///C:/SAGE/crates/sage-tools/src/update.rs#L499-L502)).
- `sage_publish`: Cria commit e faz push para o repositório remoto ([linhas 385-423](file:///C:/SAGE/crates/sage-tools/src/update.rs#L385-L423)). Executa `leaked_files()` ([linhas 366-383](file:///C:/SAGE/crates/sage-tools/src/update.rs#L366-L383)) conferindo linhas adicionadas no git diff contra segredos do `config/config.json`; aborta se detectar qualquer chave de API.

---

## 5. Pipeline de Auto-Edição (`sage_self_edit`) em Detalhes

O pipeline de auto-edição ([`crates/sage-tools/src/selfedit.rs`](file:///C:/SAGE/crates/sage-tools/src/selfedit.rs)) permite que o S.A.G.E. modifique seu próprio código Rust em tempo de execução com total isolamento e segurança, executando em segundo plano sem travar a interface de chat.

```mermaid
sequenceDiagram
    autonumber
    actor U as Usuário
    participant SE as SelfEdit (Toolbox)
    participant WT as Git Worktree (C:\SAGE-dev)
    participant AG as Agente CLI (Codex/Claude/Agy)
    participant CG as Cargo Build & Test
    participant SCR as reiniciar-atualizado.ps1
    participant SAGE as Novo sage.exe

    U->>SE: sage_self_edit(pedido: "...")
    SE-->>U: "Comecei a me atualizar (upd-xxx) numa cópia..."
    SE->>WT: 1. copia: git worktree add -b sage/upd-xxx
    SE->>AG: 2. codigo: AgentTask(mode: Write, dir: C:\SAGE-dev\upd-xxx)
    AG->>WT: Edita código Rust e cria testes
    AG-->>SE: Concluído (SUMMARY)
    
    loop Compilação e Testes (até 1 rodada de conserto)
        SE->>CG: 3. compilar: cargo build --release -p sage
        CG-->>SE: Status do Build
        opt Se build ok
            SE->>CG: 4. testes: cargo test --workspace
            CG-->>SE: TestTally (passed / failed)
        end
        opt Se falhar (fix_round == 0)
            SE->>AG: Conserto: prompt com error_digest
            AG->>WT: Corrige código
        end
    end

    SE->>SE: 5. aplicar: scan de leaks (leaked_files)
    SE->>WT: git commit -m "S.A.G.E. se atualizou: ..."
    SE->>WT: git merge --ff-only no main & git push
    SE->>SE: Copia target/release/sage.exe -> sage.new.exe
    SE->>SE: Grava data/atualizacao_pendente.json
    SE->>WT: Cleanup: worktree remove & branch delete
    SE->>SCR: launch_restart(-EsperarPid, -Novo sage.new.exe)
    SCR->>SCR: Espera processo antigo fechar
    SCR->>SCR: Rename sage.exe -> sage.old.exe
    SCR->>SCR: Move sage.new.exe -> sage.exe
    SCR->>SAGE: Inicia novo processo
    SAGE->>SAGE: write_health() -> data/saude.json
    SCR->>SCR: Confere saúde (timeout 90s)
    SCR->>SAGE: Grava data/resultado_atualizacao.json
    SAGE-->>U: "Estou atualizado e rodando a versão nova."
```

### 5.1. As 5 Etapas do Fluxo (`STEPS`)
Definidas em [`crates/sage-tools/src/selfedit.rs:30`](file:///C:/SAGE/crates/sage-tools/src/selfedit.rs#L30): `["copia", "codigo", "compilar", "testes", "aplicar"]`.

1. **`copia`** ([`crates/sage-tools/src/selfedit.rs:248-255`](file:///C:/SAGE/crates/sage-tools/src/selfedit.rs#L248-L255)):
   - Gera um ID único: `upd-YYYYMMDD-HHMMSS`.
   - Local da cópia: `C:\SAGE-dev\<id>` (obtido via `dev_root(&root)`, [linha 131](file:///C:/SAGE/crates/sage-tools/src/selfedit.rs#L131)).
   - Comando executado: `git worktree add -b sage/<id> <dir> HEAD`. A pasta `target` é compartilhada com o workspace principal para acelerar a compilação incremental.

2. **`codigo`** ([`crates/sage-tools/src/selfedit.rs:258-273`](file:///C:/SAGE/crates/sage-tools/src/selfedit.rs#L258-L273)):
   - Monta o brief com diretrizes rígidas ([linhas 135-152](file:///C:/SAGE/crates/sage-tools/src/selfedit.rs#L135-L152)): trabalhar apenas na pasta da cópia, não tocar em `config/config.json` ou `data/`, escrever testes, comentários em português do Brasil e finalizar com `SUMMARY:`.
   - Despacha via `SelfEdit::agent` ([linhas 193-227](file:///C:/SAGE/crates/sage-tools/src/selfedit.rs#L193-L227)): tenta agentes em ordem de preferência (`codex` -> `claude` -> `agy`). Se um agente bater em limite de cota (`FailureKind::RateLimited`), chaveia automaticamente para o próximo.
   - Confere se arquivos foram realmente modificados via `git status --porcelain`. Se nada mudou, aborta e limpa a worktree.

3. **`compilar`** ([`crates/sage-tools/src/selfedit.rs:276-280`](file:///C:/SAGE/crates/sage-tools/src/selfedit.rs#L276-L280)):
   - Executa `cargo build --release -p sage` na cópia através de `cargo(&dir, &target, ...)` ([linhas 81-104](file:///C:/SAGE/crates/sage-tools/src/selfedit.rs#L81-L104)).
   - No Windows GNU, injeta `C:\mingw64\bin` no `PATH` automaticamente via `cargo_env()`. Timeout: 30 minutos.

4. **`testes`** ([`crates/sage-tools/src/selfedit.rs:281-289`](file:///C:/SAGE/crates/sage-tools/src/selfedit.rs#L281-L289)):
   - Executa `cargo test --workspace` na cópia.
   - Faz o parse da saída com `TestTally::parse(&output)` ([linhas 44-64](file:///C:/SAGE/crates/sage-tools/src/selfedit.rs#L44-L64)), capturando contadores de `passed`, `failed` e lista de testes reprovados.
   - **Rodada de Conserto** ([linhas 290-311](file:///C:/SAGE/crates/sage-tools/src/selfedit.rs#L290-L311)): Se o build ou os testes falharem, o compilador extrai as mensagens relevantes através de `error_digest(&err_text, 6000)` ([linhas 107-128](file:///C:/SAGE/crates/sage-tools/src/selfedit.rs#L107-L128)) e aciona o agente de código em uma segunda rodada para consertar o erro antes de desistir.

5. **`aplicar`** ([`crates/sage-tools/src/selfedit.rs:336-383`](file:///C:/SAGE/crates/sage-tools/src/selfedit.rs#L336-L383)):
   - **Leak-Scan**: Extrai segredos configurados com `update::configured_secrets(root)` e inspeciona o `git diff --cached` da cópia com `update::leaked_files()`. Se encontrar indícios de chaves de API, cancela a operação imediatamente.
   - **Commit**: Realiza `git commit -m "S.A.G.E. se atualizou: ... Co-Authored-By: S.A.G.E. <sage@localhost>"`.
   - **Merge**: Executa `git merge --ff-only sage/<id>` na raiz do repositório principal. Se o `main` tiver avançado, aborta para evitar conflitos sujos.
   - **Push**: Tenta enviar para o GitHub (`git push`).
   - **Staging**: Copia o binário recém-construído `target/release/sage.exe` para `sage.new.exe` na raiz do projeto.
   - **Metadados**: Grava `data/atualizacao_pendente.json` com ID, resumo, contagem de testes e hash do commit.
   - **Limpeza**: Remove a worktree e deleta o branch local temporário via `cleanup(&dir, &branch)` ([linhas 385-389](file:///C:/SAGE/crates/sage-tools/src/selfedit.rs#L385-L389)).
   - **Reinício**: Dispara `launch_restart()` ([linhas 429-453](file:///C:/SAGE/crates/sage-tools/src/selfedit.rs#L429-L453)).

### 5.2. O Script de Reinício Seguro (`scripts/reiniciar-atualizado.ps1`)
O script PowerShell roda de forma totalmente desacoplada do processo do executável:
1. Recebe `-EsperarPid <PID>` do processo atual do S.A.G.E. e aguarda seu encerramento completo.
2. Faz o backup do executável em execução: renomeia `sage.exe` para `sage.old.exe` (no Windows, executáveis abertos não podem ser sobrescritos, mas podem ser renomeados).
3. Move `sage.new.exe` para `sage.exe`.
4. Spawna o novo processo `sage.exe` com o argumento `--depois-de-reiniciar`.
5. **Verificação de Saúde (Health Check)**: O novo executável chama `write_health()` em [`app/src/runtime.rs:306-309`](file:///C:/SAGE/app/src/runtime.rs#L306-L309) logo no primeiro frame de inicialização, gerando `data/saude.json` com o novo PID e timestamp.
6. **Mecanismo de Reversão Automática (Rollback)**:
   - Se o novo executável travar, entrar em pânico ou não gerar `data/saude.json` em até 90 segundos, o script mata o processo com falha, restaura `sage.old.exe` de volta para `sage.exe` e reinicia a versão antiga estável.
   - O resultado final (`atualizado`, `revertido` ou `falhou_build`) é gravado em `data/resultado_atualizacao.json`.
7. **Anúncio no Chat**: A rotina `announce_updates` em [`app/src/runtime.rs:264-276`](file:///C:/SAGE/app/src/runtime.rs#L264-L276) monitora esse arquivo e emite o evento `SageEvent::Reply`, fazendo com que a voz do S.A.G.E. confirme: *"Estou atualizado e rodando a versão nova."*

---

## 6. O Motor Construtor de Módulos (`module_build`)

Implementado em [`crates/sage-tools/src/module_builder.rs:20-297`](file:///C:/SAGE/crates/sage-tools/src/module_builder.rs#L20-L297), o `ModuleBuilder` é especializado em criar ou evoluir superpoderes declarativos sem exigir recompilação do núcleo Rust, utilizando agentes inteligentes.

### 6.1. Fluxo de Execução do `build`
1. **Validação e Parâmetros**: Recebe `name` (ou gera slug automaticamente via `slugify(goal)` em [linha 299](file:///C:/SAGE/crates/sage-tools/src/module_builder.rs#L299)), `goal` (objetivo funcional) e `scope` (`"module"` para extensão hot-reload ou `"native"` para código Rust nativo).
2. **Seleção de Agente CLI**: Consulta `self.hub.agent(p)` priorizando `claude` -> `codex` -> `agy` ([linhas 49-63](file:///C:/SAGE/crates/sage-tools/src/module_builder.rs#L49-L63)).
3. **Eventos no `EventBus`**:
   - Emite `SageEvent::PlanReady` com o playbook `"module-builder"` ([linhas 79-89](file:///C:/SAGE/crates/sage-tools/src/module_builder.rs#L79-L89)).
   - Emite `SageEvent::WorkerStart` identificando o worker (ex.: `"claude-builder"`, `Tier::Strong`) ([linhas 91-98](file:///C:/SAGE/crates/sage-tools/src/module_builder.rs#L91-L98)).
4. **Prompt de Engenharia Estruturado**:
   Gerado por `build_engineering_prompt` ([linhas 214-295](file:///C:/SAGE/crates/sage-tools/src/module_builder.rs#L214-L295)), instrui o agente sobre:
   - Acesso total ao PC e internet para pesquisa de documentação Win32, WinRT e PowerShell.
   - Uso do orquestrador Alethe em `C:\Users\Rikudai\.gemini\config\skills\alethe\scripts\orchestrate.py` caso o módulo se beneficie de sub-workers paralelos.
   - Estrutura obrigatória: `MODULE.yaml`, `INSTRUCTIONS.md`, `config.json` e pasta `scripts/`.
   - Contrato de execução: variáveis de ambiente `SAGE_TOOL_ARGS` e `SAGE_MODULE_DIR`.
5. **Streaming em Tempo Real**: `DeltaSink` ([linhas 112-118](file:///C:/SAGE/crates/sage-tools/src/module_builder.rs#L112-L118)) transmite os pensamentos e ações do agente diretamente para a interface gráfica (`SageEvent::Stream`).
6. **Verificação Concreta no Disco (Anti-Alucinação)**:
   - Em [`linhas 158-189`](file:///C:/SAGE/crates/sage-tools/src/module_builder.rs#L158-L189), o construtor recarrega o registro com `self.registry.reload()`.
   - Checa se o arquivo `MODULE.yaml` existe fisicamente em `modules/<id>/MODULE.yaml`. Se o agente alegar sucesso mas não tiver gerado o manifesto em disco, a operação retorna erro real.
   - Coleta a lista de arquivos criados com seus tamanhos em bytes para comprovação objetiva no relatório de retorno.

---

## 7. Guia Passo a Passo: Como Adicionar uma Nova Ferramenta com Segurança

Para expandir o S.A.G.E. adicionando uma nova ferramenta nativa no `PcToolbox`, siga rigorosamente o procedimento abaixo:

### Passo 1: Definir o Contrato da Ferramenta
No arquivo [`crates/sage-tools/src/lib.rs`](file:///C:/SAGE/crates/sage-tools/src/lib.rs), adicione a definição do `ToolSpec` dentro de `PcToolbox::all_specs()` ([linhas 75-108](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L75-L108)):
```rust
s(
    "meu_comando_seguro",
    "Descrição em português do que a ferramenta realiza e quando acioná-la.",
    json!({"parametro_obrigatorio": "string", "opcional": "int?"}),
    true,  // mutates: true se altera estado do sistema; false se é somente leitura
    false  // needs_confirmation: true se requer confirmação na UI quando full_access == false
),
```

### Passo 2: Configurar Regras de Liberação
No método `PcToolbox::is_allowed` ([`crates/sage-tools/src/lib.rs:110-117`](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L110-L117)):
- Se for puramente de consulta e leitura, inclua o nome na lista de ferramentas liberadas incondicionalmente.
- Se realizar mutações no sistema, mantenha sob a guarda de `self.enable_actions`.

### Passo 3: Implementar a Execução e Segurança
Se a ferramenta executar comandos de terminal ou scripts, adicione validação de sanitização contra caracteres de injeção em [`crates/sage-tools/src/lib.rs:407-410`](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L407-L410) (`safe_for_cmd`) ou cheque se o comando viola regras de segurança destrutivas em [`crates/sage-tools/src/safety.rs`](file:///C:/SAGE/crates/sage-tools/src/safety.rs).

Se envolver chamadas Win32 bloqueantes (GUI, mouse, janelas, clipboard), nunca execute na thread assíncrona do Tokio; utilize sempre `blocking_win` ou `blocking` ([`crates/sage-tools/src/lib.rs:287-303`](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L287-L303)):
```rust
// Exemplo no dispatch em crates/sage-tools/src/lib.rs
"meu_comando_seguro" => {
    let p = req_str(a, "parametro_obrigatorio")?;
    Ok(blocking(move || minha_funcao_nativa(&p)).await)
}
```

### Passo 4: Retornar Saída Padronizada
Construa sempre um `ToolResult::ok(spoken, details)` com mensagem falada amigável e detalhes estruturados em `r.data`. Em caso de falha de validação de argumentos, retorne `ToolResult::err(...)`.

### Passo 5: Testes Automatizados
Escreva testes unitários no módulo `tests` ([`crates/sage-tools/src/lib.rs:479-543`](file:///C:/SAGE/crates/sage-tools/src/lib.rs#L479-L543)) garantindo que:
- Argumentos faltantes retornem erro.
- Ferramenta desconhecida devolva `ok == false`.
- Flags de permissão (`enable_actions`, `full_access`) sejam rigorosamente respeitadas.
Execute a validação com:
```bash
cargo test -p sage-tools
```
