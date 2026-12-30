use crate::bottle::Bottle;
use crate::i18n::{t, tf};
use std::{env, ffi::OsString, fs, io::{self, Write}, os::unix::fs::PermissionsExt,
    path::{Path, PathBuf}, process::{Child, Command}};

/// Czy w PATH jest plik wykonywalny o tej nazwie.
fn available(tool: &str) -> bool {
    env::var_os("PATH").is_some_and(|paths| env::split_paths(&paths).any(|dir| {
        fs::metadata(dir.join(tool))
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }))
}

fn args(v: &mut Vec<OsString>, items: &[&str]) {
    v.extend(items.iter().map(OsString::from));
}

/// Montuje ścieżkę w piaskownicy pod tą samą nazwą.
fn bind(v: &mut Vec<OsString>, flag: &str, path: &Path) {
    v.extend([flag.into(), path.into(), path.into()]);
}

/// Dzieli argumenty po spacjach; "cudzysłów" łączy, ukośniki zostają bez zmian.
fn split_args(line: &str) -> Vec<String> {
    let (mut out, mut word, mut quoted, mut started) = (Vec::new(), String::new(), false, false);
    for ch in line.chars() {
        match ch {
            '"' => { quoted = !quoted; started = true; }
            c if c.is_whitespace() && !quoted => {
                if started { out.push(std::mem::take(&mut word)); started = false; }
            }
            c => { word.push(c); started = true; }
        }
    }
    if started { out.push(word); }
    out
}

