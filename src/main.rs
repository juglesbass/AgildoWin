//! AgildoWin — gerenciador nativo de janelas, pilha LIFO de minimização, Modo Zen,
//! invocação inteligente de apps, layout por workspace e Auto Game Mode para Hyprland 0.57+.

mod gamemode;
mod hypr;
mod json;
mod picker;
mod state;
mod summon;
mod workspaces;
mod zen;

use std::env;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

fn cmd_minimize() -> Result<(), String> {
    let ws = hypr::get_active_workspace_id()?;
    if ws == 99 {
        hypr::dispatch_lua("hl.dsp.focus({ workspace = 1 })")?;
        return Ok(());
    }
    let Some(active) = hypr::get_active_window()? else {
        return Ok(());
    };
    let stack_file = state::minimized_stack_path();
    let mut stack = state::read_stack(&stack_file);
    state::push_unique(&mut stack, &active.address, 64);
    state::write_stack(&stack_file, &stack);

    hypr::dispatch_lua("hl.dsp.window.move({ workspace = 99, follow = false })")?;
    Ok(())
}

fn cmd_restore() -> Result<(), String> {
    let clients = hypr::get_clients()?;
    let live_min: Vec<String> = clients
        .iter()
        .filter(|c| c.is_minimized() && c.class != "dev.noctalia.Noctalia")
        .map(|c| c.address.clone())
        .collect();

    let stack_file = state::minimized_stack_path();
    let mut stack = state::read_stack(&stack_file);
    let Some(target) = state::pick_restore_target(&mut stack, &live_min) else {
        state::write_stack(&stack_file, &stack);
        return Ok(());
    };
    state::write_stack(&stack_file, &stack);

    let mut ws = hypr::get_active_workspace_id()?;
    if ws == 99 {
        ws = 1;
    }
    hypr::dispatch_lua(&format!(
        "hl.dsp.window.move({{ workspace = {ws}, window = 'address:{target}' }})"
    ))?;
    hypr::dispatch_lua(&format!("hl.dsp.focus({{ window = 'address:{target}' }})"))?;
    Ok(())
}

fn cmd_toggle() -> Result<(), String> {
    let ws = hypr::get_active_workspace_id()?;
    if ws == 99 {
        hypr::dispatch_lua("hl.dsp.focus({ workspace = 1 })")?;
        return Ok(());
    }
    if hypr::get_active_window()?.is_some() {
        cmd_minimize()
    } else {
        cmd_restore()
    }
}

fn cmd_focus_prev() -> Result<(), String> {
    let clients = hypr::get_clients()?;
    let live_visible: Vec<String> = clients
        .iter()
        .filter(|c| c.mapped && !c.hidden && !c.is_minimized())
        .map(|c| c.address.clone())
        .collect();
    let current = hypr::get_active_window()?.map(|c| c.address);
    let hist = state::read_stack(&state::focus_history_path());
    if let Some(prev) = state::pick_previous_focus(&hist, current.as_deref(), &live_visible) {
        hypr::dispatch_lua(&format!("hl.dsp.focus({{ window = 'address:{prev}' }})"))?;
    }
    Ok(())
}

fn cmd_toggle_layout() -> Result<(), String> {
    let cur = hypr::get_layout()?;
    let ws = hypr::get_active_workspace_id().unwrap_or(1);
    let (next, label) = if cur == "scrolling" {
        ("dwindle", "Grade 2x2 (Dwindle)")
    } else {
        ("scrolling", "Fita Horizontal (Scrolling / Niri)")
    };
    workspaces::apply_layout(next)?;
    workspaces::remember_layout(ws, next);
    gamemode::notify(&format!("Layout (Área {ws})"), label);
    Ok(())
}

fn cmd_set_layout(target: &str) -> Result<(), String> {
    let ws = hypr::get_active_workspace_id().unwrap_or(1);
    workspaces::apply_layout(target)?;
    workspaces::remember_layout(ws, target);
    gamemode::notify(&format!("Layout (Área {ws})"), target);
    Ok(())
}

