//! Piloto do SaveBeforeDeath sobre o Native Shell (nsh).
//!
//! Escopo do piloto: lista de cards, cadastro por URL, sincronização
//! automática (mesmo `git.rs`/`store.rs` do app Tauri), bandeja e "fechar
//! para a bandeja". A interface é Rust puro desenhada com views nativas
//! (Win32/Direct2D) — sem WebView e sem QuickJS.

#[allow(dead_code)]
#[path = "../../src-tauri/src/store.rs"]
mod store;
#[allow(dead_code)]
#[path = "../../src-tauri/src/git.rs"]
mod git;
mod sync;

use chrono::{DateTime, Local, Utc};
use nsh_base::theme;
use nsh_core::desktop::WindowAttributes;
use nsh_core::element::desktop::{
    MenuItem, WindowRef, current_window, quit, set_tray, tray, window as app_window,
};
use nsh_core::element::input;
use nsh_core::prelude::*;

use store::Status;

#[native_module("savebeforedeath/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

/// O que um card mostra: uma cópia "achatada" do `Repo`, comparável para o `each`.
#[derive(Clone, PartialEq)]
struct Card {
    id: String,
    name: String,
    url: String,
    path: String,
    status: Status,
    paused: bool,
    branch: String,
    commit: Option<(String, String, String)>,
    last_sync: Option<DateTime<Utc>>,
    error: Option<String>,
}

#[derive(Clone, Default, PartialEq)]
struct Summary {
    total: usize,
    offline: usize,
    errors: usize,
    syncing: usize,
}

fn snapshot(store: &store::Store) -> (Vec<Card>, Summary) {
    let cards = store
        .repos
        .iter()
        .map(|r| Card {
            id: r.id.clone(),
            name: r.name.clone(),
            url: r.url.clone(),
            path: r.path.clone(),
            status: r.status,
            paused: r.paused,
            branch: r.current_branch.clone().or(r.branch.clone()).unwrap_or_else(|| "—".into()),
            commit: r.last_commit.as_ref().map(|c| (c.short_hash.clone(), c.message.clone(), c.date.clone())),
            last_sync: r.last_sync,
            error: r.last_error.as_ref().map(|e| sync::first_line(e)),
        })
        .collect();
    let summary = Summary {
        total: store.repos.len(),
        offline: store.repos.iter().filter(|r| r.remote_online == Some(false)).count(),
        errors: store.repos.iter().filter(|r| r.status == Status::Error).count(),
        syncing: store.repos.iter().filter(|r| r.status == Status::Syncing).count(),
    };
    (cards, summary)
}

/// Roda um future `Send` nas threads do tokio a partir de qualquer handler.
fn run_bg(fut: impl std::future::Future<Output = ()> + Send + 'static) {
    spawn(async move {
        let _ = background(fut).await;
    });
}

thread_local! {
    /// A janela "main". `main_window()` é o host oculto do app (não a janela),
    /// então guardamos o `current_window()` capturado ao renderizar o conteúdo.
    static MAIN: std::cell::RefCell<Option<WindowRef>> = const { std::cell::RefCell::new(None) };
}

fn with_main(f: impl FnOnce(&WindowRef)) {
    MAIN.with(|m| {
        if let Some(w) = m.borrow().as_ref() {
            f(w)
        }
    });
}

fn show_main() {
    with_main(|w| {
        w.show();
        w.restore();
        w.focus();
    });
}

fn tooltip(s: &Summary) -> String {
    let mut tip = format!("SaveBeforeDeath — {} repositório(s)", s.total);
    if s.syncing > 0 {
        tip.push_str(&format!("\nSincronizando {}…", s.syncing));
    }
    if s.offline > 0 {
        tip.push_str(&format!("\n{} offline", s.offline));
    }
    if s.errors > 0 {
        tip.push_str(&format!("\n{} com erro", s.errors));
    }
    tip
}

