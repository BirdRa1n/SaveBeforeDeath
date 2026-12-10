//! `sbdeath` — CLI do SaveBeforeDeath.
//!
//! Faz as mesmas ações da interface, no mesmo banco SQLite. Pode rodar com o
//! app aberto ou fechado: as gravações são transações e a sincronização de
//! cada repositório é reservada no banco, então os dois não se atropelam. O
//! app percebe as mudanças em até 2 segundos e atualiza a janela.

mod fmt;
mod system;
mod web;
mod winpath;

use std::{
    io::{IsTerminal, Write},
    path::PathBuf,
    process::ExitCode,
};

use clap::{Parser, Subcommand, ValueEnum};
use sbd_core::{
    db::{self, Db},
    git, paths, remote,
    service::{self, CreateRepo, UpdateRepo},
    store::{self, EventKind, Repo, Status},
};
use serde_json::{json, Value};

// ───────────────────────── argumentos ─────────────────────────

#[derive(Parser)]
#[command(
    name = "sbdeath",
    version,
    about = "SaveBeforeDeath pelo terminal: mantém cópias locais de repositórios Git sempre atualizadas.",
    after_help = "Os repositórios podem ser indicados pelo nome, pelo id ou pelo começo do id.\n\
                  Códigos de saída: 0 ok · 1 erro · 2 uso incorreto · 3 git não encontrado · 4 sincronização com falha"
)]
struct Cli {
    /// Saída em JSON (para scripts)
    #[arg(long, global = true)]
    json: bool,

    /// Pasta de dados (padrão: SBD_DATA_DIR ou a pasta de dados do sistema)
    #[arg(long, global = true, value_name = "PASTA")]
    data_dir: Option<PathBuf>,

    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Lista os repositórios
    #[command(visible_alias = "ls")]
    List {
        /// Mostra só os repositórios nessa situação
        #[arg(long, short, value_enum)]
        status: Option<StatusFilter>,
        /// Filtra por nome, URL, branch ou mensagem do último commit
        #[arg(long, short = 'q')]
        search: Option<String>,
    },
    /// Lista os repositórios cujo remoto está inacessível
    Offline,
    /// Mostra os detalhes de um repositório
    Show { repo: String },
    /// Consulta uma origin antes de cadastrar (plataforma, branches, descrição…)
    Inspect { url: String },
    /// Cadastra um repositório e faz o primeiro clone
    Add {
        /// URL HTTPS, SSH ou caminho local
        url: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        description: Option<String>,
        /// Branch a acompanhar (padrão: a branch padrão do remoto)
        #[arg(long, short)]
        branch: Option<String>,
        /// Pasta do clone (relativa à pasta dos repositórios ou absoluta)
        #[arg(long)]
        path: Option<PathBuf>,
        /// Intervalo entre sincronizações: 15, 30m, 2h, 1d (padrão: 15 min)
        #[arg(long, short, value_parser = parse_interval)]
        interval: Option<u64>,
        /// Só cadastra; o clone fica para o app ou para `sbdeath sync`
        #[arg(long)]
        no_sync: bool,
    },
    /// Altera um repositório
    Edit {
        repo: String,
        #[arg(long)]
        name: Option<String>,
        /// Texto vazio remove a descrição (use --description=)
        #[arg(long)]
        description: Option<String>,
        #[arg(long)]
        url: Option<String>,
        /// Texto vazio volta para a branch padrão do remoto (use --branch=)
        #[arg(long, short)]
        branch: Option<String>,
        /// Intervalo entre sincronizações: 15, 30m, 2h, 1d
        #[arg(long, short, value_parser = parse_interval)]
        interval: Option<u64>,
    },
    /// Pausa a sincronização automática de um repositório
    Pause { repo: String },
    /// Retoma a sincronização automática de um repositório
    Resume { repo: String },
    /// Sincroniza agora (fetch + merge fast-forward)
    Sync {
        /// Repositórios a sincronizar
        repos: Vec<String>,
        /// Todos os repositórios que não estão pausados
        #[arg(long, short, conflicts_with = "repos")]
        all: bool,
    },
    /// Remove um repositório do SaveBeforeDeath
    #[command(visible_alias = "rm")]
    Remove {
        repo: String,
        /// Também apaga a pasta do clone
        #[arg(long)]
        delete_files: bool,
        /// Não pede confirmação
        #[arg(long, short)]
        yes: bool,
    },
    /// Abre a pasta de um repositório no gerenciador de arquivos
    Open {
        #[arg(required_unless_present_any = ["repos", "data"])]
        repo: Option<String>,
        /// Abre a pasta onde os repositórios são clonados
        #[arg(long, conflicts_with_all = ["repo", "data"])]
        repos: bool,
        /// Abre a pasta de dados do SaveBeforeDeath
        #[arg(long, conflicts_with_all = ["repo", "repos"])]
        data: bool,
    },
    /// Mostra o caminho da pasta de um repositório
    Path { repo: String },
    /// Mostra o histórico de atividade
    Activity {
        /// Só deste repositório
        #[arg(long, short)]
        repo: Option<String>,
        /// Só deste tipo de evento
        #[arg(long, short, value_enum)]
        kind: Option<KindFilter>,
        /// Quantidade de eventos
        #[arg(long, short = 'n', default_value_t = 20)]
        limit: usize,
    },
    /// Mostra ou altera as configurações
    Config {
        #[command(subcommand)]
        action: Option<ConfigCmd>,
    },
    /// Verifica o git e as pastas do SaveBeforeDeath
    Doctor {
        /// Abre a página de download do Git
        #[arg(long)]
        download: bool,
    },
    /// Abre o app desktop
    Gui,
    /// Painel de gerenciamento pelo navegador (para servidores); também sincroniza no intervalo
    #[command(args_conflicts_with_subcommands = true)]
    Web {
        #[command(subcommand)]
        action: Option<WebCmd>,
        /// Endereço onde escutar; use 0.0.0.0 para aceitar conexões da rede
        #[arg(long, default_value = "127.0.0.1", env = "SBD_WEB_HOST")]
        host: String,
        /// Porta
        #[arg(long, short, default_value_t = 7878, env = "SBD_WEB_PORT")]
        port: u16,
        /// Não sincroniza automaticamente (só o painel)
        #[arg(long)]
        no_scheduler: bool,
        /// Nome de host aceito no modo sem senha, além de IPs e localhost (pode repetir)
        #[arg(long = "allowed-host", value_name = "HOST")]
        allowed_hosts: Vec<String>,
        /// Usa o IP do cabeçalho X-Forwarded-For (só atrás de um proxy reverso)
        #[arg(long)]
        trust_proxy: bool,
        /// Marca o cookie de sessão como Secure (quando servido por HTTPS)
        #[arg(long)]
        secure_cookie: bool,
    },
    /// Usado pelo instalador do Windows (não aparece na ajuda)
    #[command(name = "__installer", hide = true)]
    Installer {
        #[command(subcommand)]
        action: InstallerCmd,
    },
}

