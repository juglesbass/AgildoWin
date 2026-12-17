//! Persistência e aplicação automática de layout (`scrolling` ou `dwindle`) por workspace.
//! Arquivo: ~/.config/agildowin/workspaces.conf (formato `1=scrolling`, `2=dwindle`).

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use crate::gamemode;
use crate::hypr;
use crate::state;
use crate::zen;

fn config_path() -> PathBuf {
    state::config_dir().join("workspaces.conf")
}

pub fn load_map() -> BTreeMap<i64, String> {
    parse_map(&fs::read_to_string(config_path()).unwrap_or_default())
}

pub fn parse_map(raw: &str) -> BTreeMap<i64, String> {
    let mut map = BTreeMap::new();
    for line in raw.lines() {
        let clean = line.trim();
        if clean.is_empty() || clean.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = clean.split_once('=') {
            if let Ok(ws) = k.trim().parse::<i64>() {
                let lay = v.trim();
                if matches!(lay, "scrolling" | "dwindle" | "master" | "monocle") {
                    map.insert(ws, lay.to_string());
                }
            }
        }
    }
    map
}

pub fn save_map(map: &BTreeMap<i64, String>) {
    let mut out = String::from("# Layout preferido por workspace (scrolling ou dwindle)\n");
    for (ws, lay) in map {
        out.push_str(&format!("{ws}={lay}\n"));
    }
    state::write_atomic(&config_path(), &out);
}

pub fn remember_layout(ws: i64, layout: &str) {
    if ws <= 0 || ws == 99 {
        return;
    }
    let mut map = load_map();
    map.insert(ws, layout.to_string());
    save_map(&map);
}

pub fn apply_layout(layout: &str) -> Result<(), String> {
    if !matches!(layout, "scrolling" | "dwindle" | "master" | "monocle") {
        return Err(format!("layout inválido: {layout}"));
    }
    hypr::eval_lua(&format!("hl.config({{ general = {{ layout = '{layout}' }} }})"))?;
    state::publish_state(gamemode::is_enabled(), zen::is_enabled(), Some(layout));
    Ok(())
}

/// Chamado pelo daemon ao trocar de workspace (`workspacev2>>` / `workspace>>`).
pub fn sync_for_workspace(ws: i64) {
    if ws <= 0 || ws == 99 {
        return;
    }
    let map = load_map();
    let Some(desired) = map.get(&ws) else {
        return;
    };
    if let Ok(cur) = hypr::get_layout() {
        if cur != *desired {
            let _ = apply_layout(desired);
        }
    }
}

pub fn cmd_ws_layout() -> Result<(), String> {
    let map = load_map();
    if map.is_empty() {
        println!("Nenhum layout salvo por workspace ainda (use Super+Shift+J para definir).");
        return Ok(());
    }
    for (ws, lay) in map {
        println!("  Workspace {ws}: {lay}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpreta_mapa_de_workspaces() {
        let m = parse_map("# comentario\n1=scrolling\n2 = dwindle\n3=invalido\n");
        assert_eq!(m.get(&1).map(String::as_str), Some("scrolling"));
        assert_eq!(m.get(&2).map(String::as_str), Some("dwindle"));
        assert!(!m.contains_key(&3));
    }
}
