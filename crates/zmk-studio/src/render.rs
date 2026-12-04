//! Text and HTML rendering of a [`KeymapSnapshot`].

use std::fmt::Write as _;

use crate::labels::{Kind, kind};
use crate::{KeyGeometry, KeymapSnapshot, Legend};

const TEXT_MAX_CELL: usize = 10;

fn char_len(s: &str) -> usize {
    s.chars().count()
}

fn truncate(s: &str, max: usize) -> String {
    if char_len(s) <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max - 1).collect();
        t.push('…');
        t
    }
}

/// Split key positions into visual rows: a new row starts whenever a key is
/// to the left of the previous one (keymaps are listed row by row, left to
/// right). Falls back to grouping by `y` when there is no geometry.
fn rows(keys: &[KeyGeometry], n: usize) -> Vec<Vec<usize>> {
    let mut rows: Vec<Vec<usize>> = Vec::new();
    if keys.len() < n {
        // No (or incomplete) geometry: 12 keys per row.
        return (0..n)
            .collect::<Vec<_>>()
            .chunks(12)
            .map(<[usize]>::to_vec)
            .collect();
    }
    for i in 0..n {
        let new_row = match rows.last().and_then(|r| r.last()) {
            Some(&prev) => keys[i].x <= keys[prev].x,
            None => true,
        };
        if new_row {
            rows.push(vec![i]);
        } else {
            rows.last_mut().unwrap().push(i);
        }
    }
    rows
}

/// Readable terminal view, one grid per layer.
pub fn render_text(snap: &KeymapSnapshot, legend: Legend) -> String {
    let n = snap
        .layers
        .iter()
        .map(|l| l.bindings.len())
        .max()
        .unwrap_or(0);
    let rows = rows(&snap.keys, n);
    let have_geom = snap.keys.len() >= n;

    // Grid column (in whole key units) of each key position.
    let col_of = |i: usize, pos_in_row: usize| -> usize {
        if have_geom {
            ((snap.keys[i].x.max(0) as f64) / 100.0).round() as usize
        } else {
            pos_in_row
        }
    };
    let ncols = (0..n)
        .map(|i| {
            let pos = rows
                .iter()
                .find_map(|r| r.iter().position(|&k| k == i))
                .unwrap_or(0);
            col_of(i, pos) + 1
        })
        .max()
        .unwrap_or(0);

    // Column widths shared by all layers so the grids line up.
    let mut widths = vec![0usize; ncols];
    for layer in &snap.layers {
        for row in &rows {
            for (p, &i) in row.iter().enumerate() {
                if let Some(b) = layer.bindings.get(i) {
                    let w = char_len(&truncate(&b.label(legend).text(), TEXT_MAX_CELL));
                    let c = col_of(i, p);
                    widths[c] = widths[c].max(w);
                }
            }
        }
    }
    let used: Vec<bool> = widths.iter().map(|&w| w > 0).collect();

    let mut out = String::new();
    let _ = writeln!(
        out,
        "{} — layout \"{}\"{}",
        snap.device_name,
        snap.layout_name,
        if legend == Legend::Fr {
            " (AZERTY legends)"
        } else {
            ""
        }
    );
    for (li, layer) in snap.layers.iter().enumerate() {
        let _ = writeln!(out, "\n== Layer {li}: {} (id {}) ==", layer.name, layer.id);
        for row in &rows {
            let mut cells: Vec<Option<String>> = vec![None; ncols];
            for (p, &i) in row.iter().enumerate() {
                if let Some(b) = layer.bindings.get(i) {
                    cells[col_of(i, p)] = Some(truncate(&b.label(legend).text(), TEXT_MAX_CELL));
                }
            }
            let mut line = String::new();
            let mut prev_key = false;
            for (c, cell) in cells.iter().enumerate() {
                if !used[c] {
                    // Collapse runs of columns without any key (split gap).
                    if c > 0 && used[c - 1] {
                        line.push(if prev_key { '│' } else { ' ' });
                        line.push_str("    ");
                        prev_key = false;
                    }
                    continue;
                }
                let w = widths[c];
                match cell {
                    Some(s) => {
                        line.push(if prev_key { '│' } else { ' ' });
                        line.push(' ');
                        line.push_str(s);
                        line.push_str(&" ".repeat(w - char_len(s) + 1));
                        prev_key = true;
                    }
                    None => {
                        line.push(if prev_key { '│' } else { ' ' });
                        line.push_str(&" ".repeat(w + 2));
                        prev_key = false;
                    }
                }
            }
            if prev_key {
                line.push('│');
            }
            let _ = writeln!(out, "{}", line.trim_end());
        }
    }
    out
}

