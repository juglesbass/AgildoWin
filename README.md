# AgildoWin (Rust)

Gerenciador nativo de janelas, pilha LIFO de minimização, **Modo Zen**, invocação inteligente de apps (`summon`), layout persistente por workspace (`scrolling` ↔ `dwindle`) e **Auto Game Mode** escrito em **Rust puro** (zero dependências externas) para Hyprland 0.57+.

Integra-se diretamente com a **AgildoDock** via `$XDG_RUNTIME_DIR/agildowin/state` (observado por `inotify`, `0%` CPU em repouso).

## Instalação (Arch / CachyOS via AUR)

```bash
paru -S agildowin
systemctl --user enable --now agildowin.service
```

## Compilar e testar localmente

```bash
cargo test
cargo build --release
install -m 755 target/release/agildowin ~/.local/bin/agildowin
```

## Comandos

- `agildowin minimize` — envia janela ativa para a área 99 (sem seguir) e empilha em LIFO.
- `agildowin restore` — traz de volta a última janela minimizada para a área atual.
- `agildowin toggle` — minimiza se houver janela focada, ou restaura a última minimizada.
- `agildowin list-minimized` / `pick-minimized` — lista ou abre seletor (`rofi`/`wofi`) das janelas minimizadas.
- `agildowin focus-prev` — volta o foco para a janela anterior (histórico real mantido pelo daemon).
- `agildowin summon <app> [cmd]` — foca/traz o app, minimiza se já estiver focado ou abre se estiver fechado.
- `agildowin toggle-layout` / `set-layout <scrolling|dwindle>` / `ws-layout` — alterna e persiste o layout por workspace.
- `agildowin zen [on|off|toggle|status]` — Modo Zen/Foco (remove gaps, bordas e arredondamento preservando valores anteriores e o Game Mode).
- `agildowin gamemode [on|off|toggle|status]` — desliga/restaura blur, sombras, animações, gaps e ativa `systemd-inhibit`.
- `agildowin daemon` — ouve `.socket2.sock` com `0%` CPU em repouso (histórico de foco, pilha LIFO sincronizada com a doca, layout por workspace, reset no `configreloaded` e Auto Game Mode para jogos Steam/Proton/Gamescope; padrões extras opcionais em `~/.config/agildowin/games.conf`).
- `agildowin status` — exibe o estado atual da sessão Hyprland.
