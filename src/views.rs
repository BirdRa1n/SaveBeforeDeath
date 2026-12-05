//! Telas: estrutura (sidebar + conteúdo), repositórios, atividade, offline e configurações.

use nsh_base::theme;
use nsh_core::element::FontWeight;
use nsh_core::file_dialog::OpenDialog;
use nsh_core::element::{open_path, pick_paths};
use nsh_core::prelude::*;

use crate::store::{EventKind, Repo};
use crate::ui::{self, Health, Kind, button, health, label, panel, small, tag};
use crate::{Filter, FormMode, Page, Ui, command, run_bg, sync, update};

/// Janela inteira: sidebar, conteúdo e as camadas (detalhes, formulário, confirmação, toast).
pub fn shell(ui: Ui) -> impl IntoElement {
    view()
        .flex_1()
        .relative()
        .bg(move || theme().background)
        .text_color(move || theme().foreground)
        .child(
            view()
                .flex_1()
                .flex_row()
                .child(sidebar(ui))
                .child(
                    view()
                        .flex_1()
                        .child(topbar(ui))
                        .child(update_banner(ui))
                        .child(scroll().flex_1().child(dynamic(move || match ui.view.get() {
                            Page::Repos => repos_page(ui).into_element(),
                            Page::Activity => activity_page(ui).into_element(),
                            Page::Offline => offline_page(ui).into_element(),
                            Page::Settings => settings_page(ui).into_element(),
                        }))),
                ),
        )
        .child(crate::dialogs::drawer(ui))
        .child(crate::dialogs::form(ui))
        .child(crate::dialogs::confirm(ui))
        .child(crate::dialogs::git_gate(ui))
        .child(toast(ui))
}

fn open_folder(ui: Ui, path: String) {
    crate::spawn_root(async move {
        let st = sync::shared();
        let p = path.clone();
        match background(async move { sync::known_folder(&st, &p).await }).await {
            Ok(Ok(())) => {
                if let Err(e) = open_path(path).await {
                    ui.toast(e, true);
                }
            }
            Ok(Err(e)) => ui.toast(e, true),
            Err(e) => ui.toast(e.to_string(), true),
        }
    });
}

pub fn open_repo_folder(ui: Ui, path: String) {
    open_folder(ui, path)
}

pub fn sync_now(ui: Ui, id: String) {
    // Mostra "Sincronizando" já, como o app.js faz.
    ui.repos.update(|rs| {
        if let Some(r) = rs.iter_mut().find(|r| r.id == id) {
            r.status = crate::store::Status::Syncing;
        }
    });
    run_bg(sync::sync_repo(sync::shared(), id));
}

pub fn sync_all(ui: Ui) {
    let n = ui.repos.with(|rs| rs.iter().filter(|r| !r.paused).count());
    run_bg(sync::sync_all(sync::shared()));
    ui.toast(if n == 0 { "Nenhum repositório ativo".to_string() } else { format!("Sincronizando {n} repositório(s)…") }, false);
}

// ───────────────────────── Sidebar e topo ─────────────────────────

