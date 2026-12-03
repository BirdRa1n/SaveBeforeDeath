# SaveBeforeDeath

App desktop para Windows e Linux que mantém **cópias locais de repositórios Git sempre atualizadas**.
Você cadastra as origins e o app faz o `fetch`/`pull` periodicamente em segundo plano. Se um repositório
sumir do remoto, sua cópia local continua salva e ele aparece como **Offline**.

Roda 100% local: sem servidor, sem conta, sem nuvem. A única comunicação externa é o próprio `git fetch`.

## Funcionalidades

- Cadastro de várias origins (HTTPS, SSH ou caminho local), com branch, pasta e intervalo próprios
- Sincronização automática: `git fetch` → `git merge --ff-only` (nunca sobrescreve mudanças locais)
- Status por repositório: **Online**, **Offline** (fetch falhou: remoto removido, sem acesso ou sem rede) e **Erro** (o remoto respondeu, mas o merge falhou)
- Cards no estilo do dashboard da Vercel com último commit, branch, data do último commit e última sincronização
- Histórico de atividade (clones, novos commits, erros, repositórios que ficaram offline)
- Ícone na bandeja do sistema: fechar a janela mantém a sincronização rodando
- Opção de iniciar com o sistema (minimizado na bandeja)
- Instância única

## Requisitos

- **Windows** 10/11 com [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) (já vem no Windows 11)
- **Linux** x86_64 com WebKitGTK 4.1 (Ubuntu 22.04+, Debian 12+, Fedora 38+ ou equivalente). Os pacotes `.deb` e `.rpm` instalam as dependências; o `.AppImage` roda sem instalar
- [Git](https://git-scm.com/) instalado e no `PATH` (no Linux: `sudo apt install git`, `sudo dnf install git`…)
- Para repositórios privados, as credenciais precisam já estar configuradas no Git (Git Credential Manager, chave SSH ou outro credential helper). O app nunca pede senha.

### Observações para Linux

- **Bandeja:** o ícone usa AppIndicator. KDE, XFCE, Cinnamon e o Ubuntu mostram por padrão; no GNOME puro (ex.: Fedora) é preciso a extensão *AppIndicator and KStatusNotifierItem Support*. Sem ela, ao fechar a janela o app continua rodando: abra-o de novo pelo menu de aplicativos para trazer a janela de volta, ou desligue **Continuar na bandeja ao fechar** nas Configurações.
- **Credenciais:** normalmente não há Git Credential Manager. Para repositórios privados, use chave SSH (com `ssh-agent`) ou configure um credential helper (`git config --global credential.helper store` ou `libsecret`).
- **Renderização:** o app define `WEBKIT_DISABLE_DMABUF_RENDERER=1` por padrão, que evita a janela em branco/invisível com algumas GPUs (NVIDIA + Wayland, VMs, WSL). Para reativar, inicie com `WEBKIT_DISABLE_DMABUF_RENDERER=0`.

## Desenvolvimento

Pré-requisitos: [Rust](https://rustup.rs/) e o Tauri CLI. No **Windows**, também a toolchain MSVC e o Visual Studio Build Tools (C++). No **Linux** (Debian/Ubuntu):

```bash
sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev libxdo-dev
```

Tauri CLI:

```powershell
cargo install tauri-cli --version "^2" --locked
```

Rodar em modo desenvolvimento:

```powershell
cd src-tauri
cargo tauri dev
```

Gerar os pacotes (no Windows: `.exe` NSIS e `.msi`; no Linux: `.AppImage`, `.deb` e `.rpm`):

```powershell
cd src-tauri
cargo tauri build
```

Os pacotes ficam em `src-tauri/target/release/bundle/`. Cada sistema só gera os próprios pacotes: para os de Linux, compile no Linux (ou no WSL2).

**Testar no Linux a partir do Windows:** com WSL2 + WSLg (Ubuntu 22.04/24.04), instale as dependências acima e o Rust dentro do WSL e rode `cargo tauri dev` na pasta `src-tauri`. A janela abre no Windows. Use `CARGO_TARGET_DIR=~/sbd-target` para compilar fora de `/mnt/c` (bem mais rápido e não mistura com o `target` do Windows). Bandeja e inicialização automática não são representativas no WSL: teste esses pontos numa VM.

## Releases

As releases são geradas pelo GitHub Actions **apenas manualmente**: nenhum push, tag ou PR dispara o build.

1. No GitHub, abra **Actions → Release → Run workflow**
2. Escolha a branch (normalmente `main`) e informe:
   - **Versão**: `0.2.0` (sem o `v`). Para pré-release use sufixo numérico, ex.: `0.2.0-1` (o instalador `.msi` não aceita `-beta`)
   - **Rascunho**: marcado por padrão. A release fica como rascunho para você revisar as notas e publicar
   - **Pré-release**: marca a release como pré-lançamento
3. O workflow ([`.github/workflows/release.yml`](.github/workflows/release.yml)):
   - valida a versão e confere que a tag ainda não existe
   - atualiza a versão em `tauri.conf.json`, `Cargo.toml` e `Cargo.lock`
   - compila em paralelo no Windows (`SaveBeforeDeath_<versão>_x64-setup.exe` e `.msi`) e no Linux (`.AppImage`, `.deb` e `.rpm`, gerados no Ubuntu 22.04 para rodar em distros com glibc igual ou mais nova)
   - junta tudo e gera um `SHA256SUMS.txt`
   - **só se todos os builds derem certo**: commita `chore(release): vX.Y.Z`, cria a tag `vX.Y.Z` e cria a release com notas geradas a partir dos commits

Para mudar a versão localmente sem publicar:

```powershell
./.github/scripts/set-version.ps1 -Version 0.2.0
```

### Variáveis de ambiente (opcionais, úteis para testes)

| Variável         | Padrão no Windows                        | Padrão no Linux                                  |
| ---------------- | ---------------------------------------- | ------------------------------------------------ |
| `SBD_DATA_DIR`   | `%APPDATA%\com.savebeforedeath.desktop`  | `~/.local/share/com.savebeforedeath.desktop`     |
| `SBD_REPOS_DIR`  | `Documentos\SaveBeforeDeath`             | `~/Documentos/SaveBeforeDeath` (ou `~/SaveBeforeDeath` se não houver pasta Documentos) |

## Estrutura

```
web/                 Interface (HTML/CSS/JS puro, sem build)
src-tauri/
  src/main.rs        Janela, bandeja, plugins
  src/commands.rs    Comandos chamados pela interface
  src/sync.rs        Agendador e rotina de sincronização
  src/git.rs         Execução do git (fetch, merge, clone)
  src/store.rs       Modelos e persistência em JSON
  tauri.conf.json    Configuração do app e do instalador
```