#[derive(Subcommand)]
enum InstallerCmd {
    /// Coloca a pasta do sbdeath no PATH do usuário
    PathAdd {
        /// Pasta a usar (padrão: a pasta deste executável)
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Tira a pasta do sbdeath do PATH do usuário
    PathRemove {
        #[arg(long)]
        dir: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum WebCmd {
    /// Apaga usuário e senha do painel web; o próximo acesso pede para configurar de novo
    Reset {
        /// Não pede confirmação
        #[arg(long, short)]
        yes: bool,
    },
}

#[derive(Subcommand)]
enum ConfigCmd {
    /// Altera uma configuração
    Set { key: ConfigKey, value: String },
    /// Volta uma configuração para o padrão
    Reset { key: ConfigKey },
}

#[derive(Clone, Copy, ValueEnum)]
enum ConfigKey {
    /// Pasta onde novos repositórios são clonados (caminho absoluto)
    ReposDir,
    /// Fechar a janela mantém o app na bandeja (on/off)
    CloseToTray,
    /// Abrir o app ao iniciar o sistema (on/off)
    Autostart,
    /// Procurar versões novas do app a cada 30 min (on/off)
    AutoUpdate,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum StatusFilter {
    Online,
    Offline,
    Error,
    Paused,
    Syncing,
    Pending,
}

#[derive(Clone, Copy, ValueEnum)]
enum KindFilter {
    Added,
    Removed,
    Clone,
    Pull,
    Error,
    Offline,
}

impl From<KindFilter> for EventKind {
    fn from(k: KindFilter) -> Self {
        match k {
            KindFilter::Added => EventKind::Added,
            KindFilter::Removed => EventKind::Removed,
            KindFilter::Clone => EventKind::Clone,
            KindFilter::Pull => EventKind::Pull,
            KindFilter::Error => EventKind::Error,
            KindFilter::Offline => EventKind::Offline,
        }
    }
}

/// `15` / `15m` = minutos, `2h` = horas, `1d` = dias.
fn parse_interval(s: &str) -> Result<u64, String> {
    let s = s.trim().to_lowercase();
    let (num, mult) = match s.chars().last() {
        Some('m') => (&s[..s.len() - 1], 1),
        Some('h') => (&s[..s.len() - 1], 60),
        Some('d') => (&s[..s.len() - 1], 1440),
        _ => (s.as_str(), 1),
    };
    let n: u64 = num.trim().parse().map_err(|_| "use minutos (15), 30m, 2h ou 1d".to_string())?;
    let total = n * mult;
    if total == 0 || total > service::MAX_INTERVAL_MINUTES {
        return Err("o intervalo vai de 1 minuto a 7 dias".into());
    }
    Ok(total)
}

fn parse_bool(s: &str) -> Result<bool, Fail> {
    match s.trim().to_lowercase().as_str() {
        "on" | "true" | "1" | "sim" | "s" | "yes" | "y" => Ok(true),
        "off" | "false" | "0" | "não" | "nao" | "n" | "no" => Ok(false),
        _ => Err(Fail::usage(format!("valor inválido: {s} (use on ou off)"))),
    }
}

// ───────────────────────── erros e saída ─────────────────────────

struct Fail {
    code: u8,
    msg: String,
}

impl Fail {
    fn usage(msg: impl Into<String>) -> Self {
        Fail { code: 2, msg: msg.into() }
    }
}

impl From<String> for Fail {
    fn from(msg: String) -> Self {
        Fail { code: 1, msg }
    }
}
impl From<&str> for Fail {
    fn from(msg: &str) -> Self {
        Fail { code: 1, msg: msg.into() }
    }
}
impl From<db::Error> for Fail {
    fn from(e: db::Error) -> Self {
        Fail { code: 1, msg: e.0 }
    }
}

const EXIT_NO_GIT: u8 = 3;
const EXIT_SYNC_FAILED: u8 = 4;

type CliResult = Result<(), Fail>;

fn print_json(v: &impl serde::Serialize) {
    println!("{}", serde_json::to_string_pretty(v).unwrap_or_else(|_| "null".into()));
}

/// Repositório em JSON com o campo `health` (a situação que a interface mostra).
fn repo_json(r: &Repo) -> Value {
    let mut v = serde_json::to_value(r).unwrap_or(Value::Null);
    v["health"] = json!(fmt::health(r).0);
    v
}

// ───────────────────────── contexto ─────────────────────────

struct Ctx {
    db: Db,
    data_dir: PathBuf,
    default_repos_dir: PathBuf,
    owner: String,
    json: bool,
}

impl Ctx {
    async fn repos(&self) -> Result<Vec<Repo>, Fail> {
        Ok(service::list_repos(&self.db).await?)
    }

    async fn find(&self, query: &str) -> Result<Repo, Fail> {
        resolve(&self.repos().await?, query).cloned()
    }

    async fn repos_dir(&self) -> Result<PathBuf, Fail> {
        Ok(service::repos_dir(&self.db, &self.default_repos_dir).await?)
    }
}

/// Acha um repositório por id, nome (sem diferenciar maiúsculas), nome da
/// pasta, começo do id ou parte do nome, nessa ordem. Se mais de um combinar,
/// pede para ser mais específico.
fn resolve<'a>(repos: &'a [Repo], query: &str) -> Result<&'a Repo, Fail> {
    let q = query.trim();
    let ql = q.to_lowercase();
    let slug = store::slug(q);
    let tiers: [&dyn Fn(&Repo) -> bool; 5] = [
        &|r| r.id == q,
        &|r| r.name.to_lowercase() == ql,
        &|r| store::slug(&r.name) == slug || PathBuf::from(&r.path).file_name().is_some_and(|f| f.to_string_lossy().to_lowercase() == ql),
        &|r| q.len() >= 4 && r.id.starts_with(&ql),
        &|r| !ql.is_empty() && r.name.to_lowercase().contains(&ql),
    ];
    for matches in tiers {
        let found: Vec<&Repo> = repos.iter().filter(|r| matches(r)).collect();
        match found.len() {
            0 => continue,
            1 => return Ok(found[0]),
            _ => {
                let list = found.iter().map(|r| format!("  {}  {}", fmt::short_id(&r.id), r.name)).collect::<Vec<_>>();
                return Err(format!("\"{q}\" combina com mais de um repositório; use o id:\n{}", list.join("\n")).into());
            }
        }
    }
    Err(format!("repositório não encontrado: {q} (veja `sbdeath list`)").into())
}

async fn ensure_git() -> CliResult {
    if git::check().await.is_some() {
        return Ok(());
    }
    Err(Fail {
        code: EXIT_NO_GIT,
        msg: format!("Git não encontrado. Instale o Git ({}) ou rode `sbdeath doctor --download`.", git::DOWNLOAD_URL),
    })
}

// ───────────────────────── main ─────────────────────────

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(f) => {
            if !f.msg.is_empty() {
                eprintln!("erro: {}", f.msg);
            }
            ExitCode::from(f.code)
        }
    }
}