fn sidebar(ui: Ui) -> impl IntoElement {
    let nav = move |page: Page, title: &'static str| {
        let count = move || {
            if page == Page::Offline {
                ui.repos.with(|rs| rs.iter().filter(|r| r.remote_online == Some(false)).count())
            } else {
                0
            }
        };
        view()
            .flex_row()
            .items_center()
            .justify_between()
            .px_3()
            .py(px(7.0))
            .rounded(px(6.0))
            .cursor_pointer()
            .bg(move || if ui.view.get() == page { theme().accent } else { rgba(0x00000000).into() })
            .hover(|s| s.opacity(0.85))
            .on_press(move || {
                ui.view.set(page);
                ui.drawer.set(None);
            })
            .child(label(title).text_color(move || {
                if ui.view.get() == page { theme().foreground } else { theme().muted_foreground }
            }))
            .child(when(move || count() > 0, move || {
                view()
                    .px(px(6.0))
                    .rounded_full()
                    .bg(rgb(ui::AMBER))
                    .child(text(move || count().to_string()).text_size(px(11.0)).text_color(rgb(0x000000)))
            }))
    };

    view()
        .w(px(230.0))
        .flex_shrink_0()
        .border_r_1()
        .border_color(move || theme().border)
        .bg(move || theme().sidebar)
        .p_3()
        .gap_1()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .px_2()
                .pb_3()
                .child(view().size(px(18.0)).rounded_full().bg(rgb(0x6366f1)))
                .child(text("SaveBeforeDeath").text_size(px(14.0)).font_weight(FontWeight::SEMIBOLD))
                .child(tag("Local")),
        )
        .child(nav(Page::Repos, "Repositórios"))
        .child(nav(Page::Activity, "Atividade"))
        .child(nav(Page::Offline, "Offline"))
        .child(view().h(px(1.0)).my_2().bg(move || theme().border))
        .child(nav(Page::Settings, "Configurações"))
        .child(view().flex_1())
        .child(
            panel()
                .p_3()
                .gap_2()
                .child(small("Próxima sincronização"))
                .child(label(move || {
                    let now = ui.now.get();
                    ui.repos.with(|rs| {
                        rs.iter()
                            .filter_map(|r| ui::next_run(r).map(|t| (t, r.name.clone())))
                            .min_by_key(|(t, _)| *t)
                            .map(|(t, name)| {
                                if t <= now { format!("{name} · agora") } else { format!("{name} · {}", ui::time_ago(Some(t), now)) }
                            })
                            .unwrap_or_else(|| "—".into())
                    })
                }))
                .child(button("Sincronizar tudo", Kind::Default, move || sync_all(ui))),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .px_2()
                .pt_3()
                .child(view().size(px(8.0)).rounded_full().bg(move || {
                    let syncing = ui.repos.with(|rs| rs.iter().any(|r| health(r) == Health::Syncing));
                    rgb(if syncing { ui::BLUE } else { ui::GREEN })
                }))
                .child(small(move || {
                    ui.repos.with(|rs| {
                        let n = rs.iter().filter(|r| health(r) == Health::Syncing).count();
                        if n > 0 { format!("Sincronizando {n}…") } else { format!("Monitorando {} repositório(s)", rs.len()) }
                    })
                })),
        )
}

fn topbar(ui: Ui) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .h(px(56.0))
        .px_6()
        .border_b_1()
        .border_color(move || theme().border)
        .child(text(move || match ui.view.get() {
            Page::Repos => "Todos os repositórios",
            Page::Activity => "Atividade",
            Page::Offline => "Offline",
            Page::Settings => "Configurações",
        })
        .text_size(px(14.0))
        .font_weight(FontWeight::MEDIUM))
        .child(button("+ Adicionar", Kind::Default, move || ui.form.set(Some(FormMode::Add))))
}

/// Faixa "Atualização disponível" com o botão "Atualizar" (some quando não há versão nova).
fn update_banner(ui: Ui) -> impl IntoElement {
    when(move || ui.update.with(|u| u.is_some()), move || {
        let version = move || ui.update.with(|u| u.as_ref().map(|u| u.version.clone()).unwrap_or_default());
        let busy = move || ui.update_phase.get() != update::Phase::Idle;
        view()
            .flex_row()
            .items_center()
            .gap_3()
            .px_6()
            .py(px(10.0))
            .border_b_1()
            .border_color(move || theme().border)
            .bg(AdaptiveColor::from(rgb(ui::BLUE)).opacity(0.12))
            .child(view().size(px(8.0)).rounded_full().bg(rgb(ui::BLUE)))
            .child(
                view()
                    .flex_1()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(label("Atualização disponível").font_weight(FontWeight::SEMIBOLD))
                    .child(small(move || format!("v{} → v{}", update::CURRENT, version()))),
            )
            .child(when(move || !busy(), move || {
                button("Ver novidades", Kind::Default, move || {
                    if let Some(u) = ui.update.get_untracked() {
                        crate::spawn_root(async move {
                            let _ = open_url(u.page).await;
                        });
                    }
                })
            }))
            .child(
                button(
                    move || match ui.update_phase.get() {
                        update::Phase::Idle => "Atualizar",
                        update::Phase::Downloading => "Baixando…",
                        update::Phase::Installing => "Instalando…",
                    },
                    Kind::Primary,
                    move || ui.apply_update(),
                )
                .opacity(move || if busy() { 0.6_f32 } else { 1.0 }),
            )
    })
}

// ───────────────────────── Repositórios ─────────────────────────

