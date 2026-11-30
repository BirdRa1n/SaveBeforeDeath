# SaveBeforeDeath

App desktop para Windows que mantém **cópias locais de repositórios Git sempre atualizadas**.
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
- Opção de iniciar com o Windows (minimizado na bandeja)
- Instância única

## Requisitos

- Windows 10/11 com [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) (já vem no Windows 11)
- [Git](https://git-scm.com/) instalado e no `PATH`
- Para repositórios privados, as credenciais precisam já estar configuradas no Git (Git Credential Manager ou chave SSH). O app nunca pede senha.

## Desenvolvimento

Pré-requisitos: [Rust](https://rustup.rs/) (toolchain MSVC), Visual Studio Build Tools (C++), e o Tauri CLI:

```powershell
cargo install tauri-cli --version "^2" --locked
```

Rodar em modo desenvolvimento:

```powershell
cd src-tauri
cargo tauri dev
```

Gerar o instalador (`.exe` NSIS e `.msi`):

```powershell
cd src-tauri
cargo tauri build
```

Os instaladores ficam em `src-tauri/target/release/bundle/`.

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
   - compila e gera `SaveBeforeDeath_<versão>_x64-setup.exe`, o `.msi` e um `SHA256SUMS.txt`
   - **só se o build der certo**: commita `chore(release): vX.Y.Z`, cria a tag `vX.Y.Z` e cria a release com notas geradas a partir dos commits

Para mudar a versão localmente sem publicar:

```powershell
./.github/scripts/set-version.ps1 -Version 0.2.0
```

### Variáveis de ambiente (opcionais, úteis para testes)

| Variável         | Padrão                                   |
| ---------------- | ---------------------------------------- |
| `SBD_DATA_DIR`   | `%APPDATA%\com.savebeforedeath.desktop`  |
| `SBD_REPOS_DIR`  | `Documentos\SaveBeforeDeath`             |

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
