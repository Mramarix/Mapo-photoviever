// Установщик «Mapo» с оконным интерфейсом (egui):
//  - язык определяется по системе, но его можно переключить
//    (English / Русский / 中文);
//  - выбор папки установки (по умолчанию %LOCALAPPDATA%\PhotoViewer);
//  - ярлыки в «Пуске» и на рабочем столе, запись в «Приложения и возможности»;
//  - удаление (--uninstall) работает без окна, тихо.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::thread;

use eframe::egui;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    SHBrowseForFolderW, SHGetKnownFolderPath, SHGetPathFromIDListW, BROWSEINFOW,
    BIF_EDITBOX, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BIF_VALIDATE, FOLDERID_Desktop,
    KNOWN_FOLDER_FLAG,
};

const APP_EXE: &[u8] = include_bytes!("../../photoviewer/target/release/photoviewer.exe");
const APP_ICON: &[u8] = include_bytes!("../../photoviewer/icon.ico");
const ICON_PNG: &[u8] = include_bytes!("../../photoviewer/icon.png");
const APP_BIN: &str = "photoviewer.exe";
const DISPLAY_NAME: &str = "Mapo";
const VERSION: &str = "1.1.0";
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\PhotoViewer";

const ACCENT: egui::Color32 = egui::Color32::from_rgb(86, 140, 255);

// ---------- строки интерфейса ----------
// Языки: 0 — английский, 1 — русский, 2 — китайский (упрощённый).

const LANG_NAMES: [&str; 3] = ["English", "Русский", "中文"];

struct Strings {
    window_title: &'static str,
    subtitle: &'static str,
    location: &'static str,
    browse: &'static str,
    browse_title: &'static str,
    desktop_cb: &'static str,
    launch_cb: &'static str,
    install: &'static str,
    cancel: &'static str,
    installing: &'static str,
    step_copy: &'static str,
    step_shortcuts: &'static str,
    step_registry: &'static str,
    done_title: &'static str,
    done_text: &'static str,
    finish: &'static str,
    error_title: &'static str,
    back: &'static str,
    app_locked: &'static str,
}

impl Strings {
    fn for_lang(lang: usize) -> Self {
        match lang {
            1 => Self {
                window_title: "Установка Mapo",
                subtitle: "Просмотрщик фотографий",
                location: "Папка установки:",
                browse: "Обзор…",
                browse_title: "Выберите папку установки",
                desktop_cb: "Создать ярлык на рабочем столе",
                launch_cb: "Запустить Mapo после установки",
                install: "Установить",
                cancel: "Отмена",
                installing: "Установка…",
                step_copy: "Копирование файлов…",
                step_shortcuts: "Создание ярлыков…",
                step_registry: "Добавление в список приложений…",
                done_title: "Готово!",
                done_text: "Mapo установлена в {}.",
                finish: "Завершить",
                error_title: "Ошибка установки",
                back: "Назад",
                app_locked: "Mapo запущен. Закройте его и повторите попытку.",
            },
            2 => Self {
                window_title: "安装 Mapo",
                subtitle: "照片查看器",
                location: "安装位置：",
                browse: "浏览…",
                browse_title: "选择安装文件夹",
                desktop_cb: "创建桌面快捷方式",
                launch_cb: "安装后运行 Mapo",
                install: "安装",
                cancel: "取消",
                installing: "正在安装…",
                step_copy: "正在复制文件…",
                step_shortcuts: "正在创建快捷方式…",
                step_registry: "正在添加到应用列表…",
                done_title: "完成！",
                done_text: "Mapo 已安装到 {}。",
                finish: "完成",
                error_title: "安装失败",
                back: "返回",
                app_locked: "Mapo 正在运行。请关闭后重试。",
            },
            _ => Self {
                window_title: "Mapo Setup",
                subtitle: "Photo viewer",
                location: "Install location:",
                browse: "Browse…",
                browse_title: "Select Install Folder",
                desktop_cb: "Create a desktop shortcut",
                launch_cb: "Launch Mapo after installation",
                install: "Install",
                cancel: "Cancel",
                installing: "Installing…",
                step_copy: "Copying files…",
                step_shortcuts: "Creating shortcuts…",
                step_registry: "Adding to the apps list…",
                done_title: "Done!",
                done_text: "Mapo has been installed to {}.",
                finish: "Finish",
                error_title: "Installation failed",
                back: "Back",
                app_locked: "Mapo is running. Close it and try again.",
            },
        }
    }
}

