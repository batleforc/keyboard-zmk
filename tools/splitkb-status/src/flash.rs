//! `splitkb-status flash`: guided, manually triggered firmware flashing over the UF2 bootloader.
//!
//! 1. take the .uf2 files from the latest successful GitHub Actions run (via `gh`) or a local dir;
//! 2. for each half: ask to double-press reset, wait for the bootloader drive,
//!    mount it if needed (udisksctl), copy the file, wait for the board to reboot.

use std::{
    fs,
    io::{BufRead, Write},
    path::{Path, PathBuf},
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};

use crate::config::Config;

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Side {
    Left,
    Right,
    Both,
}

pub struct Options {
    pub side: Side,
    /// Use this directory (or `firmware_local_dir`) instead of GitHub Actions.
    pub local: Option<Option<PathBuf>>,
    /// GitHub Actions run id; latest successful run when `None`.
    pub run: Option<u64>,
    /// Only consider runs on this branch.
    pub branch: Option<String>,
    pub label: String,
    pub yes: bool,
}

pub fn run(cfg: &Config, opts: Options) -> Result<()> {
    let dir = match &opts.local {
        Some(dir) => dir
            .clone()
            .or_else(|| cfg.firmware_local_dir.clone())
            .context("no local directory: pass one or set `firmware_local_dir` in the config")?,
        None => download(cfg, opts.run, opts.branch.as_deref())?,
    };
    let halves: &[&str] = match opts.side {
        Side::Left => &["left"],
        Side::Right => &["right"],
        Side::Both => &["left", "right"],
    };
    let files = halves.iter().map(|h| Ok((*h, find_uf2(&dir, h)?))).collect::<Result<Vec<_>>>()?;

    println!("\nFirmware:");
    for (half, f) in &files {
        let size = fs::metadata(f).map(|m| m.len() / 1024).unwrap_or(0);
        println!("  {half:5} {} ({size} KiB)", f.display());
    }
    if !opts.yes && !confirm("\nFlash now?")? {
        bail!("aborted");
    }
    for (half, f) in &files {
        flash_one(half, f, &opts.label)?;
    }
    println!("\nDone. Both halves reboot on their own; give them a few seconds to reconnect.");
    Ok(())
}

/// Downloads the firmware artifact of a run into the cache, reusing it if already there.
fn download(cfg: &Config, run: Option<u64>, branch: Option<&str>) -> Result<PathBuf> {
    let repo =
        cfg.firmware_repo.as_deref().context("set `firmware_repo = \"owner/repo\"` in the config (or use --local)")?;
    let run = match run {
        Some(id) => id,
        None => {
            let mut args = vec![
                "run",
                "list",
                "-R",
                repo,
                "--workflow",
                &cfg.firmware_workflow,
                "--status",
                "success",
                "--limit",
                "1",
                "--json",
                "databaseId,displayTitle,headSha,createdAt,headBranch",
            ];
            if let Some(b) = branch {
                args.extend(["--branch", b]);
            }
            let out = gh(&args)?;
            let runs: Vec<serde_json::Value> = serde_json::from_str(&out).context("parsing `gh run list`")?;
            let r = runs.first().with_context(|| {
                format!(
                    "no successful `{}` run in {repo}{} (still building? use --run ID or --local)",
                    cfg.firmware_workflow,
                    branch.map_or(String::new(), |b| format!(" on {b}"))
                )
            })?;
            println!(
                "Latest successful build: run {} on {} — \"{}\" ({}, {})",
                r["databaseId"],
                r["headBranch"].as_str().unwrap_or("?"),
                r["displayTitle"].as_str().unwrap_or("?"),
                r["headSha"].as_str().unwrap_or("").get(..7).unwrap_or("?"),
                r["createdAt"].as_str().unwrap_or("?"),
            );
            r["databaseId"].as_u64().context("bad run id")?
        }
    };
    let cache = directories::ProjectDirs::from("", "", "splitkb-status")
        .context("no cache directory")?
        .cache_dir()
        .join("firmware")
        .join(run.to_string());
    if has_uf2(&cache) {
        println!("Using cached artifact {}", cache.display());
        return Ok(cache);
    }
    println!("Downloading artifact `{}`…", cfg.firmware_artifact);
    let _ = fs::remove_dir_all(&cache);
    fs::create_dir_all(&cache)?;
    let cache_str = cache.to_string_lossy();
    gh(&["run", "download", &run.to_string(), "-R", repo, "-n", &cfg.firmware_artifact, "-D", &cache_str])?;
    Ok(cache)
}

