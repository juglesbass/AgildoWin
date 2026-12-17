//! Game Mode automático e manual para Hyprland 0.57+ com systemd-inhibit (bloqueio de tela/suspensão)
//! e sincronização de estado com a Barra Superior da AgildoDock.

use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use crate::hypr::{self, HyprClient};
use crate::state;
use crate::zen;

static IS_DAEMON: AtomicBool = AtomicBool::new(false);

pub fn set_daemon_mode(enabled: bool) {
    IS_DAEMON.store(enabled, Ordering::Relaxed);
}

fn reap_in_background(mut child: Child) {
    let _ = thread::Builder::new()
        .name("agildowin-reaper".into())
        .stack_size(64 * 1024)
        .spawn(move || {
            let _ = child.wait();
        });
}

const DEFAULT_GAME_PATTERNS: &[&str] = &[
    "steam_app_",
    "gamescope",
    "cs2",
    "dota2",
    "cyberpunk2077",
    "wine",
    "lutris",
    "heroic",
];

fn state_path() -> PathBuf {
    state::runtime_dir().join("gamemode.saved")
}

fn inhibit_pid_path() -> PathBuf {
    state::runtime_dir().join("inhibit.pid")
}

fn user_patterns() -> Vec<String> {
    let cfg = state::config_dir().join("games.conf");
    let mut pats: Vec<String> = DEFAULT_GAME_PATTERNS.iter().map(|s| (*s).into()).collect();
    if let Ok(txt) = fs::read_to_string(cfg) {
        for line in txt.lines() {
            let clean = line.trim().to_ascii_lowercase();
            if !clean.is_empty() && !clean.starts_with('#') {
                pats.push(clean);
            }
        }
    }
    pats
}

pub fn is_game_window(client: &HyprClient) -> bool {
    if !client.mapped || client.hidden {
        return false;
    }
    let cls = client.class.to_ascii_lowercase();
    let init_cls = client.initial_class.to_ascii_lowercase();
    let title = client.title.to_ascii_lowercase();
    let pats = user_patterns();

    if matches!(
        cls.as_str(),
        "steam" | "org.agildosoft.agildodock" | "agildospecs" | "rofi" | "wofi"
    ) {
        return false;
    }

    for pat in &pats {
        if cls.starts_with(pat)
            || init_cls.starts_with(pat)
            || cls == *pat
            || init_cls == *pat
            || (pat.len() >= 6 && title.contains(pat))
        {
            return true;
        }
    }
    (cls.ends_with(".exe") || init_cls.ends_with(".exe")) && client.fullscreen != 0
}

pub fn has_active_game(clients: &[HyprClient]) -> Option<String> {
    clients.iter().find(|c| is_game_window(c)).map(|c| {
        if !c.title.is_empty() {
            c.title.clone()
        } else {
            c.class.clone()
        }
    })
}

pub fn is_enabled() -> bool {
    state_path().exists()
}

pub fn notify(title: &str, body: &str) {
    if let Ok(child) = Command::new("notify-send")
        .args(["-a", "AgildoWin", "-t", "2200", title, body])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if IS_DAEMON.load(Ordering::Relaxed) {
            reap_in_background(child);
        }
    }
}