async fn run(cli: Cli) -> CliResult {
    // `doctor` e `gui` funcionam mesmo se o banco não abrir.
    let data_dir = cli.data_dir.clone().unwrap_or_else(paths::data_dir);
    match &cli.cmd {
        Cmd::Doctor { download } => return doctor(&data_dir, *download, cli.json).await,
        // O instalador não deve criar pasta de dados nem banco.
        Cmd::Installer { action } => return installer(action),
        Cmd::Gui => {
            let exe = system::launch_gui()?;
            if !cli.json {
                println!("Abrindo {}", exe.display());
            }
            return Ok(());
        }
        _ => {}
    }

    let db = Db::open(&data_dir)?;
    let ctx = Ctx {
        db,
        default_repos_dir: paths::default_repos_dir(&data_dir),
        data_dir,
        owner: service::new_owner("cli"),
        json: cli.json,
    };

    match cli.cmd {
        Cmd::List { status, search } => list(&ctx, status, search).await,
        Cmd::Offline => list(&ctx, Some(StatusFilter::Offline), None).await,
        Cmd::Show { repo } => show(&ctx, &repo).await,
        Cmd::Inspect { url } => inspect(&ctx, &url).await,
        Cmd::Add { url, name, description, branch, path, interval, no_sync } => {
            let input = CreateRepo {
                url,
                name,
                description,
                branch,
                path: path.map(|p| p.display().to_string()),
                parent_dir: None,
                interval_minutes: interval,
            };
            add(&ctx, input, no_sync).await
        }
        Cmd::Edit { repo, name, description, url, branch, interval } => {
            let input = UpdateRepo { name, description, url, branch, interval_minutes: interval, paused: None };
            if input.name.is_none()
                && input.description.is_none()
                && input.url.is_none()
                && input.branch.is_none()
                && input.interval_minutes.is_none()
            {
                return Err(Fail::usage("nada para alterar (veja `sbdeath edit --help`)"));
            }
            edit(&ctx, &repo, input, "Atualizado").await
        }
        Cmd::Pause { repo } => {
            edit(&ctx, &repo, UpdateRepo { paused: Some(true), ..Default::default() }, "Pausado").await
        }
        Cmd::Resume { repo } => {
            edit(&ctx, &repo, UpdateRepo { paused: Some(false), ..Default::default() }, "Retomado").await
        }
        Cmd::Sync { repos, all } => sync(&ctx, repos, all).await,
        Cmd::Remove { repo, delete_files, yes } => remove(&ctx, &repo, delete_files, yes).await,
        Cmd::Open { repo, repos, data } => open(&ctx, repo, repos, data).await,
        Cmd::Path { repo } => {
            let r = ctx.find(&repo).await?;
            if ctx.json {
                print_json(&json!({ "path": r.path }));
            } else {
                println!("{}", r.path);
            }
            Ok(())
        }
        Cmd::Activity { repo, kind, limit } => activity(&ctx, repo, kind, limit).await,
        Cmd::Config { action } => config(&ctx, action).await,
        Cmd::Web { action: Some(WebCmd::Reset { yes }), .. } => web_reset(&ctx, yes),
        Cmd::Web { action: None, host, port, no_scheduler, allowed_hosts, trust_proxy, secure_cookie } => {
            let opts = web::Options { host, port, scheduler: !no_scheduler, allowed_hosts, trust_proxy, secure_cookie };
            Ok(web::serve(ctx.db.clone(), ctx.data_dir.clone(), ctx.default_repos_dir.clone(), opts).await?)
        }
        Cmd::Doctor { .. } | Cmd::Gui | Cmd::Installer { .. } => unreachable!(),
    }
}

