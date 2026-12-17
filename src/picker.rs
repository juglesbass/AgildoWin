//! Seletor de janelas minimizadas (área 99) via rofi/wofi ou listagem CLI.

use std::io::Write;
use std::process::{Command, Stdio};

use crate::gamemode;
use crate::hypr::{self, HyprClient};
use crate::state;

fn ordered_minimized(clients: &[HyprClient]) -> Vec<HyprClient> {
    let min_clients: Vec<HyprClient> = clients
        .iter()
        .filter(|c| c.is_minimized() && c.class != "dev.noctalia.Noctalia")
        .cloned()
        .collect();

    let stack = state::read_stack(&state::minimized_stack_path());
    let mut ordered = Vec::with_capacity(min_clients.len());

    // Mais recentes no topo (ordem LIFO)
    for addr in stack.iter().rev() {
        if let Some(c) = min_clients.iter().find(|w| &w.address == addr) {
            ordered.push(c.clone());
        }
    }
    for c in min_clients {
        if !ordered.iter().any(|o| o.address == c.address) {
            ordered.push(c);
        }
    }
    ordered
}

pub fn format_entry(idx: usize, c: &HyprClient) -> String {
    let cls = if c.class.is_empty() { "Janela" } else { c.class.as_str() };
    let title = if c.title.is_empty() {
        c.address.as_str()
    } else {
        c.title.as_str()
    };
    format!("{idx}. {cls} — {title}")
}

fn parse_selected_index(line: &str) -> Option<usize> {
    let prefix = line.trim().split('.').next()?;
    prefix.parse::<usize>().ok().and_then(|n| n.checked_sub(1))
}

fn run_dmenu(prompt: &str, lines: &[String]) -> Result<Option<String>, String> {
    let input = lines.join("\n");
    let candidates: &[(&str, &[&str])] = &[
        ("rofi", &["-dmenu", "-i", "-p", prompt]),
        ("wofi", &["--dmenu", "-i", "--prompt", prompt]),
    ];

    for (bin, args) in candidates {
        let spawn = Command::new(bin)
            .args(*args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = spawn else {
            continue;
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(input.as_bytes());
        }
        let out = child
            .wait_with_output()
            .map_err(|e| format!("falha ao executar {bin}: {e}"))?;
        if !out.status.success() {
            return Ok(None); // Usuário cancelou com ESC
        }
        let chosen = String::from_utf8_lossy(&out.stdout).trim().to_string();
        return Ok((!chosen.is_empty()).then_some(chosen));
    }
    Err("nenhum seletor (rofi ou wofi) encontrado no PATH".into())
}

pub fn restore_specific(addr: &str) -> Result<(), String> {
    let mut ws = hypr::get_active_workspace_id()?;
    if ws == 99 {
        ws = 1;
    }
    let stack_file = state::minimized_stack_path();
    let mut stack = state::read_stack(&stack_file);
    stack.retain(|a| a != addr);
    state::write_stack(&stack_file, &stack);

    hypr::dispatch_lua(&format!(
        "hl.dsp.window.move({{ workspace = {ws}, window = 'address:{addr}' }})"
    ))?;
    hypr::dispatch_lua(&format!("hl.dsp.focus({{ window = 'address:{addr}' }})"))?;
    Ok(())
}

pub fn cmd_list_minimized() -> Result<(), String> {
    let clients = hypr::get_clients()?;
    let list = ordered_minimized(&clients);
    if list.is_empty() {
        println!("Nenhuma janela minimizada na área 99.");
        return Ok(());
    }
    for (i, c) in list.iter().enumerate() {
        println!("{} [{}]", format_entry(i + 1, c), c.address);
    }
    Ok(())
}

pub fn cmd_pick_minimized() -> Result<(), String> {
    let clients = hypr::get_clients()?;
    let list = ordered_minimized(&clients);
    if list.is_empty() {
        gamemode::notify("AgildoWin", "Nenhuma janela minimizada");
        return Ok(());
    }
    if list.len() == 1 {
        return restore_specific(&list[0].address);
    }
    let lines: Vec<String> = list
        .iter()
        .enumerate()
        .map(|(i, c)| format_entry(i + 1, c))
        .collect();
    if let Some(chosen) = run_dmenu("Janelas minimizadas", &lines)? {
        if let Some(idx) = parse_selected_index(&chosen) {
            if let Some(win) = list.get(idx) {
                return restore_specific(&win.address);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extrai_indice_selecionado() {
        assert_eq!(parse_selected_index("1. zen — YouTube"), Some(0));
        assert_eq!(parse_selected_index("3. thunar — Home"), Some(2));
        assert_eq!(parse_selected_index("0. invalido"), None);
        assert_eq!(parse_selected_index(""), None);
    }
}