/// Raiz do app: janela principal + bandeja + agendador.
#[component]
pub fn App() -> impl IntoElement {
    let st = sync::shared();
    let (cards0, summary0) = st.store.try_read().map(|s| snapshot(&s)).unwrap_or_default();
    let cards = signal(cards0);
    let summary = signal(summary0);
    let now = signal(Utc::now());

    // Agendador em segundo plano (threads do tokio).
    run_bg(sync::scheduler(st.clone()));

    // "state-changed": relê o store sempre que o backend avisa.
    {
        let st = st.clone();
        spawn(async move {
            let mut rx = st.subscribe();
            while rx.changed().await.is_ok() {
                let (c, s) = snapshot(&*st.store.read().await);
                cards.set(c);
                summary.set(s);
            }
        });
    }
    // Atualiza os "há N min".
    set_interval(std::time::Duration::from_secs(30), move || now.set(Utc::now()));

    // Bandeja: o tooltip segue o resumo.
    effect(move || {
        let st = sync::shared();
        set_tray(
            tray()
                .tooltip(tooltip(&summary.get()))
                .menu([
                    MenuItem::new("Abrir SaveBeforeDeath").on_select(show_main),
                    MenuItem::new("Sincronizar tudo agora").on_select(move || run_bg(sync::sync_all(st.clone()))),
                    MenuItem::separator(),
                    MenuItem::new("Sair").on_select(quit),
                ])
                .on_click(|_| show_main()),
        );
    });

    app_window()
        .id("main")
        .title("SaveBeforeDeath")
        .attributes({
            let mut a = WindowAttributes::default();
            a.close_on_press = Some(false);
            a
        })
        // Fechar a janela só esconde: a sincronização continua na bandeja.
        .on_close_press(|_| with_main(|w| w.hide()))
        .content(move || {
            MAIN.with(|m| *m.borrow_mut() = Some(current_window()));
            page(cards, summary, now)
        })
}

fn page(cards: Signal<Vec<Card>>, summary: Signal<Summary>, now: Signal<DateTime<Utc>>) -> impl IntoElement {
    let url = signal(String::new());
    let message = signal(Option::<String>::None);

    let add = move || {
        let value = url.get();
        spawn(async move {
            match background(sync::add_repo(sync::shared(), value)).await {
                Ok(Ok(())) => {
                    url.set(String::new());
                    message.set(None);
                }
                Ok(Err(e)) => message.set(Some(e)),
                Err(e) => message.set(Some(e.to_string())),
            }
        });
    };

    view()
        .flex_1()
        .bg(move || theme().background)
        .text_color(move || theme().foreground)
        .child(
            // Cabeçalho
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .px_6()
                .py_4()
                .border_b_1()
                .border_color(move || theme().border)
                .child(
                    view()
                        .gap_1()
                        .child(text("SaveBeforeDeath").text_size(px(20.0)))
                        .child(
                            text(move || {
                                let s = summary.get();
                                format!("{} repositórios · {} offline · {} com erro", s.total, s.offline, s.errors)
                            })
                            .text_size(px(13.0))
                            .text_color(move || theme().muted_foreground),
                        ),
                )
                .child(primary_button("Sincronizar tudo", || run_bg(sync::sync_all(sync::shared())))),
        )
        .child(
            // Cadastro
            view()
                .px_6()
                .pt_4()
                .gap_2()
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .child(
                            input()
                                .flex_1()
                                .px_3()
                                .py_2()
                                .rounded(px(8.0))
                                .border_1()
                                .border_color(move || theme().input)
                                .value(move || url.get())
                                .placeholder("https://github.com/dono/projeto.git")
                                .on_change(move |v: &str| url.set(v.to_owned())),
                        )
                        .child(primary_button("Adicionar", add)),
                )
                .child(when(move || message.get().is_some(), move || {
                    text(move || message.get().unwrap_or_default())
                        .text_size(px(13.0))
                        .text_color(move || theme().destructive)
                })),
        )
        .child(
            scroll().flex_1().child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_4()
                    .p_6()
                    .child(when(move || cards.with(|c| c.is_empty()), || {
                        text("Nenhum repositório ainda. Cole a URL de uma origin acima.")
                            .text_color(move || theme().muted_foreground)
                    }))
                    .child(each(move || cards.get(), |c: &Card| c.id.clone(), move |card, _| repo_card(card, now))),
            ),
        )
}

