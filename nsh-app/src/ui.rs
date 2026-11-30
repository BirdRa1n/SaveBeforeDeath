//! Formatação e componentes visuais reaproveitados pelas telas.

use chrono::{DateTime, Local, Utc};
use nsh_base::theme;
use nsh_core::element::FontWeight;
use nsh_core::prelude::*;

use crate::store::{EventKind, Repo, Status};

// ───────────────────────── Cores ─────────────────────────

pub const GREEN: u32 = 0x22c55e;
pub const AMBER: u32 = 0xf59e0b;
pub const RED: u32 = 0xef4444;
pub const BLUE: u32 = 0x3b82f6;
pub const GRAY: u32 = 0x737373;

// ───────────────────────── Estado de um repositório ─────────────────────────

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Health {
    Syncing,
    Offline,
    Error,
    Paused,
    Online,
    Pending,
}

/// Mesma regra do `health()` do app.js.
pub fn health(r: &Repo) -> Health {
    if r.status == Status::Syncing {
        Health::Syncing
    } else if r.remote_online == Some(false) {
        Health::Offline
    } else if r.status == Status::Error {
        Health::Error
    } else if r.paused {
        Health::Paused
    } else if r.remote_online == Some(true) {
        Health::Online
    } else {
        Health::Pending
    }
}

pub fn health_label(h: Health) -> &'static str {
    match h {
        Health::Syncing => "Sincronizando",
        Health::Offline => "Offline",
        Health::Error => "Erro",
        Health::Paused => "Pausado",
        Health::Online => "Online",
        Health::Pending => "Pendente",
    }
}

pub fn health_color(h: Health) -> u32 {
    match h {
        Health::Syncing => BLUE,
        Health::Offline => AMBER,
        Health::Error => RED,
        Health::Online => GREEN,
        Health::Paused | Health::Pending => GRAY,
    }
}

pub fn event_color(k: EventKind) -> u32 {
    match k {
        EventKind::Clone | EventKind::Pull => GREEN,
        EventKind::Offline => AMBER,
        EventKind::Error => RED,
        EventKind::Added => BLUE,
        EventKind::Removed => GRAY,
    }
}

/// Próxima sincronização (`None` = pausado).
pub fn next_run(r: &Repo) -> Option<DateTime<Utc>> {
    if r.paused {
        return None;
    }
    Some(match r.last_attempt {
        None => Utc::now(),
        Some(t) => t + chrono::Duration::minutes(r.interval_minutes as i64),
    })
}

// ───────────────────────── Formatação ─────────────────────────

pub fn time_ago(t: Option<DateTime<Utc>>, now: DateTime<Utc>) -> String {
    let Some(t) = t else { return "nunca".into() };
    let s = (now - t).num_seconds();
    let future = s < 0;
    let a = s.unsigned_abs();
    let txt = match a {
        // Pequenas diferenças de relógio entre o `now` da UI e o backend contam como "agora".
        0..=44 => return "agora mesmo".into(),
        45..=3599 => format!("{} min", (a / 60).max(1)),
        3600..=86_399 => format!("{} h", a / 3600),
        86_400..=2_591_999 => format!("{} d", a / 86_400),
        _ => return fmt_date(Some(t)),
    };
    if future { format!("em {txt}") } else { format!("há {txt}") }
}

pub fn parse_date(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s).ok().map(|d| d.with_timezone(&Utc))
}

pub fn fmt_date(t: Option<DateTime<Utc>>) -> String {
    t.map(|t| t.with_timezone(&Local).format("%d/%m/%Y %H:%M").to_string()).unwrap_or_else(|| "—".into())
}

pub fn fmt_interval(min: u64) -> String {
    match min {
        m if m % 1440 == 0 => format!("A cada {} {}", m / 1440, if m == 1440 { "dia" } else { "dias" }),
        m if m % 60 == 0 => format!("A cada {} h", m / 60),
        m => format!("A cada {m} min"),
    }
}

/// `https://github.com/dono/projeto.git` → `dono/projeto`; caminhos locais ficam como estão.
pub fn source_label(url: &str) -> String {
    let u = url.trim_end_matches('/').trim_end_matches(".git");
    if let Some(rest) = u.split("://").nth(1) {
        let rest = rest.split_once('@').map(|(_, r)| r).unwrap_or(rest);
        return rest.split_once('/').map(|(_, p)| p.to_string()).unwrap_or_else(|| rest.to_string());
    }
    if let Some((_, path)) = u.split_once(':').filter(|(h, _)| h.contains('@')) {
        return path.to_string();
    }
    u.to_string()
}

pub fn first_line(s: &str) -> String {
    crate::sync::first_line(s)
}

// ───────────────────────── Componentes ─────────────────────────

pub fn muted() -> impl Fn() -> AdaptiveColor + Copy {
    move || theme().muted_foreground
}

pub fn label(t: impl IntoReactive<SharedString>) -> Text {
    text(t).text_size(px(13.0))
}