fn matches(r: &Repo, query: &str, filter: Filter) -> bool {
    let q = query.trim().to_lowercase();
    if !q.is_empty() && !r.name.to_lowercase().contains(&q) && !r.url.to_lowercase().contains(&q) {
        return false;
    }
    match filter {
        Filter::All => true,
        Filter::Online => r.remote_online == Some(true),
        Filter::Offline => r.remote_online == Some(false),
        Filter::Error => health(r) == Health::Error,
        Filter::Paused => r.paused,
    }
}

fn section_title(t: &'static str) -> impl IntoElement {
    text(t).text_size(px(14.0)).font_weight(FontWeight::SEMIBOLD).mb_2()
}

fn repos_page(ui: Ui) -> impl IntoElement {
    let filtered = move || {
        let q = ui.query.get();
        let f = ui.filter.get();
        ui.repos.with(|rs| rs.iter().filter(|r| matches(r, &q, f)).cloned().collect::<Vec<_>>())
    };

    view()
        .p_6()
        .gap_4()
        .child(toolbar(ui))
        .child(
            view()
                .flex_row()
                .items_start()
                .gap_6()
                .child(
                    view()
                        .w(px(320.0))
                        .flex_shrink_0()
                        .gap_2()
                        .child(section_title("Visão geral"))
                        .child(overview(ui))
                        .child(view().h(px(8.0)))
                        .child(section_title("Alertas"))
                        .child(alerts(ui))
                        .child(view().h(px(8.0)))
                        .child(section_title("Atividade recente"))
                        .child(
                            panel().child(
                                when(move || ui.activity.with(|a| a.is_empty()), || ui::empty("Clones e novos commits aparecem aqui."))
                                    .otherwise(move || {
                                        each(
                                            move || ui.activity.with(|a| a.iter().take(6).cloned().collect::<Vec<_>>()),
                                            |e| e.id.clone(),
                                            move |e, _| ui::feed_item(ui, e),
                                        )
                                    }),
                            ),
                        ),
                )
                .child(
                    view()
                        .flex_1()
                        .gap_2()
                        .child(section_title("Repositórios"))
                        .child(
                            view()
                                .flex_row()
                                .flex_wrap()
                                .gap_4()
                                .child(each(filtered, |r| r.id.clone(), move |r, _| card(ui, r)))
                                .child(when(move || filtered().is_empty() && !ui.repos.with(|r| r.is_empty()), || {
                                    panel().p_6().w_full().child(small("Nenhum repositório corresponde à busca."))
                                }))
                                .child(when(move || ui.query.get().trim().is_empty() && ui.filter.get() == Filter::All, move || {
                                    view()
                                        .w(move || if ui.list_layout.get() { relative(1.0) } else { px(300.0).into() })
                                        .min_h(px(120.0))
                                        .rounded(px(10.0))
                                        .border_1()
                                        .border_dashed()
                                        .border_color(move || theme().border)
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(|s| s.opacity(0.8))
                                        .on_press(move || ui.form.set(Some(FormMode::Add)))
                                        .child(label("+ Adicionar repositório").text_color(ui::muted()))
                                })),
                        ),
                ),
        )
}

fn toolbar(ui: Ui) -> impl IntoElement {
    let chip = move |f: Filter, t: &'static str| {
        view()
            .px_3()
            .py(px(5.0))
            .rounded_full()
            .border_1()
            .cursor_pointer()
            .border_color(move || theme().border)
            .bg(move || if ui.filter.get() == f { theme().accent } else { rgba(0x00000000).into() })
            .on_press(move || ui.filter.set(f))
            .child(text(t).text_size(px(12.0)))
    };
    let layout = move |list: bool, t: &'static str| {
        view()
            .px_3()
            .py(px(5.0))
            .cursor_pointer()
            .bg(move || if ui.list_layout.get() == list { theme().accent } else { rgba(0x00000000).into() })
            .on_press(move || ui.list_layout.set(list))
            .child(text(t).text_size(px(12.0)))
    };
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(view().flex_1().child(ui::text_field(ui.query, "Buscar repositórios...")))
        .child(chip(Filter::All, "Todos"))
        .child(chip(Filter::Online, "Online"))
        .child(chip(Filter::Offline, "Offline"))
        .child(chip(Filter::Error, "Com erro"))
        .child(chip(Filter::Paused, "Pausados"))
        .child(
            view()
                .flex_row()
                .rounded(px(6.0))
                .border_1()
                .border_color(move || theme().border)
                .overflow_hidden()
                .child(layout(false, "Grade"))
                .child(layout(true, "Lista")),
        )
        .child(button("Sincronizar tudo", Kind::Primary, move || sync_all(ui)))
}