fn primary_button(label: &'static str, on_press: impl Fn() + 'static) -> impl IntoElement {
    view()
        .px_4()
        .py_2()
        .rounded(px(8.0))
        .bg(move || theme().primary)
        .active(|s| s.opacity(0.8))
        .on_press(on_press)
        .child(text(label).text_size(px(14.0)).text_color(move || theme().primary_foreground))
}

fn ghost_button(label: &'static str, on_press: impl Fn() + 'static) -> impl IntoElement {
    view()
        .px_3()
        .py_1()
        .rounded(px(6.0))
        .border_1()
        .border_color(move || theme().border)
        .active(|s| s.opacity(0.6))
        .on_press(on_press)
        .child(text(label).text_size(px(13.0)))
}

fn status_label(c: &Card) -> (&'static str, u32) {
    if c.paused {
        return ("Pausado", 0x737373);
    }
    match c.status {
        Status::Idle => ("Aguardando", 0x737373),
        Status::Syncing => ("Sincronizando", 0x2563eb),
        Status::Ok => ("Online", 0x16a34a),
        Status::Error => ("Erro", 0xdc2626),
        Status::Offline => ("Offline", 0xd97706),
    }
}

fn relative(t: Option<DateTime<Utc>>, now: DateTime<Utc>) -> String {
    let Some(t) = t else { return "nunca".into() };
    let s = (now - t).num_seconds().max(0);
    match s {
        0..=59 => "agora mesmo".into(),
        60..=3599 => format!("há {} min", s / 60),
        3600..=86_399 => format!("há {} h", s / 3600),
        _ => t.with_timezone(&Local).format("%d/%m/%Y %H:%M").to_string(),
    }
}

fn repo_card(card: ReadSignal<Card>, now: Signal<DateTime<Utc>>) -> impl IntoElement {
    let muted = move || theme().muted_foreground;
    view()
        .w(px(330.0))
        .p_4()
        .gap_2()
        .rounded(px(10.0))
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().card)
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(text(move || card.with(|c| c.name.clone())).text_size(px(16.0)))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(
                            view()
                                .w(px(8.0))
                                .h(px(8.0))
                                .rounded_full()
                                .bg(move || card.with(|c| rgb(status_label(c).1))),
                        )
                        .child(text(move || card.with(|c| status_label(c).0)).text_size(px(12.0))),
                ),
        )
        .child(text(move || card.with(|c| c.url.clone())).text_size(px(12.0)).text_color(muted))
        .child(
            text(move || {
                card.with(|c| match &c.commit {
                    Some((h, m, _)) => format!("{}  ·  {h}  {m}", c.branch),
                    None => format!("{}  ·  sem commits ainda", c.branch),
                })
            })
            .text_size(px(13.0)),
        )
        .child(
            text(move || {
                let n = now.get();
                card.with(|c| {
                    let commit = c
                        .commit
                        .as_ref()
                        .and_then(|(_, _, d)| DateTime::parse_from_rfc3339(d).ok())
                        .map(|d| relative(Some(d.with_timezone(&Utc)), n))
                        .unwrap_or_else(|| "—".into());
                    format!("Último commit {commit} · Sincronizado {}", relative(c.last_sync, n))
                })
            })
            .text_size(px(12.0))
            .text_color(muted),
        )
        .child(when(move || card.with(|c| c.error.is_some()), move || {
            text(move || card.with(|c| c.error.clone().unwrap_or_default()))
                .text_size(px(12.0))
                .text_color(move || theme().destructive)
        }))
        .child(
            view()
                .flex_row()
                .gap_2()
                .pt_1()
                .child(ghost_button("Sincronizar", move || {
                    let id = card.with(|c| c.id.clone());
                    run_bg(sync::sync_repo(sync::shared(), id));
                }))
                .child(ghost_button("Abrir pasta", move || {
                    let path = card.with(|c| c.path.clone());
                    spawn(async move {
                        let _ = open_path(path).await;
                    });
                })),
        )
}
