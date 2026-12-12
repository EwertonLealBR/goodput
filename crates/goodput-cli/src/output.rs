//! Tables and number formatting for human output.

use comfy_table::{Cell, CellAlignment, ContentArrangement, Table, presets};
use serde_json::Value;

/// A borderless table with upper-case headers, sized to the terminal.
pub fn table(headers: &[&str]) -> Table {
    let mut t = Table::new();
    t.load_preset(presets::NOTHING)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_header(headers.iter().map(|h| Cell::new(h.to_uppercase())));
    t
}

/// Right-align the given columns (numbers).
pub fn align_right(t: &mut Table, cols: &[usize]) {
    for &i in cols {
        if let Some(c) = t.column_mut(i) {
            c.set_cell_alignment(CellAlignment::Right);
        }
    }
}

/// A two-column key/value table.
pub fn kv(rows: &[(&str, String)]) -> Table {
    let mut t = Table::new();
    t.load_preset(presets::NOTHING)
        .set_content_arrangement(ContentArrangement::Dynamic);
    for (k, v) in rows {
        t.add_row(vec![Cell::new(k), Cell::new(v)]);
    }
    t
}

/// Render a table without the preset's outer padding or trailing spaces.
pub fn show(t: &Table) -> String {
    let text = t.to_string();
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    let indent = lines
        .iter()
        .filter(|l| !l.is_empty())
        .map(|l| l.len() - l.trim_start_matches(' ').len())
        .min()
        .unwrap_or(0);
    lines
        .iter()
        .map(|l| l.get(indent..).unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Print a table with a leading heading line.
pub fn section(title: &str, t: &Table) {
    println!("{title}");
    println!("{}", show(t));
}

pub const NONE: &str = "-";

pub fn s(v: &Option<String>) -> String {
    v.clone().unwrap_or_else(|| NONE.into())
}

pub fn int(v: Option<i64>) -> String {
    v.map(thousands).unwrap_or_else(|| NONE.into())
}

pub fn thousands(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// Dollars: two decimals from $1, four below (per-request costs are tiny).
pub fn usd(v: Option<f64>) -> String {
    match v {
        None => NONE.into(),
        Some(x) if x.abs() >= 1000.0 => {
            let whole = x.trunc() as i64;
            let cents = ((x.abs().fract()) * 100.0).round() as i64;
            format!("${}.{cents:02}", thousands(whole))
        }
        Some(x) if x.abs() >= 1.0 || x == 0.0 => format!("${x:.2}"),
        Some(x) => format!("${x:.4}"),
    }
}

/// A 0..1 ratio as a percentage.
pub fn pct(v: Option<f64>) -> String {
    v.map(|x| format!("{:.1}%", x * 100.0))
        .unwrap_or_else(|| NONE.into())
}

pub fn ms(v: Option<f64>) -> String {
    v.map(|x| {
        if x >= 10_000.0 {
            format!("{:.1}s", x / 1000.0)
        } else {
            format!("{x:.0}ms")
        }
    })
    .unwrap_or_else(|| NONE.into())
}

pub fn yes(v: Option<bool>) -> String {
    match v {
        Some(true) => "yes".into(),
        Some(false) => "no".into(),
        None => NONE.into(),
    }
}

/// RFC 3339 to `YYYY-MM-DD HH:MM` (UTC); anything else unchanged.
pub fn time(v: &Option<String>) -> String {
    match v {
        None => NONE.into(),
        Some(t) => chrono::DateTime::parse_from_rfc3339(t)
            .map(|d| {
                d.with_timezone(&chrono::Utc)
                    .format("%Y-%m-%d %H:%M")
                    .to_string()
            })
            .unwrap_or_else(|_| t.clone()),
    }
}

/// A compact one-line rendering of loose JSON.
pub fn compact(v: &Value) -> String {
    match v {
        Value::Null => NONE.into(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => yes(Some(*b)),
        Value::Number(n) => n.to_string(),
        Value::Array(a) if a.is_empty() => NONE.into(),
        Value::Array(a) => a.iter().map(compact).collect::<Vec<_>>().join(", "),
        Value::Object(o) if o.is_empty() => NONE.into(),
        Value::Object(o) => o
            .iter()
            .filter(|(_, v)| !v.is_null())
            .map(|(k, v)| format!("{k}={}", compact(v)))
            .collect::<Vec<_>>()
            .join(" "),
    }
}

pub fn print_json(v: &Value) {
    println!(
        "{}",
        serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string())
    );
}

/// A path for people to read: `~/…` for paths under the home directory.
pub fn tilde(path: &str) -> String {
    if cfg!(unix)
        && let Ok(home) = std::env::var("HOME")
        && !home.is_empty()
        && let Some(rest) = path.strip_prefix(home.trim_end_matches('/'))
        && rest.starts_with('/')
    {
        return format!("~{rest}");
    }
    path.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn numbers() {
        assert_eq!(usd(Some(0.0031)), "$0.0031");
        assert_eq!(usd(Some(0.0)), "$0.00");
        assert_eq!(usd(Some(12.345)), "$12.35");
        assert_eq!(usd(Some(3120.0)), "$3,120.00");
        assert_eq!(usd(None), "-");
        assert_eq!(pct(Some(0.934)), "93.4%");
        assert_eq!(thousands(184220), "184,220");
        assert_eq!(thousands(-1000), "-1,000");
        assert_eq!(ms(Some(910.0)), "910ms");
        assert_eq!(ms(Some(12_500.0)), "12.5s");
    }

    #[test]
    fn times_and_json() {
        assert_eq!(
            time(&Some("2026-12-05T10:00:03Z".into())),
            "2026-12-05 10:00"
        );
        assert_eq!(time(&Some("soon".into())), "soon");
        assert_eq!(
            compact(&json!({"privacy": "zdr", "region": "eu", "x": null})),
            "privacy=zdr region=eu"
        );
        assert_eq!(compact(&json!(["a", "b"])), "a, b");
    }
}