// Подстановка аргумента в шаблон с {}.
fn tpl(template: &str, arg: impl std::fmt::Display) -> String {
    template.replacen("{}", &arg.to_string(), 1)
}

// Язык системы по коду HKCU\Control Panel\International\sLanguage
// (ENU, RUS, CHS, CHT…). Если не удалось определить — английский.
fn detect_lang() -> usize {
    let out = Command::new("reg.exe")
        .args(["query", r"HKCU\Control Panel\International", "/v", "sLanguage"])
        .output();
    if let Ok(o) = out {
        let s = String::from_utf8_lossy(&o.stdout).to_uppercase();
        if s.contains("RUS") {
            return 1;
        }
        if s.contains("CHS") || s.contains("CHT") {
            return 2;
        }
    }
    0
}

// ---------- выбор папки ----------

// Классический диалог выбора папки Windows (SHBrowseForFolder): дерево папок,
// диски, кнопка «Создать папку» — как в большинстве установщиков. Возвращает
// выбранную папку или None, если диалог отменён.
fn browse_folder_dialog(title: &str) -> Option<PathBuf> {
    let mut bi = BROWSEINFOW::default();
    let title_w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    bi.lpszTitle = windows::core::PCWSTR(title_w.as_ptr());
    bi.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_EDITBOX | BIF_VALIDATE;
    unsafe {
        let pidl = SHBrowseForFolderW(&bi);
        if pidl.is_null() {
            return None; // отмена
        }
        let mut path = [0u16; 260];
        let ok = SHGetPathFromIDListW(pidl, &mut path).as_bool();
        CoTaskMemFree(Some(pidl as *const std::ffi::c_void));
        if !ok {
            return None;
        }
        let len = path.iter().position(|&c| c == 0).unwrap_or(path.len());
        Some(PathBuf::from(String::from_utf16_lossy(&path[..len])))
    }
}

// ---------- пути ----------

fn install_dir() -> PathBuf {
    let base = env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(base).join("PhotoViewer")
}

fn start_menu_dir() -> PathBuf {
    let base = env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(base)
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("Mapo")
}

// Строка из широкого C-строкового указателя (до первого нуля).
unsafe fn wide_to_string(p: *const u16) -> String {
    let mut len = 0usize;
    while *p.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
}

// Настоящая папка «Рабочий стол» из системы: работает и при редирекции
// OneDrive, и с локализованными именами папок («Рабочий стол» и т.п.).
fn desktop_dir() -> Option<PathBuf> {
    unsafe {
        match SHGetKnownFolderPath(&FOLDERID_Desktop, KNOWN_FOLDER_FLAG(0), None) {
            Ok(path) => {
                let s = wide_to_string(path.0 as *const u16);
                CoTaskMemFree(Some(path.0 as *const std::ffi::c_void));
                if s.is_empty() {
                    None
                } else {
                    Some(PathBuf::from(s))
                }
            }
            Err(_) => {
                let profile = env::var("USERPROFILE").ok()?;
                Some(Path::new(&profile).join("Desktop"))
            }
        }
    }
}

// ---------- установка ----------

#[derive(PartialEq, Clone, Copy)]
enum Screen {
    Welcome,
    Installing,
    Done,
    Error,
}

#[derive(Clone, Copy, PartialEq)]
enum StepKind {
    Copy,
    Shortcuts,
    Registry,
}

enum Msg {
    Step(StepKind),
    Done(PathBuf),
    Err(std::io::Error),
}

struct SetupApp {
    lang: usize,
    s: Strings,
    screen: Screen,
    dir: String,
    desktop: bool,
    launch: bool,
    step: StepKind,
    error: Option<std::io::Error>,
    installed_dir: String,
    rx: Option<mpsc::Receiver<Msg>>,
}

impl SetupApp {
    fn new(lang: usize) -> Self {
        Self {
            lang,
            s: Strings::for_lang(lang),
            screen: Screen::Welcome,
            dir: install_dir().display().to_string(),
            desktop: true,
            launch: true,
            step: StepKind::Copy,
            error: None,
            installed_dir: String::new(),
            rx: None,
        }
    }

