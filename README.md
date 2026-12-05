# SaveBeforeDeath

![SaveBeforeDeath: cópias locais dos seus repositórios Git, sempre atualizadas](assets/banner.png)

App desktop para Windows e Linux que mantém **cópias locais de repositórios Git sempre atualizadas**.
Você cadastra as origins e o app faz o `fetch`/`pull` periodicamente em segundo plano. Se um repositório
sumir do remoto, sua cópia local continua salva e ele aparece como **Offline**.

Roda 100% local: sem servidor, sem conta, sem nuvem. A única comunicação externa é o próprio `git fetch`
(e, ao cadastrar uma origin do GitHub/GitLab, a consulta pública à API da plataforma).

A interface é nativa (Win32 no Windows, GTK 4 no Linux), feita com o [Native Shell (nsh)](https://nsh.dev/)
em Rust: sem WebView, em um único processo e com cerca de 60 MB de memória.

## Funcionalidades

- Cadastro de várias origins (HTTPS, SSH ou caminho local), com branch, pasta e intervalo próprios; ao colar a URL
  o app consulta a origin (plataforma, descrição, visibilidade, estrelas, branches)
- Sincronização automática: `git fetch` → `git merge --ff-only` (nunca sobrescreve mudanças locais)
- Status por repositório: **Online**, **Offline** (fetch falhou: remoto removido, sem acesso ou sem rede) e **Erro** (o remoto respondeu, mas o merge falhou)
- Cards no estilo do dashboard da Vercel, com ícone da plataforma (GitHub, GitLab, Git, pasta local), último commit,
  branch, data do último commit e última sincronização; busca, filtros e layout em grade ou lista
- Painel de detalhes, pausar/retomar, editar e remover (com opção de apagar a cópia local)
- Histórico de atividade (clones, novos commits, erros, repositórios que ficaram offline)
- Ícone na bandeja do sistema: fechar a janela mantém a sincronização rodando
- Opção de iniciar com o sistema (minimizado na bandeja)
- Instância única
- Atualização automática: a cada 30 min o app consulta as releases do GitHub e mostra a faixa
  **Atualização disponível** com o botão **Atualizar** (veja [Atualizações](#atualizações))
- Bloqueio com instruções quando o Git não está instalado

## Requisitos

- **Windows** 10 (1809+) ou 11, x64
- **Linux** x86_64 com glibc 2.39+ e GTK 4.14+: Ubuntu 24.04+, Debian 13+, Fedora 40+ ou equivalente
  (o runtime do nsh não roda em distros mais antigas, como o Ubuntu 22.04)
- [Git](https://git-scm.com/) instalado (no Linux: `sudo apt install git`, `sudo dnf install git`…)
- Para repositórios privados, as credenciais precisam já estar configuradas no Git (Git Credential Manager, chave SSH
  ou outro credential helper). O app nunca pede senha.

### Linux

- **Pacotes:** `SaveBeforeDeath-<versão>-x86_64.AppImage` (roda sem instalar: `chmod +x` e abra) e
  `SaveBeforeDeath-<versão>-linux-x86_64.tar.gz` (pasta com o executável, o `.desktop` e o metainfo do AppStream).
  O GTK 4 e o WebKitGTK 6.0 não vão dentro do pacote: precisam estar instalados no sistema (o runtime do nsh
  usa os dois). No Ubuntu/Debian: `sudo apt install libgtk-4-1 libwebkitgtk-6.0-4`; no Fedora: `sudo dnf install gtk4 webkitgtk6.0`.
  Sem FUSE, rode o AppImage com `APPIMAGE_EXTRACT_AND_RUN=1`.
- **Bandeja:** o ícone usa StatusNotifierItem. KDE, XFCE, Cinnamon e o Ubuntu mostram por padrão; no GNOME puro
  (ex.: Fedora) é preciso a extensão *AppIndicator and KStatusNotifierItem Support*. Sem ela, ao fechar a janela o
  app continua rodando: abra-o de novo pelo menu de aplicativos para trazer a janela de volta, ou desligue
  **Continuar na bandeja ao fechar** nas Configurações.
- **Credenciais:** normalmente não há Git Credential Manager. Para repositórios privados, use chave SSH
  (com `ssh-agent`) ou configure um credential helper (`libsecret`, `store`…).
- **Iniciar com o sistema** cria `~/.config/autostart/SaveBeforeDeath.desktop` (num AppImage, aponta para o
  próprio `.AppImage`).

## Desenvolvimento

Pré-requisitos: [Rust](https://rustup.rs/) e o [nsh](https://nsh.dev/docs/installation) 0.7.2.

No **Windows**, também a toolchain MSVC e o Visual Studio Build Tools (C++):

```powershell
$env:NSH_VERSION = 'v0.7.2'; irm https://nsh.dev/install.ps1 | iex
```

No **Linux** (Ubuntu 24.04+/Debian), o GTK 4 de desenvolvimento e o clang:

```bash
sudo apt install build-essential libgtk-4-dev libwebkitgtk-6.0-dev clang
curl -fsSL https://nsh.dev/install.sh | NSH_VERSION=v0.7.2 sh
```

**Testar no Linux a partir do Windows:** use o WSL2 com WSLg e Ubuntu 24.04, com as dependências acima e o Rust
instalados dentro do WSL, e rode `cargo run --release` na pasta do projeto: a janela abre no Windows. Use
`CARGO_TARGET_DIR=~/sbd-target` para compilar fora de `/mnt/c` (bem mais rápido e não mistura com o `target`
do Windows). Bandeja e inicialização automática não são representativas no WSL: teste esses pontos numa VM.

Rodar:

```powershell
cargo run --release
```

Testes (Rust e o teste headless da interface em `App.test.tsx`):

```powershell
cargo test
nsh test
```

Gerar o instalador e a versão portátil do Windows (precisa do [Inno Setup 6](https://jrsoftware.org/isdl.php)):

```powershell
./.github/scripts/package.ps1 -Version 1.0.0
```

Gerar o AppImage e o `.tar.gz` do Linux (precisa do
[appimagetool](https://github.com/AppImage/appimagetool/releases) no `PATH` ou em `NSH_APPIMAGETOOL`):

```bash
./.github/scripts/package-linux.sh 1.0.0
```

Os arquivos ficam em `dist/`. Cada sistema só gera os próprios pacotes.

### Variáveis de ambiente (opcionais, úteis para testes)

| Variável         | Padrão no Windows                        | Padrão no Linux                                    |
| ---------------- | ---------------------------------------- | -------------------------------------------------- |
| `SBD_DATA_DIR`   | `%APPDATA%\com.savebeforedeath.desktop`  | `~/.local/share/com.savebeforedeath.desktop`       |
| `SBD_REPOS_DIR`  | `Documentos\SaveBeforeDeath`             | `<pasta Documentos do XDG>/SaveBeforeDeath` (sem ela, `~/SaveBeforeDeath`) |

## CI e releases

- **CI** ([`ci.yml`](.github/workflows/ci.yml)): em todo PR e push no `main`, roda os testes e gera os pacotes
  do Windows e do Linux (Ubuntu 24.04), disponíveis como artefatos do run.
- **Release** ([`release.yml`](.github/workflows/release.yml)): **apenas manual**.
  1. No GitHub, abra **Actions → Release → Run workflow**
  2. Escolha a branch (normalmente `main`) e informe:
     - **Versão**: `1.0.0` (sem o `v`). Para pré-release use sufixo numérico, ex.: `1.1.0-1`
     - **Rascunho**: marcado por padrão. A release fica como rascunho para você revisar e publicar
     - **Pré-release**: marca a release como pré-lançamento
  3. O workflow valida a versão e, em paralelo no Windows e no Linux, atualiza `nsh.json`, `Cargo.toml` e
     `Cargo.lock`, roda os testes e gera `SaveBeforeDeath-<versão>-setup.exe`, `SaveBeforeDeath-<versão>-portable.zip`,
     `SaveBeforeDeath-<versão>-x86_64.AppImage` e `SaveBeforeDeath-<versão>-linux-x86_64.tar.gz`. Depois junta tudo
     com um `SHA256SUMS.txt` e, **só se os dois builds derem certo**, commita `chore(release): vX.Y.Z`, cria a tag e a release. O texto de
     [`.github/release-notes.md`](.github/release-notes.md) vai no topo das notas; edite-o antes de cada release.

### Atualizações

O app consulta `https://api.github.com/repos/danonep2/SabeBeforeDeath/releases/latest` ao abrir e a cada 30 min
(dá para desligar em **Configurações → Verificar atualizações automaticamente**). Esse endpoint ignora rascunhos e
pré-releases, então **uma versão só chega aos usuários quando a release é publicada** e não está marcada como pré-release.

Ao clicar em **Atualizar**, o app baixa `SaveBeforeDeath-<versão>-setup.exe`, confere o hash com o `SHA256SUMS.txt`
da release, roda o instalador em modo silencioso e fecha. O app reabre sozinho ao fim da instalação. Na versão portátil
do Windows, no Linux (AppImage e `.tar.gz`) e no `cargo run`, o aviso aparece igual, mas o botão só abre a página da release. Para isso funcionar:

- o repositório precisa ser público (a consulta é anônima: 60 requisições/hora por IP);
- os nomes dos assets (`*-setup.exe` e `SHA256SUMS.txt`) não podem mudar;
- a versão é comparada pelo semver: `1.1.0-1` vem antes de `1.1.0`. O repositório e o intervalo ficam em [`src/update.rs`](src/update.rs).

Para mudar a versão localmente sem publicar:

```powershell
./.github/scripts/set-version.ps1 -Version 1.0.0
```

## Estrutura

```
nsh.json           Metadados do app para o nsh (id, versão, instância única)
assets/icon.png    Ícone do app (1024×1024)
assets/banner.png  Banner do README (2560×1280)
src/
  main.rs          `cargo run`: abre o app direto no backend nativo (Win32 ou GTK 4)
  lib.rs           Raiz da interface: estado, janela e bandeja
  views.rs         Telas: repositórios, atividade, offline e configurações
  dialogs.rs       Detalhes, formulário, remoção e bloqueio sem Git
  ui.rs            Componentes, ícones e formatação
  sync.rs          Agendador, sincronização e comandos da interface
  git.rs           Execução do git (fetch, merge, clone)
  remote.rs        Consulta da origin antes do cadastro
  update.rs        Atualização automática pelas releases do GitHub
  store.rs         Modelos e persistência em JSON
App.test.tsx       Teste headless da interface (`nsh test`)
```
