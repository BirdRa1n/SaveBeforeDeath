# Piloto: SaveBeforeDeath sobre o Native Shell (nsh)

Port completo do app para o [nsh](https://nsh.dev/) (v0.7.2), um framework de UI nativa em Rust, no lugar do
Tauri + WebView2. **Não substitui o app em `src-tauri/`**, que continua sendo o produto. Este diretório existe para
comparar as duas abordagens com o mesmo backend.

## Cobertura (paridade com a interface web)

| Recurso | Status |
| --- | --- |
| Sidebar: Repositórios, Atividade, Offline (com contador), Configurações; próxima sincronização; "Sincronizar tudo"; indicador ao vivo | ✅ |
| Visão geral (Online, Offline, Com erro, Verificados e Commits puxados nas últimas 24 h), Alertas, Atividade recente | ✅ |
| Busca, filtros (Todos/Online/Offline/Com erro/Pausados), layout Grade/Lista | ✅ |
| Cards: status, último commit, branch, hash, última sincronização, aviso offline/erro, pílulas, botão de sincronizar | ✅ |
| Painel de detalhes: Sincronizar, Pausar/Retomar, Abrir pasta, Editar, Remover; status, repositório, autor, hash, copiar caminho, atividade | ✅ |
| Cadastro e edição: consulta à origin (plataforma, descrição, privado/público, estrelas, forks, data, branches, já cadastrado), nome automático, branch por chips, pasta local com "Escolher…", intervalo | ✅ |
| Remover, com opção de apagar a cópia local | ✅ |
| Configurações: pasta dos repositórios (alterar/usar padrão/abrir), iniciar com o Windows, continuar na bandeja, dados do app, versão do git | ✅ |
| Bandeja com tooltip de resumo e menu; fechar → bandeja (ou sair, conforme a configuração); `--minimized` | ✅ |
| Instância única | ✅ no app empacotado por `nsh package`; pelo `cargo build` direto não é aplicada |
| Ícones dos provedores (GitHub, GitLab, servidor Git, pasta local) e rótulo `host/caminho` em cards, detalhes e formulário | ✅ (os mesmos SVGs do app.js) |
| Atalhos de teclado `/` e `F`, anéis de progresso | ➖ simplificados (anéis viraram barras) |

## Como foi feito

- **UI em Rust puro** (template `nsh init --template rust`): sem QuickJS e sem WebView. Views nativas Win32/Direct2D.
- `store.rs`, `git.rs` e `remote.rs` são **os arquivos do Tauri**, incluídos via `#[path = "../../src-tauri/src/…"]`.
  Mudanças neles para o piloto: `PartialEq` nos modelos e `tokio::task::spawn_blocking` em vez de
  `tauri::async_runtime::spawn_blocking`. O app Tauri continua compilando.
- `sync.rs` porta o agendador e os comandos de `commands.rs`. O `app.emit("state-changed")` vira um
  `tokio::sync::watch`, que uma task da UI escuta para atualizar os signals.
- Arquivos: `lib.rs` (raiz, estado, bandeja), `views.rs` (telas), `dialogs.rs` (detalhes, formulário, remoção),
  `ui.rs` (componentes e formatação). Cerca de 2.500 linhas no total, contra cerca de 1.450 de HTML/CSS/JS.

## Rodar

```powershell
cargo run --release            # dados separados: %APPDATA%\com.savebeforedeath.nsh-pilot
nsh package --target windows   # zip + runner com instância única (instalador: precisa do Inno Setup 6)
nsh test                       # teste headless (App.test.tsx)
```

`SBD_DATA_DIR` e `SBD_REPOS_DIR` funcionam como no app Tauri. Por padrão o piloto **não** usa os dados do app
instalado, para os dois não disputarem os mesmos JSON.

## Medições (Windows 11, x86_64, mesmos repositórios de teste)

| | Tauri 2 (atual) | nsh 0.7.2 (piloto completo) |
| --- | --- | --- |
| Processos | 7 (app + 6 `msedgewebview2`) | **1** |
| Memória privada, janela aberta | ~275 MB | **~66 MB** |
| Memória privada, só na bandeja | ~300 MB | **~55–60 MB** |
| `.exe` release (`cargo build`) | **5,2 MB** | 14,2 MB (com o recurso `svg`) |
| App empacotado (`nsh package`) | instalador NSIS/MSI | runner de 31 MB, zip de 12,4 MB |
| Depende do WebView2 | sim | **não** |
| Build release | — | ~9,5 min do zero, ~3 min incremental |

## Armadilhas do nsh encontradas (e como foram contornadas)

1. **`main_window()` não é a janela**, e sim o host oculto do app. Esconder/mostrar exige guardar o
   `current_window()` capturado durante a renderização.
2. **Camadas absolutas não ficam por cima no clique.** O desenho aparece por cima, mas o clique atravessava para o
   conteúdo de baixo. Resolvido com `z_index` nas camadas (painel, formulário, confirmação, toast).
3. **`spawn` e timers morrem com o dono atual.** Uma ação que fecha o próprio diálogo cancelava a task que acabou de
   criar (a remoção não acontecia e o toast não sumia). Resolvido rodando comandos sob o dono da raiz (`spawn_root`).
4. **Leituras rastreadas dentro de `dynamic` recriam a região.** O formulário seria recriado a cada sincronização,
   perdendo o que foi digitado. Resolvido com `with_untracked`.
5. **O autostart do nsh não aceita argumentos** (grava só o caminho do `.exe` no `Run`), então não dá para usar
   `--minimized`. O piloto grava o valor no registro por conta própria, como o tauri-plugin-autostart.
6. Não há componente pronto de select/checkbox/toggle simples em Rust sem conhecer o sistema de props do `nsh-base`.
   Toggle, checkbox e chips foram feitos à mão com `view()`.
7. A documentação cobre bem o TSX; a API Rust foi descoberta lendo o código das crates. Os binários do nsh não são
   assinados e a API muda entre versões 0.x.

## Não verificado

- Clique real no ícone da bandeja e "Abrir" a partir do `--minimized` (o código chama `open.set(true)`, mas não foi
  testado com clique).
- O seletor de pasta "Escolher…" e o "Abrir pasta" abrem diálogos/Explorer do sistema; o código foi exercitado só até
  a chamada.