fn overview(ui: Ui) -> impl IntoElement {
    let stat = move |t: &'static str, color: u32, value: Box<dyn Fn() -> (usize, Option<usize>)>| {
        let value = std::rc::Rc::new(value);
        let v2 = value.clone();
        view()
            .flex_row()
            .items_center()
            .gap_3()
            .px_4()
            .py(px(10.0))
            .border_b_1()
            .border_color(move || theme().border)
            .child(
                // "Anel" simplificado: uma barra de progresso.
                view()
                    .w(px(48.0))
                    .h(px(6.0))
                    .rounded_full()
                    .bg(move || theme().muted)
                    .overflow_hidden()
                    .child(view().h_full().bg(rgb(color)).w(move || {
                        let (v, total) = value();
                        let pct = match total {
                            Some(0) => 0.0,
                            Some(t) => v as f32 / t as f32,
                            None => if v > 0 { 1.0 } else { 0.0 },
                        };
                        relative(pct.min(1.0))
                    })),
            )
            .child(label(t).flex_1().text_color(ui::muted()))
            .child(label(move || {
                let (v, total) = v2();
                match total {
                    Some(t) => format!("{v} / {t}"),
                    None => v.to_string(),
                }
            }))
    };
    let since = move || ui.now.get() - chrono::Duration::hours(24);
    panel()
        .child(
            view()
                .flex_row()
                .justify_between()
                .items_center()
                .px_4()
                .py(px(10.0))
                .border_b_1()
                .border_color(move || theme().border)
                .child(small("Últimas 24 horas"))
                .child(button("Adicionar", Kind::Primary, move || ui.form.set(Some(FormMode::Add)))),
        )
        .child(stat("Online", ui::GREEN, Box::new(move || ui.repos.with(|r| (r.iter().filter(|r| r.remote_online == Some(true)).count(), Some(r.len()))))))
        .child(stat("Offline", ui::AMBER, Box::new(move || ui.repos.with(|r| (r.iter().filter(|r| r.remote_online == Some(false)).count(), Some(r.len()))))))
        .child(stat("Com erro", ui::RED, Box::new(move || ui.repos.with(|r| (r.iter().filter(|r| health(r) == Health::Error).count(), Some(r.len()))))))
        .child(stat("Verificados", ui::BLUE, Box::new(move || {
            let s = since();
            ui.repos.with(|r| (r.iter().filter(|r| r.last_attempt.is_some_and(|t| t >= s)).count(), Some(r.len())))
        })))
        .child(stat("Commits puxados", ui::BLUE, Box::new(move || {
            let s = since();
            let n = ui.activity.with(|a| {
                a.iter()
                    .filter(|e| matches!(e.kind, EventKind::Pull | EventKind::Clone) && e.at >= s)
                    .map(|e| e.commits as usize)
                    .sum()
            });
            (n, None)
        })))
}

fn alerts(ui: Ui) -> impl IntoElement {
    let problems = move || {
        ui.repos.with(|rs| {
            rs.iter().filter(|r| r.remote_online == Some(false) || health(r) == Health::Error).cloned().collect::<Vec<_>>()
        })
    };
    panel().child(
        when(move || problems().is_empty(), move || {
            ui::empty(if ui.repos.with(|r| r.is_empty()) {
                "Você será alertado quando um repositório ficar offline ou falhar."
            } else {
                "Tudo certo — todos os remotos responderam ao último fetch."
            })
        })
        .otherwise(move || {
            each(problems, |r| r.id.clone(), move |r, _| {
                view()
                    .flex_row()
                    .gap_3()
                    .px_4()
                    .py(px(10.0))
                    .border_b_1()
                    .border_color(move || theme().border)
                    .cursor_pointer()
                    .on_press(move || ui.drawer.set(Some(r.with(|r| r.id.clone()))))
                    .child(view().mt(px(5.0)).size(px(8.0)).rounded_full().bg(move || {
                        r.with(|r| rgb(if r.remote_online == Some(false) { ui::AMBER } else { ui::RED }))
                    }))
                    .child(
                        view()
                            .flex_1()
                            .gap(px(2.0))
                            .child(label(move || r.with(|r| r.name.clone())).font_weight(FontWeight::MEDIUM))
                            .child(small(move || {
                                let n = ui.now.get();
                                r.with(|r| {
                                    if r.remote_online == Some(false) {
                                        format!("Offline {}", ui::time_ago(r.offline_since, n))
                                    } else {
                                        ui::first_line(r.last_error.as_deref().unwrap_or(""))
                                    }
                                })
                            }).number_of_lines(2)),
                    )
            })
        }),
    )
}