// ───────────────────────── comandos ─────────────────────────

async fn list(ctx: &Ctx, status: Option<StatusFilter>, search: Option<String>) -> CliResult {
    let q = search.unwrap_or_default().trim().to_lowercase();
    let repos: Vec<Repo> = ctx
        .repos()
        .await?
        .into_iter()
        .filter(|r| match status {
            None => true,
            // Mesmos filtros da interface.
            Some(StatusFilter::Online) => r.remote_online == Some(true),
            Some(StatusFilter::Offline) => r.remote_online == Some(false),
            Some(StatusFilter::Error) => fmt::health(r).0 == "error",
            Some(StatusFilter::Paused) => r.paused,
            Some(StatusFilter::Syncing) => r.status == Status::Syncing,
            Some(StatusFilter::Pending) => fmt::health(r).0 == "pending",
        })
        .filter(|r| {
            q.is_empty()
                || [Some(&r.name), Some(&r.url), r.branch.as_ref(), r.current_branch.as_ref(), r.last_commit.as_ref().map(|c| &c.message)]
                    .into_iter()
                    .flatten()
                    .any(|v| v.to_lowercase().contains(&q))
        })
        .collect();

    if ctx.json {
        print_json(&repos.iter().map(repo_json).collect::<Vec<_>>());
        return Ok(());
    }
    if repos.is_empty() {
        let any = !ctx.repos().await?.is_empty();
        println!(
            "{}",
            if any { "Nenhum repositório com esse filtro." } else { "Nenhum repositório cadastrado. Use `sbdeath add <url>`." }
        );
        return Ok(());
    }
    let rows: Vec<Vec<String>> = repos
        .iter()
        .map(|r| {
            let commit = r
                .last_commit
                .as_ref()
                .map(|c| format!("{} {}", c.short_hash, fmt::truncate(&c.message, 40)))
                .unwrap_or_else(|| "—".into());
            vec![
                r.name.clone(),
                fmt::health(r).1.to_string(),
                r.current_branch.clone().or(r.branch.clone()).unwrap_or_else(|| "—".into()),
                commit,
                fmt::ago(r.last_sync),
                fmt::short_id(&r.id).to_string(),
            ]
        })
        .collect();
    println!("{}", fmt::table(&["NOME", "SITUAÇÃO", "BRANCH", "ÚLTIMO COMMIT", "SINCRONIZADO", "ID"], &rows));
    Ok(())
}

async fn show(ctx: &Ctx, query: &str) -> CliResult {
    let r = ctx.find(query).await?;
    let events = {
        let id = r.id.clone();
        ctx.db.call(move |c| db::query_activity(c, Some(&id), None, 5)).await?
    };
    if ctx.json {
        let mut v = repo_json(&r);
        v["activity"] = serde_json::to_value(&events).unwrap_or_default();
        print_json(&v);
        return Ok(());
    }

    let mut pairs: Vec<(&str, String)> = vec![("ID", r.id.clone()), ("URL", r.url.clone())];
    if let Some(d) = &r.description {
        pairs.push(("Descrição", d.clone()));
    }
    let branch = match (&r.current_branch, &r.branch) {
        (Some(cur), Some(cfg)) if cur != cfg => format!("{cur} (configurada: {cfg})"),
        (Some(cur), None) => format!("{cur} (padrão do remoto)"),
        (cur, cfg) => cur.clone().or(cfg.clone()).unwrap_or_else(|| "padrão do remoto".into()),
    };
    pairs.push(("Branch", branch));
    pairs.push(("Pasta", r.path.clone()));
    pairs.push((
        "Intervalo",
        if r.paused { format!("{} (pausado)", fmt::interval(r.interval_minutes)) } else { fmt::interval(r.interval_minutes) },
    ));
    if let Some(c) = &r.last_commit {
        let when = chrono::DateTime::parse_from_rfc3339(&c.date)
            .map(|d| fmt::ago(Some(d.with_timezone(&chrono::Utc))))
            .unwrap_or_else(|_| c.date.clone());
        pairs.push(("Último commit", format!("{} {} — {}, {}", c.short_hash, fmt::truncate(&c.message, 60), c.author, when)));
    }
    pairs.push((
        "Última sincronização",
        r.last_sync.map(|d| format!("{} ({})", fmt::ago(Some(d)), fmt::local(d))).unwrap_or_else(|| "nunca".into()),
    ));
    if !r.paused && r.status != Status::Syncing {
        let next = r.last_attempt.map(|t| t + chrono::Duration::minutes(r.interval_minutes as i64));
        let when = match next {
            Some(n) if n > chrono::Utc::now() => fmt::ago(Some(n)),
            _ => "na próxima verificação do app".into(),
        };
        pairs.push(("Próxima (pelo app)", when));
    }
    pairs.push((
        "Remoto",
        match r.remote_online {
            Some(true) => "respondendo ao fetch".into(),
            Some(false) => format!("inacessível {}", fmt::ago(r.offline_since)),
            None => "ainda não verificado".into(),
        },
    ));
    if let Some(e) = &r.last_error {
        pairs.push(("Erro", git::first_line(e)));
    }
    pairs.push(("Commits baixados", r.total_pulled.to_string()));
    pairs.push(("Cadastrado em", fmt::local(r.created_at)));

    println!("{}  [{}]", r.name, fmt::health(&r).1);
    println!("{}", fmt::kv(&pairs));
    if !events.is_empty() {
        println!("\n  Atividade recente");
        for e in events {
            println!("    {}  {}", fmt::local(e.at), e.message);
        }
    }
    Ok(())
}

