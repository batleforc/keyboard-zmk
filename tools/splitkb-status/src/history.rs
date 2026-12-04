//! Battery history (CSV in `~/.local/share/splitkb-status/history.csv`) and runtime estimate.
//!
//! One line per level change: `unix_seconds,address,label,level`.

use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::Write,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};

/// Points older than this are not loaded.
const KEEP_SECS: u64 = 60 * 24 * 3600;
/// A rise of at least this many points means the battery was charged.
const CHARGE_JUMP: i16 = 5;

#[derive(Debug, Clone, Copy)]
struct Point {
    t: u64,
    level: u8,
}

pub struct History {
    path: Option<PathBuf>,
    /// (address, label) -> points, oldest first.
    series: HashMap<(String, String), Vec<Point>>,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "splitkb-status").map(|d| d.data_dir().join("history.csv"))
}

impl History {
    pub fn load() -> Self {
        let path = path();
        let mut series: HashMap<(String, String), Vec<Point>> = HashMap::new();
        let min_t = now().saturating_sub(KEEP_SECS);
        if let Some(text) = path.as_ref().and_then(|p| fs::read_to_string(p).ok()) {
            for line in text.lines() {
                let mut f = line.splitn(4, ',');
                let (Some(t), Some(addr), Some(label), Some(level)) = (f.next(), f.next(), f.next(), f.next()) else {
                    continue;
                };
                let (Ok(t), Ok(level)) = (t.parse::<u64>(), level.parse::<u8>()) else { continue };
                if t >= min_t {
                    series.entry((addr.to_owned(), label.to_owned())).or_default().push(Point { t, level });
                }
            }
        }
        Self { path, series }
    }

    /// Records the level if it changed since the last record.
    pub fn record(&mut self, address: &str, label: &str, level: u8) {
        if level == 0 {
            return; // unknown
        }
        let key = (address.to_owned(), label.to_owned());
        let points = self.series.entry(key).or_default();
        if points.last().is_some_and(|p| p.level == level) {
            return;
        }
        let p = Point { t: now(), level };
        points.push(p);
        if let Err(e) = self.append(address, label, p) {
            log::warn!("cannot write history: {e:#}");
        }
    }

    fn append(&self, address: &str, label: &str, p: Point) -> Result<()> {
        let path = self.path.as_ref().context("no data directory")?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut f = OpenOptions::new().create(true).append(true).open(path)?;
        writeln!(f, "{},{address},{},{}", p.t, label.replace(',', " "), p.level)?;
        Ok(())
    }

    /// Hours until empty, from a least-squares fit over the current discharge cycle.
    pub fn hours_left(&self, address: &str, label: &str, current: u8) -> Option<f64> {
        let points = self.series.get(&(address.to_owned(), label.to_owned()))?;
        estimate(points, now(), current)
    }

    /// (address, label, first point time, last level, points count, hours left) per series.
    pub fn summary(&self) -> Vec<(String, String, u64, u8, usize, Option<f64>)> {
        let mut out: Vec<_> = self
            .series
            .iter()
            .filter_map(|((addr, label), pts)| {
                let last = pts.last()?;
                Some((addr.clone(), label.clone(), pts[0].t, last.level, pts.len(), estimate(pts, now(), last.level)))
            })
            .collect();
        out.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
        out
    }
}

fn estimate(points: &[Point], now: u64, current: u8) -> Option<f64> {
    // Start of the current discharge cycle: after the last significant rise.
    let start = points
        .windows(2)
        .rposition(|w| w[1].level as i16 - w[0].level as i16 >= CHARGE_JUMP)
        .map_or(0, |i| i + 1);
    let mut cycle: Vec<Point> = points[start..].to_vec();
    cycle.push(Point { t: now, level: current });

    let (t0, t1) = (cycle.first()?.t, cycle.last()?.t);
    let drop = cycle[0].level as i16 - current as i16;
    if t1.saturating_sub(t0) < 2 * 3600 || drop < 2 {
        return None; // not enough data
    }
    // Least squares: level = a + slope * hours
    let n = cycle.len() as f64;
    let xs: Vec<f64> = cycle.iter().map(|p| (p.t - t0) as f64 / 3600.0).collect();
    let ys: Vec<f64> = cycle.iter().map(|p| p.level as f64).collect();
    let (mx, my) = (xs.iter().sum::<f64>() / n, ys.iter().sum::<f64>() / n);
    let cov: f64 = xs.iter().zip(&ys).map(|(x, y)| (x - mx) * (y - my)).sum();
    let var: f64 = xs.iter().map(|x| (x - mx).powi(2)).sum();
    let slope = cov / var; // % per hour
    if !slope.is_finite() || slope >= 0.0 {
        return None;
    }
    let hours = current as f64 / -slope;
    (hours < 24.0 * 120.0).then_some(hours)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pts(v: &[(u64, u8)]) -> Vec<Point> {
        v.iter().map(|&(h, level)| Point { t: h * 3600, level }).collect()
    }

    #[test]
    fn linear_discharge() {
        // 1% per hour, at 80% now -> ~80 h
        let p = pts(&[(0, 100), (10, 90), (20, 80)]);
        let h = estimate(&p, 20 * 3600, 80).unwrap();
        assert!((h - 80.0).abs() < 1.0, "{h}");
    }

    #[test]
    fn resets_after_charge() {
        // Fast drain before the charge must be ignored.
        let p = pts(&[(0, 90), (1, 50), (2, 100), (12, 95), (22, 90)]);
        let h = estimate(&p, 22 * 3600, 90).unwrap();
        assert!((h - 180.0).abs() < 5.0, "{h}");
    }

    #[test]
    fn not_enough_data() {
        assert!(estimate(&pts(&[(0, 80)]), 3600, 80).is_none());
        assert!(estimate(&pts(&[(0, 80), (10, 80)]), 10 * 3600, 80).is_none());
    }
}