    fn set_lang(&mut self, i: usize, ctx: &egui::Context) {
        self.lang = i;
        self.s = Strings::for_lang(i);
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.s.window_title.to_string()));
    }

    fn drain_messages(&mut self, ctx: &egui::Context) {
        let mut finished = false;
        if let Some(rx) = self.rx.as_ref() {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    Msg::Step(k) => self.step = k,
                    Msg::Done(dir) => {
                        self.installed_dir = dir.display().to_string();
                        self.screen = Screen::Done;
                        if self.launch {
                            let _ = Command::new(dir.join(APP_BIN)).spawn();
                        }
                        finished = true;
                        break;
                    }
                    Msg::Err(e) => {
                        self.error = Some(e);
                        self.screen = Screen::Error;
                        finished = true;
                        break;
                    }
                }
            }
        }
        if finished {
            self.rx = None;
        }
        if self.screen == Screen::Installing {
            ctx.request_repaint();
        }
    }

    fn start_install(&mut self) {
        let dir = PathBuf::from(self.dir.trim());
        if !self.dir.trim().is_empty() {
            let (tx, rx) = mpsc::channel();
            let desktop = self.desktop;
            thread::spawn(move || {
                if let Err(e) = install_worker(&dir, desktop, &tx) {
                    let _ = tx.send(Msg::Err(e));
                }
            });
            self.rx = Some(rx);
            self.step = StepKind::Copy;
            self.screen = Screen::Installing;
        }
    }

    fn step_text(&self) -> &'static str {
        match self.step {
            StepKind::Copy => self.s.step_copy,
            StepKind::Shortcuts => self.s.step_shortcuts,
            StepKind::Registry => self.s.step_registry,
        }
    }
}

fn install_worker(dir: &Path, desktop: bool, tx: &mpsc::Sender<Msg>) -> std::io::Result<()> {
    let _ = tx.send(Msg::Step(StepKind::Copy));
    fs::create_dir_all(dir)?;
    fs::write(dir.join(APP_BIN), APP_EXE)?;
    fs::write(dir.join("icon.ico"), APP_ICON)?;

    // Копия установщика в папке установки — чтобы удаление работало даже,
    // если оригинальный файл будет перемещён или удалён.
    if let Ok(current) = env::current_exe() {
        let _ = fs::copy(&current, dir.join("photoviewer-setup.exe"));
    }

    let _ = tx.send(Msg::Step(StepKind::Shortcuts));
    let app_path = dir.join(APP_BIN);
    let icon_path = dir.join("icon.ico");

    // Ярлык в «Пуске».
    let sm = start_menu_dir();
    if fs::create_dir_all(&sm).is_ok() {
        let _ = make_shortcut(&sm.join("Mapo.lnk"), &app_path, dir, &icon_path);
    }
    // Ярлык на рабочем столе (по галочке).
    if desktop {
        if let Some(dd) = desktop_dir() {
            let _ = make_shortcut(&dd.join("Mapo.lnk"), &app_path, dir, &icon_path);
        }
    }

    let _ = tx.send(Msg::Step(StepKind::Registry));
    write_registry(&registry_install_content(dir));

    let _ = tx.send(Msg::Done(dir.to_path_buf()));
    Ok(())
}

// ---------- удаление (без окна) ----------

fn run_uninstall() {
    // Папка установки — та, где лежит копия установщика (её и запускает
    // «Приложения и возможности»). Если запускают не копию — папка по умолчанию.
    let dir = env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(install_dir);

    // Ярлыки.
    let sm = start_menu_dir();
    let _ = fs::remove_file(sm.join("Mapo.lnk"));
    let _ = fs::remove_dir(sm);
    if let Some(dd) = desktop_dir() {
        let _ = fs::remove_file(dd.join("Mapo.lnk"));
    }

    // Запись из реестра.
    write_registry(&registry_removal_content());

    // Удаляем только файлы, которые создала программа. Папку пользователя
    // не трогаем: rmdir без /s удалит папку, только если она пуста.
    for name in [APP_BIN, "icon.ico", "photoviewer-setup.exe", "config.json"] {
        let _ = fs::remove_file(dir.join(name));
    }

    // Остаток (сам установщик и пустая папка) удаляем отложенно через cmd:
    // свой файл удалить, пока программа запущена, нельзя.
    let setup = dir.join("photoviewer-setup.exe");
    let cmd_str = format!(
        "ping -n 4 127.0.0.1 >nul & del /q \"{}\" & rmdir \"{}\"",
        setup.display(),
        dir.display()
    );
    let _ = Command::new("cmd").args(["/c", cmd_str.as_str()]).spawn();
}

// ---------- ярлыки через VBS ----------