async fn inspect(ctx: &Ctx, url: &str) -> CliResult {
    let url = url.trim();
    service::validate_url(url)?;
    ensure_git().await?;
    let info = remote::inspect(url).await;
    let registered = ctx.repos().await?.into_iter().find(|r| r.url == url).map(|r| r.name);
    if ctx.json {
        let mut v = serde_json::to_value(&info).unwrap_or_default();
        v["registered_as"] = json!(registered);
        print_json(&v);
        return Ok(());
    }
    print_remote(&info);
    if let Some(name) = registered {
        println!("\n  Essa origin já está cadastrada como \"{name}\".");
    }
    if !info.reachable {
        return Err(Fail { code: 1, msg: String::new() });
    }
    Ok(())
}

fn print_remote(info: &remote::RemoteInfo) {
    let title = info.full_name.clone().or(info.host.clone()).unwrap_or_else(|| info.name.clone());
    println!("{title}  [{}]", info.provider_label);
    let mut pairs: Vec<(&str, String)> = Vec::new();
    if let Some(d) = &info.description {
        pairs.push(("Descrição", d.clone()));
    }
    let mut tags = Vec::new();
    match info.private {
        Some(true) => tags.push("privado".to_string()),
        Some(false) => tags.push("público".to_string()),
        None => {}
    }
    if info.archived == Some(true) {
        tags.push("arquivado".into());
    }
    if let Some(l) = &info.language {
        tags.push(l.clone());
    }
    if let Some(s) = info.stars {
        tags.push(format!("★ {s}"));
    }
    if let Some(f) = info.forks {
        tags.push(format!("{f} forks"));
    }
    if !tags.is_empty() {
        pairs.push(("Detalhes", tags.join(" · ")));
    }
    if let Some(u) = &info.updated_at {
        let when = chrono::DateTime::parse_from_rfc3339(u).map(|d| fmt::ago(Some(d.with_timezone(&chrono::Utc)))).unwrap_or(u.clone());
        pairs.push(("Atualizado", when));
    }
    if let Some(w) = &info.web_url {
        pairs.push(("Página", w.clone()));
    }
    if info.reachable {
        let n = info.branches.len();
        let mut b = format!("{n} no remoto");
        if let Some(d) = &info.default_branch {
            b.push_str(&format!(" · padrão: {d}"));
        }
        if n == 0 {
            b.push_str(" · repositório vazio");
        }
        pairs.push(("Branches", b));
        if n > 0 {
            let mut shown: Vec<&str> = info.branches.iter().take(15).map(String::as_str).collect();
            if n > 15 {
                shown.push("…");
            }
            pairs.push(("", shown.join(", ")));
        }
    } else {
        pairs.push(("Acesso", info.error.clone().unwrap_or_else(|| "erro desconhecido".into())));
    }
    println!("{}", fmt::kv(&pairs));
}

async fn add(ctx: &Ctx, mut input: CreateRepo, no_sync: bool) -> CliResult {
    let url = input.url.trim().to_string();
    service::validate_url(&url)?;
    ensure_git().await?;

    // Como na interface: consulta a origin para sugerir nome e descrição.
    if input.name.is_none() || input.description.is_none() {
        if !ctx.json {
            println!("Consultando {url}…");
        }
        let info = remote::inspect(&url).await;
        if input.name.is_none() {
            input.name = Some(info.name.clone());
        }
        if input.description.is_none() {
            input.description = info.description.clone();
        }
        if !info.reachable && !ctx.json {
            println!(
                "Aviso: o remoto não respondeu ({}). O repositório será cadastrado mesmo assim.",
                info.error.as_deref().unwrap_or("erro desconhecido")
            );
        }
    }

    let repo = service::create_repo(&ctx.db, ctx.default_repos_dir.clone(), input).await?;
    if !ctx.json {
        println!("✓ Cadastrado: {} → {}", repo.name, repo.path);
    }
    if no_sync {
        if ctx.json {
            print_json(&repo_json(&repo));
        } else {
            println!("O clone será feito pelo app ou com `sbdeath sync {}`.", fmt::short_id(&repo.id));
        }
        return Ok(());
    }
    let results = run_syncs(ctx, vec![repo]).await;
    finish_syncs(ctx, results)
}

async fn edit(ctx: &Ctx, query: &str, input: UpdateRepo, verb: &str) -> CliResult {
    let r = ctx.find(query).await?;
    let updated = service::update_repo(&ctx.db, r.id, input).await?;
    if ctx.json {
        print_json(&repo_json(&updated));
    } else {
        println!("✓ {verb}: {}", updated.name);
    }
    Ok(())
}

