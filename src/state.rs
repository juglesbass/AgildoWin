//! Pilha LIFO persistente, histórico de foco e publicação atômica do estado do AgildoWin
//! em $XDG_RUNTIME_DIR/agildowin/ (lido pela AgildoDock sem polling via QFileSystemWatcher).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub fn runtime_dir() -> PathBuf {
    let base = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    let dir = PathBuf::from(base).join("agildowin");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn config_dir() -> PathBuf {
    let base = env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env::var("HOME").unwrap_or_default()).join(".config"));
    let dir = base.join("agildowin");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn minimized_stack_path() -> PathBuf {
    runtime_dir().join("minimized.stack")
}

pub fn focus_history_path() -> PathBuf {
    runtime_dir().join("focus.stack")
}

pub fn public_state_path() -> PathBuf {
    runtime_dir().join("state")
}

pub fn write_atomic(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("tmp");
    if fs::write(&tmp, content).is_ok() {
        let _ = fs::rename(&tmp, path);
    }
}

pub fn publish_state(gamemode: bool, zen: bool, layout: Option<&str>) {
    let mut out = format!(
        "gamemode={}\nzen={}\n",
        if gamemode { 1 } else { 0 },
        if zen { 1 } else { 0 }
    );
    if let Some(l) = layout {
        out.push_str(&format!("layout={l}\n"));
    }
    write_atomic(&public_state_path(), &out);
}

pub fn read_stack(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

pub fn write_stack(path: &Path, items: &[String]) {
    let mut content = items.join("\n");
    if !content.is_empty() {
        content.push('\n');
    }
    write_atomic(path, &content);
}

pub fn push_unique(items: &mut Vec<String>, addr: &str, max_len: usize) {
    if addr.is_empty() {
        return;
    }
    items.retain(|x| x != addr);
    items.push(addr.to_string());
    if items.len() > max_len {
        let excess = items.len() - max_len;
        items.drain(0..excess);
    }
}

/// Escolhe a janela mais recente da pilha que ainda existe na área 99;
/// se a pilha não tiver correspondência, faz fallback para a última da lista viva.
pub fn pick_restore_target(stack: &mut Vec<String>, live_minimized: &[String]) -> Option<String> {
    if live_minimized.is_empty() {
        stack.clear();
        return None;
    }
    stack.retain(|a| live_minimized.iter().any(|live| live == a));
    if let Some(top) = stack.pop() {
        return Some(top);
    }
    live_minimized.last().cloned()
}

/// Sincroniza a pilha LIFO com a lista viva de janelas na área 99:
/// remove endereços fechados/restaurados e acrescenta minimizadas ainda ausentes.
pub fn reconcile_minimized_stack(stack: &mut Vec<String>, live_minimized: &[String]) -> bool {
    let before = stack.clone();
    stack.retain(|a| live_minimized.iter().any(|live| live == a));
    for addr in live_minimized {
        if !stack.iter().any(|existing| existing == addr) {
            push_unique(stack, addr, 64);
        }
    }
    *stack != before
}

/// Escolhe a janela anterior mais recente no histórico de foco diferente da atual.
pub fn pick_previous_focus(
    history: &[String],
    current_addr: Option<&str>,
    live_visible: &[String],
) -> Option<String> {
    history
        .iter()
        .rev()
        .find(|addr| {
            Some(addr.as_str()) != current_addr && live_visible.iter().any(|live| live == *addr)
        })
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifo_restaura_ultima_minimizada_viva() {
        let mut stack = vec!["0x1".into(), "0x2".into(), "0x3".into()];
        let live = vec!["0x1".into(), "0x2".into()];
        let alvo = pick_restore_target(&mut stack, &live);
        assert_eq!(alvo.as_deref(), Some("0x2"));
        assert_eq!(stack, vec!["0x1".to_string()]);
    }

    #[test]
    fn focus_prev_ignora_janela_atual_e_fechadas() {
        let hist = vec!["0x1".into(), "0x2".into(), "0x3".into()];
        let live = vec!["0x1".into(), "0x3".into()];
        assert_eq!(
            pick_previous_focus(&hist, Some("0x3"), &live).as_deref(),
            Some("0x1")
        );
    }

    #[test]
    fn reconcile_remove_obsoletas_e_hidrata_novas_minimizadas() {
        let mut stack = vec!["0x1".into(), "0xdead".into()];
        let live = vec!["0x1".into(), "0x2".into()];
        assert!(reconcile_minimized_stack(&mut stack, &live));
        assert_eq!(stack, vec!["0x1".to_string(), "0x2".to_string()]);
        assert!(!reconcile_minimized_stack(&mut stack, &live));
    }
}
