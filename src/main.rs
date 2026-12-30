mod bottle;
mod i18n;
mod icons;
mod theme;
mod tux;
mod installer;
mod runner;
mod runners;

use bottle::{Bottle, Category, Config};
use i18n::{t, tf};
use eframe::egui::{self, vec2, Color32, RichText};
use std::{collections::{HashMap, HashSet}, path::PathBuf, sync::mpsc, thread, time::{Duration, Instant}};

const CARD_W: f32 = 200.0;
const COVER: egui::Vec2 = egui::Vec2::new(180.0, 240.0);

fn main() -> eframe::Result {
    let icon = image::load_from_memory(include_bytes!("../assets/icon.png"))
        .expect("wbudowana ikona").to_rgba8();
    let (width, height) = icon.dimensions();
    i18n::load();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1000.0, 720.0])
            .with_app_id("glassbox")
            .with_icon(egui::IconData { rgba: icon.into_raw(), width, height }),
        ..Default::default()
    };
    eframe::run_native("Glassbox", options, Box::new(|cc| {
        theme::apply(&cc.egui_ctx);
        Ok(Box::new(App::new()))
    }))
}

#[derive(Default)]
struct Form {
    config: Config,
    cover: Option<PathBuf>,
}

enum Fetch {
    List(Result<Vec<runners::Package>, String>),
    Progress(u8),
    Done(Result<PathBuf, String>),
}

enum Action { Run(Bottle), Edit(Bottle), AskDelete(Bottle) }

struct App {
    bottles: Vec<Bottle>,
    filter: Option<Category>,
    form: Option<Form>,
    to_delete: Option<Bottle>,
    editing: Option<Bottle>,
    running: HashSet<String>,
    textures: HashMap<String, Option<(egui::TextureHandle, bool)>>,
    tx: mpsc::Sender<(String, Option<String>)>,
    rx: mpsc::Receiver<(String, Option<String>)>,
    error: Option<String>,
    tux: tux::Tux,
    installed: Vec<(String, PathBuf)>,
    packages: Option<Result<Vec<runners::Package>, String>>,
    loading: bool,
    download: Option<(String, u8)>,
    fetch_tx: mpsc::Sender<Fetch>,
    fetch_rx: mpsc::Receiver<Fetch>,
}

