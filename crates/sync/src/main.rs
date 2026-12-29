//! `filament-sync [--out FILE] [--force]`: download the filament catalogs into
//! `catalog.tsv` (and `catalog-2.tsv`, ... beside it), with their licences in
//! `CATALOG-LICENSE.txt`. Skips the download when no source has changed. When any
//! source fails, the old files stay as they are.

mod filamentcolors;
mod http;
mod openfilament;
mod source;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use filament_core::{
    catalog_part, Filament, Finish, CATALOG_FILE, CATALOG_PARTS, CATALOG_PART_BYTES,
};
use source::Source;

const LICENSE_FILE: &str = "CATALOG-LICENSE.txt";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("filament-sync: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut out = PathBuf::from("dist/catalog").join(CATALOG_FILE);
    let mut force = false;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--force") => force = true,
            Some("--out") => out = args.next().ok_or("--out needs a file")?.into(),
            _ => return Err("usage: filament-sync [--out FILE] [--force]".into()),
        }
    }

    let sources: Vec<Box<dyn Source>> = vec![
        Box::new(filamentcolors::FilamentColors::new()),
        Box::new(openfilament::OpenFilament::new()),
    ];

    // What each source holds now, one `id<TAB>version` line each.
    let mut versions = String::new();
    let mut comparable = true;
    for s in &sources {
        match s.version()? {
            Some(v) => versions.push_str(&format!("{}\t{v}\n", s.id())),
            None => comparable = false,
        }
    }
    let stamp = with_suffix(&out, ".version");
    if !force && comparable && out.is_file() && is_current(&out, &stamp, &versions) {
        println!("{} is up to date (--force downloads anyway)", out.display());
        return Ok(());
    }

    let mut all: Vec<Filament> = Vec::new();
    let mut notices = Vec::new();
    for s in &sources {
        let fetched = s.fetch().map_err(|e| format!("{}: {e}", s.id()))?;
        if fetched.filaments.is_empty() {
            return Err(format!("{}: no filaments", s.id()));
        }
        let mut finishes = BTreeMap::new();
        for f in &fetched.filaments {
            *finishes.entry(f.finish.as_str()).or_insert(0) += 1;
        }
        println!(
            "{}: {} filaments, {} skipped",
            s.id(),
            fetched.filaments.len(),
            fetched.skipped
        );
        for finish in Finish::ALL {
            println!(
                "  {}: {}",
                finish.as_str(),
                finishes.get(finish.as_str()).unwrap_or(&0)
            );
        }
        notices.push(s.notice());
        all.extend(fetched.filaments);
    }
    // The sources mixed, so the plugin's first matches are not all from one.
    all.sort_by_cached_key(|f| {
        (
            f.manufacturer.to_lowercase(),
            f.name.to_lowercase(),
            f.key(),
        )
    });
    let parts = split(all.iter().map(Filament::to_line), CATALOG_PART_BYTES);
    if parts.len() > CATALOG_PARTS {
        return Err(format!(
            "the catalog needs {} files, the plugin reads {CATALOG_PARTS}",
            parts.len()
        ));
    }

    // Without a stamp, a write cut short is downloaded again.
    let _ = fs::remove_file(&stamp);
    write_parts(&out, &parts)?;
    write_atomic(&out.with_file_name(LICENSE_FILE), &notices.join("\n\n"))?;
    if comparable {
        write_atomic(&stamp, &format!("{versions}parts\t{}\n", parts.len()))?;
    }
    for (i, part) in parts.iter().enumerate() {
        println!(
            "wrote {} ({} bytes)",
            part_path(&out, i + 1).display(),
            part.len()
        );
    }
    Ok(())
}

/// Whether the files on disk are those of `versions`.
fn is_current(out: &Path, stamp: &Path, versions: &str) -> bool {
    let Ok(old) = fs::read_to_string(stamp) else {
        return false;
    };
    old.strip_prefix(versions)
        .and_then(|rest| rest.trim_end().strip_prefix("parts\t"))
        .and_then(|n| n.parse::<usize>().ok())
        .is_some_and(|n| (1..=n).all(|i| part_path(out, i).is_file()))
}

/// Lines into texts of at most `limit` bytes.
fn split(lines: impl Iterator<Item = String>, limit: usize) -> Vec<String> {
    let mut parts = vec![String::new()];
    for line in lines {
        let last = parts.len() - 1;
        if !parts[last].is_empty() && parts[last].len() + line.len() + 1 > limit {
            parts.push(String::new());
        }
        let last = parts.len() - 1;
        parts[last].push_str(&line);
        parts[last].push('\n');
    }
    parts
}

fn part_path(first: &Path, n: usize) -> PathBuf {
    let name = first.file_name().unwrap_or_default().to_string_lossy();
    first.with_file_name(catalog_part(&name, n))
}

/// Write every part beside its target, then rename them all, then remove the
/// parts a longer catalog left behind.
fn write_parts(out: &Path, parts: &[String]) -> Result<(), String> {
    let mut staged = Vec::new();
    for (i, content) in parts.iter().enumerate() {
        let path = part_path(out, i + 1);
        staged.push((write_beside(&path, content)?, path));
    }
    for (tmp, path) in &staged {
        fs::rename(tmp, path).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    for n in parts.len() + 1.. {
        let path = part_path(out, n);
        if !path.is_file() {
            break;
        }
        fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    s.into()
}

/// The temporary file holding `content`, to rename over `path`.
fn write_beside(path: &Path, content: &str) -> Result<PathBuf, String> {
    let err = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        fs::create_dir_all(dir).map_err(err)?;
    }
    let tmp = with_suffix(path, ".tmp");
    fs::write(&tmp, content).map_err(err)?;
    Ok(tmp)
}

fn write_atomic(path: &Path, content: &str) -> Result<(), String> {
    let tmp = write_beside(path, content)?;
    fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_on_lines_and_removes_stale_parts() {
        let lines = || ["aaaa", "bbbb", "cccc"].map(String::from).into_iter();
        assert_eq!(split(lines(), 10), ["aaaa\nbbbb\n", "cccc\n"]);
        assert_eq!(split(lines(), 100).len(), 1);

        let dir = std::env::temp_dir().join(format!("filament-sync-{}", std::process::id()));
        let out = dir.join("catalog.tsv");
        write_parts(&out, &split(lines(), 5)).unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("catalog-3.tsv")).unwrap(),
            "cccc\n"
        );
        write_parts(&out, &split(lines(), 100)).unwrap();
        assert!(out.is_file() && !dir.join("catalog-2.tsv").exists());
        assert!(!dir.join("catalog-3.tsv").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
