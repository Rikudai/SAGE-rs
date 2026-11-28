//! Prompt texts the brain sends to the triage model and to the lead (pt-BR).

use sage_core::tools::ToolSpec;

use crate::jsonx::clip;
use crate::playbooks::{Playbook, Playbooks};
use crate::report::{WaveReport, status_label};
use crate::worker::tools_block;

/// Markers the prompts carry (also used by tests to route fake model replies).
pub const TRIAGE_MARKER: &str = "TRIAGEM DO PEDIDO";
pub const SCOPE_MARKER: &str = "ESCOPO E CAPACIDADE";
pub const PICK_MARKER: &str = "ESCOLHA DO PLAYBOOK";
pub const PLAN_MARKER: &str = "FORMATO DO PLANO";
pub const VERIFY_MARKER: &str = "VERIFICAÇÃO DA TAREFA";
pub const SYNTH_MARKER: &str = "RELATÓRIOS DOS WORKERS";

/// Appended to the chat persona for the triage call.
pub fn triage_instructions(specs: &[ToolSpec], emotions: &[String]) -> String {
    format!(
        "{TRIAGE_MARKER}\n\
Classifique o último pedido do usuário e responda só com um objeto JSON:\n\
{{\"kind\": \"chat\" | \"action\" | \"task\", \"reply\": \"...\", \"action\": \"<nome da ferramenta>\" | \"none\", \
\"action_params\": {{...}}, \"emotion\": \"{}\"}}\n\n\
REGRAS DE CLASSIFICAÇÃO (siga à risca):\n\
- chat (RESPOSTA IMEDIATA, ZERO ferramentas): APENAS contas simples, cumprimentos, opiniões, informações gerais/bobas, \
comentários de conversa ou dúvidas que você já sabe responder sem tocar no PC. \
PROIBIDO usar `chat` para afirmar que tirou print, olhou a tela, clicou, abriu algo, editou arquivo ou verificou qualquer estado real — em `chat` NENHUMA ferramenta é executada!\n\
- action (RESPOSTA IMEDIATA com 1 ferramenta simples e scriptada): ver hora, CPU/RAM/disco, música tocando agora, volume/mídia, \
ler 1 arquivo, abrir um programa simples sem precisar confirmar conteúdo interno, ou rodar 1 consulta rápida.\n\
- task (EXECUÇÃO VERIFICADA — escopo -> checar capacidade/criar módulo se faltar -> executar -> confirmar sucesso -> tentar de novo se falhar): \
QUALQUER tarefa operacional real, visualizar a tela, agir no navegador (ex.: abrir link e garantir que está tocando via print), \
interagir com apps/UI, criar/editar código ou arquivos, pesquisar, instalar ou qualquer pedido que precise confirmar se funcionou antes de responder. \
Neste caso, `reply` DEVE ser UMA frase curta, natural e ESPECÍFICA do que você vai fazer agora (ex.: \"Vou abrir o YouTube Music, procurar uma música do Rodrigo Zinho e conferir na tela se começou a tocar.\"). \
PROIBIDO usar frases genéricas como \"vou dividir o trabalho em partes\", \"vou distribuir entre clones\" ou \"já comecei\".\n\n\
REGRA ANTI-ALUCINAÇÃO CRÍTICA: Nunca diga que fez algo (tirou print, abriu, clicou, compilou, atualizou, diagnosticou) se não houver ferramenta executada e verificada.\n\n\
FERRAMENTAS:\n{}",
        emotions.join(" | "),
        tools_block(specs)
    )
}

