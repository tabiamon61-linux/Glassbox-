//! Wykrywanie i pobieranie GE-Proton oraz Wine.
use crate::i18n::{t, tf};
use sha2::{Digest, Sha256};
use std::{fs, io::{self, Read, Write}, path::{Path, PathBuf}, time::Duration};

#[derive(Clone)]
pub struct Package {
    pub name: String,
    url: String,
    sha256: String,
    size: u64,
}

impl Package {
    pub fn label(&self) -> String {
        format!("{} ({} MB)", self.name, self.size / 1_000_000)
    }
}

pub fn is_runner(path: &Path) -> bool {
    path.join("proton").is_file() || path.join("bin/wine").is_file()
}

fn runners_dir() -> io::Result<PathBuf> {
    let base = dirs::data_dir().ok_or_else(|| io::Error::other(t("brak katalogu danych", "no data directory")))?;
    let dir = base.join("moj-launcher/runners");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// (nazwa, folder) dla runnerów obecnych na dysku.
pub fn installed() -> Vec<(String, PathBuf)> {
    let mut roots: Vec<PathBuf> = runners_dir().into_iter().collect();
    if let Some(home) = dirs::home_dir() {
        for steam in [".steam/steam", ".local/share/Steam"] {
            roots.push(home.join(steam).join("compatibilitytools.d"));
            roots.push(home.join(steam).join("steamapps/common"));
        }
    }
    let mut found: Vec<(String, PathBuf)> = roots.iter()
        .filter_map(|r| fs::read_dir(r).ok())
        .flatten()
        .filter_map(|e| e.ok())
        .filter(|e| is_runner(&e.path()))
        .map(|e| {
            let path = fs::canonicalize(e.path()).unwrap_or_else(|_| e.path());
            (e.file_name().to_string_lossy().into_owned(), path)
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.dedup_by(|a, b| a.1 == b.1);
    if is_runner(Path::new("/usr")) {
        found.push((t("Wine systemowe", "System Wine").into(), "/usr".into()));
    }
    found
}

fn get(url: &str) -> Result<ureq::Response, String> {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(60))
        .build()
        .get(url)
        .set("User-Agent", "moj-launcher")
        .call()
        .map_err(|e| tf!("Błąd sieci: {e}", "Network error: {e}"))
}

fn wanted(name: &str) -> bool {
    let ge = name.starts_with("GE-Proton") && name.ends_with(".tar.gz")
        && !name.contains("aarch64") && !name.contains("arm64");
    // wow64: nie wymaga 32-bitowych bibliotek w systemie
    let wine = name.starts_with("wine-") && name.ends_with("-amd64-wow64.tar.xz")
        && !name.contains("staging") && !name.contains("proton");
    ge || wine
}

/// Najnowsze wydania z GitHuba.
pub fn available() -> Result<Vec<Package>, String> {
    let mut list = Vec::new();
    let mut error = None;
    for repo in ["GloriousEggroll/proton-ge-custom", "Kron4ek/Wine-Builds"] {
        let url = format!("https://api.github.com/repos/{repo}/releases?per_page=8");
        let releases: serde_json::Value = match get(&url)
            .and_then(|r| r.into_string().map_err(|e| e.to_string()))
            .and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string()))
        {
            Ok(v) => v,
            Err(e) => {
                error = Some(e);
                continue;
            }
        };
        let packages = releases.as_array().into_iter().flatten()
            .filter_map(|r| r["assets"].as_array())
            .flatten()
            .filter_map(|a| {
                let file = a["name"].as_str().filter(|n| wanted(n))?;
                Some(Package {
                    name: file.trim_end_matches(".tar.gz").trim_end_matches(".tar.xz").to_string(),
                    url: a["browser_download_url"].as_str()?.to_string(),
                    // bez sumy kontrolnej nie oferujemy paczki
                    sha256: a["digest"].as_str()?.strip_prefix("sha256:")?.to_string(),
                    size: a["size"].as_u64()?,
                })
            })
            .take(3);
        list.extend(packages);
    }
    match error {
        Some(e) if list.is_empty() => Err(e),
        _ => Ok(list),
    }
}

/// Pobiera, weryfikuje SHA-256 i rozpakowuje. Zwraca folder runnera.
pub fn install(package: &Package, progress: impl Fn(u8)) -> Result<PathBuf, String> {
    let root = runners_dir().map_err(|e| e.to_string())?;
    let work = root.join(format!(".tmp-{}", package.name));
    let _ = fs::remove_dir_all(&work);
    let result = install_in(package, &root, &work, progress);
    let _ = fs::remove_dir_all(&work);
    result
}

fn install_in(package: &Package, root: &Path, work: &Path, progress: impl Fn(u8))
    -> Result<PathBuf, String>
{
    let io_err = |e: io::Error| format!("{}: {e}", package.name);
    let unpacked = work.join("files");
    fs::create_dir_all(&unpacked).map_err(io_err)?;
    let archive = work.join("archive");

    let mut reader = get(&package.url)?.into_reader();
    let mut file = fs::File::create(&archive).map_err(io_err)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let (mut done, mut last) = (0u64, 0u8);
    loop {
        let n = reader.read(&mut buffer).map_err(io_err)?;
        if n == 0 { break; }
        file.write_all(&buffer[..n]).map_err(io_err)?;
        hash.update(&buffer[..n]);
        done += n as u64;
        let percent = (done * 100 / package.size.max(1)).min(100) as u8;
        if percent != last {
            last = percent;
            progress(percent);
        }
    }
    if format!("{:x}", hash.finalize()) != package.sha256 {
        return Err(t("Zła suma kontrolna, spróbuj pobrać ponownie", "Checksum mismatch, try downloading again").into());
    }

    let file = fs::File::open(&archive).map_err(io_err)?;
    let stream: Box<dyn Read> = if package.url.ends_with(".gz") {
        Box::new(flate2::read::GzDecoder::new(file))
    } else {
        Box::new(xz2::read::XzDecoder::new(file))
    };
    tar::Archive::new(stream).unpack(&unpacked).map_err(io_err)?;

    let top = fs::read_dir(&unpacked).map_err(io_err)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| is_runner(p))
        .ok_or(t("W archiwum nie ma Protona ani Wine", "The archive contains neither Proton nor Wine"))?;
    let dest = root.join(&package.name);
    if !is_runner(&dest) {
        fs::rename(top, &dest).map_err(io_err)?;
    }
    Ok(dest)
}