fn cmd_gamemode(sub: Option<&str>) -> Result<(), String> {
    match sub.unwrap_or("toggle") {
        "on" => gamemode::enable("Ativado manualmente"),
        "off" => gamemode::disable("Desativado manualmente"),
        "toggle" => {
            if gamemode::is_enabled() {
                gamemode::disable("Desativado manualmente")
            } else {
                gamemode::enable("Ativado manualmente")
            }
        }
        "status" => {
            println!("{}", if gamemode::is_enabled() { "on" } else { "off" });
            Ok(())
        }
        other => Err(format!("subcomando gamemode desconhecido: {other}")),
    }
}

fn cmd_status() -> Result<(), String> {
    let layout = hypr::get_layout().unwrap_or_else(|_| "?".into());
    let ws = hypr::get_active_workspace_id().unwrap_or(0);
    let active = hypr::get_active_window()?.map(|c| format!("{} — {}", c.class, c.title));
    let clients = hypr::get_clients()?;
    let min_count = clients.iter().filter(|c| c.is_minimized()).count();
    let gm = if gamemode::is_enabled() { "ATIVO" } else { "desativado" };
    let z = if zen::is_enabled() { "ATIVO" } else { "desativado" };

    println!("AgildoWin v{}", env!("CARGO_PKG_VERSION"));
    println!("  Layout:     {layout}");
    println!("  Workspace:  {ws}");
    println!("  Janela:     {}", active.as_deref().unwrap_or("(nenhuma)"));
    println!("  Minimiz.:   {min_count} janela(s) na área 99");
    println!("  Game Mode:  {gm}");
    println!("  Modo Zen:   {z}");
    Ok(())
}

fn sync_auto_gamemode(auto_engaged: &mut bool) {
    let Ok(clients) = hypr::get_clients() else {
        return;
    };
    if let Some(game_name) = gamemode::has_active_game(&clients) {
        if !gamemode::is_enabled() {
            if gamemode::enable(&format!("Jogo detectado: {game_name}")).is_ok() {
                *auto_engaged = true;
            }
        }
    } else if *auto_engaged && gamemode::is_enabled() {
        let _ = gamemode::disable("Jogo encerrado — efeitos restaurados");
        *auto_engaged = false;
    }
}

fn record_focus(addr_raw: &str) {
    let addr = hypr::normalize_addr(addr_raw);
    if addr.is_empty() {
        return;
    }
    let path = state::focus_history_path();
    let mut hist = state::read_stack(&path);
    state::push_unique(&mut hist, &addr, 32);
    state::write_stack(&path, &hist);
}

fn parse_ws_id(payload: &str) -> Option<i64> {
    // workspacev2>><id>,<name>  |  workspace>><name>
    payload.split(',').next()?.trim().parse::<i64>().ok()
}

fn parse_movewindow_event(payload: &str, v2: bool) -> Option<(String, i64, String)> {
    // movewindowv2>><addr>,<ws_id>,<ws_name> | movewindow>><addr>,<ws_name>
    let mut parts = payload.splitn(if v2 { 3 } else { 2 }, ',');
    let addr = hypr::normalize_addr(parts.next()?);
    if addr.is_empty() {
        return None;
    }
    if v2 {
        let ws_id = parts.next()?.trim().parse::<i64>().ok().unwrap_or(0);
        let ws_name = parts.next().unwrap_or("").trim().to_string();
        Some((addr, ws_id, ws_name))
    } else {
        let ws_name = parts.next()?.trim().to_string();
        let ws_id = ws_name.parse::<i64>().unwrap_or(0);
        Some((addr, ws_id, ws_name))
    }
}

fn remove_addr_from_stack(path: &std::path::Path, addr: &str) {
    if addr.is_empty() {
        return;
    }
    let mut items = state::read_stack(path);
    let before = items.len();
    items.retain(|x| x != addr);
    if items.len() != before {
        state::write_stack(path, &items);
    }
}

