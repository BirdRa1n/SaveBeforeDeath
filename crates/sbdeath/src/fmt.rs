//! Formatação da saída no terminal (mesmos textos da interface).

use chrono::{DateTime, Local, Utc};
use sbd_core::store::{Repo, Status};

/// Situação mostrada para o usuário, na mesma ordem de prioridade da interface.
/// Devolve (chave estável para `--json`, rótulo).
pub fn health(r: &Repo) -> (&'static str, &'static str) {
    if r.status == Status::Syncing {
        ("syncing", "sincronizando")
    } else if r.remote_online == Some(false) {
        ("offline", "offline")
    } else if r.status == Status::Error {
        ("error", "erro")
    } else if r.paused {
        ("paused", "pausado")
    } else if r.remote_online == Some(true) {
        ("online", "online")
    } else {
        ("pending", "pendente")
    }
}

/// "há 5 min", "em 2 h", "agora".
pub fn ago(date: Option<DateTime<Utc>>) -> String {
    let Some(d) = date else { return "nunca".into() };
    let s = (d - Utc::now()).num_seconds();
    let a = s.unsigned_abs();
    if a < 45 {
        return if s <= 0 { "agora".into() } else { "em instantes".into() };
    }
    let units: [(u64, &str, &str); 5] = [
        (60, "min", "min"),
        (3600, "h", "h"),
        (86_400, "dia", "dias"),
        (2_592_000, "mês", "meses"),
        (31_536_000, "ano", "anos"),
    ];
    let (size, one, many) = units.iter().rev().find(|u| a >= u.0).copied().unwrap_or(units[0]);
    let n = ((a as f64) / (size as f64)).round().max(1.0) as u64;
    let unit = if n == 1 { one } else { many };
    if s < 0 { format!("há {n} {unit}") } else { format!("em {n} {unit}") }
}

pub fn local(date: DateTime<Utc>) -> String {
    date.with_timezone(&Local).format("%d/%m/%Y %H:%M").to_string()
}

pub fn interval(min: u64) -> String {
    if min.is_multiple_of(1440) {
        if min == 1440 { "a cada 24 h".into() } else { format!("a cada {} dias", min / 1440) }
    } else if min.is_multiple_of(60) {
        format!("a cada {} h", min / 60)
    } else {
        format!("a cada {min} min")
    }
}

pub fn short_id(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

pub fn truncate(s: &str, max: usize) -> String {
    let s = s.lines().next().unwrap_or("");
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

/// Tabela simples alinhada por colunas.
pub fn table(headers: &[&str], rows: &[Vec<String>]) -> String {
    let mut widths: Vec<usize> = headers.iter().map(|h| h.chars().count()).collect();
    for row in rows {
        for (i, cell) in row.iter().enumerate() {
            widths[i] = widths[i].max(cell.chars().count());
        }
    }
    let line = |cells: Vec<&str>| {
        let mut out = String::new();
        for (i, c) in cells.iter().enumerate() {
            if i + 1 == cells.len() {
                out.push_str(c);
            } else {
                out.push_str(c);
                out.push_str(&" ".repeat(widths[i] - c.chars().count() + 2));
            }
        }
        out.trim_end().to_string()
    };
    let mut out = line(headers.to_vec());
    for row in rows {
        out.push('\n');
        out.push_str(&line(row.iter().map(String::as_str).collect()));
    }
    out
}

/// Pares "rótulo  valor" alinhados.
pub fn kv(pairs: &[(&str, String)]) -> String {
    let w = pairs.iter().map(|(k, _)| k.chars().count()).max().unwrap_or(0);
    pairs
        .iter()
        .map(|(k, v)| format!("  {k}{}  {v}", " ".repeat(w - k.chars().count())))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_times() {
        let now = Utc::now();
        assert_eq!(ago(None), "nunca");
        assert_eq!(ago(Some(now)), "agora");
        assert_eq!(ago(Some(now - chrono::Duration::minutes(5))), "há 5 min");
        assert_eq!(ago(Some(now - chrono::Duration::hours(3))), "há 3 h");
        assert_eq!(ago(Some(now - chrono::Duration::days(1))), "há 1 dia");
        assert_eq!(ago(Some(now + chrono::Duration::minutes(10) + chrono::Duration::seconds(5))), "em 10 min");
    }

    #[test]
    fn intervals() {
        assert_eq!(interval(15), "a cada 15 min");
        assert_eq!(interval(120), "a cada 2 h");
        assert_eq!(interval(1440), "a cada 24 h");
        assert_eq!(interval(2880), "a cada 2 dias");
    }

    #[test]
    fn table_aligns_unicode() {
        let t = table(&["NOME", "X"], &[vec!["ação".into(), "1".into()], vec!["ab".into(), "2".into()]]);
        assert_eq!(t, "NOME  X\nação  1\nab    2");
    }
}