fn xml_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            _ => o.push(c),
        }
    }
    o
}

/// Pixels per key unit in the SVG.
const U: f64 = 60.0;
const GAP: f64 = 3.0;
const PAD: f64 = 6.0;

fn rotate(px: f64, py: f64, cx: f64, cy: f64, deg: f64) -> (f64, f64) {
    let (s, c) = deg.to_radians().sin_cos();
    let (dx, dy) = (px - cx, py - cy);
    (cx + dx * c - dy * s, cy + dx * s + dy * c)
}

/// Fallback geometry when the snapshot has no physical layout.
fn grid_geometry(n: usize) -> Vec<KeyGeometry> {
    (0..n)
        .map(|i| KeyGeometry {
            x: (i % 12) as i32 * 100,
            y: (i / 12) as i32 * 100,
            w: 100,
            h: 100,
            r: 0,
            rx: 0,
            ry: 0,
        })
        .collect()
}

fn font_size(text: &str, width_px: f64, base: f64) -> f64 {
    let len = char_len(text).max(1) as f64;
    // Rough average glyph width of 0.6em.
    base.min((width_px - 8.0) / (len * 0.6)).max(7.0)
}

/// Self-contained HTML page: one SVG per layer drawn from the physical
/// layout, light and dark themes, no external resources.
pub fn render_html(snap: &KeymapSnapshot, legend: Legend) -> String {
    let n = snap
        .layers
        .iter()
        .map(|l| l.bindings.len())
        .max()
        .unwrap_or(0);
    let keys = if snap.keys.len() >= n {
        snap.keys.clone()
    } else {
        grid_geometry(n)
    };
    let s = U / 100.0;

    // Bounding box of all (rotated) keys, in px.
    let (mut minx, mut miny, mut maxx, mut maxy) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for k in keys.iter().take(n) {
        let (x, y, w, h) = (
            k.x as f64 * s,
            k.y as f64 * s,
            k.w as f64 * s,
            k.h as f64 * s,
        );
        let (cx, cy) = (k.rx as f64 * s, k.ry as f64 * s);
        for (px, py) in [(x, y), (x + w, y), (x, y + h), (x + w, y + h)] {
            let (qx, qy) = rotate(px, py, cx, cy, k.r as f64 / 100.0);
            minx = minx.min(qx);
            miny = miny.min(qy);
            maxx = maxx.max(qx);
            maxy = maxy.max(qy);
        }
    }
    if n == 0 {
        (minx, miny, maxx, maxy) = (0.0, 0.0, U, U);
    }
    let vb_w = maxx - minx + 2.0 * PAD;
    let vb_h = maxy - miny + 2.0 * PAD;

    let title = format!("{} keymap", snap.device_name);
    let mut out = String::new();
    let _ = write!(
        out,
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>
:root {{
  --bg: #f6f6f4; --fg: #1d1d1f; --muted: #6b6b70;
  --key: #ffffff; --key-stroke: #c9c9cf;
  --layer: #e3ecfb; --layer-fg: #1f4fa3;
  --sys: #fbeee0; --sys-fg: #9a4b00;
  --trans: #f0f0f0; --trans-fg: #a8a8ad;
  --sub: #5d6b82;
}}
@media (prefers-color-scheme: dark) {{
  :root {{
    --bg: #17181b; --fg: #e8e8ea; --muted: #9a9aa2;
    --key: #26282d; --key-stroke: #3b3e45;
    --layer: #1d2a40; --layer-fg: #8fb4ff;
    --sys: #3a2a1a; --sys-fg: #ffb870;
    --trans: #1e1f23; --trans-fg: #5b5d64;
    --sub: #9aa7bd;
  }}
}}
* {{ box-sizing: border-box; }}
body {{ margin: 0; padding: 24px 16px 48px; background: var(--bg); color: var(--fg);
  font: 15px/1.4 system-ui, -apple-system, "Segoe UI", Roboto, sans-serif; }}
main {{ max-width: 1100px; margin: 0 auto; }}
h1 {{ font-size: 1.5rem; margin: 0 0 4px; }}
.meta {{ color: var(--muted); margin: 0 0 24px; }}
section {{ margin: 0 0 32px; }}
h2 {{ font-size: 1.1rem; margin: 0 0 8px; }}
h2 small {{ color: var(--muted); font-weight: normal; }}
svg {{ width: 100%; height: auto; display: block; }}
.k rect {{ fill: var(--key); stroke: var(--key-stroke); stroke-width: 1; }}
.k text {{ fill: var(--fg); text-anchor: middle; dominant-baseline: central;
  font-family: system-ui, -apple-system, "Segoe UI", Roboto, sans-serif; }}
.k text.sub {{ fill: var(--sub); }}
.k.layer rect {{ fill: var(--layer); }} .k.layer text {{ fill: var(--layer-fg); }}
.k.sys rect {{ fill: var(--sys); }} .k.sys text {{ fill: var(--sys-fg); }}
.k.trans rect {{ fill: var(--trans); stroke-dasharray: 3 3; }} .k.trans text {{ fill: var(--trans-fg); }}
.k.none text {{ fill: var(--trans-fg); }}
</style>
</head>
<body>
<main>
<h1>{title}</h1>
<p class="meta">Layout “{layout}” · {nl} layers · {legend} legends</p>
"#,
        title = xml_escape(&title),
        layout = xml_escape(&snap.layout_name),
        nl = snap.layers.len(),
        legend = match legend {
            Legend::Us => "US",
            Legend::Fr => "French AZERTY",
        },
    );

    for (li, layer) in snap.layers.iter().enumerate() {
        let _ = write!(
            out,
            "<section>\n<h2>{} <small>layer {li} · id {}</small></h2>\n\
             <svg viewBox=\"0 0 {vb_w:.1} {vb_h:.1}\" role=\"img\" aria-label=\"{} layer\">\n",
            xml_escape(&layer.name),
            layer.id,
            xml_escape(&layer.name),
        );
        for (i, b) in layer.bindings.iter().enumerate() {
            let Some(k) = keys.get(i) else { continue };
            let x = k.x as f64 * s - minx + PAD;
            let y = k.y as f64 * s - miny + PAD;
            let w = k.w as f64 * s;
            let h = k.h as f64 * s;
            let class = match kind(&b.behavior) {
                Kind::Layer => "k layer",
                Kind::System => "k sys",
                Kind::Transparent => "k trans",
                Kind::None => "k none",
                Kind::Key | Kind::Other => "k",
            };
            let label = b.label(legend);
            let transform = if k.r != 0 {
                format!(
                    " transform=\"rotate({:.2} {:.1} {:.1})\"",
                    k.r as f64 / 100.0,
                    k.rx as f64 * s - minx + PAD,
                    k.ry as f64 * s - miny + PAD
                )
            } else {
                String::new()
            };
            let _ = write!(
                out,
                "<g class=\"{class}\"{transform}><title>{}: {} {} {}</title>\
                 <rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"6\"/>",
                i,
                xml_escape(&b.behavior),
                b.param1,
                b.param2,
                x + GAP / 2.0,
                y + GAP / 2.0,
                w - GAP,
                h - GAP,
            );
            let cx = x + w / 2.0;
            match &label.sub {
                Some(sub) => {
                    let _ = write!(
                        out,
                        "<text x=\"{cx:.1}\" y=\"{:.1}\" font-size=\"{:.1}\">{}</text>\
                         <text class=\"sub\" x=\"{cx:.1}\" y=\"{:.1}\" font-size=\"{:.1}\">{}</text>",
                        y + h * 0.40,
                        font_size(&label.main, w, 15.0),
                        xml_escape(&label.main),
                        y + h * 0.75,
                        font_size(sub, w, 10.0),
                        xml_escape(sub),
                    );
                }
                None => {
                    let _ = write!(
                        out,
                        "<text x=\"{cx:.1}\" y=\"{:.1}\" font-size=\"{:.1}\">{}</text>",
                        y + h / 2.0,
                        font_size(&label.main, w, 15.0),
                        xml_escape(&label.main),
                    );
                }
            }
            out.push_str("</g>\n");
        }
        out.push_str("</svg>\n</section>\n");
    }
    out.push_str("</main>\n</body>\n</html>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Binding, Layer};

    fn snap() -> KeymapSnapshot {
        let names = vec![(0, "Base".to_string()), (1, "Fn".to_string())];
        let bind = |behavior: &str, p1: u32| {
            let (label_us, label_fr) = crate::labels::both(behavior, p1, 0, &names);
            Binding {
                behavior_id: 0,
                behavior: behavior.into(),
                param1: p1,
                param2: 0,
                label_us,
                label_fr,
            }
        };
        let key = |x, y, r| KeyGeometry {
            x,
            y,
            w: 100,
            h: 100,
            r,
            rx: x,
            ry: y,
        };
        KeymapSnapshot {
            device_name: "Test <kbd>".into(),
            serial_number: String::new(),
            unlocked: true,
            layout_name: "Default".into(),
            keys: vec![
                key(0, 0, 0),
                key(100, 0, 0),
                key(400, 0, 0),
                key(50, 100, 1500),
            ],
            layers: vec![Layer {
                id: 0,
                name: "Base".into(),
                bindings: vec![
                    bind("Key Press", 0x07_0014),
                    bind("Key Press", 0x07_0033),
                    bind("Momentary Layer", 1),
                    bind("Transparent", 0),
                ],
            }],
            available_layers: 0,
            behaviors: Default::default(),
        }
    }

    #[test]
    fn text_rows_and_labels() {
        let t = render_text(&snap(), Legend::Fr);
        let lines: Vec<&str> = t.lines().collect();
        assert!(lines[2].contains("Base"));
        assert!(lines[3].contains("A") && lines[3].contains("M") && lines[3].contains("MO Fn"));
        assert!(lines[4].contains("▽"));
        let t = render_text(&snap(), Legend::Us);
        assert!(t.contains("Q") && t.contains(';'));
    }

    #[test]
    fn html_is_self_contained_and_escaped() {
        let h = render_html(&snap(), Legend::Fr);
        assert!(h.contains("Test &lt;kbd&gt;"));
        assert!(h.contains("prefers-color-scheme: dark"));
        assert!(h.contains("rotate(15.00"));
        assert_eq!(h.matches("<svg").count(), 1);
        assert!(!h.contains("http://") && !h.contains("https://"));
    }

    #[test]
    fn snapshot_json_roundtrip() {
        let s = snap();
        let j = serde_json::to_string(&s).unwrap();
        let back: KeymapSnapshot = serde_json::from_str(&j).unwrap();
        assert_eq!(render_text(&back, Legend::Fr), render_text(&s, Legend::Fr));
    }
}
