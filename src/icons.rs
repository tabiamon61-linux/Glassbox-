//! Ikona z zasobów pliku .exe oraz czytelna nazwa z folderu gry.
use std::path::Path;

pub fn from_exe(exe: &Path) -> Option<image::RgbaImage> {
    let map = pelite::FileMap::open(exe).ok()?;
    let pe = pelite::PeFile::from_bytes(&map).ok()?;
    // Pierwsza grupa ikon to ikona główna programu.
    let (_, group) = pe.resources().ok()?.icons().filter_map(Result::ok).next()?;
    let mut ico = Vec::new();
    group.write(&mut ico).ok()?;
    let img = image::load_from_memory_with_format(&ico, image::ImageFormat::Ico).ok()?;
    Some(img.to_rgba8())
}

/// "…/Program Files/AssaultCube_v1.3.0.2/bin_win32/x.exe" → "AssaultCube"
pub fn clean_name(exe: &Path) -> Option<String> {
    let mut parts = exe.components().map(|c| c.as_os_str().to_string_lossy());
    parts.find(|p| matches!(p.as_ref(), "Program Files" | "Program Files (x86)" | "GOG Games"))?;
    let folder = parts.next()?;
    // plik leżący bezpośrednio w Program Files nie ma folderu gry
    parts.next()?;
    let words: Vec<String> = folder.replace('_', " ").split_whitespace()
        .take_while(|w| {
            let v = w.trim_start_matches(['v', 'V', '(']);
            !(v.starts_with(|c: char| c.is_ascii_digit()) && v.contains('.'))
        })
        .map(String::from)
        .collect();
    let name = words.join(" ").trim_end_matches([' ', '-']).to_string();
    (!name.is_empty()).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        let name = |p: &str| clean_name(Path::new(p));
        assert_eq!(name("/c/Program Files (x86)/AssaultCube_v1.3.0.2/bin_win32/a.exe").as_deref(), Some("AssaultCube"));
        assert_eq!(name("/c/Program Files/Half-Life 2/hl2.exe").as_deref(), Some("Half-Life 2"));
        assert_eq!(name("/c/Program Files/a.exe"), None);
    }

    #[test]
    fn icon_from_real_exe() {
        let Ok(exe) = std::env::var("ICON_EXE") else { return };
        let icon = from_exe(Path::new(&exe)).expect("brak ikony");
        println!("ikona {}x{}", icon.width(), icon.height());
    }
}