pub fn small(t: impl IntoReactive<SharedString>) -> Text {
    text(t).text_size(px(12.0)).text_color(muted())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Default,
    Danger,
}

pub fn button(t: impl IntoReactive<SharedString>, kind: Kind, on_press: impl Fn() + 'static) -> View {
    let base = view()
        .px_3()
        .py(px(6.0))
        .rounded(px(6.0))
        .border_1()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .active(|s| s.opacity(0.7))
        .on_press(on_press);
    let (bg, fg): (Box<dyn Fn() -> AdaptiveColor>, Box<dyn Fn() -> AdaptiveColor>) = match kind {
        Kind::Primary => (Box::new(|| theme().foreground), Box::new(|| theme().background)),
        Kind::Default => (Box::new(|| theme().background), Box::new(|| theme().foreground)),
        Kind::Danger => (Box::new(|| rgb(RED).into()), Box::new(|| rgb(0xffffff).into())),
    };
    let border: Box<dyn Fn() -> AdaptiveColor> = match kind {
        Kind::Default => Box::new(|| theme().border),
        _ => Box::new(|| rgba(0x00000000).into()),
    };
    base.bg(bg).border_color(border).child(text(t).text_size(px(13.0)).text_color(fg))
}

/// Pílula com bolinha colorida.
pub fn pill(t: impl IntoReactive<SharedString>, color: impl Fn() -> u32 + 'static) -> View {
    let color = std::rc::Rc::new(color);
    let c2 = color.clone();
    view()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .px_2()
        .py(px(2.0))
        .rounded_full()
        .border_1()
        .border_color(move || theme().border)
        .child(view().size(px(7.0)).rounded_full().bg(move || rgb(c2())))
        .child(text(t).text_size(px(12.0)).text_color(move || {
            let _ = color();
            theme().foreground
        }))
}

/// Pílula sem cor (metadados).
pub fn tag(t: impl IntoReactive<SharedString>) -> View {
    view()
        .px_2()
        .py(px(2.0))
        .rounded_full()
        .border_1()
        .border_color(move || theme().border)
        .child(text(t).text_size(px(12.0)).text_color(muted()))
}

/// Caixa com borda (os "panels" do layout web).
pub fn panel() -> View {
    view()
        .rounded(px(10.0))
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().card)
        .overflow_hidden()
}

/// Linha chave/valor (detalhes e configurações).
pub fn kv(key: &'static str, value: impl IntoElement) -> View {
    view()
        .flex_row()
        .gap_3()
        .py(px(5.0))
        .child(view().w(px(150.0)).flex_shrink_0().child(small(key)))
        .child(view().flex_1().child(value))
}

/// Interruptor liga/desliga (sem componente pronto: dois views).
pub fn toggle(on: impl Fn() -> bool + Copy + 'static, on_press: impl Fn() + 'static) -> View {
    view()
        .w(px(36.0))
        .h(px(20.0))
        .rounded_full()
        .p(px(2.0))
        .cursor_pointer()
        .bg(move || if on() { rgb(GREEN).into() } else { theme().muted })
        .items_start()
        .on_press(on_press)
        .child(
            view()
                .size(px(16.0))
                .rounded_full()
                .bg(rgb(0xffffff))
                .ml(move || if on() { px(16.0) } else { px(0.0) }),
        )
}

/// Campo de texto controlado por um signal.
pub fn text_field(value: Signal<String>, placeholder: &'static str) -> impl IntoElement {
    nsh_core::element::input()
        .px_3()
        .py_2()
        .rounded(px(6.0))
        .border_1()
        .border_color(move || theme().input)
        .bg(move || theme().background)
        .value(move || value.get())
        .placeholder(placeholder)
        .on_change(move |v: &str| value.set(v.to_owned()))
}

/// Uma linha do feed de atividade.
pub fn feed_item(ui: crate::Ui, e: ReadSignal<crate::store::Event>) -> impl IntoElement {
    view()
        .flex_row()
        .items_start()
        .gap_3()
        .px_4()
        .py(px(10.0))
        .border_b_1()
        .border_color(move || theme().border)
        .child(view().mt(px(5.0)).size(px(8.0)).rounded_full().bg(move || e.with(|e| rgb(event_color(e.kind)))))
        .child(
            view()
                .flex_1()
                .gap(px(2.0))
                .child(
                    text(move || e.with(|e| e.repo_name.clone()))
                        .text_size(px(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .cursor_pointer()
                        .on_press(move || {
                            let id = e.with(|e| e.repo_id.clone());
                            if ui.repo(&id).is_some() {
                                ui.drawer.set(Some(id));
                            }
                        }),
                )
                .child(small(move || e.with(|e| e.message.clone())).number_of_lines(2)),
        )
        .child(small(move || {
            let n = ui.now.get();
            e.with(|e| time_ago(Some(e.at), n))
        }))
}

pub fn empty(msg: &'static str) -> impl IntoElement {
    view().p_6().items_center().child(small(msg).text_center())
}