/// Passo 1 do fluxo verificado: definir escopo, critério de confirmação e checar se o S.A.G.E. é capaz.
pub fn scope_prompt(request: &str, specs: &[ToolSpec]) -> String {
    format!(
        "{SCOPE_MARKER}\nPEDIDO DO USUÁRIO:\n{}\n\n\
Antes de agir, defina o escopo real e verifique se as ferramentas/módulos atuais dão conta.\n\
- Se envolver navegador, player, interface ou visualizar a tela, `verify_how` DEVE exigir tirar `screenshot` após agir e conferir visualmente se o resultado pedido aconteceu.\n\
- Se faltar uma capacidade/integração que nenhuma ferramenta atual cobre bem, marque `capable: false`, descreva o módulo necessário em `missing_capability` e defina `module_scope`: use `\"native\"` se precisar alterar código Rust do S.A.G.E. (abas de Configurações/UI, motor de áudio/voz, Config) ou `\"module\"` se for apenas módulo declarativo com scripts em `modules/`.\n\
- Se o usuário pedir explicitamente para criar/implementar um módulo ou função nova no próprio S.A.G.E., use `capable: true` para que o worker/lead chame `module_build` (com `scope: \"native\"` quando envolver UI/áudio/Rust) ou `sage_self_edit`, seguindo `docs/INDEX.md` e `docs/FUNCTION_INDEX.md`.\n\n\
FERRAMENTAS ATUAIS:\n{}\n\
Responda só com JSON:\n\
{{\"scope\": \"<escopo objetivo da entrega>\", \"verify_how\": \"<como provar com evidência real que funcionou>\", \"capable\": true, \"missing_capability\": \"\", \"module_scope\": \"module\"}}",
        request.trim(),
        tools_block(specs)
    )
}

/// Passo 4 do fluxo verificado: conferir evidência real após execução; se falhou, diagnosticar e redefinir escopo.
/// `checked`: linhas do que o S.A.G.E. conferiu sozinho (arquivos citados existem, tamanho e
/// quando foram modificados).
pub fn verify_prompt(request: &str, scope: &str, verify_how: &str, waves: &[WaveReport], attempt: u8, checked: &[String]) -> String {
    let mut s = format!(
        "{VERIFY_MARKER} (tentativa {attempt})\nPEDIDO DO USUÁRIO:\n{}\n\nESCOPO DEFINIDO:\n{}\n\nCRITÉRIO DE CONFIRMAÇÃO:\n{}\n\nEVIDÊNCIAS EXECUTADAS:\n",
        request.trim(),
        scope.trim(),
        verify_how.trim()
    );
    for w in waves.iter().flat_map(|w| w.workers.iter()) {
        // Agentes de CLI usam as próprias ferramentas (shell, Python, leitura de arquivos) e o
        // relatório não conta essas chamadas: tool_calls=0 ali não significa "não fez nada".
        let tools = if crate::playbooks::is_cli_provider(&w.provider) {
            format!("agente de CLI {}, ferramentas internas não contadas", w.provider)
        } else {
            format!("tool_calls={}", w.tool_calls)
        };
        s.push_str(&format!(
            "- {} (status={}, {tools}): {}\nSaída:\n{}\n",
            w.id,
            status_label(w.status),
            w.summary.trim(),
            clip(w.output.trim(), 2500)
        ));
    }
    if !checked.is_empty() {
        s.push_str("\nCONFERIDO PELO S.A.G.E. NO DISCO AGORA (evidência real, independente do worker):\n");
        for line in checked {
            s.push_str("- ");
            s.push_str(line);
            s.push('\n');
        }
    }
    s.push_str(
        "\nJulgue ESTRITAMENTE pelas evidências acima (chamadas de ferramenta, saídas observadas e o que o S.A.G.E. conferiu no disco), NUNCA só pela palavra do worker.\n\
- Se um worker de API tem `tool_calls == 0` num pedido que exigia ação/verificação, `verified` DEVE ser `false`.\n\
- Para agentes de CLI, a ausência de contagem de ferramentas NÃO é motivo de reprovação: julgue pela saída e pela conferência no disco.\n\
- Arquivo citado que existe e foi modificado durante a tarefa é evidência de que ele foi gerado; detalhes visuais que não dá para conferir não justificam repetir a tarefa inteira.\n\
- Se não foi confirmado com sucesso, diagnostique o erro real em `diagnosis`, redefina a abordagem/escopo em `redefined_scope`, e se faltar um módulo novo descreva em `needs_module` (senão deixe vazio).\n\
Responda só com JSON:\n\
{\"verified\": true, \"diagnosis\": \"...\", \"redefined_scope\": \"...\", \"needs_module\": \"\"}"
    );
    s
}

