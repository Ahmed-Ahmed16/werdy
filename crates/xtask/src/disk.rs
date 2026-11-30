//! `disk`: free space on the repo's drive and the biggest worktrees.

use std::fs;
use std::path::Path;

use crate::clean::{WORKTREES_DIR, normalize_path, parse_worktrees};
use crate::process::capture_ok;

/// Below this much free space a large build may fill the drive.
pub const LOW_SPACE: u64 = 20 * GB;
const GB: u64 = 1024 * 1024 * 1024;
const MB: u64 = 1024 * 1024;
const SHOW_BIGGEST: usize = 10;

/// Bytes as `12.3 GB` or `456 MB`.
pub fn format_size(bytes: u64) -> String {
    // Display only: one decimal place is all the precision shown.
    #[allow(clippy::cast_precision_loss)]
    let gigabytes = bytes as f64 / GB as f64;
    if bytes >= GB {
        format!("{gigabytes:.1} GB")
    } else {
        format!("{} MB", bytes / MB)
    }
}

pub fn low_space_warning(free: u64) -> Option<String> {
    (free < LOW_SPACE).then(|| {
        format!(
            "WARNING: only {} free, under {}. Run `cargo xtask clean merged` before a large build.",
            format_size(free),
            format_size(LOW_SPACE)
        )
    })
}

/// The bytes in a folder and everything under it. Links are not followed and
/// files that cannot be read count as zero, so the result is a lower bound.
pub fn folder_size(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if !meta.is_dir() {
        return meta.len();
    }
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| folder_size(&entry.path()))
        .sum()
}

/// The available kilobytes from `df -Pk <path>`: the fourth column of the
/// second line.
pub fn parse_df(output: &str) -> Option<u64> {
    let line = output.lines().nth(1)?;
    let kilobytes: u64 = line.split_whitespace().nth(3)?.parse().ok()?;
    kilobytes.checked_mul(1024)
}

fn free_space(path: &str) -> Result<u64, String> {
    if cfg!(windows) {
        let quoted = path.replace('\'', "''");
        let script = format!("[System.IO.DriveInfo]::new('{quoted}').AvailableFreeSpace");
        let output = capture_ok("powershell", ["-NoProfile", "-Command", script.as_str()])?;
        output
            .trim()
            .parse()
            .map_err(|_| format!("could not read free space from: {}", output.trim()))
    } else {
        let output = capture_ok("df", ["-Pk", path])?;
        parse_df(&output).ok_or_else(|| format!("could not read free space from df: {output}"))
    }
}

pub fn run() -> Result<(), String> {
    let listed = parse_worktrees(&capture_ok("git", ["worktree", "list", "--porcelain"])?);
    let main_path = listed
        .first()
        .map(|w| w.path.clone())
        .ok_or("git listed no worktrees")?;
    let free = free_space(&main_path)?;
    println!("Free on the drive of {main_path}: {}", format_size(free));
    let prefix = format!("{}/{WORKTREES_DIR}/", normalize_path(&main_path));
    let mut sizes: Vec<(u64, String)> = listed
        .iter()
        .filter(|w| normalize_path(&w.path).starts_with(&prefix))
        .map(|w| (folder_size(w.path.as_ref()), w.path.clone()))
        .collect();
    sizes.sort_by_key(|(size, _)| std::cmp::Reverse(*size));
    let total: u64 = sizes.iter().map(|(size, _)| size).sum();
    println!(
        "Worktrees under {WORKTREES_DIR}: {}, {} in all. Biggest:",
        sizes.len(),
        format_size(total)
    );
    for (size, path) in sizes.iter().take(SHOW_BIGGEST) {
        println!("  {:>9}  {path}", format_size(*size));
    }
    let main_target = Path::new(&main_path).join("target");
    println!(
        "Main checkout target folder: {}",
        format_size(folder_size(&main_target))
    );
    if let Some(warning) = low_space_warning(free) {
        println!("{warning}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_show_gigabytes_with_one_decimal_and_megabytes_whole() {
        assert_eq!(format_size(0), "0 MB");
        assert_eq!(format_size(512 * MB), "512 MB");
        assert_eq!(format_size(GB), "1.0 GB");
        assert_eq!(format_size(12 * GB + 300 * MB), "12.3 GB");
    }

    #[test]
    fn a_warning_appears_only_under_twenty_gigabytes() {
        assert!(low_space_warning(LOW_SPACE).is_none());
        assert!(low_space_warning(105 * GB).is_none());
        let warning = low_space_warning(LOW_SPACE - 1).unwrap();
        assert!(warning.contains("clean merged"));
        assert!(low_space_warning(0).is_some());
    }

    #[test]
    fn df_output_gives_available_bytes() {
        let output = "Filesystem 1024-blocks Used Available Capacity Mounted on\n\
                      /dev/sda1 1000 400 600 40% /\n";
        assert_eq!(parse_df(output), Some(600 * 1024));
        assert_eq!(parse_df("header only\n"), None);
        assert_eq!(parse_df("h\n/dev/sda1 1 2 lots 3% /\n"), None);
    }

    #[test]
    fn folder_size_counts_nested_files() {
        let root = std::env::temp_dir().join(format!("xtask-size-{}", std::process::id()));
        let nested = root.join("a").join("b");
        fs::create_dir_all(&nested).unwrap();
        fs::write(root.join("one"), [0u8; 10]).unwrap();
        fs::write(nested.join("two"), [0u8; 32]).unwrap();
        let size = folder_size(&root);
        // Test cleanup of its own temp folder, not a repo file.
        let _ = fs::remove_dir_all(&root);
        assert_eq!(size, 42);
        assert_eq!(folder_size(&root), 0, "a missing folder counts as zero");
    }
}