fn make_shortcut(
    lnk: &Path,
    target: &Path,
    workdir: &Path,
    icon: &Path,
) -> std::io::Result<()> {
    // Пути передаём через переменные окружения: они Unicode-безопасны,
    // а сам скрипт остаётся ASCII (wscript читает его в ANSI-кодировке,
    // кириллица в пути иначе превратилась бы в мусор).
    let script = "Set o = CreateObject(\"WScript.Shell\")\n\
     Set l = o.CreateShortcut(o.ExpandEnvironmentStrings(\"%MAPO_LNK%\"))\n\
     l.TargetPath = o.ExpandEnvironmentStrings(\"%MAPO_TARGET%\")\n\
     l.WorkingDirectory = o.ExpandEnvironmentStrings(\"%MAPO_WORK%\")\n\
     l.IconLocation = o.ExpandEnvironmentStrings(\"%MAPO_ICON%\")\n\
     l.Description = \"Mapo\"\n\
     l.Save\n";
    let tmp = env::temp_dir().join("photoviewer-shortcut.vbs");
    fs::write(&tmp, script)?;
    let status = Command::new("wscript.exe")
        .args(["//B", tmp.to_string_lossy().as_ref()])
        .env("MAPO_LNK", lnk.to_string_lossy().as_ref())
        .env("MAPO_TARGET", target.to_string_lossy().as_ref())
        .env("MAPO_WORK", workdir.to_string_lossy().as_ref())
        .env("MAPO_ICON", icon.to_string_lossy().as_ref())
        .status()?;
    let _ = fs::remove_file(&tmp);
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other("wscript exited with an error"))
    }
}

// ---------- реестр через reg.exe ----------

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn registry_install_content(dir: &Path) -> String {
    format!(
        "Windows Registry Editor Version 5.00\r\n\r\n\
         [HKEY_CURRENT_USER\\{}]\r\n\
         \"DisplayName\"=\"{}\"\r\n\
         \"DisplayVersion\"=\"{}\"\r\n\
         \"Publisher\"=\"PhotoViewer\"\r\n\
         \"InstallLocation\"=\"{}\"\r\n\
         \"DisplayIcon\"=\"{}\"\r\n\
         \"UninstallString\"=\"\\\"{}\\\" --uninstall\"\r\n",
        UNINSTALL_KEY,
        DISPLAY_NAME,
        VERSION,
        esc(&dir.to_string_lossy()),
        esc(&dir.join("icon.ico").to_string_lossy()),
        esc(&dir.join("photoviewer-setup.exe").to_string_lossy())
    )
}

fn registry_removal_content() -> String {
    format!(
        "Windows Registry Editor Version 5.00\r\n\r\n[-HKEY_CURRENT_USER\\{}]\r\n",
        UNINSTALL_KEY
    )
}

fn write_registry(content: &str) -> bool {
    // .reg-файлы должны быть в UTF-16LE с BOM
    let mut bytes: Vec<u8> = vec![0xFF, 0xFE];
    for u in content.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    let tmp = env::temp_dir().join("photoviewer-reg.reg");
    if fs::write(&tmp, &bytes).is_err() {
        return false;
    }
    let ok = Command::new("reg.exe")
        .args(["import", tmp.to_string_lossy().as_ref()])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let _ = fs::remove_file(&tmp);
    ok
}

// ---------- интерфейс ----------

impl eframe::App for SetupApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.drain_messages(&ctx);

        // Переключатель языка — справа сверху, доступен на всех экранах.
        egui::Panel::top("lang_bar").show(ui, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for i in (0..LANG_NAMES.len()).rev() {
                    let active = i == self.lang;
                    let text = if active {
                        egui::RichText::new(LANG_NAMES[i]).color(ACCENT).strong()
                    } else {
                        egui::RichText::new(LANG_NAMES[i]).color(egui::Color32::from_gray(170))
                    };
                    let btn = ui.add(
                        egui::Button::new(text)
                            .frame(true)
                            .corner_radius(egui::CornerRadius::ZERO),
                    );
                    if btn.clicked() && !active {
                        self.set_lang(i, &ctx);
                    }
                }
            });
        });

        match self.screen {
            Screen::Welcome => self.show_welcome(ui),
            Screen::Installing => self.show_installing(ui),
            Screen::Done => self.show_done(ui),
            Screen::Error => self.show_error(ui),
        }
    }
}

