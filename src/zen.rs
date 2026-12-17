//! Modo Zen / Foco (Super + Z): remove gaps, bordas e cantos e destaca a janela ativa;
//! ao sair, restaura exatamente as opções anteriores.

use std::fs;
use std::path::PathBuf;

use crate::gamemode;
use crate::hypr;
use crate::state;

fn state_path() -> PathBuf {
    state::runtime_dir().join("zen.saved")
}

pub fn is_enabled() -> bool {
    state_path().exists()
}

pub fn parse_saved_geometry(saved: &str) -> (i64, i64, i64, i64, bool) {
    let mut gaps_in = 4_i64;
    let mut gaps_out = 8_i64;
    let mut border_size = 2_i64;
    let mut rounding = 10_i64;
    let mut did_maximize = false;

    for line in saved.lines() {
        if let Some((k, v)) = line.split_once('=') {
            match k {
                "gaps_in" => gaps_in = v.parse().unwrap_or(4),
                "gaps_out" => gaps_out = v.parse().unwrap_or(8),
                "border_size" => border_size = v.parse().unwrap_or(2),
                "rounding" => rounding = v.parse().unwrap_or(10),
                "did_maximize" => did_maximize = v == "true",
                _ => {}
            }
        }
    }
    (gaps_in, gaps_out, border_size, rounding, did_maximize)
}

pub fn read_saved_geometry() -> Option<(i64, i64, i64)> {
    let saved = fs::read_to_string(state_path()).ok()?;
    let (gaps_in, gaps_out, _, rounding, _) = parse_saved_geometry(&saved);
    Some((gaps_in, gaps_out, rounding))
}

pub fn reset_on_config_reload() {
    let _ = fs::remove_file(state_path());
}

pub fn enable() -> Result<(), String> {
    if is_enabled() {
        return Ok(());
    }
    let (gaps_in, gaps_out, rounding) = if gamemode::is_enabled() {
        gamemode::read_saved_geometry().unwrap_or((4, 8, 10))
    } else {
        (
            hypr::get_option_int("general:gaps_in").unwrap_or(4),
            hypr::get_option_int("general:gaps_out").unwrap_or(8),
            hypr::get_option_int("decoration:rounding").unwrap_or(10),
        )
    };
    let border_size = hypr::get_option_int("general:border_size").unwrap_or(2);

    let active = hypr::get_active_window()?;
    let did_maximize = active.as_ref().is_some_and(|w| w.fullscreen == 0);

    let saved = format!(
        "gaps_in={gaps_in}\ngaps_out={gaps_out}\nborder_size={border_size}\nrounding={rounding}\ndid_maximize={did_maximize}\n"
    );
    state::write_atomic(&state_path(), &saved);

    let lua = "hl.config({ general = { gaps_in = 0, gaps_out = 0, border_size = 0 }, decoration = { rounding = 0 } })";
    hypr::eval_lua(lua)?;
    if did_maximize {
        let _ = hypr::dispatch_lua("hl.dsp.window.fullscreen({ mode = 'maximized' })");
    }
    let layout = hypr::get_layout().ok();
    state::publish_state(gamemode::is_enabled(), true, layout.as_deref());
    gamemode::notify("Modo Zen ATIVADO", "Foco total — pressione Super+Z para sair");
    Ok(())
}

pub fn disable() -> Result<(), String> {
    let saved = fs::read_to_string(state_path()).unwrap_or_default();
    let (gaps_in, gaps_out, border_size, rounding, did_maximize) = parse_saved_geometry(&saved);
    let _ = fs::remove_file(state_path());

    if did_maximize {
        if let Ok(Some(w)) = hypr::get_active_window() {
            if w.fullscreen == 1 {
                let _ = hypr::dispatch_lua("hl.dsp.window.fullscreen({ mode = 'maximized' })");
            }
        }
    }
    let lua = if gamemode::is_enabled() {
        format!("hl.config({{ general = {{ border_size = {border_size} }} }})")
    } else {
        format!(
            "hl.config({{ general = {{ gaps_in = {gaps_in}, gaps_out = {gaps_out}, border_size = {border_size} }}, decoration = {{ rounding = {rounding} }} }})"
        )
    };
    hypr::eval_lua(&lua)?;
    let layout = hypr::get_layout().ok();
    state::publish_state(gamemode::is_enabled(), false, layout.as_deref());
    gamemode::notify("Modo Zen DESATIVADO", "Layout normal restaurado");
    Ok(())
}

pub fn cmd_zen(sub: Option<&str>) -> Result<(), String> {
    match sub.unwrap_or("toggle") {
        "on" => enable(),
        "off" => disable(),
        "toggle" => {
            if is_enabled() {
                disable()
            } else {
                enable()
            }
        }
        "status" => {
            println!("{}", if is_enabled() { "on" } else { "off" });
            Ok(())
        }
        other => Err(format!("subcomando zen desconhecido: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_saved_geometry_preserva_valores_e_defaults() {
        let raw = "gaps_in=6\ngaps_out=12\nborder_size=3\nrounding=14\ndid_maximize=true\n";
        assert_eq!(parse_saved_geometry(raw), (6, 12, 3, 14, true));
        assert_eq!(parse_saved_geometry(""), (4, 8, 2, 10, false));
    }
}