pub fn launch(bottle: &Bottle) -> io::Result<Child> {
    let c = &bottle.config;
    // Folder Protona albo Wine (stare butelki mogą wskazywać na sam plik `proton`).
    let chosen = fs::canonicalize(&c.proton_path)
        .map_err(|e| io::Error::other(format!("Proton/Wine: {e}")))?;
    let root = match chosen.parent() {
        Some(parent) if chosen.is_file() => parent.to_path_buf(),
        _ => chosen.clone(),
    };
    let wine = !root.join("proton").is_file();
    let program = root.join(if wine { "bin/wine" } else { "proton" });
    if !program.is_file() {
        return Err(io::Error::other(t("W wybranym folderze nie ma Protona ani Wine", "The selected folder contains neither Proton nor Wine")));
    }
    let exe = fs::canonicalize(&c.exe_path)
        .map_err(|e| io::Error::other(tf!("Plik .exe: {e}", ".exe file: {e}")))?;
    let proton_dir = root.as_path();
    let exe_dir = exe.parent().ok_or_else(|| io::Error::other(t("zła ścieżka exe", "invalid exe path")))?;
    let home = dirs::home_dir().ok_or_else(|| io::Error::other(t("brak HOME", "HOME is not set")))?;

    // Proton sam tworzy w compatdata podkatalog pfx/ oraz pliki blokad.
    // Compatdata = <butelka>/pfx, więc jedyny zapisywalny katalog to pfx.
    let data = bottle.pfx();
    fs::create_dir_all(&data)?;
    let data = fs::canonicalize(data)?;

    // W piaskownicy NIE udostępniamy katalogu Steama (zawiera dane logowania).
    let steam = if c.sandbox {
        None
    } else {
        [".steam/steam", ".local/share/Steam"].iter().map(|p| home.join(p)).find(|p| p.is_dir())
    };
    let steam = match steam {
        Some(path) => path,
        None => {
            let stub = data.join("steam-stub");
            fs::create_dir_all(&stub)?;
            stub
        }
    };

    let mut envs: Vec<(&str, OsString)> = vec![
        ("STEAM_COMPAT_DATA_PATH", data.clone().into()),
        ("STEAM_COMPAT_CLIENT_INSTALL_PATH", steam.into()),
    ];
    if wine {
        envs = vec![("WINEPREFIX", data.join("wine").into())];
    } else if !c.dxvk {
        envs.push(("PROTON_USE_WINED3D", "1".into()));
    }

    // Bez bwrap nie uruchamiamy po cichu bez izolacji.
    if (c.sandbox || c.disable_network) && !available("bwrap") {
        return Err(io::Error::other(
            t("Brak bwrap: zainstaluj pakiet bubblewrap albo wyłącz sandbox i odcięcie sieci", "bwrap is missing: install bubblewrap or turn off the sandbox and network blocking"),
        ));
    }
    // Dodatki są opcjonalne: brakujące pomijamy i zapisujemy to w logu.
    let gamemode = c.gamemode && available("gamemoderun");
    let mangohud = c.mangohud && available("mangohud");

    if mangohud {
        envs.push(("MANGOHUD", "1".into()));
    }

    let mut argv: Vec<OsString> = Vec::new();
    if gamemode {
        args(&mut argv, &["gamemoderun"]);
    }

    if c.sandbox {
        let real_home = fs::canonicalize(&home)?;
        // Blokujemy tylko katalogi, które ZAWIERAJĄ HOME lub XDG_RUNTIME_DIR
        // (np. /, /home, /run). Podkatalogi domu są dozwolone.
        let runtime_dir = env::var_os("XDG_RUNTIME_DIR").and_then(|p| fs::canonicalize(p).ok());
        for (what, dir) in [(".exe", exe_dir), ("Proton", proton_dir)] {
            let too_wide = real_home.starts_with(dir)
                || runtime_dir.as_ref().is_some_and(|r| r.starts_with(dir));
            if too_wide {
                return Err(io::Error::other(tf!(
                    "Folder {what} ({}) jest zbyt szeroki dla sandboxa, użyj podfolderu",
                    "The {what} folder ({}) is too broad for the sandbox, use a subfolder",
                    dir.display()
                )));
            }
        }
        args(&mut argv, &["bwrap", "--unshare-pid", "--new-session", "--clearenv"]);
        for p in ["/usr", "/lib", "/lib64", "/lib32", "/bin", "/sbin", "/etc", "/sys", "/run/systemd/resolve"] {
            bind(&mut argv, "--ro-bind-try", Path::new(p));
        }
        args(&mut argv, &["--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp", "--tmpfs", "/home"]);
        if !real_home.starts_with("/home") {
            argv.push("--tmpfs".into());
            argv.push(real_home.into());
        }
        // GPU i dźwięk ALSA
        for p in ["/dev/dri", "/dev/snd", "/dev/nvidia0", "/dev/nvidiactl", "/dev/nvidia-modeset", "/dev/nvidia-uvm"] {
            bind(&mut argv, "--dev-bind-try", Path::new(p));
        }
        // MangoHud, warstwy Vulkana i pamięć współdzielona (Chromium).
        // Po "--dev /dev", bo inaczej /dev/shm zostałby przykryty.
        for p in ["/usr/lib/mangohud", "/usr/lib64/mangohud", "/usr/lib/x86_64-linux-gnu/mangohud",
                  "/usr/lib/i386-linux-gnu/mangohud", "/usr/share/vulkan", "/etc/vulkan"] {
            bind(&mut argv, "--ro-bind-try", Path::new(p));
        }
        bind(&mut argv, "--dev-bind-try", Path::new("/dev/shm"));
        // X11
        bind(&mut argv, "--ro-bind-try", Path::new("/tmp/.X11-unix"));
        if let Some(auth) = env::var_os("XAUTHORITY") {
            bind(&mut argv, "--ro-bind-try", Path::new(&auth));
        }
        // Wayland, PipeWire, PulseAudio (celowo bez D-Bus)
        if let Some(runtime) = env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) {
            argv.push("--tmpfs".into());
            argv.push(runtime.clone().into());
            let wayland = env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-0".into());
            for p in [wayland.as_str(), "pipewire-0", "pulse"] {
                bind(&mut argv, "--ro-bind-try", &runtime.join(p));
            }
        }
        // Montowane po tmpfs, żeby nie zostały przykryte.
        bind(&mut argv, "--ro-bind", proton_dir);
        bind(&mut argv, "--ro-bind", exe_dir);
        bind(&mut argv, "--bind", &data);

        for key in ["HOME", "USER", "PATH", "LANG", "DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY",
                    "XDG_RUNTIME_DIR", "XDG_SESSION_TYPE"] {
            if let Some(val) = env::var_os(key) {
                argv.extend(["--setenv".into(), key.into(), val]);
            }
        }
        for (key, val) in &envs {
            argv.extend(["--setenv".into(), (*key).into(), val.clone()]);
        }
        if c.disable_network {
            args(&mut argv, &["--unshare-net"]);
        }
        argv.push("--chdir".into());
        argv.push(exe_dir.into());
        args(&mut argv, &["--"]);
    } else if c.disable_network {
        // Bez piaskownicy plików, ale nadal bez sieci.
        args(&mut argv, &["bwrap", "--dev-bind", "/", "/", "--unshare-net", "--"]);
    }

    if wine {
        // Czekamy na wineserver, żeby instalatory z procesami potomnymi nie zostały ubite.
        args(&mut argv, &["/bin/sh", "-c", r#"server=$1; shift; "$@"; s=$?; "$server" -w; exit $s"#, "sh"]);
        argv.extend([root.join("bin/wineserver").into(), program.clone().into(), exe.clone().into()]);
    } else {
        argv.push(program.clone().into());
        args(&mut argv, &["waitforexitandrun"]);
        argv.push(exe.clone().into());
    }
    argv.extend(split_args(&c.launch_args).into_iter().map(OsString::from));

    let mut log = fs::File::create(bottle.dir.join("launcher.log"))?;
    writeln!(log, "[launcher] sandbox: {}, {}: {}",
        if c.sandbox { t("tak", "yes") } else { t("nie", "no") },
        t("sieć", "network"),
        if c.disable_network { t("odcięta", "blocked") } else { t("dostępna", "available") })?;
    for (wanted, found, tool) in [(c.gamemode, gamemode, "gamemoderun"), (c.mangohud, mangohud, "mangohud")] {
        if wanted && !found {
            writeln!(log, "{}", tf!("[launcher] brak {tool}, pomijam", "[launcher] {tool} not found, skipping"))?;
        }
    }
    Command::new(&argv[0])
        .args(&argv[1..])
        .envs(envs)
        .current_dir(exe_dir)
        .stdout(log.try_clone()?)
        .stderr(log)
        .spawn()
        .map_err(|e| io::Error::other(format!("{}: {e}", argv[0].to_string_lossy())))
}

#[cfg(test)]
mod tests {
    #[test]
    fn splits_arguments() {
        assert_eq!(super::split_args(r#" --disable-gpu  -dir "C:\\My Games" "" "#),
            ["--disable-gpu", "-dir", r"C:\\My Games", ""]);
        assert!(super::split_args("   ").is_empty());
    }
}