/// Card no estilo do dashboard da Vercel.
pub fn card(ui: Ui, r: ReadSignal<Repo>) -> impl IntoElement {
    let h = move || r.with(health);
    view()
        .w(move || if ui.list_layout.get() { relative(1.0) } else { px(300.0).into() })
        .p_4()
        .gap_2()
        .rounded(px(10.0))
        .border_1()
        .border_color(move || if h() == Health::Offline { AdaptiveColor::from(rgb(ui::AMBER)).opacity(0.5) } else { theme().border })
        .bg(move || theme().card)
        .opacity(move || if r.with(|r| r.paused) { 0.7_f32 } else { 1.0 })
        // O card inteiro abre os detalhes; o botão de sincronizar, por ser o
        // alvo de clique mais interno, continua com a própria ação.
        .cursor_pointer()
        .on_press(move || ui.drawer.set(Some(r.with(|r| r.id.clone()))))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(ui::provider_badge(move || r.with(|r| ui::source(&r.url).0), 32.0))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(text(move || r.with(|r| r.name.clone())).text_size(px(14.0)).font_weight(FontWeight::SEMIBOLD).number_of_lines(1))
                        .child(small(move || r.with(|r| ui::source_label(&r.url))).number_of_lines(1)),
                )
                .child(
                    view()
                        .size(px(28.0))
                        .rounded_full()
                        .border_1()
                        .border_color(move || theme().border)
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .active(|s| s.opacity(0.6))
                        .on_press(move || sync_now(ui, r.with(|r| r.id.clone())))
                        .child(text(move || match h() {
                            Health::Syncing => "…",
                            Health::Online => "✓",
                            Health::Offline | Health::Error => "!",
                            _ => "↻",
                        }).text_size(px(13.0)).text_color(move || rgb(ui::health_color(h())))),
                ),
        )
        .child(
            label(move || {
                r.with(|r| match &r.last_commit {
                    Some(c) => c.message.clone(),
                    None if r.status == crate::store::Status::Syncing => "Clonando repositório…".into(),
                    None => "Aguardando primeira sincronização".into(),
                })
            })
            .number_of_lines(1),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .child(view().opacity(0.6).child(ui::icon(ui::branch_markup, 12.0)))
                .child(small(move || {
                    let n = ui.now.get();
                    r.with(|r| {
                        let branch = r.current_branch.clone().or(r.branch.clone()).unwrap_or_else(|| "—".into());
                        let hash = r.last_commit.as_ref().map(|c| format!(" · {}", c.short_hash)).unwrap_or_default();
                        let sync = match r.last_sync {
                            Some(t) => format!("sincronizado {}", ui::time_ago(Some(t), n)),
                            None => "nunca sincronizado".into(),
                        };
                        format!("{branch}{hash} · {sync}")
                    })
                })),
        )
        .child(when(move || r.with(|r| r.remote_online == Some(false) || health(r) == Health::Error), move || {
            text(move || {
                let n = ui.now.get();
                r.with(|r| {
                    if r.remote_online == Some(false) {
                        let seen = match r.last_seen_online {
                            Some(t) => format!("último contato {}", ui::time_ago(Some(t), n)),
                            None => "remoto nunca respondeu".into(),
                        };
                        format!("Offline {} · {seen}", ui::time_ago(r.offline_since, n))
                    } else {
                        ui::first_line(r.last_error.as_deref().unwrap_or(""))
                    }
                })
            })
            .text_size(px(12.0))
            .number_of_lines(2)
            .text_color(move || rgb(if h() == Health::Offline { ui::AMBER } else { ui::RED }))
        }))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(6.0))
                .pt_1()
                .child(ui::pill(move || ui::health_label(h()), move || ui::health_color(h())))
                .child(when(move || r.with(|r| r.paused) && h() != Health::Paused, || tag("Pausado")))
                .child(when(move || r.with(|r| r.last_commit.is_some()), move || {
                    tag(move || {
                        let n = ui.now.get();
                        r.with(|r| {
                            let d = r.last_commit.as_ref().and_then(|c| ui::parse_date(&c.date));
                            format!("Último commit {}", ui::time_ago(d, n))
                        })
                    })
                }))
                .child(tag(move || r.with(|r| ui::fmt_interval(r.interval_minutes)))),
        )
}

