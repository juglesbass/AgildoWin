//! Comunicação nativa via Unix Domain Sockets do Hyprland 0.57+ (.socket.sock e .socket2.sock).

use std::env;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use crate::json::{self, Value};

#[derive(Debug, Clone)]
pub struct HyprClient {
    pub address: String,
    pub class: String,
    pub initial_class: String,
    pub title: String,
    pub workspace_id: i64,
    pub workspace_name: String,
    pub mapped: bool,
    pub hidden: bool,
    pub fullscreen: i64,
}

impl HyprClient {
    fn from_value(v: &Value) -> Option<Self> {
        let address = normalize_addr(v.get("address")?.as_str()?);
        if address.is_empty() {
            return None;
        }
        let ws = v.get("workspace");
        Some(Self {
            address,
            class: v.get("class").and_then(Value::as_str).unwrap_or("").to_string(),
            initial_class: v
                .get("initialClass")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            title: v.get("title").and_then(Value::as_str).unwrap_or("").to_string(),
            workspace_id: ws.and_then(|w| w.get("id")).and_then(Value::as_i64).unwrap_or(0),
            workspace_name: ws
                .and_then(|w| w.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            mapped: v.get("mapped").and_then(Value::as_bool).unwrap_or(true),
            hidden: v.get("hidden").and_then(Value::as_bool).unwrap_or(false),
            fullscreen: v.get("fullscreen").and_then(Value::as_i64).unwrap_or(0),
        })
    }

    pub fn is_minimized(&self) -> bool {
        self.workspace_id == 99 || self.workspace_name == "99"
    }
}

pub fn normalize_addr(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed == "0x0" || trimmed == "null" {
        return String::new();
    }
    if trimmed.starts_with("0x") {
        trimmed
    } else {
        format!("0x{trimmed}")
    }
}

fn find_newest_socket(name: &str) -> Option<PathBuf> {
    let runtime = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for base in [PathBuf::from(&runtime).join("hypr"), PathBuf::from("/tmp/hypr")] {
        let Ok(entries) = std::fs::read_dir(&base) else {
            continue;
        };
        for entry in entries.flatten() {
            let candidate = entry.path().join(name);
            if !candidate.exists() {
                continue;
            }
            let mtime = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            if best.as_ref().is_none_or(|(t, _)| mtime > *t) {
                best = Some((mtime, candidate));
            }
        }
    }
    best.map(|(_, p)| p)
}

pub fn socket_path(name: &str) -> Result<PathBuf, String> {
    if let Ok(sig) = env::var("HYPRLAND_INSTANCE_SIGNATURE") {
        let runtime = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
        let primary = PathBuf::from(&runtime).join("hypr").join(&sig).join(name);
        if primary.exists() {
            return Ok(primary);
        }
        let legacy = PathBuf::from("/tmp/hypr").join(&sig).join(name);
        if legacy.exists() {
            return Ok(legacy);
        }
    }
    if let Some(found) = find_newest_socket(name) {
        return Ok(found);
    }
    Err(format!("socket '{name}' do Hyprland não encontrado"))
}

pub fn send_command(cmd: &str) -> Result<String, String> {
    let path = socket_path(".socket.sock")?;
    let mut stream = UnixStream::connect(&path)
        .map_err(|e| format!("falha ao conectar em {}: {e}", path.display()))?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
    stream
        .write_all(cmd.as_bytes())
        .map_err(|e| format!("falha ao enviar comando IPC: {e}"))?;
    let mut buf = String::new();
    stream
        .read_to_string(&mut buf)
        .map_err(|e| format!("falha ao ler resposta IPC: {e}"))?;
    Ok(buf)
}

pub fn dispatch_lua(lua_expr: &str) -> Result<String, String> {
    send_command(&format!("/dispatch {lua_expr}"))
}

pub fn eval_lua(lua_code: &str) -> Result<String, String> {
    send_command(&format!("/eval {lua_code}"))
}

pub fn get_clients() -> Result<Vec<HyprClient>, String> {
    let raw = send_command("j/clients")?;
    let val = json::parse(&raw)?;
    let arr = val.as_array().ok_or("j/clients não retornou um array")?;
    Ok(arr.iter().filter_map(HyprClient::from_value).collect())
}

pub fn get_active_window() -> Result<Option<HyprClient>, String> {
    let raw = send_command("j/activewindow")?;
    let val = json::parse(&raw)?;
    Ok(HyprClient::from_value(&val))
}

pub fn get_active_workspace_id() -> Result<i64, String> {
    let raw = send_command("j/activeworkspace")?;
    let val = json::parse(&raw)?;
    Ok(val.get("id").and_then(Value::as_i64).unwrap_or(1))
}

pub fn get_layout() -> Result<String, String> {
    let raw = send_command("getoption general:layout")?;
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("str:") {
            return Ok(rest.trim().to_string());
        }
    }
    Err(format!("não foi possível ler general:layout: {raw}"))
}

pub fn get_option_bool(opt: &str) -> Option<bool> {
    let raw = send_command(&format!("getoption {opt}")).ok()?;
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("bool:") {
            return Some(rest.trim() == "true" || rest.trim() == "1");
        }
        if let Some(rest) = line.strip_prefix("int:") {
            return Some(rest.trim() != "0");
        }
    }
    None
}

pub fn get_option_int(opt: &str) -> Option<i64> {
    let raw = send_command(&format!("getoption {opt}")).ok()?;
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("int:") {
            return rest.trim().parse::<i64>().ok();
        }
    }
    None
}

/// Abre o stream bloqueante de eventos `.socket2.sock` (0% CPU em repouso).
pub fn open_event_stream() -> Result<BufReader<UnixStream>, String> {
    let path = socket_path(".socket2.sock")?;
    let stream = UnixStream::connect(&path)
        .map_err(|e| format!("falha ao conectar em {}: {e}", path.display()))?;
    Ok(BufReader::new(stream))
}

/// Lê a próxima linha de evento `nome>>payload` do stream.
pub fn read_event(reader: &mut BufReader<UnixStream>, line: &mut String) -> std::io::Result<usize> {
    line.clear();
    reader.read_line(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normaliza_enderecos_hyprland() {
        assert_eq!(normalize_addr("560324724930"), "0x560324724930");
        assert_eq!(normalize_addr("0x560324724930\n"), "0x560324724930");
        assert_eq!(normalize_addr("0x0"), "");
        assert_eq!(normalize_addr(""), "");
    }
}
