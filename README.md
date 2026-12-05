# SaveBeforeDeath

App desktop para Windows que mantém **cópias locais de repositórios Git sempre atualizadas**.
Você cadastra as origins e o app faz o `fetch`/`pull` periodicamente em segundo plano. Se um repositório
sumir do remoto, sua cópia local continua salva e ele aparece como **Offline**.

Roda 100% local: sem servidor, sem conta, sem nuvem. A única comunicação externa é o próprio `git fetch`
(e, ao cadastrar uma origin do GitHub/GitLab, a consulta pública à API da plataforma).

A interface é nativa do Windows, feita com o [Native Shell (nsh)](https://nsh.dev/) em Rust: sem WebView,
em um único processo e com cerca de 60 MB de memória.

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
- Opção de iniciar com o Windows (minimizado na bandeja)
- Instância única
- Atualização automática: a cada 30 min o app consulta as releases do GitHub e mostra a faixa
  **Atualização disponível** com o botão **Atualizar** (veja [Atualizações](#atualizações))
- Bloqueio com instruções quando o Git não está instalado

## Requisitos

- Windows 10 (1809+) ou 11, x64
- [Git](https://git-scm.com/) instalado
- Para repositórios privados, as credenciais precisam já estar configuradas no Git (Git Credential Manager ou chave SSH). O app nunca pede senha.

## Desenvolvimento

Pré-requisitos: [Rust](https://rustup.rs/) (toolchain MSVC), Visual Studio Build Tools (C++) e o
[nsh](https://nsh.dev/docs/installation) 0.7.2:

```powershell
$env:NSH_VERSION = 'v0.7.2'; irm https://nsh.dev/install.ps1 | iex
```

Rodar:

```powershell
cargo run --release
```

Testes (Rust e o teste headless da interface em `App.test.tsx`):

```powershell
cargo test
nsh test
```

Gerar o instalador e a versão portátil (precisa do [Inno Setup 6](https://jrsoftware.org/isdl.php)):

```powershell
./.github/scripts/package.ps1 -Version 1.0.0
```

Os arquivos ficam em `dist/`.

### Variáveis de ambiente (opcionais, úteis para testes)

| Variável         | Padrão                                   |
| ---------------- | ---------------------------------------- |
| `SBD_DATA_DIR`   | `%APPDATA%\com.savebeforedeath.desktop`  |
| `SBD_REPOS_DIR`  | `Documentos\SaveBeforeDeath`             |

## CI e releases

- **CI** ([`ci.yml`](.github/workflows/ci.yml)): em todo PR e push no `main`, roda os testes e gera o instalador,
  disponível como artefato do run.
- **Release** ([`release.yml`](.github/workflows/release.yml)): **apenas manual**.
  1. No GitHub, abra **Actions → Release → Run workflow**
  2. Escolha a branch (normalmente `main`) e informe:
     - **Versão**: `1.0.0` (sem o `v`). Para pré-release use sufixo numérico, ex.: `1.1.0-1`
     - **Rascunho**: marcado por padrão. A release fica como rascunho para você revisar e publicar
     - **Pré-release**: marca a release como pré-lançamento
  3. O workflow valida a versão, atualiza `nsh.json`, `Cargo.toml` e `Cargo.lock`, roda os testes, gera
     `SaveBeforeDeath-<versão>-setup.exe`, `SaveBeforeDeath-<versão>-portable.zip` e `SHA256SUMS.txt` e,
     **só se tudo der certo**, commita `chore(release): vX.Y.Z`, cria a tag e a release. O texto de
     [`.github/release-notes.md`](.github/release-notes.md) vai no topo das notas; edite-o antes de cada release.

### Atualizações

O app consulta `https://api.github.com/repos/danonep2/SabeBeforeDeath/releases/latest` ao abrir e a cada 30 min
(dá para desligar em **Configurações → Verificar atualizações automaticamente**). Esse endpoint ignora rascunhos e
pré-releases, então **uma versão só chega aos usuários quando a release é publicada** e não está marcada como pré-release.

Ao clicar em **Atualizar**, o app baixa `SaveBeforeDeath-<versão>-setup.exe`, confere o hash com o `SHA256SUMS.txt`
da release, roda o instalador em modo silencioso e fecha. O app reabre sozinho ao fim da instalação. Na versão portátil
(e no `cargo run`) o botão só abre a página da release. Para isso funcionar:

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
src/
  main.rs          `cargo run`: abre o app direto no backend Win32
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