async fn remove(ctx: &Ctx, query: &str, delete_files: bool, yes: bool) -> CliResult {
    let r = ctx.find(query).await?;
    if !yes {
        if !std::io::stdin().is_terminal() {
            return Err(Fail::usage("confirme com --yes para remover sem perguntar"));
        }
        let what = if delete_files {
            format!("Remover \"{}\" e APAGAR a pasta {}? [s/N] ", r.name, r.path)
        } else {
            format!("Remover \"{}\" do SaveBeforeDeath? A pasta {} será mantida. [s/N] ", r.name, r.path)
        };
        print!("{what}");
        let _ = std::io::stdout().flush();
        let mut answer = String::new();
        std::io::stdin().read_line(&mut answer).map_err(|e| e.to_string())?;
        if !matches!(answer.trim().to_lowercase().as_str(), "s" | "sim" | "y" | "yes") {
            println!("Cancelado.");
            return Ok(());
        }
    }
    let (removed, files_deleted) = service::delete_repo(&ctx.db, r.id, delete_files).await?;
    if ctx.json {
        print_json(&json!({ "removed": repo_json(&removed), "files_deleted": files_deleted }));
        return Ok(());
    }
    println!("✓ Removido: {}", removed.name);
    if delete_files {
        if files_deleted {
            println!("  Pasta apagada: {}", removed.path);
        } else {
            println!("  A pasta não foi apagada (não existe ou não é um repositório git): {}", removed.path);
        }
    }
    Ok(())
}

async fn open(ctx: &Ctx, repo: Option<String>, repos: bool, data: bool) -> CliResult {
    let path = if repos {
        ctx.repos_dir().await?
    } else if data {
        ctx.data_dir.clone()
    } else {
        PathBuf::from(ctx.find(repo.as_deref().unwrap_or_default()).await?.path)
    };
    if !path.exists() {
        return Err(format!("A pasta ainda não existe: {}", path.display()).into());
    }
    system::open(&path.display().to_string())?;
    if ctx.json {
        print_json(&json!({ "opened": path }));
    }
    Ok(())
}

async fn activity(ctx: &Ctx, repo: Option<String>, kind: Option<KindFilter>, limit: usize) -> CliResult {
    let repo_id = match repo {
        Some(q) => Some(ctx.find(&q).await?.id),
        None => None,
    };
    let kind = kind.map(EventKind::from);
    let events = ctx.db.call(move |c| db::query_activity(c, repo_id.as_deref(), kind, limit.max(1))).await?;
    if ctx.json {
        print_json(&events);
        return Ok(());
    }
    if events.is_empty() {
        println!("Nenhuma atividade ainda.");
        return Ok(());
    }
    let rows: Vec<Vec<String>> = events
        .iter()
        .map(|e| vec![fmt::local(e.at), e.kind.as_str().to_string(), e.repo_name.clone(), fmt::truncate(&e.message, 80)])
        .collect();
    println!("{}", fmt::table(&["QUANDO", "TIPO", "REPOSITÓRIO", "MENSAGEM"], &rows));
    Ok(())
}

// ───────────────────────── sincronização ─────────────────────────

#[allow(clippy::large_enum_variant)] // poucos itens, vida curta
enum SyncResult {
    /// Sincronizou; `event` é o que foi registrado na atividade (se houve mudança).
    Done { after: Repo, event: Option<sbd_core::store::Event> },
    /// Outro processo (o app, por exemplo) já está sincronizando.
    Busy(Repo),
    /// Removido ou reserva perdida no meio do caminho.
    Gone(Repo),
    Failed(Repo, String),
}

async fn sync(ctx: &Ctx, queries: Vec<String>, all: bool) -> CliResult {
    let repos = ctx.repos().await?;
    let targets: Vec<Repo> = if all {
        repos.into_iter().filter(|r| !r.paused).collect()
    } else if queries.is_empty() {
        return Err(Fail::usage("informe os repositórios ou use --all"));
    } else {
        let mut out: Vec<Repo> = Vec::new();
        for q in &queries {
            let r = resolve(&repos, q)?;
            if !out.iter().any(|o| o.id == r.id) {
                out.push(r.clone());
            }
        }
        out
    };
    if targets.is_empty() {
        if !ctx.json {
            println!("Nada para sincronizar.");
        } else {
            print_json(&Vec::<Value>::new());
        }
        return Ok(());
    }
    ensure_git().await?;
    let results = run_syncs(ctx, targets).await;
    finish_syncs(ctx, results)
}

/// Sincroniza em paralelo e mostra cada resultado assim que termina.
async fn run_syncs(ctx: &Ctx, repos: Vec<Repo>) -> Vec<SyncResult> {
    let mut set = tokio::task::JoinSet::new();
    for repo in repos {
        let (db, owner, quiet) = (ctx.db.clone(), ctx.owner.clone(), ctx.json);
        set.spawn(async move {
            let claimed = match service::claim_sync(&db, &repo.id, &owner).await {
                Ok(Some(c)) => c,
                Ok(None) => {
                    let exists = db.call({
                        let id = repo.id.clone();
                        move |c| db::get_repo(c, &id)
                    });
                    return match exists.await {
                        Ok(Some(_)) => SyncResult::Busy(repo),
                        _ => SyncResult::Gone(repo),
                    };
                }
                Err(e) => return SyncResult::Failed(repo, e),
            };
            if !quiet {
                let what = if claimed.last_commit.is_none() { "clonando" } else { "sincronizando" };
                println!("→ {}: {what}…", repo.name);
            }
            match service::run_claimed_sync(&db, claimed, &owner).await {
                Ok(Some((after, event))) => SyncResult::Done { after, event },
                Ok(None) => SyncResult::Gone(repo),
                Err(e) => SyncResult::Failed(repo, e),
            }
        });
    }
    let mut results = Vec::new();
    while let Some(joined) = set.join_next().await {
        let Ok(result) = joined else { continue };
        if !ctx.json {
            println!("{}", describe(&result));
        }
        results.push(result);
    }
    results
}