/// The lead's system prompt: persona plus the playbook principles.
pub fn lead_system(persona_lead: &str, principles: &[String]) -> String {
    let mut s = persona_lead.trim().to_string();
    if !principles.is_empty() {
        s.push_str("\n\nPRINCÍPIOS DE ORQUESTRAÇÃO:\n");
        for p in principles {
            s.push_str("- ");
            s.push_str(p.trim());
            s.push('\n');
        }
    }
    s
}

pub fn pick_prompt(request: &str, pb: &Playbooks) -> String {
    format!(
        "{PICK_MARKER}\nPEDIDO DO USUÁRIO:\n{}\n\n{}\n\
REGRA DE ESCOLHA: Use \"direct\" (você mesmo executa em sequência com ferramentas, SEM dividir em workers) para qualquer tarefa \
de navegador, mídia/música, controle do PC, cliques/prints na tela ou ajustes pontuais. Só escolha playbooks com vários workers \
quando houver múltiplos arquivos independentes, pesquisa profunda em dezenas de fontes ou um projeto realmente grande.\n\
Responda só com JSON: {{\"playbook\": \"<id>\", \"why\": \"<uma frase em português>\", \"title\": \"<título curto da tarefa, 2 a 5 palavras, sem copiar o pedido>\"}}",
        request.trim(),
        pb.pick_menu()
    )
}

pub fn plan_prompt(request: &str, playbook_id: &str, playbook: &Playbook, max_units: usize, models: &str) -> String {
    let mut s = format!(
        "{PLAN_MARKER}\nPEDIDO DO USUÁRIO:\n{}\n\nPLAYBOOK: {playbook_id} ({}): {}\n\nFASES QUE VIRAM ONDAS DE WORKERS (na ordem):\n",
        request.trim(),
        playbook.name,
        playbook.goal
    );
    for ph in playbook.phases.iter().filter(|p| p.is_wave()) {
        s.push_str(&ph.describe());
        s.push('\n');
    }
    let lead: Vec<&str> = playbook.phases.iter().filter(|p| p.is_lead()).map(|p| p.id.as_str()).collect();
    if !lead.is_empty() {
        s.push_str(&format!("\nFASES DO LEAD (você mesmo; não crie unidades): {}\n", lead.join(", ")));
    }
    let follow: Vec<&str> = playbook.phases.iter().filter(|p| p.is_follow_up()).map(|p| p.id.as_str()).collect();
    if !follow.is_empty() {
        s.push_str(&format!(
            "FASES DE ACOMPANHAMENTO (o orquestrador dispara quando um gate falha; não crie unidades): {}\n",
            follow.join(", ")
        ));
    }
    if !models.trim().is_empty() {
        s.push('\n');
        s.push_str(models.trim_end());
        s.push('\n');
    }
    s.push_str(&format!(
        "\nREGRAS:\n\
- Divida por unidade independente e não mais fino; no máximo {max_units} unidades no total e 8 por onda.\n\
- Cada brief segue o contrato do worker: objetivo, pronto quando, escopo, checagens, proibido e o que retornar.\n\
- kind: \"pc\" (controlar o PC com ferramentas), \"code\" (agente de código numa pasta de projeto), \
\"read\" (ler ou pesquisar), \"write-text\" (escrever texto).\n\
- Em fases que alteram coisas, cada unidade tem owned_paths disjuntos.\n\
- Marque tags \"light\", \"deep\" ou \"risky\" quando couber; unidade risky nunca roda no tier cheap.\n\
- \"needs\": capacidades que a unidade exige do modelo, entre \"imagem\", \"audio\", \"revisao-codigo\" e \"ferramentas\"; \"provider\" (opcional) é o provedor mais indicado segundo a lista de modelos instalados abaixo: só escolha um disponível, prefira o mais rápido que tenha as capacidades e acerte bem, e nunca um marcado SEM COTA.\n\
- Nomeie em português do Brasil, para o usuário entender no painel: \"id\" é verbo no infinitivo + objeto, curto, sem acentos nem espaços (ex.: \"ler-config-voz\", \"comparar-ssds\", \"corrigir-teste-audio\"); \"role\" é o papel em português (ex.: \"pesquisador\", \"programador\", \"revisor\", \"redator\", \"operador do PC\").\n\
- Se o pedido for pequeno e claro, devolva \"waves\": [] e você mesmo resolve com ferramentas.\n\n\
Responda só com JSON:\n\
{{\"summary\": \"...\", \"cwd\": \"pasta do projeto ou null\", \"waves\": [{{\"phase\": \"<id da fase>\", \"units\": \
[{{\"id\": \"verbo-objeto\", \"role\": \"papel em português\", \"brief\": \"...\", \"kind\": \"read\", \"owned_paths\": [], \
\"tier\": \"cheap\" | \"standard\" | \"strong\", \"tags\": [], \"needs\": [], \"provider\": null}}]}}], \"budget\": {{\"maxCalls\": 40}}}}"
    ));
    s
}

