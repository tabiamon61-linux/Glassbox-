//! Po zakończeniu procesu wyszukuje zainstalowaną grę w drive_c.
use std::{cmp::Reverse, collections::HashSet, fs, path::{Path, PathBuf}};

/// Katalogi gier przeszukiwane w drive_c.
const GAME_DIRS: [&str; 3] = ["Program Files", "Program Files (x86)", "GOG Games"];
/// Foldery systemowe (Wine i Proton tworzą je same) oraz dodatki instalatorów.
const SKIP_DIRS: [&str; 12] = ["common files", "internet explorer", "windows media player",
    "windows nt", "windows defender", "steam", "redist", "_commonredist", "_redist",
    "directx", "dotnet", "microsoft.net"];
const SKIP_EXES: [&str; 12] = ["unins", "uninstall", "vcredist", "vc_redist", "dxsetup",
    "dxwebsetup", "dotnet", "oalinst", "unitycrashhandler", "crashreport", "crashhandler", "setup"];

fn drives(pfx: &Path) -> [PathBuf; 2] {
    // Proton: pfx/pfx/drive_c, Wine: pfx/wine/drive_c
    [pfx.join("pfx/drive_c"), pfx.join("wine/drive_c")]
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<(usize, u64, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.filter_map(|e| e.ok()) {
        // file_type() nie podąża za dowiązaniami, więc nie wyjdziemy poza prefiks.
        let Ok(kind) = entry.file_type() else { continue };
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if kind.is_dir() {
            if depth < 8 && !SKIP_DIRS.contains(&name.as_str()) {
                walk(&entry.path(), depth + 1, out);
            }
        } else if kind.is_file() && name.ends_with(".exe") {
            let size = entry.metadata().map_or(0, |m| m.len());
            out.push((depth, size, entry.path()));
        }
    }
}

fn games(pfx: &Path) -> Vec<(usize, u64, PathBuf)> {
    let mut found = Vec::new();
    for drive in drives(pfx) {
        for dir in GAME_DIRS {
            walk(&drive.join(dir), 0, &mut found);
        }
    }
    found.retain(|(_, _, path)| {
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        !SKIP_EXES.iter().any(|skip| name.starts_with(skip))
    });
    found
}

/// Lista plików .exe przed uruchomieniem instalatora.
pub fn snapshot(pfx: &Path) -> HashSet<PathBuf> {
    games(pfx).into_iter().map(|g| g.2).collect()
}

/// Największy z NOWYCH plików .exe. Bez nowych plików niczego nie zmieniamy.
pub fn find_game(pfx: &Path, before: &HashSet<PathBuf>) -> Option<PathBuf> {
    games(pfx).into_iter()
        .filter(|g| !before.contains(&g.2))
        .max_by_key(|(_, size, path)| (*size, Reverse(path.clone())))
        .map(|g| g.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_new_game_and_skips_tools() {
        let pfx = std::env::temp_dir().join(format!("glassbox-test-{}", std::process::id()));
        let pf = pfx.join("wine/drive_c/Program Files (x86)");
        let put = |rel: &str, size: usize| {
            let path = pf.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, vec![0u8; size]).unwrap();
            path
        };
        put("Windows NT/wordpad.exe", 9);
        let before = snapshot(&pfx);
        assert_eq!(find_game(&pfx, &before), None);
        put("Gra/unins000.exe", 900);
        put("Gra/vcredist_x64.exe", 900);
        put("Gra/launcher.exe", 100);
        let game = put("Gra/bin_win32/gra.exe", 800);
        assert_eq!(find_game(&pfx, &before), Some(game));
        // nic nowego = bez zmian, niezależnie od nazwy uruchomionego pliku
        assert_eq!(find_game(&pfx, &snapshot(&pfx)), None);
        fs::remove_dir_all(pfx).unwrap();
    }
}