fn sync_movewindow(addr: &str, ws_id: i64, ws_name: &str) {
    let stack_path = state::minimized_stack_path();
    if ws_id == 99 || ws_name == "99" {
        let mut stack = state::read_stack(&stack_path);
        if stack.last().is_some_and(|top| top == addr) {
            return;
        }
        state::push_unique(&mut stack, addr, 64);
        state::write_stack(&stack_path, &stack);
    } else {
        remove_addr_from_stack(&stack_path, addr);
    }
}

fn hydrate_minimized_stack() {
    let Ok(clients) = hypr::get_clients() else {
        return;
    };
    let live_min: Vec<String> = clients
        .iter()
        .filter(|c| c.is_minimized() && c.class != "dev.noctalia.Noctalia")
        .map(|c| c.address.clone())
        .collect();
    let stack_path = state::minimized_stack_path();
    let mut stack = state::read_stack(&stack_path);
    if state::reconcile_minimized_stack(&mut stack, &live_min) || !stack_path.exists() {
        state::write_stack(&stack_path, &stack);
    }
}

fn cmd_daemon() -> Result<(), String> {
    gamemode::set_daemon_mode(true);
    let mut auto_engaged = false;
    hydrate_minimized_stack();
    if let Ok(Some(win)) = hypr::get_active_window() {
        record_focus(&win.address);
    }
    sync_auto_gamemode(&mut auto_engaged);
    let cur_layout = hypr::get_layout().ok();
    state::publish_state(gamemode::is_enabled(), zen::is_enabled(), cur_layout.as_deref());

    loop {
        let mut reader = match hypr::open_event_stream() {
            Ok(r) => r,
            Err(_) => {
                thread::sleep(Duration::from_secs(2));
                continue;
            }
        };
        let mut line = String::new();
        loop {
            match hypr::read_event(&mut reader, &mut line) {
                Ok(0) => break,
                Ok(_) => {
                    let trimmed = line.trim_end();
                    if let Some(addr) = trimmed.strip_prefix("activewindowv2>>") {
                        record_focus(addr);
                    } else if let Some(payload) = trimmed
                        .strip_prefix("workspacev2>>")
                        .or_else(|| trimmed.strip_prefix("workspace>>"))
                    {
                        if let Some(ws_id) = parse_ws_id(payload) {
                            workspaces::sync_for_workspace(ws_id);
                        }
                    } else if let Some(payload) = trimmed.strip_prefix("movewindowv2>>") {
                        if let Some((addr, ws_id, ws_name)) = parse_movewindow_event(payload, true) {
                            sync_movewindow(&addr, ws_id, &ws_name);
                        }
                    } else if let Some(payload) = trimmed.strip_prefix("movewindow>>") {
                        if let Some((addr, ws_id, ws_name)) = parse_movewindow_event(payload, false) {
                            sync_movewindow(&addr, ws_id, &ws_name);
                        }
                    } else if let Some(raw_addr) = trimmed.strip_prefix("closewindow>>") {
                        let addr = hypr::normalize_addr(raw_addr);
                        remove_addr_from_stack(&state::minimized_stack_path(), &addr);
                        remove_addr_from_stack(&state::focus_history_path(), &addr);
                        sync_auto_gamemode(&mut auto_engaged);
                    } else if trimmed == "configreloaded" || trimmed.starts_with("configreloaded>>") {
                        zen::reset_on_config_reload();
                        gamemode::reset_on_config_reload();
                        auto_engaged = false;
                        if let Ok(ws_id) = hypr::get_active_workspace_id() {
                            workspaces::sync_for_workspace(ws_id);
                        }
                        sync_auto_gamemode(&mut auto_engaged);
                        let cur_layout = hypr::get_layout().ok();
                        state::publish_state(
                            gamemode::is_enabled(),
                            zen::is_enabled(),
                            cur_layout.as_deref(),
                        );
                    } else if trimmed.starts_with("openwindow>>")
                        || trimmed.starts_with("fullscreen>>")
                    {
                        sync_auto_gamemode(&mut auto_engaged);
                    }
                }
                Err(_) => break,
            }
        }
        thread::sleep(Duration::from_millis(800));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_movewindow_event_v1_e_v2() {
        assert_eq!(
            parse_movewindow_event("55a1bc,99,99", true),
            Some(("0x55a1bc".into(), 99, "99".into()))
        );
        assert_eq!(
            parse_movewindow_event("0xABC,2,code", true),
            Some(("0xabc".into(), 2, "code".into()))
        );
        assert_eq!(
            parse_movewindow_event("deadbeef,99", false),
            Some(("0xdeadbeef".into(), 99, "99".into()))
        );
        assert_eq!(parse_movewindow_event("0x0,1", false), None);
    }
}

fn print_help() {
    println!(
        "agildowin v{} — Gerenciador nativo de janelas para Hyprland 0.57+\n\
         \n\
         Uso: agildowin <comando>\n\
         \n\
         Comandos:\n\
         \x20 minimize                       Minimiza a janela ativa para a área 99 (LIFO)\n\
         \x20 restore                        Restaura a última janela minimizada\n\
         \x20 toggle                         Minimiza se houver janela focada, senão restaura\n\
         \x20 list-minimized                 Lista as janelas minimizadas (área 99)\n\
         \x20 pick-minimized                 Abre seletor (rofi/wofi) das minimizadas\n\
         \x20 focus-prev                     Alterna foco para a janela anterior (Alt-Tab)\n\
         \x20 summon <app> [cmd]             Traz/foca app (ou minimiza se já focado / abre se fechado)\n\
         \x20 toggle-layout                  Alterna scrolling <-> dwindle e salva para a área atual\n\
         \x20 set-layout <scrolling|dwindle> Define e salva o layout da área atual\n\
         \x20 ws-layout                      Mostra layouts salvos por workspace\n\
         \x20 zen [on|off|toggle|status]     Modo Zen/Foco (sem gaps/bordas)\n\
         \x20 gamemode [on|off|toggle|status] Game Mode (sem efeitos + systemd-inhibit)\n\
         \x20 daemon                         Ouvinte reativo (.socket2.sock, 0% CPU)\n\
         \x20 status                         Resumo ao vivo da sessão Hyprland",
        env!("CARGO_PKG_VERSION")
    );
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("help");

    let res = match cmd {
        "minimize" => cmd_minimize(),
        "restore" => cmd_restore(),
        "toggle" => cmd_toggle(),
        "list-minimized" => picker::cmd_list_minimized(),
        "pick-minimized" => picker::cmd_pick_minimized(),
        "focus-prev" => cmd_focus_prev(),
        "summon" => match args.get(2) {
            Some(target) => summon::cmd_summon(target, args.get(3).map(String::as_str)),
            None => Err("uso: agildowin summon <app> [comando]".into()),
        },
        "toggle-layout" => cmd_toggle_layout(),
        "set-layout" => match args.get(2) {
            Some(lay) => cmd_set_layout(lay),
            None => Err("uso: agildowin set-layout <scrolling|dwindle>".into()),
        },
        "ws-layout" => workspaces::cmd_ws_layout(),
        "zen" => zen::cmd_zen(args.get(2).map(String::as_str)),
        "gamemode" => cmd_gamemode(args.get(2).map(String::as_str)),
        "daemon" => cmd_daemon(),
        "status" => cmd_status(),
        "help" | "-h" | "--help" => {
            print_help();
            Ok(())
        }
        other => Err(format!("comando desconhecido: '{other}' (use 'agildowin help')")),
    };

    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("agildowin: {e}");
            ExitCode::FAILURE
        }
    }
}
