# S.A.G.E. — Sistema de Módulos, Extensões e Superpoderes (`ModuleRegistry`)

Este documento especifica a arquitetura e o funcionamento técnico do sistema de módulos do S.A.G.E. no Windows 11. O sistema é responsável por desacoplar os subsistemas fundamentais do assistente (**Core**) de extensões dinâmicas criadas em tempo de execução (**Capability**), permitindo hot-reload de ferramentas sem recompilação e fusão automática de configurações.

---

## 1. Roteamento: Quando mexer aqui / Onde editar

Antes de realizar alterações no sistema de módulos, consulte a tabela abaixo para localizar o ponto exato de intervenção:

| Cenário / Necessidade | Arquivo(s) a Editar | O que Fazer / Impacto |
| :--- | :--- | :--- |
| **Criar ou estender um superpoder via hot-reload** (sem mexer em Rust) | `modules/<id>/MODULE.yaml`<br>`modules/<id>/INSTRUCTIONS.md`<br>`modules/<id>/scripts/*` | Criar nova pasta em `modules/` com manifesto, documentação de instruções e scripts operacionais (.ps1, .py, .cmd). |
| **Alterar schema do manifesto de módulos ou tipos** | [`crates/sage-core/src/modules.rs`](file:///C:/SAGE/crates/sage-core/src/modules.rs) | Modificar structs `ModuleManifest`, `ModuleToolSpec`, enum `ModuleKind` ou valores default de serialização Serde. |
| **Modificar descoberta, parsing ou ordenação de módulos** | [`crates/sage-core/src/modules.rs`](file:///C:/SAGE/crates/sage-core/src/modules.rs) | Alterar a função `scan()` ([linhas 91-156](file:///C:/SAGE/crates/sage-core/src/modules.rs#L91-L156)) para suportar novos formatos de arquivos ou critérios de prioridade. |
| **Ajustar fusão de configurações de módulos Core no `Config`** | [`crates/sage-core/src/modules.rs`](file:///C:/SAGE/crates/sage-core/src/modules.rs) | Ajustar a função `apply_to_config()` ([linhas 318-344](file:///C:/SAGE/crates/sage-core/src/modules.rs#L318-L344)) ou o algoritmo recursivo `merge_json()` ([linhas 158-173](file:///C:/SAGE/crates/sage-core/src/modules.rs#L158-L173)). |
| **Alterar como os módulos são catalogados no prompt da LLM** | [`crates/sage-core/src/modules.rs`](file:///C:/SAGE/crates/sage-core/src/modules.rs) | Modificar `catalog_prompt()` ([linhas 346-407](file:///C:/SAGE/crates/sage-core/src/modules.rs#L346-L407)) para formatar triggers, descrições e lista de ferramentas ativas. |
| **Modificar execução dinâmica de ferramentas de módulos** (shells, timeouts, variáveis) | [`crates/sage-tools/src/modules.rs`](file:///C:/SAGE/crates/sage-tools/src/modules.rs) | Ajustar `handle_dynamic_tool()` ([linhas 144-254](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L144-L254)), passagem de `SAGE_TOOL_ARGS`, `SAGE_MODULE_DIR` ou captura de saída. |
| **Ajustar ferramentas de controle de módulos** (`module_list`, `module_read`, `module_toggle`, etc.) | [`crates/sage-tools/src/modules.rs`](file:///C:/SAGE/crates/sage-tools/src/modules.rs) | Alterar handlers `handle_list`, `handle_read`, `handle_toggle` ou `handle_reload` em `ModuleToolbox`. |
| **Modificar o motor de criação autônoma de módulos por IA** | [`crates/sage-tools/src/module_builder.rs`](file:///C:/SAGE/crates/sage-tools/src/module_builder.rs) | Alterar `ModuleBuilder::build()`, prompt de engenharia em `build_engineering_prompt()` ou integração com Alethe. |
| **Alterar a inicialização do registro e sincronização no app** | [`app/src/runtime.rs`](file:///C:/SAGE/app/src/runtime.rs) | Modificar `Runtime::start()` ([linhas 100-105](file:///C:/SAGE/app/src/runtime.rs#L100-L105)) ou os comandos de reload de módulos no cérebro. |

---

## 2. Visão Geral e Arquitetura do Sistema de Módulos

O S.A.G.E. adota uma arquitetura declarativa de módulos baseada em pastas autônomas localizadas em `paths::modules()` (tipicamente `C:\SAGE\modules\<id>\`). 

```mermaid
flowchart TD
    subgraph Disco ["Estrutura em Disco (C:\SAGE\modules\)"]
        CoreMods["Módulos Core<br>(ui, voice, listening, avatar, brain)"]
        CapMods["Módulos Capability<br>(media-now-playing, automações...)"]
    end

    subgraph CoreEngine ["sage-core (crates/sage-core/src/modules.rs)"]
        MR[ModuleRegistry - RwLock]
        Scan[scan: MODULE.yaml + INSTRUCTIONS.md + config.json]
        ApplyConfig[apply_to_config: funde config.json no Config global]
        PromptCat[catalog_prompt: injeta capacidades ativas na LLM]
    end

    subgraph ToolsEngine ["sage-tools (crates/sage-tools/src/modules.rs)"]
        MTB[ModuleToolbox]
        FixedTools["Ferramentas Fixas:<br>module_list, module_read, module_toggle,<br>module_reload, module_build"]
        DynTools["Ferramentas Dinâmicas:<br>Exportadas dos MODULE.yaml ativos"]
        Runner["handle_dynamic_tool:<br>SAGE_TOOL_ARGS + SAGE_MODULE_DIR<br>(PowerShell, Python, CMD)"]
    end

    Disco --> Scan --> MR
    MR --> ApplyConfig
    MR --> PromptCat
    MR --> MTB
    MTB --> FixedTools
    MTB --> DynTools
    DynTools --> Runner
    Runner -->|Execução em subprocesso isolado| Disco
```

### 2.1. Princípios Arquiteturais
1. **Zero Downtime (Hot-Reload)**: Módulos podem ser criados, atualizados, ativados ou desativados em tempo de execução sem reiniciar o executável `sage.exe`.
2. **Isolamento de Processos**: Ferramentas declaradas por módulos rodam em subprocessos independentes com limites de tempo (`timeout_secs`), diretório de trabalho isolado e passagem de parâmetros via variáveis de ambiente, prevenindo que um erro em um script derrube o runtime principal.
3. **Dualidade Estrutural**:
   - **`Core`**: Documenta e parametriza os subsistemas nativos em Rust (`ui`, `voice`, `listening`, `avatar`, `brain`). Seu arquivo `config.json` alimenta diretamente as opções do assistente via `apply_to_config()`.
   - **`Capability`**: Extensões de superpoderes externos que operam por meio de scripts (PowerShell, Python ou Batch) e APIs do sistema operacional.

---

## 3. `ModuleRegistry`: O Registro Central (`sage-core`)

Implementado em [`crates/sage-core/src/modules.rs:86-408`](file:///C:/SAGE/crates/sage-core/src/modules.rs#L86-L408), o `ModuleRegistry` gerencia o ciclo de vida e a memória dos módulos carregados.

### 3.1. Estrutura Interna
```rust
// crates/sage-core/src/modules.rs:86-89
pub struct ModuleRegistry {
    root: PathBuf,
    inner: RwLock<Vec<LoadedModule>>,
}
```
A lista de módulos carregados (`LoadedModule`) é protegida por um `RwLock` para permitir leituras concorrentes ultrarrápidas pelo cérebro e workers, permitindo atualizações atômicas no reload.

### 3.2. Estrutura `LoadedModule`
Definida em [`crates/sage-core/src/modules.rs:78-85`](file:///C:/SAGE/crates/sage-core/src/modules.rs#L78-L85):
- `manifest: ModuleManifest`: Dados estruturados lidos do arquivo de manifesto.
- `dir: PathBuf`: Caminho absoluto do diretório do módulo.
- `instructions: String`: Conteúdo textual lido do manual `INSTRUCTIONS.md`.
- `config: serde_json::Value`: Dados de configuração lidos de `config.json`.

### 3.3. Algoritmo de Varredura e Ordenação (`scan`)
A função `scan()` ([`crates/sage-core/src/modules.rs:91-156`](file:///C:/SAGE/crates/sage-core/src/modules.rs#L91-L156)) percorre todas as subpastas da raiz de módulos:
1. **Resolução de Manifesto**: Busca por ordem de precedência: `MODULE.yaml` -> `MODULE.yml` -> `MODULE.json`.
2. **Carregamento de Instruções**: Lê o arquivo indicado por `manifest.instructions_file` ou o padrão `"INSTRUCTIONS.md"`.
3. **Carregamento de Configurações**: Lê o arquivo indicado por `manifest.config_file` ou o padrão `"config.json"`.
4. **Ordenação Determinística** ([linhas 143-154](file:///C:/SAGE/crates/sage-core/src/modules.rs#L143-L154)):
   - Módulos `Core` têm prioridade absoluta (`kind_a = 0` vs `kind_b = 1`), aparecendo sempre no topo.
   - O desempate entre módulos do mesmo tipo é feito pela ordem alfabética do `id`.

### 3.4. Métodos da API Pública
- `open(root)` ([linhas 175-182](file:///C:/SAGE/crates/sage-core/src/modules.rs#L175-L182)): Abre o registro varrendo a pasta informada.
- `reload(&self)` ([linhas 188-193](file:///C:/SAGE/crates/sage-core/src/modules.rs#L188-L193)): Reexecuta o scan e atualiza atômica e silenciosamente o `inner: RwLock`.
- `list(&self) -> Vec<LoadedModule>` ([linhas 195-200](file:///C:/SAGE/crates/sage-core/src/modules.rs#L195-L200)): Devolve clone da lista de módulos.
- `get(&self, id: &str) -> Option<LoadedModule>` ([linhas 202-209](file:///C:/SAGE/crates/sage-core/src/modules.rs#L202-L209)): Busca módulo por ID exato.
- `subsystem(&self, name: &str) -> Option<LoadedModule>` ([linhas 211-222](file:///C:/SAGE/crates/sage-core/src/modules.rs#L211-L222)): Localiza módulo Core associado ao subsistema (`voice`, `ui`, etc.).
- `set_enabled(&self, id: &str, enabled: bool)` ([linhas 224-275](file:///C:/SAGE/crates/sage-core/src/modules.rs#L224-L275)): Altera o campo `enabled` no arquivo físico de manifesto (`.yaml` ou `.json`) no disco e dispara o reload imediato.
- `save_instructions(&self, id: &str, content: &str)` ([linhas 276-294](file:///C:/SAGE/crates/sage-core/src/modules.rs#L276-L294)): Grava conteúdo atualizado em `INSTRUCTIONS.md`.
- `save_config(&self, id: &str, content: &str)` ([linhas 296-316](file:///C:/SAGE/crates/sage-core/src/modules.rs#L296-L316)): Valida a sintaxe JSON e salva em `config.json`.
- `apply_to_config(&self, cfg: &mut Config)` ([linhas 318-344](file:///C:/SAGE/crates/sage-core/src/modules.rs#L318-L344)): Mescla configurações Core sobre o objeto `Config` global.
- `catalog_prompt(&self) -> String` ([linhas 346-407](file:///C:/SAGE/crates/sage-core/src/modules.rs#L346-L407)): Monta o catálogo formatado para injeção no prompt das LLMs.

---

## 4. Esquema do Manifesto (`ModuleManifest` / `MODULE.yaml`)

O manifesto `MODULE.yaml` é a declaração formal de identidade, capacidades e ferramentas de um módulo.

### 4.1. Structs no Código Rust
Definidas em [`crates/sage-core/src/modules.rs:32-76`](file:///C:/SAGE/crates/sage-core/src/modules.rs#L32-L76):

```rust
// crates/sage-core/src/modules.rs:53-76
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleManifest {
    pub id: String,
    pub name: String,
    #[serde(default = "default_version")] // "0.1.0"
    pub version: String,
    #[serde(default = "default_kind")]    // ModuleKind::Capability
    pub kind: ModuleKind,
    #[serde(default)]
    pub subsystem: Option<String>,
    #[serde(default = "default_true")]    // true
    pub enabled: bool,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub triggers: Vec<String>,
    #[serde(default)]
    pub tools: Vec<ModuleToolSpec>,
    #[serde(default)]
    pub config_file: Option<String>,
    #[serde(default)]
    pub instructions_file: Option<String>,
    #[serde(default)]
    pub code_paths: Vec<String>,
}

// crates/sage-core/src/modules.rs:40-50
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleToolSpec {
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub parameters: serde_json::Value,
    pub command: String,
    #[serde(default = "default_shell")]   // "powershell"
    pub shell: String,
    #[serde(default = "default_timeout")] // 30
    pub timeout_secs: u64,
}
```

### 4.2. Especificação dos Campos do `MODULE.yaml`

| Campo | Tipo | Obrigatório | Descrição / Padrão |
| :--- | :--- | :---: | :--- |
| `id` | string | Sim | Identificador kebab-case único da pasta e do módulo (ex.: `media-now-playing`). |
| `name` | string | Sim | Nome legível para humanos e exibição na interface (ex.: `Mídia em Reprodução`). |
| `version` | string | Não | Versão semântica do módulo. Padrão: `"0.1.0"`. |
| `kind` | string | Não | Tipo do módulo: `core` ou `capability`. Padrão: `"capability"`. |
| `subsystem` | string | Não | Identificador do subsistema Core associado (`ui`, `voice`, `listening`, `avatar`, `brain`). |
| `enabled` | bool | Não | Define se o módulo e suas ferramentas estão ativas. Padrão: `true`. |
| `description`| string | Não | Resumo do propósito e momento ideal de ativação. |
| `triggers` | list | Não | Termos, palavras-chave e intenções do usuário que disparam o módulo no cérebro. |
| `tools` | list | Não | Vetor de ferramentas executáveis exportadas pelo módulo. |
| `tools[].name` | string | Sim | Nome snake_case único da ferramenta exportada (ex.: `media_now_playing`). |
| `tools[].description` | string | Sim | Linha explicativa em pt-BR instruindo a LLM sobre o resultado da ferramenta. |
| `tools[].parameters` | object | Não | Esquema JSON dos parâmetros aceitos pela ferramenta. |
| `tools[].command` | string | Sim | Comando ou script a executar (ex.: `powershell.exe -File get_media.ps1`). |
| `tools[].shell` | string | Não | Ambiente de execução: `powershell`, `cmd` ou `python`. Padrão: `"powershell"`. |
| `tools[].timeout_secs` | int | Não | Limite de tempo em segundos para a execução. Padrão: `30`. |
| `config_file` | string | Não | Nome customizado do arquivo de config JSON. Padrão: `"config.json"`. |
| `instructions_file` | string | Não | Nome customizado do arquivo de instruções. Padrão: `"INSTRUCTIONS.md"`. |
| `code_paths` | list | Não | Lista de arquivos de código-fonte Rust nativos mapeados pelo módulo Core. |

---

## 5. `ModuleKind`: `Core` vs `Capability`

O enum `ModuleKind` ([`crates/sage-core/src/modules.rs:32-37`](file:///C:/SAGE/crates/sage-core/src/modules.rs#L32-L37)) estabelece uma divisão nítida no ecossistema do assistente:

```rust
// crates/sage-core/src/modules.rs:32-37
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModuleKind {
    Core,
    Capability,
}
```

### 5.1. Comparativo Técnico

| Característica | `ModuleKind::Core` | `ModuleKind::Capability` |
| :--- | :--- | :--- |
| **Objetivo Primário** | Representar e parametrizar subsistemas vitais nativos do S.A.G.E. | Adicionar superpoderes, novas ferramentas e integrações externas. |
| **Acoplamento com Rust** | Alto: Mapeia código nativo nos crates via `code_paths`. | Nulo: Desacoplado do código Rust; roda como script isolado. |
| **Alteração de Código** | Requer recompilação (`cargo build -p sage`) ou auto-edição nativa (`sage_self_edit`). | Totalmente livre: edições em scripts funcionam imediatamente. |
| **Impacto no `Config`** | Ativo: Seu `config.json` é mesclado no `Config` global por `apply_to_config()`. | Passivo: Seu `config.json` é de uso exclusivo dos seus próprios scripts. |
| **Prioridade de Catálogo** | Máxima: Listado primeiro no prompt do cérebro (`kind_a = 0`). | Secundária: Listado após os módulos Core (`kind_b = 1`). |
| **Exemplos Existentes** | `ui`, `voice`, `listening`, `avatar`, `brain`. | `media-now-playing`. |

---

## 6. O Papel dos Arquivos `INSTRUCTIONS.md` e `config.json`

Cada diretório de módulo abriga dois arquivos fundamentais que orientam o funcionamento da IA e a parametrização dos scripts:

### 6.1. O Arquivo `INSTRUCTIONS.md`
É o manual operacional consumido pelo cérebro do S.A.G.E. Diferente de um README genérico para humanos, o `INSTRUCTIONS.md` é escrito com foco em consumo por LLMs.

- **Como o S.A.G.E. acessa**: Quando o cérebro detecta que a intenção do usuário bate com os `triggers` ou `description` de um módulo, ele invoca a ferramenta `module_read(id: "...")` ([`crates/sage-tools/src/modules.rs:72-104`](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L72-L104)).
- **Conteúdo Típico Recomendado**:
  1. **Objetivo e Cenário de Uso**: Explicação de quando e por que ativar a capacidade.
  2. **Contrato das Ferramentas**: Descrição detalhada dos parâmetros esperados.
  3. **Esquema do JSON de Saída**: Exemplo real de resposta esperada do script, permitindo que a LLM saiba exatamente como interpretar os dados estruturados.
  4. **Fallbacks e Casos de Erro**: Orientações sobre o que responder ao usuário caso a ferramenta falhe ou retorne dados incompletos.

### 6.2. O Arquivo `config.json`
Armazena parâmetros editáveis que controlam o comportamento do módulo.
- **Validação e Persistência**: A função `ModuleRegistry::save_config` ([`crates/sage-core/src/modules.rs:296-316`](file:///C:/SAGE/crates/sage-core/src/modules.rs#L296-L316)) valida a integridade da sintaxe JSON antes de gravar no disco, evitando corrupções acidentais.
- **Uso em Módulos Capability**: Scripts executáveis leem seu próprio `config.json` local presente em `$env:SAGE_MODULE_DIR/config.json`.
- **Uso em Módulos Core**: Alimentam dinamicamente campos da struct `Config` global do S.A.G.E. através da fusão recursiva de chaves.

---

## 7. Contrato de Execução Dinâmica de Ferramentas (`handle_dynamic_tool`)

O método `handle_dynamic_tool` em [`crates/sage-tools/src/modules.rs:144-254`](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L144-L254) é o executor universal de scripts de módulos.

```mermaid
sequenceDiagram
    autonumber
    actor LLM as Cérebro LLM
    participant MTB as ModuleToolbox
    participant OS as Subprocesso do SO
    participant SCR as Script do Módulo

    LLM->>MTB: call("media_now_playing", args_json)
    MTB->>MTB: Localiza módulo ativo e ModuleToolSpec
    MTB->>OS: tokio::process::Command::new(shell)
    Note over MTB,OS: Configura CWD = SAGE_MODULE_DIR<br/>Injeta SAGE_TOOL_ARGS e SAGE_MODULE_DIR<br/>Define CREATE_NO_WINDOW e timeout_secs
    OS->>SCR: Executa script (PowerShell / Python / CMD)
    SCR->>SCR: Lê $env:SAGE_TOOL_ARGS<br/>Processa lógica de negócio
    SCR-->>OS: Escreve JSON em stdout (UTF-8) com exit_code 0
    OS-->>MTB: Captura stdout, stderr e exit_code
    MTB->>MTB: Parse de stdout em serde_json::Value
    MTB-->>LLM: Retorna ToolResult(ok: true, spoken: "...", data: {...})
```

### 7.1. Injeção de Contexto por Variáveis de Ambiente
Quando uma ferramenta dinâmica é disparada, o S.A.G.E. injeta duas variáveis críticas no ambiente do processo:
1. **`SAGE_TOOL_ARGS`** ([`crates/sage-tools/src/modules.rs:196`](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L196)): Contém a string JSON exata com os argumentos enviados pela LLM (ex.: `{"query": "rock", "volume": 80}`).
2. **`SAGE_MODULE_DIR`** ([`crates/sage-tools/src/modules.rs:197`](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L197)): Contém o caminho absoluto do diretório do módulo no disco (ex.: `C:\SAGE\modules\media-now-playing`).
3. **Diretório de Trabalho Atual (`current_dir`)** ([`crates/sage-tools/src/modules.rs:195`](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L195)): O diretório de execução do comando é explicitamente configurado para ser a pasta do módulo. Isso permite que scripts importem arquivos locais (ex.: `.\outro_script.ps1` ou `config.json`) diretamente por caminho relativo.

### 7.2. Suporte a Múltiplos Shells (`tool.shell`)
O executor seleciona o interpretador adequado com base no campo `shell` ([`crates/sage-tools/src/modules.rs:166-193`](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L166-L193)):
- **`"cmd"`** ([linhas 167-171](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L167-L171)):
  ```rust
  let mut c = tokio::process::Command::new("cmd.exe");
  c.args(["/C", &tool.command]);
  ```
- **`"python"` ou `"py"`** ([linhas 172-182](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L172-L182)):
  Se o comando terminar em `.py`, roda `python.exe <args>`. Caso contrário, executa código inline via `python.exe -c <command>`.
- **`"powershell"` (Padrão)** ([linhas 184-192](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L184-L192)):
  Injeta cabeçalho UTF-8 para prevenir problemas de codificação de caracteres acentuados no Windows:
  ```rust
  let mut c = tokio::process::Command::new("powershell.exe");
  let script = format!("[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; {}", tool.command);
  c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script]);
  ```

### 7.3. Como os Scripts Consomem os Parâmetros (Exemplos Canônicos)

#### No PowerShell (.ps1):
```powershell
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$args = if ($env:SAGE_TOOL_ARGS) { $env:SAGE_TOOL_ARGS | ConvertFrom-Json } else { @{} }
$moduleDir = $env:SAGE_MODULE_DIR

# Lendo parâmetros recebidos da LLM
$parametro = $args.meu_parametro

# Retornando saída em JSON estruturado
[ordered]@{
    status = "ok"
    spoken = "Operação concluída com sucesso."
    resultado = 42
} | ConvertTo-Json -Compress
exit 0
```

#### No Python (.py):
```python
import os
import json
import sys

# Força UTF-8 na saída
sys.stdout.reconfigure(encoding='utf-8')

args_raw = os.environ.get("SAGE_TOOL_ARGS", "{}")
args = json.loads(args_raw)
module_dir = os.environ.get("SAGE_MODULE_DIR", ".")

# Retornando JSON estruturado
result = {
    "status": "ok",
    "spoken": "Processamento concluído em Python.",
    "dados": args
}
print(json.dumps(result, ensure_ascii=False))
sys.exit(0)
```

### 7.4. Resiliência e Isolamento do Processo
- **Timeout Rígido**: Executado sob `tokio::time::timeout(Duration::from_secs(timeout_secs), ...)` ([`crates/sage-tools/src/modules.rs:204-211`](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L204-L211)). Scripts travados são abortados sem bloquear a fila do cérebro.
- **Processos Limpos (`kill_on_drop`)**: Garante que subprocessos filhos sejam terminados se a Future for descartada.
- **Sem Telas Piscando**: No Windows, aplica a flag de criação `0x0800_0000` (`CREATE_NO_WINDOW`) ([linha 202](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L202)).

---

## 8. Fusão de Configurações no Sistema (`apply_to_config`)

O mecanismo `apply_to_config` ([`crates/sage-core/src/modules.rs:318-344`](file:///C:/SAGE/crates/sage-core/src/modules.rs#L318-L344)) conecta a camada de configuração declarativa dos módulos Core com a struct fortemente tipada [`Config`](file:///C:/SAGE/crates/sage-core/src/config.rs#L69-L205) do S.A.G.E.

### 8.1. Fluxo de Fusão
1. Durante a inicialização do app em [`app/src/runtime.rs:100-105`](file:///C:/SAGE/app/src/runtime.rs#L100-L105):
   ```rust
   let modules = sage_core::ModuleRegistry::open(sage_core::paths::modules());
   let mut snapshot = cfg.read().map_err(|_| anyhow::anyhow!("config travada"))?.clone();
   modules.apply_to_config(&mut snapshot);
   if let Ok(mut w) = cfg.write() {
       *w = snapshot.clone();
   }
   ```
2. O método filtra apenas módulos com `manifest.kind == ModuleKind::Core` e `manifest.enabled == true`.
3. Verifica se o campo `subsystem` ou o `id` pertence à lista de subsistemas reconhecidos: `["voice", "listening", "avatar", "brain"]`.
4. Se o módulo contiver um `config.json` válido (representado por `m.config`), chama a função recursiva `merge_json`:

```rust
// crates/sage-core/src/modules.rs:158-173
fn merge_json(target: &mut serde_json::Value, source: &serde_json::Value) {
    if let (serde_json::Value::Object(t_map), serde_json::Value::Object(s_map)) = (target, source) {
        for (k, v) in s_map {
            if let Some(t_val) = t_map.get_mut(k) {
                if t_val.is_object() && v.is_object() {
                    merge_json(t_val, v);
                } else {
                    *t_val = v.clone();
                }
            } else {
                t_map.insert(k.clone(), v.clone());
            }
        }
    }
}
```
5. Por fim, o JSON mesclado é desserializado de volta em `crate::Config`, garantindo que quaisquer opções definidas nos módulos Core sobreponham a configuração base sem quebrar tipagem ou integridade.

---

## 9. Hot-Reload e Ferramentas de Gerenciamento (`ModuleToolbox`)

O `ModuleToolbox` ([`crates/sage-tools/src/modules.rs:25-338`](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L25-L338)) disponibiliza 5 ferramentas fixas de administração para o cérebro:

1. **`module_list`** ([linhas 35-70](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L35-L70)): Retorna relatório completo de todos os módulos instalados, informando tipo (Core vs Capability), status (`ativo` ou `desativado`), versão e lista de ferramentas exportadas.
2. **`module_read`** ([linhas 72-104](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L72-L104)): Recebe o argumento `id` e lê o conteúdo integral de `MODULE.yaml`, `INSTRUCTIONS.md` e `config.json`, entregando o contexto formatado em Markdown para a LLM.
3. **`module_toggle`** ([linhas 106-125](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L106-L125)): Recebe `id` e `enabled: bool`. Modifica o manifesto em disco e força o recarregamento imediato.
4. **`module_reload`** ([linhas 127-134](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L127-L134)): Varre a pasta de módulos e atualiza o catálogo sem necessidade de reinício do aplicativo.
5. **`module_build`** ([linhas 136-142](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L136-L142)): Aciona o motor autônomo `ModuleBuilder` com um agente CLI para construir um superpoder solicitado pelo usuário.

### 9.1. Atualização Contínua das Ferramentas Exportadas (`specs`)
Em [`crates/sage-tools/src/modules.rs:259-326`](file:///C:/SAGE/crates/sage-tools/src/modules.rs#L259-L326), a cada vez que o runtime ou o cérebro solicita a lista de ferramentas disponíveis chamando `specs()`, o `ModuleToolbox` consulta a lista atual de módulos ativos no `ModuleRegistry`. As ferramentas dinâmicas de qualquer módulo recém-ativado ou criado tornam-se imediatamente utilizáveis no próximo turno.

---

## 10. Estudos de Caso Práticos com Módulos Reais

### 10.1. Módulo Capability: `media-now-playing`
Localização: [`modules/media-now-playing/`](file:///C:/SAGE/modules/media-now-playing/)

Superpoder que permite ao S.A.G.E. responder o que está tocando no computador em tempo real.
- **Manifesto** ([`modules/media-now-playing/MODULE.yaml`](file:///C:/SAGE/modules/media-now-playing/MODULE.yaml)):
  ```yaml
  id: media-now-playing
  name: Mídia em Reprodução
  version: 0.1.0
  kind: capability
  description: Consulta em tempo real qual música, podcast ou vídeo está tocando no Windows 11 via WinRT GSMTC e players locais.
  enabled: true
  triggers:
    - musica
    - tocando
    - spotify
    - now playing
  tools:
    - name: media_now_playing
      description: Consulta em tempo real a música ou mídia que está tocando agora no computador.
      parameters:
        type: object
        properties: {}
      command: powershell.exe -NoProfile -ExecutionPolicy Bypass -File get_media.ps1
      shell: powershell
      timeout_secs: 15
  ```
- **Implementação** ([`modules/media-now-playing/get_media.ps1`](file:///C:/SAGE/modules/media-now-playing/get_media.ps1)):
  1. Acessa a API oficial do Windows Runtime `Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager` (GSMTC) usando interoperabilidade C#/WinRT assíncrona com `System.Runtime.WindowsRuntime`.
  2. Extrai metadados: Título, Artista, Álbum e identificador do aplicativo de origem (Spotify, Chrome, Edge, VLC).
  3. Em caso de falha no GSMTC, possui fallback automático inspecionando o título da janela principal do processo `Spotify.exe`.
  4. Retorna um objeto JSON compacto contendo `is_playing`, `title`, `artist`, `app`, `status` e a frase de voz pré-formatada `spoken`.

### 10.2. Módulo Core: `voice`
Localização: [`modules/voice/`](file:///C:/SAGE/modules/voice/)

Representa o subsistema de síntese de voz nativo do S.A.G.E.
- **Manifesto** ([`modules/voice/MODULE.yaml`](file:///C:/SAGE/modules/voice/MODULE.yaml)):
  ```yaml
  id: voice
  name: Voz e Síntese
  version: 0.1.0
  kind: core
  subsystem: voice
  description: Síntese de voz neural (TTS via Fish Audio, Edge TTS e Kokoro local)...
  enabled: true
  code_paths:
    - crates/sage-voice/src/lib.rs
    - crates/sage-voice/src/audio.rs
    - crates/sage-voice/src/tts.rs
    - crates/sage-voice/src/playback.rs
  tools: []
  ```
- **Configuração Integrada** ([`modules/voice/config.json`](file:///C:/SAGE/modules/voice/config.json)):
  Define valores como `"provider": "local"`, `"fallback_provider": "edge"`, `"fish_voice_id": "rimuru"` e `"pause_media_during_speech": true`. Através do `apply_to_config`, esses valores são automaticamente integrados ao runtime do S.A.G.E. na inicialização.

---

## 11. Guia: Como Criar um Novo Módulo Capability Passo a Passo

Para criar uma extensão ou superpoder customizado (por exemplo, um módulo de clima ou automação):

1. **Criar Diretório**: Crie uma subpasta em `modules/`, ex.: `modules/meu-modulo/`.
2. **Definir `MODULE.yaml`**:
   ```yaml
   id: meu-modulo
   name: Meu Superpoder
   version: 0.1.0
   kind: capability
   description: Automação customizada para o usuário.
   enabled: true
   triggers:
     - executar automacao
     - meu superpoder
   tools:
     - name: executar_minha_tarefa
       description: Executa a tarefa automatizada no sistema.
       parameters:
         type: object
         properties:
           parametro_um:
             type: string
             description: Descrição do parâmetro para a LLM.
       command: powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/executar.ps1
       shell: powershell
       timeout_secs: 30
   ```
3. **Criar `INSTRUCTIONS.md`**: Escreva o manual com exemplos de entrada e saída esperados para que a LLM saiba quando e como acionar.
4. **Criar `scripts/executar.ps1`**: Implemente a lógica consumindo `$env:SAGE_TOOL_ARGS`, gerando saída JSON no `stdout` em UTF-8 e finalizando com `exit 0`.
5. **Recarregar**: Peça no chat do S.A.G.E. *"recarregue os módulos"* (aciona `module_reload`) ou chame `Runtime::reload_modules()`. A ferramenta `executar_minha_tarefa` estará disponível imediatamente.