fn gh(args: &[&str]) -> Result<String> {
    let out = Command::new("gh").args(args).output().context("running `gh` (GitHub CLI) — is it installed?")?;
    if !out.status.success() {
        bail!("gh {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn uf2_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(uf2_files(&p));
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("uf2")) {
            out.push(p);
        }
    }
    out.sort();
    out
}

fn has_uf2(dir: &Path) -> bool {
    !uf2_files(dir).is_empty()
}

/// The single .uf2 whose name mentions `half` ("left" / "right").
fn find_uf2(dir: &Path, half: &str) -> Result<PathBuf> {
    let all = uf2_files(dir);
    let mut matching: Vec<_> = all
        .iter()
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().contains(half)))
        .collect();
    match matching.len() {
        1 => Ok(matching.remove(0).clone()),
        0 => bail!(
            "no {half} .uf2 in {} (found: {})",
            dir.display(),
            all.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ")
        ),
        _ => bail!(
            "several {half} .uf2 in {}: {}",
            dir.display(),
            matching.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ")
        ),
    }
}

fn flash_one(half: &str, file: &Path, label: &str) -> Result<()> {
    println!("\n▶ {} half: plug it in over USB and double-press its reset button.", half.to_uppercase());
    println!("  Waiting for the `{label}` drive…");
    let mount = wait_for_bootloader(label, Duration::from_secs(300))?;
    if !mount.join("INFO_UF2.TXT").exists() {
        bail!("{} does not look like a UF2 bootloader (no INFO_UF2.TXT)", mount.display());
    }
    let dest = mount.join(file.file_name().context("bad file name")?);
    println!("  Copying to {}…", mount.display());
    let data = fs::read(file)?;
    let res = (|| -> std::io::Result<()> {
        let mut f = fs::File::create(&dest)?;
        f.write_all(&data)?;
        f.sync_all()
    })();
    // The board reboots as soon as it has the whole image, which can make the
    // final flush fail; that's fine if the drive went away.
    if let Err(e) = res
        && device_path(label).is_some()
    {
        return Err(e).context("copy failed");
    }
    let start = Instant::now();
    while device_path(label).is_some() && start.elapsed() < Duration::from_secs(30) {
        sleep(Duration::from_millis(300));
    }
    if device_path(label).is_some() {
        println!("  ⚠ the drive is still there; the board may not have rebooted. Check it.");
    } else {
        println!("  ✓ {half} flashed, board rebooted.");
    }
    Ok(())
}

/// `/dev/sdX` behind the filesystem label, if present.
fn device_path(label: &str) -> Option<PathBuf> {
    fs::canonicalize(Path::new("/dev/disk/by-label").join(label)).ok()
}

fn mount_point(dev: &Path) -> Option<PathBuf> {
    let mounts = fs::read_to_string("/proc/self/mounts").ok()?;
    let dev = dev.to_string_lossy();
    mounts.lines().find_map(|l| {
        let mut f = l.split(' ');
        (f.next()? == dev).then(|| PathBuf::from(f.next().unwrap_or_default().replace("\\040", " ")))
    })
}

fn wait_for_bootloader(label: &str, timeout: Duration) -> Result<PathBuf> {
    let start = Instant::now();
    let mut seen_at: Option<Instant> = None;
    let mut tried_mount = false;
    loop {
        if let Some(dev) = device_path(label) {
            if let Some(m) = mount_point(&dev) {
                return Ok(m);
            }
            let seen = *seen_at.get_or_insert_with(Instant::now);
            // Give the desktop automounter a moment, then mount it ourselves.
            if !tried_mount && seen.elapsed() > Duration::from_secs(2) {
                tried_mount = true;
                let dev_s = dev.to_string_lossy();
                let out = Command::new("udisksctl")
                    .args(["mount", "-b", &dev_s, "--no-user-interaction"])
                    .output()
                    .context("running udisksctl")?;
                if !out.status.success() {
                    bail!("cannot mount {dev_s}: {}", String::from_utf8_lossy(&out.stderr).trim());
                }
            }
        }
        if start.elapsed() > timeout {
            bail!("timed out waiting for the `{label}` drive");
        }
        sleep(Duration::from_millis(300));
    }
}

fn confirm(question: &str) -> Result<bool> {
    print!("{question} [y/N] ");
    std::io::stdout().flush()?;
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;
    Ok(matches!(line.trim().to_lowercase().as_str(), "y" | "yes" | "o" | "oui"))
}