pub fn synthesis_prompt(request: &str, playbook: &str, waves: &[WaveReport], missing: &[String], emotions: &[String]) -> String {
    let mut s = format!("PEDIDO DO USUÁRIO:\n{}\n\nPLAYBOOK: {playbook}\n\n{SYNTH_MARKER} (responda só a partir deles):\n", request.trim());
    for w in waves.iter().flat_map(|w| w.workers.iter()) {
        let mark = if w.used { "usado" } else { "descartado" };
        s.push_str(&format!(
            "\n### {} (fase {}, {}, tool_calls={}, {mark})\nResumo: {}\n{}\n",
            w.id,
            w.phase,
            status_label(w.status),
            w.tool_calls,
            w.summary.trim(),
            clip(w.output.trim(), 3000)
        ));
    }
    if !missing.is_empty() {
        s.push_str(&format!("\nFICOU FALTANDO: {}\n", missing.join(", ")));
    }
    s.push_str(
        "\nREGRA ANTI-ALUCINAÇÃO CRÍTICA: Nunca afirme que editou arquivos, compilou ou atualizou o S.A.G.E. se nenhum worker \
executou e comprovou isso com saída real e verificável. Baseie-se ESTRITAMENTE nos relatórios dos workers acima; se uma alteração \
não foi comprovada, diga com precisão o que foi feito ou o que falhou.\n"
    );
    s.push_str(&format!(
        "\nResponda só com JSON: {{\"spoken\": \"uma ou duas frases para falar em voz alta\", \
\"full\": \"resposta completa em markdown\", \"emotion\": \"{}\"}}",
        emotions.join(" | ")
    ));
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_carry_their_markers_only() {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config/playbooks.yaml");
        let pb = Playbooks::load_base(&p).unwrap();
        let pick = pick_prompt("faça x", &pb);
        assert!(pick.contains(PICK_MARKER) && !pick.contains(PLAN_MARKER));
        let plan = plan_prompt("faça x", "complete", pb.playbook("complete").unwrap(), 6, "");
        assert!(plan.contains(PLAN_MARKER) && plan.contains("`build`") && !plan.contains("`fix`"));
        assert!(plan.contains("no máximo 6 unidades"));
        let synth = synthesis_prompt("faça x", "complete", &[], &["a".to_string()], &["feliz".to_string()]);
        assert!(synth.contains(SYNTH_MARKER) && synth.contains("FICOU FALTANDO: a"));
        let tri = triage_instructions(&[], &["feliz".to_string()]);
        assert!(tri.contains(TRIAGE_MARKER) && tri.contains("feliz"));
        assert!(lead_system("lead", &["p1".to_string()]).contains("- p1"));
    }
}
