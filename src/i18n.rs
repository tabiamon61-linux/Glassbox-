//! Dwa języki interfejsu: polski i angielski.
use std::{env, fs, path::PathBuf, sync::atomic::{AtomicBool, Ordering}};

static POLISH: AtomicBool = AtomicBool::new(false);

pub fn polish() -> bool {
    POLISH.load(Ordering::Relaxed)
}

pub fn t(pl: &'static str, en: &'static str) -> &'static str {
    if polish() { pl } else { en }
}

/// Jak `format!`, z osobnym wzorem dla każdego języka.
macro_rules! tf {
    ($pl:literal, $en:literal $(, $arg:expr)*) => {
        if $crate::i18n::polish() { format!($pl $(, $arg)*) } else { format!($en $(, $arg)*) }
    };
}
pub(crate) use tf;

fn file() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join("moj-launcher/language"))
}

/// Zapisany wybór, a przy pierwszym starcie język systemu.
pub fn load() {
    let saved = file().and_then(|f| fs::read_to_string(f).ok());
    let code = saved.unwrap_or_else(|| {
        ["LC_ALL", "LC_MESSAGES", "LANG"].iter()
            .find_map(|k| env::var(k).ok().filter(|v| !v.is_empty()))
            .unwrap_or_default()
    });
    POLISH.store(code.starts_with("pl"), Ordering::Relaxed);
}

pub fn set(polish: bool) {
    POLISH.store(polish, Ordering::Relaxed);
    let Some(path) = file() else { return };
    let saved = path.parent().map_or(Ok(()), fs::create_dir_all)
        .and_then(|_| fs::write(&path, if polish { "pl" } else { "en" }));
    if let Err(e) = saved {
        eprintln!("[glassbox] {e}");
    }
}