fn start_inhibit() {
    stop_inhibit();
    if let Ok(child) = Command::new("systemd-inhibit")
        .args([
            "--what=idle:sleep",
            "--who=AgildoWin",
            "--why=Game Mode ativo no Hyprland",
            "--mode=block",
            "sleep",
            "infinity",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        state::write_atomic(&inhibit_pid_path(), &format!("{}\n", child.id()));
        if IS_DAEMON.load(Ordering::Relaxed) {
            reap_in_background(child);
        }
    }
}

fn stop_inhibit() {
    if let Ok(txt) = fs::read_to_string(inhibit_pid_path()) {
        if let Ok(pid) = txt.trim().parse::<u32>() {
            // Verifica se o PID ainda pertence ao nosso systemd-inhibit/sleep antes de encerrar.
            let cmdline = fs::read_to_string(format!("/proc/{pid}/cmdline")).unwrap_or_default();
            if cmdline.contains("systemd-inhibit") || cmdline.contains("sleep") {
                let _ = Command::new("kill")
                    .arg(pid.to_string())
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
        }
    }
    let _ = fs::remove_file(inhibit_pid_path());
}

fn parse_saved_options(saved: &str) -> (bool, bool, bool, i64, i64, i64) {
    let mut blur = true;
    let mut shadow = true;
    let mut anims = true;
    let mut rounding = 10_i64;
    let mut gaps_in = 4_i64;
    let mut gaps_out = 8_i64;

    for line in saved.lines() {
        if let Some((k, v)) = line.split_once('=') {
            match k {
                "blur" => blur = v == "true",
                "shadow" => shadow = v == "true",
                "anims" => anims = v == "true",
                "rounding" => rounding = v.parse().unwrap_or(10),
                "gaps_in" => gaps_in = v.parse().unwrap_or(4),
                "gaps_out" => gaps_out = v.parse().unwrap_or(8),
                _ => {}
            }
        }
    }
    (blur, shadow, anims, rounding, gaps_in, gaps_out)
}

pub fn read_saved_geometry() -> Option<(i64, i64, i64)> {
    let saved = fs::read_to_string(state_path()).ok()?;
    let (_, _, _, rounding, gaps_in, gaps_out) = parse_saved_options(&saved);
    Some((gaps_in, gaps_out, rounding))
}

pub fn reset_on_config_reload() {
    let _ = fs::remove_file(state_path());
    stop_inhibit();
}

pub fn enable(reason: &str) -> Result<(), String> {
    if is_enabled() {
        return Ok(());
    }
    let blur = hypr::get_option_bool("decoration:blur:enabled").unwrap_or(true);
    let shadow = hypr::get_option_bool("decoration:shadow:enabled").unwrap_or(true);
    let anims = hypr::get_option_bool("animations:enabled").unwrap_or(true);
    let (gaps_in, gaps_out, rounding) = if zen::is_enabled() {
        zen::read_saved_geometry().unwrap_or((4, 8, 10))
    } else {
        (
            hypr::get_option_int("general:gaps_in").unwrap_or(4),
            hypr::get_option_int("general:gaps_out").unwrap_or(8),
            hypr::get_option_int("decoration:rounding").unwrap_or(10),
        )
    };

    let saved = format!(
        "blur={blur}\nshadow={shadow}\nanims={anims}\nrounding={rounding}\ngaps_in={gaps_in}\ngaps_out={gaps_out}\n"
    );
    state::write_atomic(&state_path(), &saved);

    let lua = concat!(
        "hl.config({",
        " animations = { enabled = false },",
        " decoration = { rounding = 0, blur = { enabled = false }, shadow = { enabled = false } },",
        " general = { gaps_in = 0, gaps_out = 0 }",
        " })"
    );
    hypr::eval_lua(lua)?;
    start_inhibit();
    let layout = hypr::get_layout().ok();
    state::publish_state(true, zen::is_enabled(), layout.as_deref());
    notify("Game Mode ATIVADO", &format!("{reason} · tela inibida"));
    Ok(())
}

pub fn disable(reason: &str) -> Result<(), String> {
    let saved = fs::read_to_string(state_path()).unwrap_or_default();
    let (blur, shadow, anims, rounding, gaps_in, gaps_out) = parse_saved_options(&saved);
    let _ = fs::remove_file(state_path());
    stop_inhibit();

    let lua = if zen::is_enabled() {
        format!(
            "hl.config({{ animations = {{ enabled = {anims} }}, decoration = {{ blur = {{ enabled = {blur} }}, shadow = {{ enabled = {shadow} }} }} }})"
        )
    } else {
        format!(
            "hl.config({{ animations = {{ enabled = {anims} }}, decoration = {{ rounding = {rounding}, blur = {{ enabled = {blur} }}, shadow = {{ enabled = {shadow} }} }}, general = {{ gaps_in = {gaps_in}, gaps_out = {gaps_out} }} }})"
        )
    };
    hypr::eval_lua(&lua)?;
    let layout = hypr::get_layout().ok();
    state::publish_state(false, zen::is_enabled(), layout.as_deref());
    notify("Game Mode DESATIVADO", reason);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(class: &str, title: &str, fs: i64) -> HyprClient {
        HyprClient {
            address: "0x1".into(),
            class: class.into(),
            initial_class: class.into(),
            title: title.into(),
            workspace_id: 1,
            workspace_name: "1".into(),
            mapped: true,
            hidden: false,
            fullscreen: fs,
        }
    }

    #[test]
    fn detecta_jogos_e_ignora_launcher_steam() {
        assert!(is_game_window(&mk("steam_app_1091500", "Cyberpunk 2077", 2)));
        assert!(is_game_window(&mk("gamescope", "Game", 0)));
        assert!(is_game_window(&mk("Cyberpunk2077.exe", "Cyberpunk 2077", 1)));
        assert!(!is_game_window(&mk("steam", "Steam", 0)));
        assert!(!is_game_window(&mk("zen", "YouTube", 0)));
    }
}
