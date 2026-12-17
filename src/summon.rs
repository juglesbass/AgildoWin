//! Invocação inteligente de apps (`agildowin summon <app> [cmd]`):
//! - Se já estiver focado, minimiza para a área 99;
//! - Se estiver minimizado na área 99, restaura para a área atual;
//! - Se estiver aberto em outro workspace, salta e foca direto;
//! - Se não estiver aberto, inicia o comando automaticamente.

use std::process::{Command, Stdio};

use crate::hypr::{self, HyprClient};
use crate::picker;
use crate::state;

fn resolve_alias(target: &str) -> (&str, &str) {
    match target.to_ascii_lowercase().as_str() {
        "zen" | "browser" => ("zen", "zen-browser"),
        "ghostty" | "term" | "terminal" => ("ghostty", "ghostty"),
        "thunar" | "files" | "arquivos" => ("thunar", "thunar"),
        "antigravity" => ("antigravity", "antigravity"),
        "steam" => ("steam", "steam"),
        "specs" | "agildospecs" => ("agildospecs", "agildospecs --mostrar"),
        "monitor" | "agildomonitor" => ("agildomonitor", "agildomonitor"),
        _ => (target, target),
    }
}

pub fn matches_app(c: &HyprClient, needle_lower: &str) -> bool {
    if !c.mapped || c.hidden {
        return false;
    }
    let cls = c.class.to_ascii_lowercase();
    let init = c.initial_class.to_ascii_lowercase();
    cls == needle_lower
        || init == needle_lower
        || cls.contains(needle_lower)
        || init.contains(needle_lower)
}

pub fn cmd_summon(target: &str, custom_cmd: Option<&str>) -> Result<(), String> {
    let (match_key, default_launch) = resolve_alias(target);
    let needle = match_key.to_ascii_lowercase();
    let launch_cmd = custom_cmd.unwrap_or(default_launch);

    let active = hypr::get_active_window()?;
    if let Some(ref cur) = active {
        if matches_app(cur, &needle) {
            // Já está focado -> alterna minimizando para a área 99.
            let stack_file = state::minimized_stack_path();
            let mut stack = state::read_stack(&stack_file);
            state::push_unique(&mut stack, &cur.address, 64);
            state::write_stack(&stack_file, &stack);
            hypr::dispatch_lua("hl.dsp.window.move({ workspace = 99, follow = false })")?;
            return Ok(());
        }
    }

    let clients = hypr::get_clients()?;
    // Prioridade 1: janela visível em qualquer workspace normal
    if let Some(found) = clients
        .iter()
        .find(|c| !c.is_minimized() && matches_app(c, &needle))
    {
        hypr::dispatch_lua(&format!(
            "hl.dsp.focus({{ window = 'address:{}' }})",
            found.address
        ))?;
        return Ok(());
    }
    // Prioridade 2: janela minimizada na área 99 -> restaura na área atual
    if let Some(found) = clients
        .iter()
        .find(|c| c.is_minimized() && matches_app(c, &needle))
    {
        return picker::restore_specific(&found.address);
    }

    // Não está aberto -> inicia via shell
    Command::new("sh")
        .args(["-c", launch_cmd])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("falha ao abrir '{launch_cmd}': {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn casa_classe_app_case_insensitive() {
        let c = HyprClient {
            address: "0xabc".into(),
            class: "com.mitchellh.ghostty".into(),
            initial_class: "com.mitchellh.ghostty".into(),
            title: "~".into(),
            workspace_id: 1,
            workspace_name: "1".into(),
            mapped: true,
            hidden: false,
            fullscreen: 0,
        };
        assert!(matches_app(&c, "ghostty"));
        assert!(!matches_app(&c, "thunar"));
    }
}