impl SetupApp {
    fn show_welcome(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.add_space(26.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new(DISPLAY_NAME)
                        .size(34.0)
                        .strong()
                        .color(ACCENT),
                );
                ui.label(egui::RichText::new(self.s.subtitle).weak());
                ui.label(egui::RichText::new(format!("Version {}", VERSION)).weak());
            });
            ui.add_space(24.0);

            ui.label(self.s.location);
            ui.horizontal(|ui| {
                // Полю пути — понятная ширина, кнопке «Обзор…» оставляем место,
                // иначе она уезжает за край окна.
                let browse_w = 90.0;
                let edit_w = (ui.available_width() - browse_w - 6.0).max(160.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.dir).desired_width(edit_w),
                );
                let browse = ui.add(
                    egui::Button::new(self.s.browse)
                        .corner_radius(egui::CornerRadius::ZERO)
                        .min_size(egui::vec2(browse_w, 24.0)),
                );
                if browse.clicked() {
                    if let Some(p) = browse_folder_dialog(self.s.browse_title) {
                        self.dir = p.display().to_string();
                    }
                }
            });
            ui.add_space(10.0);
            ui.checkbox(&mut self.desktop, self.s.desktop_cb);
            ui.checkbox(&mut self.launch, self.s.launch_cb);
            ui.add_space(22.0);

            ui.vertical_centered(|ui| {
                ui.horizontal(|ui| {
                    let install = egui::Button::new(
                        egui::RichText::new(self.s.install)
                            .color(egui::Color32::WHITE)
                            .strong()
                            .size(15.0),
                    )
                    .fill(ACCENT)
                    .corner_radius(egui::CornerRadius::ZERO)
                    .min_size(egui::vec2(140.0, 36.0));
                    if ui.add(install).clicked() {
                        self.start_install();
                    }
                    ui.add_space(10.0);
                    let cancel = ui.add(
                        egui::Button::new(self.s.cancel)
                            .corner_radius(egui::CornerRadius::ZERO)
                            .min_size(egui::vec2(90.0, 36.0)),
                    );
                    if cancel.clicked() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });
        });
    }

    fn show_installing(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(100.0);
                ui.spinner();
                ui.add_space(18.0);
                ui.label(egui::RichText::new(self.s.installing).size(16.0));
                ui.label(egui::RichText::new(self.step_text()).weak());
            });
        });
    }

    fn show_done(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(90.0);
                ui.label(
                    egui::RichText::new(self.s.done_title)
                        .size(28.0)
                        .strong()
                        .color(ACCENT),
                );
                ui.add_space(12.0);
                ui.label(tpl(self.s.done_text, &self.installed_dir));
                ui.add_space(26.0);
                let finish = egui::Button::new(
                    egui::RichText::new(self.s.finish)
                        .color(egui::Color32::WHITE)
                        .strong()
                        .size(15.0),
                )
                .fill(ACCENT)
                .corner_radius(egui::CornerRadius::ZERO)
                .min_size(egui::vec2(140.0, 36.0));
                if ui.add(finish).clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        });
    }

    fn show_error(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(90.0);
                ui.label(
                    egui::RichText::new(self.s.error_title)
                        .size(24.0)
                        .strong(),
                );
                ui.add_space(12.0);
                let text = match &self.error {
                    Some(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                        self.s.app_locked.to_string()
                    }
                    Some(e) => e.to_string(),
                    None => String::new(),
                };
                ui.label(text);
                ui.add_space(26.0);
                let back = ui.add(
                    egui::Button::new(self.s.back)
                        .corner_radius(egui::CornerRadius::ZERO)
                        .min_size(egui::vec2(110.0, 34.0)),
                );
                if back.clicked() {
                    self.error = None;
                    self.screen = Screen::Welcome;
                }
            });
        });
    }
}

// ---------- иконка окна ----------

fn app_icon() -> egui::IconData {
    let img = image::load_from_memory(ICON_PNG).expect("icon.png");
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    egui::IconData {
        rgba: rgba.into_raw(),
        width,
        height,
    }
}

fn main() -> eframe::Result<()> {
    // Тихое удаление: без окна, сразу завершаемся.
    let args: Vec<String> = env::args().collect();
    if args.iter().any(|a| a == "--uninstall") {
        run_uninstall();
        return Ok(());
    }

    let lang = detect_lang();
    let s = Strings::for_lang(lang);
    let mut native_options = eframe::NativeOptions::default();
    native_options.viewport = egui::ViewportBuilder::default()
        .with_inner_size([620.0, 500.0])
        .with_min_inner_size([620.0, 500.0])
        .with_resizable(false)
        .with_title(s.window_title)
        .with_icon(app_icon());
    eframe::run_native(
        "MapoSetup",
        native_options,
        Box::new(move |_| Ok(Box::new(SetupApp::new(lang)))),
    )
}