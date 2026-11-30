# Piloto: SaveBeforeDeath sobre o Native Shell (nsh)

Experimento para avaliar trocar o Tauri + WebView2 pelo [nsh](https://nsh.dev/) (v0.7.2), um framework de
UI nativa em Rust. **Não substitui o app em `src-tauri/`**, que continua sendo o produto.

## O que o piloto cobre

| Recurso | Status |
| --- | --- |
| Cards dos repositórios (nome, status Online/Offline/Erro, branch, último commit, última sincronização, erro) | ✅ |
| Cadastro por URL (nome e pasta automáticos, intervalo de 15 min) | ✅ |
| Agendador + `git fetch` / `merge --ff-only` em segundo plano | ✅ (o mesmo `git.rs`) |
| Persistência em JSON | ✅ (o mesmo `store.rs`, formato idêntico) |
| Botões "Sincronizar tudo", "Sincronizar" e "Abrir pasta" | ✅ |
| Ícone na bandeja (tooltip com resumo, menu Abrir / Sincronizar tudo / Sair, clique abre) | ✅ |
| Fechar a janela → continua rodando na bandeja | ✅ (testado) |
| Instância única | ✅ no app empacotado por `nsh package` (testado); pelo `cargo build` direto não é aplicada |
| Editar/remover/pausar repositório, histórico, configurações, consulta à origin, autostart, `--minimized` | ❌ fora do escopo (as APIs existem: `set_launch_at_login`, `pick_paths(OpenDialog::folders())`, `reveal_path`) |

## Como foi feito

- **UI em Rust puro** (template `nsh init --template rust`): sem QuickJS, sem WebView. Views nativas Win32/Direct2D.
- `store.rs` e `git.rs` são **os arquivos do Tauri**, incluídos via `#[path = "../../src-tauri/src/…"]`, sem nenhuma alteração.
- `sync.rs` é um porte do `src-tauri/src/sync.rs`: mesma lógica. A troca do `app.emit("state-changed")` foi para
  um `tokio::sync::watch`, que uma task da UI escuta para atualizar os signals.
- O trabalho pesado roda em `background()` (tokio); a UI é atualizada por signals (`each`, `when`).

## Rodar

```powershell
cargo run --release            # pasta de dados separada: %APPDATA%\com.savebeforedeath.nsh-pilot
```

`SBD_DATA_DIR` e `SBD_REPOS_DIR` funcionam como no app Tauri. Por padrão o piloto **não** usa os dados do app
instalado, para os dois não disputarem os mesmos JSON.

## Medições (Windows 11, x86_64, mesmos 3 repositórios: 2 locais e 1 removido)

| | Tauri 2 (atual) | nsh 0.7.2 (piloto) |
| --- | --- | --- |
| Processos | 7 (app + 6 `msedgewebview2`) | **1** |
| Memória privada, janela aberta | ~275 MB | **~60 MB** |
| Memória privada, só na bandeja | ~300 MB | **~60 MB** |
| Working set, janela aberta (soma) | ~375 MB | **~57–70 MB** |
| `.exe` release (`cargo build`) | **5,2 MB** | 10,5 MB |
| App empacotado (`nsh package`) | instalador NSIS/MSI | runner de 31 MB, zip de 12,4 MB; setup Inno só com o Inno Setup 6 instalado (gera o `.iss`); memória ~62 MB |
| Depende do WebView2 | sim | **não** |
| Build release do zero | — | ~9,5 min (`cargo`) / ~14,5 min (`nsh package`) |

## Pontos de atrito encontrados

- `main_window()` **não** é a janela: é o host oculto do app. Para esconder/mostrar é preciso guardar o
  `current_window()` capturado durante a renderização.
- A documentação cobre bem o TSX; a API Rust foi descoberta lendo o código das crates.
- Os binários do nsh não são assinados, e a API muda entre versões 0.x.
- O visual CSS (estilo Vercel) foi refeito com o estilo tipo Tailwind do nsh; não há reaproveitamento do `web/`.