impl App {
    fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let (fetch_tx, fetch_rx) = mpsc::channel();
        let mut app = Self {
            tux: Default::default(), installed: vec![], packages: None, loading: false, download: None, fetch_tx, fetch_rx,
            bottles: vec![], filter: None, form: None, to_delete: None, editing: None,
            running: HashSet::new(), textures: HashMap::new(), tx, rx, error: None,
        };
        app.reload();
        app
    }

    fn fetch_list(&mut self, ctx: egui::Context) {
        self.loading = true;
        let tx = self.fetch_tx.clone();
        thread::spawn(move || {
            let _ = tx.send(Fetch::List(runners::available()));
            ctx.request_repaint();
        });
    }

    fn download(&mut self, package: runners::Package, ctx: egui::Context) {
        self.download = Some((package.name.clone(), 0));
        self.error = None;
        let tx = self.fetch_tx.clone();
        thread::spawn(move || {
            let result = runners::install(&package, |p| {
                let _ = tx.send(Fetch::Progress(p));
                ctx.request_repaint();
            });
            let _ = tx.send(Fetch::Done(result));
            ctx.request_repaint();
        });
    }

    fn poll_fetch(&mut self) {
        while let Ok(message) = self.fetch_rx.try_recv() {
            match message {
                Fetch::List(list) => {
                    self.packages = Some(list);
                    self.loading = false;
                }
                Fetch::Progress(p) => {
                    if let Some(d) = &mut self.download { d.1 = p; }
                }
                Fetch::Done(result) => {
                    self.download = None;
                    self.installed = runners::installed();
                    match result {
                        Ok(path) => {
                            if let Some(f) = &mut self.form { f.config.proton_path = path; }
                        }
                        Err(e) => self.error = Some(e),
                    }
                }
            }
        }
    }

    fn reload(&mut self) {
        match bottle::list() {
            Ok(list) => self.bottles = list,
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    fn run(&mut self, b: Bottle, ctx: egui::Context) {
        // Listę .exe zapisujemy przed startem, żeby po zakończeniu znaleźć nowe.
        let before = installer::snapshot(&b.pfx());
        let mut child = match runner::launch(&b) {
            Ok(child) => child,
            Err(e) => return self.error = Some(e.to_string()),
        };
        self.error = None;
        self.running.insert(b.id());
        let tx = self.tx.clone();
        thread::spawn(move || {
            let start = Instant::now();
            let status = child.wait();
            let mut problem = match status {
                Ok(s) if s.success() => None,
                other => Some(tf!("Proces zakończył się błędem ({other:?}), zobacz launcher.log", "The process failed ({other:?}), see launcher.log")),
            };
            // Ponowny odczyt, żeby nie nadpisać zmian w config.json.
            let mut note = None;
            let saved = Bottle::load(&b.dir).and_then(|mut fresh| {
                fresh.config.playtime_seconds += start.elapsed().as_secs();
                // current_dir wynika z exe_path, więc wystarczy podmienić ścieżkę.
                if let Some(game) = installer::find_game(&b.pfx(), &before) {
                    note = Some(tf!("Po instalacji ustawiono: {}", "After installation set to: {}", game.display()));
                    if let Some(name) = icons::clean_name(&game) {
                        fresh.config.name = name;
                    }
                    fresh.config.exe_path = game;
                }
                fresh.save()
            });
            if let Err(e) = saved {
                problem = Some(tf!("Nie zapisano czasu gry: {e}", "Could not save playtime: {e}"));
            }
            if let Some(note) = note {
                problem = Some(match problem {
                    Some(p) => format!("{note}. {p}"),
                    None => note,
                });
            }
            let _ = tx.send((b.id(), problem));
            ctx.request_repaint();
        });
    }

    /// Okładka użytkownika (true) albo ikona z .exe (false).
    fn art(&mut self, ctx: &egui::Context, b: &Bottle) -> Option<(egui::TextureHandle, bool)> {
        let key = format!("{}|{}", b.id(), b.config.exe_path.display());
        self.textures.entry(key.clone()).or_insert_with(|| {
            let cover = b.config.cover_path.as_ref().and_then(|p| image::open(p).ok()).map(|i| {
                i.resize_to_fill(360, 480, image::imageops::FilterType::Triangle).to_rgba8()
            });
            let is_cover = cover.is_some();
            let img = cover.or_else(|| icons::from_exe(&b.config.exe_path))?;
            let size = [img.width() as usize, img.height() as usize];
            let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
            Some((ctx.load_texture(key, color, Default::default()), is_cover))
        }).clone()
    }

    fn card(&mut self, ui: &mut egui::Ui, b: &Bottle) -> Option<Action> {
        let mut action = None;
        let art = self.art(ui.ctx(), b);
        let running = self.running.contains(&b.id());
        let frame = egui::Frame::none().fill(theme::CARD).rounding(12.0)
            .stroke(egui::Stroke::new(1.0, theme::BORDER)).inner_margin(10.0);
        let response = frame.show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(COVER.x);
                let (rect, _) = ui.allocate_exact_size(COVER, egui::Sense::hover());
                ui.painter().rect_filled(rect, 10.0, theme::BG);
                match art {
                    Some((t, true)) => egui::Image::new(&t).rounding(10.0).paint_at(ui, rect),
                    Some((t, false)) => {
                        let icon = egui::Rect::from_center_size(rect.center(), vec2(112.0, 112.0));
                        egui::Image::new(&t).paint_at(ui, icon);
                    }
                    None => {
                        let letter = b.config.name.chars().next().unwrap_or('?').to_uppercase().to_string();
                        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, letter,
                            egui::FontId::proportional(72.0), Color32::from_gray(150));
                    }
                }
                let mut x = rect.left() + 6.0;
                for (show, text, color) in [(b.config.sandbox, t("Piaskownica", "Sandbox"), theme::GREEN),
                                            (b.config.disable_network, t("Bez sieci", "No network"), theme::ORANGE)] {
                    if show {
                        let pos = egui::pos2(x, rect.top() + 6.0);
                        x += 4.0 + theme::badge(ui.painter(), pos, egui::Align2::LEFT_TOP, text, color);
                    }
                }
                let s = b.config.playtime_seconds;
                theme::badge(ui.painter(), rect.right_bottom() - vec2(6.0, 6.0), egui::Align2::RIGHT_BOTTOM,
                    &format!("{} h {} min", s / 3600, s % 3600 / 60), Color32::from_black_alpha(200));
                ui.add_space(4.0);
                ui.add(egui::Label::new(RichText::new(&b.config.name).strong().size(15.0)).truncate());
                ui.horizontal(|ui| {
                    let label = if running { t("Działa…", "Running…") } else { t("Uruchom", "Run") };
                    if theme::button(ui, !running, label, theme::BLUE, theme::BLUE_HOVER) {
                        action = Some(Action::Run(b.clone()));
                    }
                    let hover = Color32::from_rgb(0x45, 0x45, 0x45);
                    if theme::button(ui, !running, t("Edytuj", "Edit"), theme::BUTTON, hover) {
                        action = Some(Action::Edit(b.clone()));
                    }
                    if theme::button(ui, !running, t("Usuń", "Delete"), theme::BUTTON, theme::RED) {
                        action = Some(Action::AskDelete(b.clone()));
                    }
                });
            });
        }).response;
        if ui.rect_contains_pointer(response.rect) {
            ui.painter().rect_stroke(response.rect, 12.0, egui::Stroke::new(1.5, theme::BLUE));
        }
        action
    }

    fn new_bottle_window(&mut self, ctx: &egui::Context) {
        let Some(mut form) = self.form.take() else { return };
        let (mut create, mut cancel, mut start) = (false, false, false);
        let (mut wanted, mut refresh) = (None, false);
        egui::Window::new(t("Nowa butelka", "New bottle")).id("New bottle".into()).collapsible(false).resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(440.0);
                let max = ui.ctx().screen_rect().height() - 100.0;
                egui::ScrollArea::vertical().max_height(max).show(ui, |ui| {
                let c = &mut form.config;
                ui.label(t("Nazwa", "Name"));
                ui.text_edit_singleline(&mut c.name);
                ui.horizontal(|ui| {
                    ui.radio_value(&mut c.category, Category::Game, t("Gra", "Game"));
                    ui.radio_value(&mut c.category, Category::App, t("Program", "App"));
                });
                let shown = |p: &PathBuf| if p.as_os_str().is_empty() {
                    t("nie wybrano", "not selected").to_string()
                } else {
                    p.display().to_string()
                };
                if ui.button(t("Wybierz .exe", "Choose .exe")).clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("Windows", &["exe"]).pick_file() {
                        if c.name.trim().is_empty() {
                            c.name = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                        }
                        c.exe_path = p;
                    }
                }
                ui.weak(shown(&c.exe_path));
                ui.separator();
                ui.label("Proton / Wine");
                let current = self.installed.iter().find(|(_, p)| *p == c.proton_path)
                    .map_or_else(|| shown(&c.proton_path), |(n, _)| n.clone());
                egui::ComboBox::from_id_salt("runner").width(300.0).selected_text(current)
                    .show_ui(ui, |ui| {
                        for (name, path) in &self.installed {
                            ui.selectable_value(&mut c.proton_path, path.clone(), name);
                        }
                    });
                if ui.button(t("Inny folder…", "Other folder…")).clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        c.proton_path = p;
                    }
                }
                egui::CollapsingHeader::new(t("Pobierz nową paczkę", "Download a new build")).id_salt("download").default_open(self.installed.is_empty()).show(ui, |ui| {
                    if let Some((name, percent)) = &self.download {
                        ui.label(tf!("{name}: {percent}% (potem rozpakowywanie)", "{name}: {percent}% (then unpacking)"));
                        ui.add(egui::ProgressBar::new(f32::from(*percent) / 100.0));
                        return;
                    }
                    match &self.packages {
                        _ if self.loading => { ui.spinner(); }
                        Some(Ok(list)) => for p in list {
                            let have = self.installed.iter().any(|(n, _)| *n == p.name);
                            let text = if have { format!("✔ {}", p.name) } else { p.label() };
                            if ui.add_enabled(!have, egui::Button::new(text)).clicked() {
                                wanted = Some(p.clone());
                            }
                        },
                        Some(Err(e)) => { ui.colored_label(Color32::LIGHT_RED, e); }
                        None => {}
                    }
                    refresh = !self.loading && ui.button(t("Odśwież listę", "Refresh list")).clicked();
                });
                ui.separator();
                if ui.button(t("Wybierz okładkę", "Choose cover")).clicked() {
                    let filter = ["png", "jpg", "jpeg", "webp"];
                    if let Some(p) = rfd::FileDialog::new().add_filter(t("Obraz", "Image"), &filter).pick_file() {
                        form.cover = Some(p);
                    }
                }
                ui.weak(form.cover.as_ref().map_or(t("brak", "none").to_string(), shown));
                ui.separator();
                ui.checkbox(&mut c.sandbox, t("Piaskownica (bubblewrap)", "Sandbox (bubblewrap)"));
                ui.checkbox(&mut c.disable_network, t("Odetnij sieć", "Block network"));
                ui.checkbox(&mut c.dxvk, t("DXVK (tylko Proton)", "DXVK (Proton only)"));
                ui.checkbox(&mut c.mangohud, "MangoHud");
                ui.checkbox(&mut c.gamemode, "GameMode");
                if let Some(e) = &self.error {
                    ui.colored_label(Color32::LIGHT_RED, e);
                }
                let ready = !c.name.trim().is_empty() && runners::is_runner(&c.proton_path)
                    && c.exe_path.is_file();
                ui.horizontal(|ui| {
                    create = ui.add_enabled(ready, egui::Button::new(t("Utwórz", "Create"))).clicked();
                    start = ui.add_enabled(ready, egui::Button::new(t("Utwórz i uruchom", "Create and run"))).clicked();
                    cancel = ui.button(t("Anuluj", "Cancel")).clicked();
                });
                });
            });
        if let Some(package) = wanted {
            self.download(package, ctx.clone());
        }
        if refresh {
            self.fetch_list(ctx.clone());
        }
        if create || start {
            match bottle::create(form.config.clone(), form.cover.as_deref()) {
                Ok(created) => {
                    self.error = None;
                    self.reload();
                    if start {
                        self.run(created, ctx.clone());
                    }
                    return;
                }
                Err(e) => self.error = Some(e.to_string()),
            }
        }
        if !cancel {
            self.form = Some(form);
        }
    }

    fn edit_window(&mut self, ctx: &egui::Context) {
        let Some(mut b) = self.editing.take() else { return };
        let (mut save, mut cancel) = (false, false);
        egui::Window::new(t("Edytuj butelkę", "Edit bottle")).id("Edit bottle".into()).collapsible(false).resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(440.0);
                ui.strong(&b.config.name);
                if ui.button(t("Zmień .exe", "Change .exe")).clicked() {
                    // Start w drive_c prefiksu (Proton: pfx/pfx, Wine: pfx/wine).
                    let start = ["pfx/drive_c", "wine/drive_c"].iter()
                        .map(|p| b.pfx().join(p))
                        .find(|p| p.is_dir())
                        .or_else(|| b.config.exe_path.parent().map(PathBuf::from));
                    let mut dialog = rfd::FileDialog::new().add_filter("Windows", &["exe"]);
                    if let Some(dir) = start {
                        dialog = dialog.set_directory(dir);
                    }
                    if let Some(p) = dialog.pick_file() {
                        b.config.exe_path = p;
                    }
                }
                ui.weak(b.config.exe_path.display().to_string());
                ui.label(t("Argumenty startowe", "Launch arguments"));
                ui.add(egui::TextEdit::singleline(&mut b.config.launch_args)
                    .hint_text(t("np. --disable-gpu", "e.g. --disable-gpu")).desired_width(f32::INFINITY));
                if let Some(e) = &self.error {
                    ui.colored_label(Color32::LIGHT_RED, e);
                }
                ui.horizontal(|ui| {
                    let ready = b.config.exe_path.is_file();
                    save = ui.add_enabled(ready, egui::Button::new(t("Zapisz", "Save"))).clicked();
                    cancel = ui.button(t("Anuluj", "Cancel")).clicked();
                });
            });
        if save {
            // Świeży odczyt, żeby nie nadpisać np. czasu gry.
            let result = Bottle::load(&b.dir).and_then(|mut fresh| {
                fresh.config.exe_path = b.config.exe_path.clone();
                fresh.config.launch_args = b.config.launch_args.clone();
                fresh.save()
            });
            match result {
                Ok(()) => {
                    self.error = None;
                    return self.reload();
                }
                Err(e) => self.error = Some(e.to_string()),
            }
        }
        if !cancel {
            self.editing = Some(b);
        }
    }

    fn delete_window(&mut self, ctx: &egui::Context) {
        let Some(b) = self.to_delete.take() else { return };
        let (mut yes, mut no) = (false, false);
        egui::Window::new(t("Usunąć butelkę?", "Delete bottle?")).id("Delete bottle?".into()).collapsible(false).resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(tf!("„{}” zniknie razem z prefiksem i zapisami gry.", "“{}” will be removed along with its prefix and saved games.", b.config.name));
                ui.horizontal(|ui| {
                    yes = ui.button(t("Usuń na zawsze", "Delete forever")).clicked();
                    no = ui.button(t("Anuluj", "Cancel")).clicked();
                });
            });
        if yes {
            if let Err(e) = bottle::delete(&b) {
                self.error = Some(e.to_string());
            }
            let prefix = format!("{}|", b.id());
            self.textures.retain(|key, _| !key.starts_with(&prefix));
            self.reload();
        } else if !no {
            self.to_delete = Some(b);
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll_fetch();
        while let Ok((id, problem)) = self.rx.try_recv() {
            self.running.remove(&id);
            if problem.is_some() {
                self.error = problem;
            }
            self.reload();
        }
        if !self.running.is_empty() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        let modal = self.form.is_some() || self.to_delete.is_some() || self.editing.is_some();

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            if modal { ui.disable(); }
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.filter, None, t("Wszystkie", "All"));
                ui.selectable_value(&mut self.filter, Some(Category::Game), t("Gry", "Games"));
                ui.selectable_value(&mut self.filter, Some(Category::App), t("Programy", "Apps"));
                ui.separator();
                if ui.button(t("+ Nowa butelka", "+ New bottle")).clicked() {
                    self.error = None;
                    self.installed = runners::installed();
                    let proton_path = self.installed.first().map(|r| r.1.clone()).unwrap_or_default();
                    self.form = Some(Form {
                        config: Config { sandbox: true, dxvk: true, proton_path, ..Default::default() },
                        cover: None,
                    });
                    if !self.loading && !matches!(self.packages, Some(Ok(_))) {
                        self.fetch_list(ui.ctx().clone());
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // układ od prawej: najpierw EN, potem PL
                    for (label, polish) in [("EN", false), ("PL", true)] {
                        if ui.selectable_label(i18n::polish() == polish, label).clicked() {
                            i18n::set(polish);
                            self.error = None;
                        }
                    }
                });
            });
            if let Some(e) = &self.error {
                ui.colored_label(Color32::LIGHT_RED, e);
            }
        });

        let mut action = None;
        egui::CentralPanel::default().show(ctx, |ui| {
            if modal { ui.disable(); }
            let visible: Vec<Bottle> = self.bottles.iter()
                .filter(|b| self.filter.map_or(true, |f| b.config.category == f))
                .cloned().collect();
            if visible.is_empty() {
                ui.centered_and_justified(|ui| ui.label(t("Brak butelek w tej kategorii", "No bottles in this category")));
                return;
            }
            let columns = ((ui.available_width() / (CARD_W + 12.0)) as usize).max(1);
            egui::ScrollArea::vertical().show(ui, |ui| {
                for row in visible.chunks(columns) {
                    ui.horizontal_top(|ui| {
                        for b in row {
                            if let Some(a) = self.card(ui, b) {
                                action = Some(a);
                            }
                        }
                    });
                    ui.add_space(8.0);
                }
                ui.add_space(90.0); // miejsce na Tuxa
            });
        });
        match action {
            Some(Action::Run(b)) => self.run(b, ctx.clone()),
            Some(Action::Edit(b)) => {
                self.error = None;
                self.editing = Some(b);
            }
            Some(Action::AskDelete(b)) => self.to_delete = Some(b),
            None => {}
        }
        self.new_bottle_window(ctx);
        self.edit_window(ctx);
        self.delete_window(ctx);
        self.tux.show(ctx);
    }
}
