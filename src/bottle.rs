use crate::i18n::{t, tf};
use serde::{Deserialize, Serialize};
use std::{fs, io::{self, Write}, path::{Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Category { #[default] Game, App }

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Config {
    pub name: String,
    pub category: Category,
    pub proton_path: PathBuf,
    pub exe_path: PathBuf,
    pub launch_args: String,
    pub cover_path: Option<PathBuf>,
    pub playtime_seconds: u64,
    pub sandbox: bool,
    pub disable_network: bool,
    pub dxvk: bool,
    pub mangohud: bool,
    pub gamemode: bool,
}

#[derive(Clone)]
pub struct Bottle {
    pub dir: PathBuf,
    pub config: Config,
}

pub fn root() -> io::Result<PathBuf> {
    let base = dirs::data_dir().ok_or_else(|| io::Error::other(t("brak katalogu danych", "no data directory")))?;
    let root = base.join("moj-launcher/bottles");
    fs::create_dir_all(&root)?;
    Ok(root)
}

impl Bottle {
    pub fn id(&self) -> String {
        self.dir.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }

    pub fn pfx(&self) -> PathBuf { self.dir.join("pfx") }

    /// Zapis atomowy: najpierw plik tymczasowy, potem rename.
    pub fn save(&self) -> io::Result<()> {
        let tmp = self.dir.join("config.json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(&self.config)?)?;
        fs::rename(tmp, self.dir.join("config.json"))
    }

    pub fn load(dir: &Path) -> io::Result<Self> {
        let path = dir.join("config.json");
        let context = |e: io::Error| io::Error::new(e.kind(), format!("{}: {e}", path.display()));
        let bytes = fs::read(&path).map_err(context)?;
        let config = serde_json::from_slice(&bytes).map_err(|e| context(e.into()))?;
        Ok(Self { dir: dir.to_path_buf(), config })
    }
}

pub fn create(mut config: Config, cover: Option<&Path>) -> io::Result<Bottle> {
    config.name = config.name.trim().to_string();
    if config.name.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, t("Nazwa butelki nie może być pusta", "The bottle name cannot be empty")));
    }
    let slug: String = config.name.to_lowercase().chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .take(40).collect();
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
    let dir = root()?.join(format!("{slug}-{stamp}"));
    fs::create_dir_all(dir.join("pfx"))?;

    if let Some(src) = cover {
        match copy_cover(src, &dir) {
            Ok(path) => config.cover_path = Some(path),
            Err(e) => {
                let _ = fs::remove_dir_all(&dir);
                return Err(e);
            }
        }
    }
    let bottle = Bottle { dir, config };
    bottle.save()?;
    Ok(bottle)
}

/// Konwertuje dowolny PNG/JPEG/WebP do cover.png w katalogu butelki.
pub fn copy_cover(src: &Path, dir: &Path) -> io::Result<PathBuf> {
    let dest = dir.join("cover.png");
    image::open(src).map_err(io::Error::other)?
        .save_with_format(&dest, image::ImageFormat::Png)
        .map_err(io::Error::other)?;
    Ok(dest)
}

/// Ślad na stderr i w ~/.local/share/moj-launcher/errors.log.
fn report(error: &io::Error) {
    eprintln!("[moj-launcher] {error}");
    let Some(base) = dirs::data_dir() else { return };
    let file = fs::OpenOptions::new().create(true).append(true)
        .open(base.join("moj-launcher/errors.log"));
    if let Err(e) = file.and_then(|mut f| writeln!(f, "{error}")) {
        eprintln!("{}", tf!("[glassbox] nie można zapisać errors.log: {e}", "[glassbox] cannot write errors.log: {e}"));
    }
}

pub fn list() -> io::Result<Vec<Bottle>> {
    let mut bottles: Vec<Bottle> = fs::read_dir(root()?)?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .filter_map(|e| Bottle::load(&e.path()).map_err(|err| report(&err)).ok())
        .collect();
    bottles.sort_by_key(|b| b.config.name.to_lowercase());
    Ok(bottles)
}

pub fn delete(bottle: &Bottle) -> io::Result<()> {
    if bottle.dir.parent() != Some(root()?.as_path()) {
        return Err(io::Error::other(t("katalog spoza folderu butelek", "folder is outside the bottles directory")));
    }
    fs::remove_dir_all(&bottle.dir)
}
