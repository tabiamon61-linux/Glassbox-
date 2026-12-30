<p align="center"><img src="assets/icon.png" width="128" alt="Glassbox icon"></p>

# Glassbox

> **No compilation required!** Just download the ready-to-use `Glassbox.AppImage` from **Releases** and run it.

Run Windows `.exe` games and programs on Linux, each in its own bottle, optionally sandboxed. From classics like Notepad++ to GOG Galaxy.

Glassbox itself is small: about 8 MB to download and about 94 MB of RAM. Proton/Wine and your Windows programs use extra disk space and memory.

The interface is available in **English and Polish**: switch with **EN / PL** in the top-right corner.

## Download & Run

1. Download `Glassbox.AppImage` from the **Releases** page.
2. Right-click the file → **Properties** → **Allow executing file as program** (or run `chmod +x Glassbox*.AppImage`).
3. Double-click it.

Then click **+ New bottle**, pick your `.exe`, choose or download Proton/Wine, and click **Create and run**.

## Features

- **One-click sandbox** (`bubblewrap`) and **one-click internet cut-off**
- **GE-Proton and Wine**, downloadable from inside the app
- **DXVK** (with Proton), **MangoHud** and **GameMode**
- **Finds the installed `.exe`** after you run an installer
- **Real icons** taken from your `.exe` files, or your own cover art
- **Playtime counter**
- **A clickable Tux** 🐧

## Compatibility / Tested & Working

**Works out of the box:** Windows `.exe` apps and games, including Notepad++, GOG Galaxy, SuperTuxKart and Firefox.

**Known limitations:** Battle.net currently does not work properly (black login screen).

Results can differ between distributions, GPUs and Proton/Wine versions.

## System Requirements

- x86_64 Linux with **glibc 2.39 or newer** (Ubuntu 24.04+, Fedora 40+, Debian 13+, up-to-date Arch)
- **GTK 3** and a working graphics driver (Vulkan for DXVK)
- **Proton or Wine**: download it inside Glassbox, or use one already installed with Steam or your system
- **`bubblewrap`** for the sandbox (on by default) and for blocking the internet
- Optional: `mangohud`, `gamemode`

## About the sandbox

The sandbox limits what a program can see and change, but it is **not a guarantee against malware**. For example, X11 apps can observe other X11 windows and keystrokes, and shared memory (`/dev/shm`) is shared with the host. Do not run files you do not trust.

Bottles are stored in `~/.local/share/moj-launcher/`.

<details>
<summary>For developers</summary>

Requires Rust, a C compiler, `pkg-config` and the GTK 3 development package.

```bash
cargo build --release
cargo test
bash build-appimage.sh   # needs appimagetool, creates Glassbox.AppImage
```

Licensed under the [MIT License](LICENSE).
</details>