// ───────────────────────── Atividade e Offline ─────────────────────────

fn page_header(title: &'static str, sub: &'static str) -> impl IntoElement {
    view()
        .gap_1()
        .mb_4()
        .child(text(title).text_size(px(24.0)).font_weight(FontWeight::SEMIBOLD))
        .child(small(sub).text_size(px(13.0)))
}

fn activity_page(ui: Ui) -> impl IntoElement {
    view()
        .p_6()
        .max_w(px(900.0))
        .child(page_header("Atividade", "Clones, novos commits puxados, erros e repositórios que ficaram offline."))
        .child(panel().child(
            when(move || ui.activity.with(|a| a.is_empty()), || ui::empty("Nenhuma atividade ainda."))
                .otherwise(move || each(move || ui.activity.get(), |e| e.id.clone(), move |e, _| ui::feed_item(ui, e))),
        ))
}

fn offline_page(ui: Ui) -> impl IntoElement {
    let list = move || ui.repos.with(|rs| rs.iter().filter(|r| r.remote_online == Some(false)).cloned().collect::<Vec<_>>());
    view()
        .p_6()
        .child(page_header(
            "Offline",
            "Repositórios cujo remoto não respondeu ao último git fetch. A cópia local continua preservada.",
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_4()
                .child(each(list, |r| r.id.clone(), move |r, _| card(ui, r)))
                .child(when(move || list().is_empty(), || panel().w_full().child(ui::empty("✓ Nenhum repositório offline.")))),
        )
}

// ───────────────────────── Configurações ─────────────────────────

fn setting(title: &'static str, desc: impl IntoElement, action: impl IntoElement) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_4()
        .px_5()
        .py_4()
        .border_b_1()
        .border_color(move || theme().border)
        .child(view().flex_1().gap_1().child(label(title).font_weight(FontWeight::MEDIUM)).child(desc))
        .child(view().flex_row().gap_2().child(action))
}

fn settings_page(ui: Ui) -> impl IntoElement {
    let info = ui.info;
    let pick_dir = move || {
        crate::spawn_root(async move {
            let mut dialog = OpenDialog::folders();
            dialog.title = Some("Pasta onde novos repositórios serão clonados".into());
            match pick_paths(dialog).await {
                Ok(Some(paths)) => {
                    if let Some(p) = paths.into_iter().next() {
                        let dir = p.display().to_string();
                        command(ui, sync::set_repos_dir(sync::shared(), dir), Some("Configuração salva"), |_| {});
                    }
                }
                Ok(None) => {}
                Err(e) => ui.toast(e, true),
            }
        });
    };
    let toggle_autostart = move || {
        let on = !info.get_untracked().autostart;
        crate::spawn_root(async move {
            match blocking(move || sync::set_autostart(on)).await {
                Ok(Ok(())) => {
                    let actual = blocking(sync::autostart_enabled).await.unwrap_or(on);
                    info.update(|i| i.autostart = actual);
                    ui.toast("Configuração salva", false);
                }
                Ok(Err(e)) => ui.toast(e, true),
                Err(e) => ui.toast(e.to_string(), true),
            }
        });
    };

    view()
        .p_6()
        .max_w(px(900.0))
        .child(page_header(
            "Configurações",
            "Tudo roda localmente nesta máquina. Nenhum dado sai do seu computador além do próprio git fetch.",
        ))
        .child(
            panel()
                .child(setting(
                    "Pasta dos repositórios",
                    view()
                        .gap_1()
                        .child(small(move || info.with(|i| {
                            let custom = i.repos_dir != i.default_repos_dir;
                            format!("{}{}", i.repos_dir, if custom { "" } else { " (padrão)" })
                        })))
                        .child(small("Novos repositórios são clonados aqui. Os já cadastrados continuam onde estão.")),
                    view()
                        .flex_row()
                        .gap_2()
                        .child(button("Abrir", Kind::Default, move || open_folder(ui, info.get_untracked().repos_dir)))
                        .child(when(move || info.with(|i| i.repos_dir != i.default_repos_dir), move || {
                            button("Usar padrão", Kind::Default, move || {
                                command(ui, sync::set_repos_dir(sync::shared(), String::new()), Some("Configuração salva"), |_| {})
                            })
                        }))
                        .child(button("Alterar…", Kind::Primary, pick_dir)),
                ))
                .child(setting(
                    if cfg!(windows) { "Iniciar com o Windows" } else { "Iniciar com o sistema" },
                    small(if cfg!(windows) {
                        "Abre minimizado na bandeja ao entrar no Windows, para os repositórios continuarem sincronizados."
                    } else {
                        "Abre minimizado na bandeja ao entrar na sua sessão, para os repositórios continuarem sincronizados."
                    }),
                    ui::toggle(move || info.with(|i| i.autostart), toggle_autostart),
                ))
                .child(setting(
                    "Continuar na bandeja ao fechar",
                    small(if cfg!(windows) {
                        "Fechar a janela mantém a sincronização rodando. Para encerrar, use “Sair” no ícone da bandeja."
                    } else {
                        "Fechar a janela mantém a sincronização rodando. Para encerrar, use “Sair” no ícone da bandeja. \
                         Se o ícone não aparecer (comum no GNOME sem a extensão AppIndicator), abra o SaveBeforeDeath \
                         de novo pelo menu de aplicativos para trazer a janela de volta."
                    }),
                    ui::toggle(move || info.with(|i| i.close_to_tray), move || {
                        let on = !info.get_untracked().close_to_tray;
                        info.update(|i| i.close_to_tray = on);
                        run_bg(sync::set_close_to_tray(sync::shared(), on));
                        ui.toast("Configuração salva", false);
                    }),
                ))
                .child(setting(
                    "Verificar atualizações automaticamente",
                    small("A cada 30 minutos o app consulta as releases do GitHub e avisa quando houver uma versão nova."),
                    ui::toggle(move || info.with(|i| i.auto_update), move || {
                        let on = !info.get_untracked().auto_update;
                        info.update(|i| i.auto_update = on);
                        run_bg(sync::set_auto_update(sync::shared(), on));
                        ui.toast("Configuração salva", false);
                        if on {
                            ui.check_updates(false);
                        }
                    }),
                ))
                .child(setting(
                    "Dados do aplicativo",
                    small(move || info.with(|i| i.data_dir.clone())),
                    button("Abrir", Kind::Default, move || open_folder(ui, info.get_untracked().data_dir)),
                ))
                .child(setting(
                    "Como funciona",
                    small(
                        "A cada 10 s o agendador verifica quais repositórios venceram o intervalo e executa git fetch. \
                         Se o fetch falhar, o repositório é marcado como offline e a cópia local é preservada. \
                         Se funcionar, aplica os commits com git merge --ff-only.",
                    ),
                    view(),
                ))
                .child(setting(
                    "Versão",
                    small(move || {
                        let g = info.with(|i| i.git_version.clone());
                        format!(
                            "SaveBeforeDeath {} · {}",
                            env!("CARGO_PKG_VERSION"),
                            if g.is_empty() { "verificando git…".to_string() } else { g }
                        )
                    }),
                    view()
                        .flex_row()
                        .gap_2()
                        .child(when(move || ui.update.with(|u| u.is_some()), move || {
                            button(
                                move || format!("Atualizar para v{}", ui.update.with(|u| u.as_ref().map(|u| u.version.clone()).unwrap_or_default())),
                                Kind::Primary,
                                move || ui.apply_update(),
                            )
                        }))
                        .child(button(
                            move || if ui.update_checking.get() { "Verificando…" } else { "Verificar atualizações" },
                            Kind::Default,
                            move || ui.check_updates(true),
                        )),
                )),
        )
}

// ───────────────────────── Toast ─────────────────────────

fn toast(ui: Ui) -> impl IntoElement {
    when(move || ui.toast.with(|t| t.is_some()), move || {
        view()
            .absolute()
            .z_index(40)
            .right(px(20.0))
            .bottom(px(20.0))
            .max_w(px(420.0))
            .px_4()
            .py_3()
            .rounded(px(8.0))
            .border_1()
            .border_color(move || {
                if ui.toast.with(|t| t.as_ref().is_some_and(|t| t.1)) { rgb(ui::RED).into() } else { theme().border }
            })
            .bg(move || theme().popover)
            .child(label(move || ui.toast.with(|t| t.as_ref().map(|t| t.0.clone()).unwrap_or_default())))
    })
}