fn describe(result: &SyncResult) -> String {
    match result {
        SyncResult::Done { after, event } => match after.status {
            Status::Ok => {
                // Mesmo texto que aparece na atividade da interface.
                let what = event.as_ref().map(|e| e.message.clone()).unwrap_or_else(|| "já estava atualizado".into());
                format!("✓ {}: {what}", after.name)
            }
            Status::Offline => format!(
                "✗ {}: offline — {}",
                after.name,
                git::first_line(after.last_error.as_deref().unwrap_or("remoto inacessível"))
            ),
            _ => format!("✗ {}: erro — {}", after.name, git::first_line(after.last_error.as_deref().unwrap_or("falha desconhecida"))),
        },
        SyncResult::Busy(r) => format!("⋯ {}: já está sendo sincronizado por outro processo (o app?)", r.name),
        SyncResult::Gone(r) => format!("✗ {}: foi removido durante a sincronização", r.name),
        SyncResult::Failed(r, e) => format!("✗ {}: {e}", r.name),
    }
}

fn finish_syncs(ctx: &Ctx, results: Vec<SyncResult>) -> CliResult {
    let failed = results.iter().any(|r| match r {
        SyncResult::Done { after, .. } => after.status != Status::Ok,
        SyncResult::Busy(_) => false,
        SyncResult::Gone(_) | SyncResult::Failed(..) => true,
    });
    if ctx.json {
        let out: Vec<Value> = results
            .iter()
            .map(|r| match r {
                SyncResult::Done { after, event } => json!({
                    "id": after.id, "name": after.name,
                    "result": after.status.as_str(),
                    "pulled": after.last_pulled,
                    "cloned": event.as_ref().is_some_and(|e| matches!(e.kind, EventKind::Clone)),
                    "message": event.as_ref().map(|e| &e.message),
                    "error": after.last_error,
                    "repo": repo_json(after),
                }),
                SyncResult::Busy(r) => json!({ "id": r.id, "name": r.name, "result": "busy" }),
                SyncResult::Gone(r) => json!({ "id": r.id, "name": r.name, "result": "gone" }),
                SyncResult::Failed(r, e) => json!({ "id": r.id, "name": r.name, "result": "error", "error": e }),
            })
            .collect();
        print_json(&out);
    }
    if failed {
        Err(Fail { code: EXIT_SYNC_FAILED, msg: String::new() })
    } else {
        Ok(())
    }
}

// ───────────────────────── painel web ─────────────────────────

fn web_reset(ctx: &Ctx, yes: bool) -> CliResult {
    if !yes {
        if !std::io::stdin().is_terminal() {
            return Err(Fail::usage("confirme com --yes para apagar as credenciais sem perguntar"));
        }
        print!("Apagar usuário e senha do painel web? Quem acessar primeiro com o novo código poderá defini-los. [s/N] ");
        let _ = std::io::stdout().flush();
        let mut answer = String::new();
        std::io::stdin().read_line(&mut answer).map_err(|e| e.to_string())?;
        if !matches!(answer.trim().to_lowercase().as_str(), "s" | "sim" | "y" | "yes") {
            println!("Cancelado.");
            return Ok(());
        }
    }
    let code = web::auth::reset(&ctx.data_dir)?;
    if ctx.json {
        print_json(&json!({ "reset": true, "setup_code": code }));
    } else {
        println!("✓ Credenciais do painel web apagadas.");
        println!("  Código de configuração: {code}");
        println!("  Abra o painel para definir o novo acesso (sessões abertas deixam de valer).");
    }
    Ok(())
}

// ───────────────────────── configurações ─────────────────────────

async fn config(ctx: &Ctx, action: Option<ConfigCmd>) -> CliResult {
    match action {
        None => show_config(ctx).await,
        Some(ConfigCmd::Set { key, value }) => {
            match key {
                ConfigKey::ReposDir => {
                    if value.trim().is_empty() {
                        return Err(Fail::usage("para voltar ao padrão use `sbdeath config reset repos-dir`"));
                    }
                    let abs = std::path::absolute(value.trim()).map_err(|e| e.to_string())?;
                    service::set_repos_dir(&ctx.db, &abs.display().to_string()).await?;
                }
                ConfigKey::CloseToTray => service::set_close_to_tray(&ctx.db, parse_bool(&value)?).await?,
                ConfigKey::Autostart => system::set_autostart(parse_bool(&value)?)?,
                ConfigKey::AutoUpdate => service::set_auto_update(&ctx.db, parse_bool(&value)?).await?,
            }
            show_config(ctx).await
        }
        Some(ConfigCmd::Reset { key }) => {
            match key {
                ConfigKey::ReposDir => service::set_repos_dir(&ctx.db, "").await?,
                ConfigKey::CloseToTray => service::set_close_to_tray(&ctx.db, true).await?,
                ConfigKey::Autostart => system::set_autostart(false)?,
                ConfigKey::AutoUpdate => service::set_auto_update(&ctx.db, true).await?,
            }
            show_config(ctx).await
        }
    }
}

async fn show_config(ctx: &Ctx) -> CliResult {
    let settings = ctx.db.call(|c| db::settings(c)).await?;
    let repos_dir = ctx.repos_dir().await?;
    let autostart = system::autostart_enabled().ok();
    if ctx.json {
        print_json(&json!({
            "repos_dir": repos_dir,
            "repos_dir_is_default": settings.repos_dir.is_none(),
            "close_to_tray": settings.close_to_tray,
            "autostart": autostart,
            "auto_update": settings.auto_update,
            "data_dir": ctx.data_dir,
            "db_path": ctx.db.path,
        }));
        return Ok(());
    }
    let yes_no = |b: bool| if b { "sim" } else { "não" }.to_string();
    let default = if settings.repos_dir.is_none() { " (padrão)" } else { "" };
    println!(
        "{}",
        fmt::kv(&[
            ("repos-dir", format!("{}{default}", repos_dir.display())),
            ("close-to-tray", yes_no(settings.close_to_tray)),
            ("autostart", autostart.map(yes_no).unwrap_or_else(|| "desconhecido".into())),
            ("auto-update", yes_no(settings.auto_update)),
            ("Pasta de dados", ctx.data_dir.display().to_string()),
            ("Banco de dados", ctx.db.path.display().to_string()),
        ])
    );
    Ok(())
}

// ───────────────────────── doctor ─────────────────────────

async fn doctor(data_dir: &std::path::Path, download: bool, json_out: bool) -> CliResult {
    if download {
        system::open(git::DOWNLOAD_URL)?;
        if !json_out {
            println!("Abrindo {}", git::DOWNLOAD_URL);
        }
    }
    let git_version = git::check().await;
    let db = Db::open(data_dir);
    let (db_ok, repo_count, repos_dir) = match &db {
        Ok(db) => {
            let count = service::list_repos(db).await.map(|r| r.len()).ok();
            let dir = service::repos_dir(db, &paths::default_repos_dir(data_dir)).await.ok();
            (true, count, dir)
        }
        Err(_) => (false, None, None),
    };
    let gui = system::gui_exe();

    if json_out {
        print_json(&json!({
            "version": env!("CARGO_PKG_VERSION"),
            "git": git_version,
            "git_download_url": git::DOWNLOAD_URL,
            "data_dir": data_dir,
            "db_ok": db_ok,
            "db_error": db.as_ref().err().map(|e| e.0.clone()),
            "repos": repo_count,
            "repos_dir": repos_dir,
            "app": gui,
        }));
    } else {
        let ok = |b: bool| if b { "✓" } else { "✗" };
        println!("sbdeath {}", env!("CARGO_PKG_VERSION"));
        println!(
            "{}",
            fmt::kv(&[
                (
                    "Git",
                    match &git_version {
                        Some(v) => format!("{} {v}", ok(true)),
                        None => format!("{} não encontrado — baixe em {} (ou `sbdeath doctor --download`)", ok(false), git::DOWNLOAD_URL),
                    }
                ),
                ("Pasta de dados", format!("{} {}", ok(data_dir.exists()), data_dir.display())),
                (
                    "Banco de dados",
                    match &db {
                        Ok(db) => format!("{} {} ({} repositórios)", ok(true), db.path.display(), repo_count.unwrap_or(0)),
                        Err(e) => format!("{} {e}", ok(false)),
                    }
                ),
                (
                    "Pasta dos repositórios",
                    repos_dir
                        .map(|d| {
                            let note = if d.exists() { "" } else { " (será criada no primeiro clone)" };
                            format!("{} {}{note}", ok(true), d.display())
                        })
                        .unwrap_or_else(|| "—".into())
                ),
                (
                    "App desktop",
                    gui.map(|p| format!("{} {}", ok(true), p.display()))
                        .unwrap_or_else(|| format!("{} não encontrado ao lado do sbdeath", ok(false)))
                ),
            ])
        );
    }

    if git_version.is_none() {
        return Err(Fail { code: EXIT_NO_GIT, msg: String::new() });
    }
    if let Err(e) = db {
        return Err(e.into());
    }
    Ok(())
}

// ───────────────────────── instalador ─────────────────────────

fn installer(action: &InstallerCmd) -> CliResult {
    let here = || -> Result<PathBuf, Fail> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        Ok(exe.parent().ok_or("pasta do executável desconhecida")?.to_path_buf())
    };
    let (dir, add) = match action {
        InstallerCmd::PathAdd { dir } => (dir.clone().map_or_else(here, Ok)?, true),
        InstallerCmd::PathRemove { dir } => (dir.clone().map_or_else(here, Ok)?, false),
    };
    let dir = dir.display().to_string();
    let changed = if add { winpath::add(&dir)? } else { winpath::remove(&dir)? };
    println!("{} {dir}", match (add, changed) {
        (true, true) => "PATH: adicionado",
        (true, false) => "PATH: já continha",
        (false, true) => "PATH: removido",
        (false, false) => "PATH: não continha",
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intervals_parse() {
        assert_eq!(parse_interval("15").unwrap(), 15);
        assert_eq!(parse_interval("30m").unwrap(), 30);
        assert_eq!(parse_interval("2h").unwrap(), 120);
        assert_eq!(parse_interval("1D").unwrap(), 1440);
        assert!(parse_interval("0").is_err());
        assert!(parse_interval("8d").is_err());
        assert!(parse_interval("abc").is_err());
    }

    fn repo(id: &str, name: &str) -> Repo {
        let mut r = Repo::new(name.into(), "u".into(), None, format!("/x/{}", store::slug(name)), 15);
        r.id = id.into();
        r
    }

    #[test]
    fn resolves_by_id_name_slug_and_prefix() {
        let repos = vec![repo("aaaa1111-x", "Readme Pessoal"), repo("bbbb2222-y", "Teste Gitlab"), repo("aaaa3333-z", "outro")];
        assert_eq!(resolve(&repos, "bbbb2222-y").ok().unwrap().name, "Teste Gitlab");
        assert_eq!(resolve(&repos, "readme pessoal").ok().unwrap().id, "aaaa1111-x");
        assert_eq!(resolve(&repos, "teste-gitlab").ok().unwrap().id, "bbbb2222-y");
        assert_eq!(resolve(&repos, "bbbb").ok().unwrap().id, "bbbb2222-y");
        assert!(resolve(&repos, "aaaa").is_err(), "prefixo ambíguo");
        assert!(resolve(&repos, "aa").is_err(), "prefixo curto demais");
        assert!(resolve(&repos, "nada").is_err());
        assert_eq!(resolve(&repos, "readme").ok().unwrap().id, "aaaa1111-x", "parte do nome");
        assert!(resolve(&repos, "e").is_err(), "parte do nome ambígua");
    }
}
