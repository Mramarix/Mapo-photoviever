// Просмотрщик фотографий: сканирует папки (или весь компьютер) в поиске фото,
// показывает сетку миниатюр и полноэкранный просмотрщик.
// Форматы: JPEG, PNG, GIF, WEBP, BMP, TIFF.
// Анимированные GIF воспроизводятся покадрово (кнопка паузы рядом с поворотом).
// Конвертация: фото можно сохранить в другом формате (кнопка в просмотрщике).

// В релизе программа не должна открывать окно консоли.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use walkdir::WalkDir;
use chrono::{Local, Timelike, TimeZone};

use eframe::egui;

const THUMB_SIZE: u32 = 180;
const CELL: f32 = THUMB_SIZE as f32 + 12.0;
const CELL_H: f32 = CELL + 26.0; // карточка + место под подпись
const MAX_CACHED_THUMBS: usize = 3000;
const THUMB_WORKERS: usize = 4;
const SLIDESHOW_SECS: u64 = 4;
// Максимум кадров анимированного GIF, которые декодируются в память.
const MAX_GIF_FRAMES: usize = 600;

// Акцентный цвет современного интерфейса (синий).
const ACCENT: egui::Color32 = egui::Color32::from_rgb(86, 140, 255);

const EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "webp", "bmp", "tif", "tiff", "heic", "heif",
];

// Каталог такого имени не сканируется (системные мусорные папки).
const SKIP_DIRS: &[&str] = &[
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "$recycle.bin",
    "system volume information",
    "appdata",
    "node_modules",
    ".git",
    "recovery",
    "windows.old",
    "$windows.~bt",
    "$windows.~ws",
    "perflogs",
    "msocache",
];

// Строки интерфейса для поддерживаемых языков: 0 — русский, 1 — английский,
// 2 — упрощённый китайский.
#[derive(Clone)]
struct Strings {
    searching: &'static str,
    scan_done: &'static str,
    total_photos: &'static str,
    shown: &'static str,
    no_folders: &'static str,
    folders: &'static str,
    add_folder: &'static str,
    remove_folder: &'static str,
    tip_scan: &'static str,
    refresh: &'static str,
    scan_all: &'static str,
    // Кнопка «сделать Mapo программой по умолчанию».
    set_default: &'static str,
    set_default_tip: &'static str,
    default_done: &'static str,
    default_failed: &'static str,
    sort: &'static str,
    copy_image: &'static str,
    copy_image_tip: &'static str,
    search_hint: &'static str,
    sorts: [&'static str; 5],
    not_found: &'static str,
    filter_empty: &'static str,
    loading: &'static str,
    back: &'static str,
    forward: &'static str,
    rotate: &'static str,
    flip: &'static str,
    // Воспроизведение/пауза анимации GIF.
    gif_play: &'static str,
    gif_pause: &'static str,
    zoom_out: &'static str,
    zoom_in: &'static str,
    fit: &'static str,
    slideshow: &'static str,
    slideshow_tip: &'static str,
    fullscreen: &'static str,
    fullscreen_tip: &'static str,
    close: &'static str,
    show_in_explorer: &'static str,
    show_in_explorer_tip: &'static str,
    fs_hint: &'static str,
    copied: &'static str,
    copy_no_photo: &'static str,
    copy_failed: &'static str,
    open_failed: &'static str,
    pick_folder: &'static str,
    language: &'static str,
    lang_name: &'static str,
    // Кнопка и панель «Информация о фото».
    info: &'static str,
    info_title: &'static str,
    info_size: &'static str,
    info_resolution: &'static str,
    info_format: &'static str,
    info_created: &'static str,
    // Кнопка конвертации формата и меню выбора формата.
    convert_tip: &'static str,
    convert_title: &'static str,
    convert_all_files: &'static str,
    save_title: &'static str,
    convert_saved: &'static str,
    convert_failed: &'static str,
    // Единицы размера файла: байты, КБ, МБ, ГБ
    units: [&'static str; 4],
}

impl Strings {
    fn for_lang(lang: usize) -> Self {
        match lang {
            1 => Self {

                searching: "Searching photos… found: {}",
                scan_done: "Search complete. Photos found: {}",
                total_photos: "Total photos: {}",
                shown: ", shown: {}",
                no_folders: "No folders selected. Add a folder or scan all drives.",
                folders: "Folders",
                add_folder: "Add folder",
                remove_folder: "Remove from list",
                tip_scan: "Tip: the 'Scan all drives' button will find photos across the whole computer.",
                refresh: "Refresh",
                scan_all: "Scan all drives",
                set_default: "Make Mapo the default photo app",
                set_default_tip: "Open image files (JPG, PNG, HEIC, …) with Mapo by double-click",
                default_done: "Mapo is now the default program for image formats",
                default_failed: "Could not set file associations: {}",
                sort: "Sort: {}",
                copy_image: "Copy image",
                copy_image_tip: "Copy the open photo to the clipboard",
                search_hint: "Search by file name…",
                sorts: ["name (A→Z)", "newest first", "oldest first", "largest first", "smallest first"],
                not_found: "No photos found.\nPress 'Add folder' or 'Scan all drives'.",
                filter_empty: "No photos match the filter.",
                loading: "Loading photo…",
                back: "Back",
                rotate: "Rotate 90° clockwise",
                flip: "Flip horizontally",
                gif_play: "Play animation",
                gif_pause: "Pause animation",
                forward: "Forward",
                zoom_out: "Zoom out",
                zoom_in: "Zoom in",
                fit: "Fit",
                slideshow: "Slideshow",
                slideshow_tip: "Change photo every 4 seconds",
                fullscreen: "Fullscreen",
                fullscreen_tip: "Fullscreen. Exit: double-click or Esc",
                close: "Close (Esc)",
                show_in_explorer: "Show in Explorer",
                show_in_explorer_tip: "Open the folder with this photo",
                fs_hint: "Double-click or Esc to go back",
                copied: "Image copied to clipboard",
                copy_no_photo: "Open a photo first to copy it",
                copy_failed: "Copy failed: {}",
                open_failed: "Could not open file: {}",
                pick_folder: "Choose a folder with photos",
                language: "Language",
                lang_name: "English",
                info: "Info",
                info_title: "Photo info",
                info_size: "File size",
                info_resolution: "Resolution",
                info_format: "Format",
                info_created: "Created",
                convert_tip: "Save the photo in another format",
                convert_title: "Choose a format",
                convert_all_files: "All files",
                save_title: "Save photo as",
                convert_saved: "Saved: {}",
                convert_failed: "Could not convert: {}",
                units: ["B", "KB", "MB", "GB"],
            },
            2 => Self {

                searching: "正在搜索照片… 已找到：{}",
                scan_done: "搜索完成。找到照片：{}",
                total_photos: "照片总数：{}",
                shown: "，显示：{}",
                no_folders: "没有选择的文件夹。请添加文件夹或扫描所有磁盘。",
                folders: "文件夹",
                add_folder: "添加文件夹",
                remove_folder: "从列表中移除",
                tip_scan: "提示：点击“扫描所有磁盘”可在整台电脑上查找照片。",
                refresh: "刷新",
                scan_all: "扫描所有磁盘",
                set_default: "将 Mapo 设为默认照片应用",
                set_default_tip: "双击即可用 Mapo 打开图像文件（JPG、PNG、HEIC 等）",
                default_done: "Mapo 已成为图像格式的默认程序",
                default_failed: "无法设置文件关联：{}",
                sort: "排序：{}",
                copy_image: "复制图像",
                copy_image_tip: "将打开的照片复制到剪贴板",
                search_hint: "按文件名搜索…",
                sorts: ["名称（A→Z）", "最新在前", "最早在前", "最大在前", "最小在前"],
                not_found: "未找到照片。\n请点击“添加文件夹”或“扫描所有磁盘”。",
                filter_empty: "没有符合筛选条件的照片。",
                loading: "正在加载照片…",
                back: "后退",
                rotate: "顺时针旋转 90°",
                flip: "水平翻转",
                gif_play: "播放动画",
                gif_pause: "暂停动画",
                forward: "前进",
                zoom_out: "缩小",
                zoom_in: "放大",
                fit: "适配",
                slideshow: "幻灯片播放",
                slideshow_tip: "每 4 秒切换照片",
                fullscreen: "全屏",
                fullscreen_tip: "全屏。退出：双击或 Esc",
                close: "关闭（Esc）",
                show_in_explorer: "在资源管理器中显示",
                show_in_explorer_tip: "打开包含此照片的文件夹",
                fs_hint: "双击或 Esc 返回",
                copied: "图像已复制到剪贴板",
                copy_no_photo: "请先打开要复制的照片",
                copy_failed: "复制失败：{}",
                open_failed: "无法打开文件：{}",
                pick_folder: "选择包含照片的文件夹",
                language: "语言",
                lang_name: "中文",
                info: "信息",
                info_title: "图片信息",
                info_size: "文件大小",
                info_resolution: "分辨率",
                info_format: "格式",
                info_created: "创建时间",
                convert_tip: "以其他格式保存照片",
                convert_title: "选择格式",
                convert_all_files: "所有文件",
                save_title: "照片另存为",
                convert_saved: "已保存：{}",
                convert_failed: "转换失败：{}",
                units: ["B", "KB", "MB", "GB"],
            },
            _ => Self {

                searching: "Поиск фото… найдено: {}",
                scan_done: "Поиск завершён. Найдено фото: {}",
                total_photos: "Всего фото: {}",
                shown: ", показано: {}",
                no_folders: "Нет выбранных папок. Добавьте папку или просканируйте диски.",
                folders: "Папки",
                add_folder: "Добавить папку",
                remove_folder: "Убрать из списка",
                tip_scan: "Совет: кнопка «Сканировать все диски» найдёт фото по всему компьютеру.",
                refresh: "Обновить",
                scan_all: "Сканировать все диски",
                set_default: "Mapo — по умолчанию",
                set_default_tip: "Открывать файлы изображений (JPG, PNG, HEIC и др.) двойным щелчком в Mapo",
                default_done: "Mapo — программа по умолчанию для форматов изображений",
                default_failed: "Не удалось настроить ассоциации форматов: {}",
                sort: "Сортировка: {}",
                copy_image: "Скопировать изображение",
                copy_image_tip: "Скопировать открытое фото в буфер обмена",
                search_hint: "Поиск по имени файла…",
                sorts: ["имя (А→Я)", "сначала новые", "сначала старые", "сначала крупные", "сначала мелкие"],
                not_found: "Фотографии не найдены.\nНажмите «Добавить папку» или «Сканировать все диски».",
                filter_empty: "Нет фото, подходящих под фильтр.",
                loading: "Загрузка фото…",
                back: "Назад",
                rotate: "Повернуть на 90° по часовой",
                flip: "Отразить по горизонтали",
                gif_play: "Воспроизвести анимацию",
                gif_pause: "Пауза анимации",
                forward: "Вперёд",
                zoom_out: "Уменьшить",
                zoom_in: "Увеличить",
                fit: "Вписать",
                slideshow: "Слайд-шоу",
                slideshow_tip: "Смена фото каждые 4 секунды",
                fullscreen: "Во весь экран",
                fullscreen_tip: "Полный экран. Выход: двойной клик или Esc",
                close: "Закрыть (Esc)",
                show_in_explorer: "Показать в Проводнике",
                show_in_explorer_tip: "Открыть папку с этим фото",
                fs_hint: "Двойной клик или Esc — вернуться",
                copied: "Изображение скопировано в буфер обмена",
                copy_no_photo: "Сначала откройте фото для копирования",
                copy_failed: "Не удалось скопировать: {}",
                open_failed: "Не удалось открыть файл: {}",
                pick_folder: "Выберите папку с фотографиями",
                language: "Язык",
                lang_name: "Русский",
                info: "Инфо",
                info_title: "Информация о фото",
                info_size: "Размер файла",
                info_resolution: "Разрешение",
                info_format: "Формат",
                info_created: "Дата создания",
                convert_tip: "Сохранить фото в другом формате",
                convert_title: "Выберите формат",
                convert_all_files: "Все файлы",
                save_title: "Сохранить фото как",
                convert_saved: "Сохранено: {}",
                convert_failed: "Не удалось конвертировать: {}",
                units: ["Б", "КБ", "МБ", "ГБ"],
            },
        }
    }
}

#[derive(Clone)]
struct PhotoInfo {
    path: PathBuf,
    size: u64,
    modified: u64, // секунды от эпохи Unix
}

#[derive(Clone, Serialize, Deserialize)]
struct FolderCfg {
    path: String,
    enabled: bool,
}

#[derive(Default, Serialize, Deserialize)]
struct AppConfig {
    folders: Vec<FolderCfg>,
    #[serde(default = "default_language")]
    language: usize,
}

// Язык по умолчанию — английский (0 = русский, 1 = английский, 2 = китайский).
fn default_language() -> usize {
    1
}

enum ScanMsg {
    Batch(Vec<PhotoInfo>),
    Done,
}

enum WorkerMsg {
    Thumb(PathBuf, image::RgbaImage),
    Full(PathBuf, image::DynamicImage),
    // Анимированный GIF: кадры (полные изображения) и задержки в миллисекундах.
    Gif(PathBuf, Vec<image::RgbaImage>, Vec<u32>),
    Failed(PathBuf),
}

// Сообщения статусной строки хранятся «в Kind», а текст строится
// уже в текущем языке — поэтому смена языка переводит и статус.
enum StatusKind {
    NoFolders,
    ScanDone(usize),
    OpenFailed(String),
    Copied,
    CopyFailed(String),
    CopyNoPhoto,
    DefaultSet,
    DefaultFailed(String),
    ConvertSaved(String),
    ConvertFailed(String),
}

struct PhotoApp {
    // Данные
    photos: Vec<PhotoInfo>,
    indexed: HashSet<PathBuf>,
    visible: Vec<usize>,
    list_dirty: bool,
    filter: String,
    sort: usize,
    status: Option<StatusKind>,

    // Папки и настройки
    folders: Vec<FolderCfg>,
    config_path: PathBuf,
    lang: usize,
    strings: Strings,

    // Сканирование
    scanning: bool,
    scan_rx: Option<mpsc::Receiver<ScanMsg>>,

    // Миниатюры
    thumbnails: HashMap<PathBuf, egui::TextureHandle>,
    thumb_order: VecDeque<PathBuf>,
    pending_thumbs: HashSet<PathBuf>,
    thumb_tx: mpsc::Sender<PathBuf>,
    thumb_res_rx: mpsc::Receiver<WorkerMsg>,

    // Полноразмерное фото
    full_tx: mpsc::Sender<PathBuf>,
    full_res_rx: mpsc::Receiver<WorkerMsg>,
    full_requested: Option<PathBuf>,

    // Просмотрщик
    viewer: Option<PathBuf>,
    viewer_tex: Option<egui::TextureHandle>,
    viewer_rgba: Option<(Vec<u8>, u32, u32)>,
    // Анимация GIF: все кадры и задержки между ними (миллисекунды),
    // индекс текущего кадра, флаг воспроизведения и начало отсчёта кадра.
    gif_frames: Option<(Vec<image::RgbaImage>, Vec<u32>)>,
    gif_idx: usize,
    gif_playing: bool,
    gif_frame_start: Instant,
    // Поворот (0..3 — число поворотов на 90° по часовой) и отражение
    // по горизонтали для каждого открытого фото.
    transforms: HashMap<PathBuf, (u8, bool)>,
    // Открыта ли панель «Информация о фото».
    info_open: bool,
    // Открыто ли меню выбора формата для конвертации фото.
    convert_open: bool,
    // Временное сообщение внизу просмотрщика (текст и время окончания).
    toast: Option<(String, Instant)>,
    zoom: f32,
    pan: egui::Vec2,
    slideshow: bool,
    last_slide: Instant,
    fullscreen: bool,
    fs_hint_until: Instant,
}

impl PhotoApp {
    fn new(ctx: egui::Context) -> Self {
        apply_theme(&ctx);
        let config_path = config_dir().join("config.json");
        let mut cfg = load_config(&config_path);
        if cfg.folders.is_empty() {
            cfg.folders = default_folders();
            save_config(&config_path, &cfg);
        }
        let lang = cfg.language.min(2);
        let folders = std::mem::take(&mut cfg.folders);

        // Рабочие потоки: миниатюры
        let (thumb_tx, thumb_rx) = mpsc::channel::<PathBuf>();
        let (thumb_res_tx, thumb_res_rx) = mpsc::channel::<WorkerMsg>();
        let shared_rx = Arc::new(Mutex::new(thumb_rx));
        for _ in 0..THUMB_WORKERS {
            let rx = Arc::clone(&shared_rx);
            let tx = thumb_res_tx.clone();
            let ctx2 = ctx.clone();
            thread::spawn(move || {
                loop {
                    let path = {
                        match rx.lock().unwrap().try_recv() {
                            Ok(p) => p,
                            Err(mpsc::TryRecvError::Disconnected) => return,
                            Err(mpsc::TryRecvError::Empty) => {
                                thread::sleep(Duration::from_millis(15));
                                continue;
                            }
                        }
                    };
                    match open_image(&path) {
                        Some(img) => {
                            let thumb: image::RgbaImage =
                                image::imageops::thumbnail(&img, THUMB_SIZE, THUMB_SIZE);
                            if tx.send(WorkerMsg::Thumb(path, thumb)).is_err() {
                                return;
                            }
                        }
                        None => {
                            if tx.send(WorkerMsg::Failed(path)).is_err() {
                                return;
                            }
                        }
                    }
                    ctx2.request_repaint();
                }
            });
        }

        // Рабочий поток: полноразмерное изображение
        let (full_tx, full_rx) = mpsc::channel::<PathBuf>();
        let (full_res_tx, full_res_rx) = mpsc::channel::<WorkerMsg>();
        {
            let ctx2 = ctx.clone();
            thread::spawn(move || {
                for path in full_rx {
                    let ext = path
                        .extension()
                        .map(|e| e.to_string_lossy().to_lowercase())
                        .unwrap_or_default();
                    let msg = if ext == "gif" {
                        // Анимированный GIF декодируется покадрово;
                        // статичный GIF открывается как одно изображение.
                        match decode_gif_frames(&path) {
                            Some((frames, delays)) => WorkerMsg::Gif(path, frames, delays),
                            None => match open_image(&path) {
                                Some(img) => WorkerMsg::Full(path, img),
                                None => WorkerMsg::Failed(path),
                            },
                        }
                    } else {
                        match open_image(&path) {
                            Some(img) => WorkerMsg::Full(path, img),
                            None => WorkerMsg::Failed(path),
                        }
                    };
                    if full_res_tx.send(msg).is_err() {
                        return;
                    }
                    ctx2.request_repaint();
                }
            });
        }

        let mut app = Self {
            photos: Vec::new(),
            indexed: HashSet::new(),
            visible: Vec::new(),
            list_dirty: true,
            filter: String::new(),
            sort: 0,
            status: None,
            folders,
            config_path,
            lang,
            strings: Strings::for_lang(lang),
            scanning: false,
            scan_rx: None,
            thumbnails: HashMap::new(),
            thumb_order: VecDeque::new(),
            pending_thumbs: HashSet::new(),
            thumb_tx,
            thumb_res_rx,
            full_tx,
            full_res_rx,
            full_requested: None,
            viewer: None,
            viewer_tex: None,
            viewer_rgba: None,
            gif_frames: None,
            gif_idx: 0,
            gif_playing: true,
            gif_frame_start: Instant::now(),
            transforms: HashMap::new(),
            info_open: false,
            convert_open: false,
            toast: None,
            zoom: 1.0,
            pan: egui::vec2(0.0, 0.0),
            slideshow: false,
            last_slide: Instant::now(),
            fullscreen: false,
            fs_hint_until: Instant::now(),
        };
        app.start_scan(None, ctx.clone());
        // Если программа запущена с путём файла (двойной щелчок по фото,
        // когда Mapo — программа по умолчанию), сразу показываем это фото.
        if let Some(arg) = std::env::args().nth(1) {
            app.open_path(PathBuf::from(arg));
        }
        app
    }

    // ---------- сканирование ----------

    fn start_scan(&mut self, only: Option<PathBuf>, ctx: egui::Context) {
        if only.is_none() {
            self.photos.clear();
            self.indexed.clear();
            self.list_dirty = true;
            self.status = None;
        }
        let folders: Vec<PathBuf> = match only {
            Some(p) => vec![p],
            None => self
                .folders
                .iter()
                .filter(|f| f.enabled)
                .map(|f| PathBuf::from(&f.path))
                .collect(),
        };
        if folders.is_empty() {
            self.scanning = false;
            self.status = Some(StatusKind::NoFolders);
            return;
        }
        self.scanning = true;
        let (tx, rx) = mpsc::channel::<ScanMsg>();
        self.scan_rx = Some(rx);
        thread::spawn(move || {
            let mut batch: Vec<PhotoInfo> = Vec::new();
            for folder in folders {
                let walker = WalkDir::new(&folder)
                    .follow_links(false)
                    .into_iter()
                    .filter_entry(|e| !is_skipped(e));
                for entry in walker {
                    let entry = match entry {
                        Ok(e) => e,
                        Err(_) => continue,
                    };
                    if !entry.file_type().is_file() {
                        continue;
                    }
                    let path = entry.path();
                    let ext = path
                        .extension()
                        .map(|e| e.to_string_lossy().to_lowercase())
                        .unwrap_or_default();
                    if !EXTENSIONS.contains(&ext.as_str()) {
                        continue;
                    }
                    let meta = match entry.metadata() {
                        Ok(m) => m,
                        Err(_) => continue,
                    };
                    let modified = meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    batch.push(PhotoInfo {
                        path: path.to_path_buf(),
                        size: meta.len(),
                        modified,
                    });
                    if batch.len() >= 250 {
                        let b = std::mem::take(&mut batch);
                        if tx.send(ScanMsg::Batch(b)).is_err() {
                            return;
                        }
                        ctx.request_repaint();
                    }
                }
            }
            if !batch.is_empty() {
                let _ = tx.send(ScanMsg::Batch(batch));
            }
            let _ = tx.send(ScanMsg::Done);
        });
    }

    fn save_config(&self) {
        save_config(
            &self.config_path,
            &AppConfig {
                folders: self.folders.clone(),
                language: self.lang,
            },
        );
    }

    // ---------- обработка сообщений ----------

    fn process_messages(&mut self, ctx: &egui::Context) {
        // Сканирование
        if self.scan_rx.is_some() {
            let rx = self.scan_rx.take().unwrap();
            let mut done = false;
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    ScanMsg::Batch(batch) => {
                        let mut added = false;
                        for p in batch {
                            if self.indexed.insert(p.path.clone()) {
                                self.photos.push(p);
                                added = true;
                            }
                        }
                        if added {
                            self.list_dirty = true;
                        }
                    }
                    ScanMsg::Done => done = true,
                }
            }
            if done {
                self.scan_rx = None;
                self.scanning = false;
                self.status = Some(StatusKind::ScanDone(self.photos.len()));
            } else {
                self.scan_rx = Some(rx);
            }
        }

        // Миниатюры и полноразмерные изображения (оба канала)
        loop {
            let msg = {
                match self.thumb_res_rx.try_recv() {
                    Ok(m) => m,
                    Err(_) => match self.full_res_rx.try_recv() {
                        Ok(m) => m,
                        Err(_) => break,
                    },
                }
            };
            match msg {
                WorkerMsg::Thumb(path, rgba) => {
                    self.pending_thumbs.remove(&path);
                    let color = egui::ColorImage::new(
                        [rgba.width() as usize, rgba.height() as usize],
                        rgba
                            .pixels()
                            .map(|p| egui::Color32::from_rgb(p[0], p[1], p[2]))
                            .collect(),
                    );
                    let name = path.to_string_lossy().into_owned();
                    let tex = ctx.load_texture(name, color, egui::TextureOptions::LINEAR);
                    self.thumbnails.insert(path.clone(), tex);
                    self.thumb_order.push_back(path);
                }
                WorkerMsg::Full(path, mut img) => {
                    if self.viewer.as_ref() == Some(&path) {
                        // Применяем сохранённые поворот и отражение этого фото.
                        let (rot, flip) = self.transforms.get(&path).copied().unwrap_or((0, false));
                        if flip {
                            img = image::DynamicImage::ImageRgba8(image::imageops::flip_horizontal(
                                &img.to_rgba8(),
                            ));
                        }
                        for _ in 0..rot {
                            img = image::DynamicImage::ImageRgba8(image::imageops::rotate270(
                                &img.to_rgba8(),
                            ));
                        }
                        let rgba = img.to_rgba8();
                        let color = egui::ColorImage::from_rgba_unmultiplied(
                            [img.width() as usize, img.height() as usize],
                            rgba.as_raw(),
                        );
                        let name = format!("full:{}", path.to_string_lossy());
                        self.viewer_tex =
                            Some(ctx.load_texture(name, color, egui::TextureOptions::LINEAR));
                        // Сохраняем пиксели для быстрого копирования в буфер.
                        self.viewer_rgba = Some((rgba.into_raw(), img.width(), img.height()));
                    }
                }
                WorkerMsg::Gif(path, mut frames, delays) => {
                    if self.viewer.as_ref() == Some(&path) {
                        // Применяем сохранённые поворот и отражение ко всем кадрам.
                        let (rot, flip) = self.transforms.get(&path).copied().unwrap_or((0, false));
                        for f in frames.iter_mut() {
                            if flip {
                                let r = image::imageops::flip_horizontal(f);
                                *f = r;
                            }
                            for _ in 0..rot {
                                let r = image::imageops::rotate270(f);
                                *f = r;
                            }
                        }
                        self.gif_frames = Some((frames, delays));
                        self.gif_idx = 0;
                        self.gif_playing = true;
                        self.gif_frame_start = Instant::now();
                        if let Some((frames, _)) = self.gif_frames.as_ref() {
                            self.apply_viewer_pixels(ctx, frames[0].clone());
                        }
                    }
                }
                WorkerMsg::Failed(path) => {
                    self.pending_thumbs.remove(&path);
                    if self.viewer.as_ref() == Some(&path) {
                        self.status = Some(StatusKind::OpenFailed(path.display().to_string()));
                        self.close_viewer();
                    }
                }
            }
        }

        // Очистка кэша миниатюр (самые старые — первыми)
        while self.thumb_order.len() > MAX_CACHED_THUMBS {
            if let Some(old) = self.thumb_order.pop_front() {
                self.thumbnails.remove(&old);
            }
        }

        // Запрос полноразмерного фото для просмотрщика
        if let Some(path) = self.viewer.clone() {
            if self.viewer_tex.is_none() && self.full_requested.as_ref() != Some(&path) {
                self.full_requested = Some(path.clone());
                let _ = self.full_tx.send(path);
            }
        }
    }

    // ---------- клавиши и слайд-шоу ----------

    fn handle_hotkeys(&mut self, ctx: &egui::Context) {
        if self.viewer.is_none() {
            return;
        }
        let fs = self.fullscreen;
        let mut cmd: Option<&'static str> = None;
        ctx.input(|i| {
            if i.key_pressed(egui::Key::Escape) {
                cmd = Some(if fs { "exit_fs" } else { "close" });
            } else if i.key_pressed(egui::Key::ArrowRight) {
                cmd = Some("next");
            } else if i.key_pressed(egui::Key::ArrowLeft) {
                cmd = Some("prev");
            }
        });
        match cmd {
            Some("exit_fs") => self.set_fullscreen(false, ctx),
            Some("close") => self.close_viewer(),
            Some("next") => self.step(1),
            Some("prev") => self.step(-1),
            _ => {}
        }
    }

    fn tick_slideshow(&mut self) {
        if self.slideshow
            && self.viewer.is_some()
            && self.last_slide.elapsed() >= Duration::from_secs(SLIDESHOW_SECS)
        {
            self.step(1);
            self.last_slide = Instant::now();
        }
    }

    // Продвигает кадры анимации GIF: показывает следующий кадр,
    // когда прошло достаточно времени (задержка кадра). Пока анимация
    // воспроизводится, запрашивает перерисовку окна.
    fn tick_gif(&mut self, ctx: &egui::Context) {
        if !self.gif_playing {
            return;
        }
        let Some((frames, delays)) = self.gif_frames.as_ref() else {
            return;
        };
        if frames.len() < 2 {
            return;
        }
        let mut idx = self.gif_idx;
        let mut elapsed = self.gif_frame_start.elapsed().as_millis() as u64;
        let mut next: Option<usize> = None;
        while elapsed >= delays[idx].max(1) as u64 {
            elapsed -= delays[idx].max(1) as u64;
            idx = (idx + 1) % frames.len();
            next = Some(idx);
        }
        if let Some(i) = next {
            self.gif_idx = i;
            self.gif_frame_start = Instant::now() - Duration::from_millis(elapsed);
            let frame = frames[i].clone();
            self.apply_viewer_pixels(ctx, frame);
        }
        ctx.request_repaint();
    }

    // ---------- просмотрщик ----------

    fn open_photo(&mut self, idx: usize) {
        if let Some(info) = self.photos.get(idx) {
            self.viewer = Some(info.path.clone());
            self.viewer_tex = None;
            self.viewer_rgba = None;
            self.gif_frames = None;
            self.gif_idx = 0;
            self.gif_playing = true;
            self.full_requested = None;
            self.zoom = 1.0;
            self.pan = egui::vec2(0.0, 0.0);
            self.last_slide = Instant::now();
        }
    }

    // Открывает фото по пути (например, из аргумента командной строки),
    // даже если этого фото нет в списке.
    fn open_path(&mut self, path: PathBuf) {
        if path.is_file() {
            self.viewer = Some(path);
            self.viewer_tex = None;
            self.viewer_rgba = None;
            self.gif_frames = None;
            self.gif_idx = 0;
            self.gif_playing = true;
            self.full_requested = None;
            self.zoom = 1.0;
            self.pan = egui::vec2(0.0, 0.0);
            self.last_slide = Instant::now();
        }
    }

    fn step(&mut self, dir: i32) {
        if self.visible.is_empty() || self.viewer.is_none() {
            return;
        }
        let n = self.visible.len();
        let cur = self.visible.iter().position(|&i| {
            self.viewer
                .as_ref()
                .map(|p| *p == self.photos[i].path)
                .unwrap_or(false)
        });
        let next = match cur {
            Some(c) => (c as i64 + dir as i64).rem_euclid(n as i64) as usize,
            None => 0,
        };
        self.open_photo(self.visible[next]);
    }

    fn close_viewer(&mut self) {
        self.viewer = None;
        self.viewer_tex = None;
        self.viewer_rgba = None;
        self.gif_frames = None;
        self.gif_idx = 0;
        self.gif_playing = true;
        self.full_requested = None;
        self.slideshow = false;
        self.fullscreen = false;
        self.convert_open = false;
        self.toast = None;
    }

    // Перерисовывает текущее фото из пикселей и обновляет текстуру.
    fn apply_viewer_pixels(&mut self, ctx: &egui::Context, img: image::RgbaImage) {
        let (w, h) = (img.width(), img.height());
        if let Some(p) = self.viewer.clone() {
            let color =
                egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
            let name = format!("full:{}", p.to_string_lossy());
            self.viewer_tex = Some(ctx.load_texture(name, color, egui::TextureOptions::LINEAR));
        }
        self.viewer_rgba = Some((img.into_raw(), w, h));
    }

    // Поворот открытого фото на 90° по часовой стрелке.
    fn rotate_current(&mut self, ctx: &egui::Context) {
        // Анимированный GIF: поворачиваются все кадры анимации.
        if self.gif_frames.is_some() {
            if let Some((frames, _)) = self.gif_frames.as_mut() {
                for f in frames.iter_mut() {
                    let r = image::imageops::rotate270(f);
                    *f = r;
                }
            }
            if let Some(p) = self.viewer.clone() {
                let e = self.transforms.entry(p).or_insert((0, false));
                e.0 = (e.0 + 1) % 4;
            }
            if let Some((frames, _)) = self.gif_frames.as_ref() {
                if self.gif_idx < frames.len() {
                    let frame = frames[self.gif_idx].clone();
                    self.apply_viewer_pixels(ctx, frame);
                }
            }
            return;
        }
        if let Some((rgba, w, h)) = self.viewer_rgba.clone() {
            if let Some(img) = image::RgbaImage::from_raw(w, h, rgba) {
                let rotated = image::imageops::rotate270(&img);
                self.apply_viewer_pixels(ctx, rotated);
                if let Some(p) = self.viewer.clone() {
                    let e = self.transforms.entry(p).or_insert((0, false));
                    e.0 = (e.0 + 1) % 4;
                }
            }
        }
    }

    // Отражение открытого фото по горизонтали.
    fn flip_current(&mut self, ctx: &egui::Context) {
        // Анимированный GIF: отражаются все кадры анимации.
        if self.gif_frames.is_some() {
            if let Some((frames, _)) = self.gif_frames.as_mut() {
                for f in frames.iter_mut() {
                    let r = image::imageops::flip_horizontal(f);
                    *f = r;
                }
            }
            if let Some(p) = self.viewer.clone() {
                let e = self.transforms.entry(p).or_insert((0, false));
                e.1 = !e.1;
            }
            if let Some((frames, _)) = self.gif_frames.as_ref() {
                if self.gif_idx < frames.len() {
                    let frame = frames[self.gif_idx].clone();
                    self.apply_viewer_pixels(ctx, frame);
                }
            }
            return;
        }
        if let Some((rgba, w, h)) = self.viewer_rgba.clone() {
            if let Some(img) = image::RgbaImage::from_raw(w, h, rgba) {
                let flipped = image::imageops::flip_horizontal(&img);
                self.apply_viewer_pixels(ctx, flipped);
                if let Some(p) = self.viewer.clone() {
                    let e = self.transforms.entry(p).or_insert((0, false));
                    e.1 = !e.1;
                }
            }
        }
    }

    // Войти/выйти из настоящего полноэкранного режима: окно занимает весь
    // экран (borderless fullscreen — поверх панели задач, без рамок).
    fn set_fullscreen(&mut self, on: bool, ctx: &egui::Context) {
        if self.fullscreen == on {
            return;
        }
        self.fullscreen = on;
        if on {
            self.fs_hint_until = Instant::now() + Duration::from_secs(4);
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
    }

    // Копирует открытое фото в буфер обмена (как изображение).
    fn copy_current_image(&mut self) {
        let data = self.viewer_rgba.clone();
        match data {
            Some((bytes, w, h)) => {
                let result = arboard::Clipboard::new().and_then(|mut cl| {
                    cl.set_image(arboard::ImageData {
                        width: w as usize,
                        height: h as usize,
                        bytes: std::borrow::Cow::Owned(bytes),
                    })
                });
                match result {
                    Ok(_) => self.status = Some(StatusKind::Copied),
                    Err(e) => self.status = Some(StatusKind::CopyFailed(e.to_string())),
                }
            }
            None => self.status = Some(StatusKind::CopyNoPhoto),
        }
    }

    // ---------- список ----------

    fn rebuild_visible(&mut self) {
        let filter = self.filter.to_lowercase();
        let mut v: Vec<usize> = self
            .photos
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                filter.is_empty()
                    || p.path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_lowercase().contains(&filter))
                        .unwrap_or(false)
            })
            .map(|(i, _)| i)
            .collect();
        match self.sort {
            1 => v.sort_by(|a, b| self.photos[*b].modified.cmp(&self.photos[*a].modified)),
            2 => v.sort_by(|a, b| self.photos[*a].modified.cmp(&self.photos[*b].modified)),
            3 => v.sort_by(|a, b| self.photos[*b].size.cmp(&self.photos[*a].size)),
            4 => v.sort_by(|a, b| self.photos[*a].size.cmp(&self.photos[*b].size)),
            _ => v.sort_by(|a, b| {
                file_name(&self.photos[*a].path).cmp(&file_name(&self.photos[*b].path))
            }),
        }
        self.visible = v;
        self.list_dirty = false;
    }

    // ---------- интерфейс ----------

    // Кнопка с прямоугольной рамкой (без скруглений).
    fn rect_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
        let stroke =
            egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.fg_stroke.color);
        ui.add(
            egui::Button::new(egui::RichText::new(text))
                .frame(true)
                .corner_radius(egui::CornerRadius::ZERO)
                .stroke(stroke),
        )
    }

    // Кнопка-иконка: символ без текста, с подсказкой при наведении.
    fn icon_button(ui: &mut egui::Ui, glyph: &str, tip: &str) -> egui::Response {
        let stroke =
            egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.fg_stroke.color);
        ui.add(
            egui::Button::new(
                egui::RichText::new(glyph)
                    .color(egui::Color32::WHITE)
                    .size(16.0),
            )
            .frame(true)
            .corner_radius(egui::CornerRadius::ZERO)
            .stroke(stroke)
            .min_size(egui::vec2(34.0, 26.0)),
        )
        .on_hover_text(tip)
    }

    // Кнопка с рисованной иконкой: тот же стиль, что в нижней панели —
    // прямоугольник с тонкой рамкой. Возвращает ответ и центр для рисования.
    fn icon_btn(ui: &mut egui::Ui, tip: &str) -> (egui::Response, egui::Pos2) {
        let stroke =
            egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.fg_stroke.color);
        let r = ui
            .add(
                egui::Button::new(egui::RichText::new(" ").size(16.0))
                    .frame(true)
                    .corner_radius(egui::CornerRadius::ZERO)
                    .stroke(stroke)
                    .min_size(egui::vec2(34.0, 26.0)),
            )
            .on_hover_text(tip);
        let center = r.rect.center();
        (r, center)
    }

    // Контур папки (без плюсика): размер ~18×14 вокруг центра.
    fn draw_folder(painter: &egui::Painter, c: egui::Pos2, w: egui::Stroke) {
        let p = |x: f32, y: f32| egui::pos2(c.x - 9.0 + x, c.y - 7.0 + y);
        let pts = [
            p(1.0, 13.0), // низ-лево
            p(1.0, 1.0), // верх-лево (язычок)
            p(6.0, 1.0), // конец язычка
            p(8.0, 3.0), // скат к верхней кромке
            p(17.0, 3.0), // верх-право
            p(17.0, 13.0), // низ-право
        ];
        for pair in pts.windows(2) {
            painter.line_segment([pair[0], pair[1]], w);
        }
        painter.line_segment([pts[0], pts[pts.len() - 1]], w); // дно
    }

    // Лупа (кружок с ручкой) с минусом или плюсом внутри — зум.
    fn draw_zoom(painter: &egui::Painter, c: egui::Pos2, w: egui::Stroke, plus: bool) {
        let center = egui::pos2(c.x - 1.5, c.y - 1.5);
        let r = 4.5;
        let steps = 24;
        for i in 0..steps {
            let a0 = 2.0 * std::f32::consts::PI * (i as f32) / (steps as f32);
            let a1 = 2.0 * std::f32::consts::PI * ((i + 1) as f32) / (steps as f32);
            painter.line_segment(
                [
                    center + egui::vec2(r * a0.cos(), r * a0.sin()),
                    center + egui::vec2(r * a1.cos(), r * a1.sin()),
                ],
                w,
            );
        }
        // Ручка.
        painter.line_segment(
            [center + egui::vec2(3.2, 3.2), center + egui::vec2(6.5, 6.5)],
            w,
        );
        // Минус (а при plus — плюс).
        painter.line_segment(
            [egui::pos2(center.x - 2.5, center.y), egui::pos2(center.x + 2.5, center.y)],
            w,
        );
        if plus {
            painter.line_segment(
                [egui::pos2(center.x, center.y - 2.5), egui::pos2(center.x, center.y + 2.5)],
                w,
            );
        }
    }

    // «Вписать»: рамка-прямоугольник.
    fn draw_fit(painter: &egui::Painter, c: egui::Pos2, w: egui::Stroke) {
        let rect = egui::Rect::from_center_size(c, egui::vec2(14.0, 10.0));
        painter.rect_stroke(rect, 0.0, w, egui::StrokeKind::Middle);
    }

    // «Слайд-шоу»: треугольник «play». color — для синего активного состояния.
    fn draw_play(painter: &egui::Painter, c: egui::Pos2, color: egui::Color32) {
        let w = egui::Stroke::new(1.6, color);
        let pts = [
            egui::pos2(c.x - 4.0, c.y - 6.0),
            egui::pos2(c.x + 6.0, c.y),
            egui::pos2(c.x - 4.0, c.y + 6.0),
        ];
        for i in 0..3 {
            painter.line_segment([pts[i], pts[(i + 1) % 3]], w);
        }
    }

    // «Пауза» (GIF-анимация): две вертикальные полоски.
    fn draw_pause(painter: &egui::Painter, c: egui::Pos2) {
        let rounding = egui::CornerRadius::same(1);
        for dx in [-3.5f32, 3.5] {
            painter.rect_filled(
                egui::Rect::from_center_size(
                    egui::pos2(c.x + dx, c.y),
                    egui::vec2(3.0, 12.0),
                ),
                rounding,
                egui::Color32::WHITE,
            );
        }
    }

    // «Во весь экран»: четыре стрелки, расходящиеся наружу по диагоналям.
    fn draw_fullscreen(painter: &egui::Painter, c: egui::Pos2, w: egui::Stroke) {
        let d = 6.5;
        for &(sx, sy) in &[
            (1.0f32, 1.0f32),
            (-1.0, 1.0),
            (1.0, -1.0),
            (-1.0, -1.0),
        ] {
            let corner = egui::pos2(c.x + sx * d, c.y + sy * d);
            let inner = egui::pos2(c.x + sx * (d - 4.0), c.y + sy * (d - 4.0));
            painter.line_segment([inner, corner], w);
            painter.line_segment([corner, egui::pos2(corner.x - sx * 3.5, corner.y)], w);
            painter.line_segment([corner, egui::pos2(corner.x, corner.y - sy * 3.5)], w);
        }
    }

    // «Инфо»: кружок с буквой «i» (точка сверху и чёрточка).
    fn draw_info(painter: &egui::Painter, c: egui::Pos2, w: egui::Stroke, color: egui::Color32) {
        let w = egui::Stroke::new(w.width, color);
        let r = 7.0;
        let steps = 28;
        for i in 0..steps {
            let a0 = 2.0 * std::f32::consts::PI * (i as f32) / (steps as f32);
            let a1 = 2.0 * std::f32::consts::PI * ((i + 1) as f32) / (steps as f32);
            painter.line_segment(
                [
                    c + egui::vec2(r * a0.cos(), r * a0.sin()),
                    c + egui::vec2(r * a1.cos(), r * a1.sin()),
                ],
                w,
            );
        }
        // Точка «i».
        painter.line_segment(
            [egui::pos2(c.x, c.y - 4.2), egui::pos2(c.x, c.y - 3.4)],
            w,
        );
        // Чёрточка «i».
        painter.line_segment([egui::pos2(c.x, c.y - 1.5), egui::pos2(c.x, c.y + 4.0)], w);
    }

    // «Конвертировать»: две встречные стрелки — символ преобразования формата.
    fn draw_convert(painter: &egui::Painter, c: egui::Pos2, w: egui::Stroke, color: egui::Color32) {
        let w = egui::Stroke::new(w.width, color);
        let y1 = c.y - 3.5;
        let y2 = c.y + 3.5;
        // Верхняя стрелка — вправо.
        painter.line_segment([egui::pos2(c.x - 6.0, y1), egui::pos2(c.x + 6.0, y1)], w);
        painter.line_segment([egui::pos2(c.x + 6.0, y1), egui::pos2(c.x + 2.5, y1 - 2.8)], w);
        painter.line_segment([egui::pos2(c.x + 6.0, y1), egui::pos2(c.x + 2.5, y1 + 2.8)], w);
        // Нижняя стрелка — влево.
        painter.line_segment([egui::pos2(c.x - 6.0, y2), egui::pos2(c.x + 6.0, y2)], w);
        painter.line_segment([egui::pos2(c.x - 6.0, y2), egui::pos2(c.x - 2.5, y2 - 2.8)], w);
        painter.line_segment([egui::pos2(c.x - 6.0, y2), egui::pos2(c.x - 2.5, y2 + 2.8)], w);
    }

    // Кнопка «папка с плюсом»: рисуется фигурами (линиями) в том же стиле,
    // что и символьные иконки — белая обводка на прямоугольной кнопке.
    fn folder_plus_button(ui: &mut egui::Ui, tip: &str) -> egui::Response {
        let stroke =
            egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.fg_stroke.color);
        let btn = ui
            .add(
                egui::Button::new(
                    egui::RichText::new(" ")
                        .color(egui::Color32::TRANSPARENT)
                        .size(16.0),
                )
                .frame(true)
                .corner_radius(egui::CornerRadius::ZERO)
                .stroke(stroke)
                .min_size(egui::vec2(34.0, 26.0)),
            )
            .on_hover_text(tip);

        // Контур папки плюс маленький плюсик внутри.
        let c = btn.rect.center();
        let w = egui::Stroke::new(1.6, egui::Color32::WHITE);
        Self::draw_folder(ui.painter(), c, w);
        let p = |x: f32, y: f32| egui::pos2(c.x - 9.0 + x, c.y - 7.0 + y);
        ui.painter().line_segment([p(6.0, 8.0), p(12.0, 8.0)], w);
        ui.painter().line_segment([p(9.0, 5.0), p(9.0, 11.0)], w);
        btn
    }

    // Верхняя панель: только строка состояния.
    fn show_status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if self.scanning {
                ui.spinner();
                ui.label(tpl(self.strings.searching, self.photos.len()));
            } else if let Some(kind) = &self.status {
                let text = match kind {
                    StatusKind::NoFolders => self.strings.no_folders.to_string(),
                    StatusKind::ScanDone(n) => tpl(self.strings.scan_done, *n),
                    StatusKind::OpenFailed(p) => tpl(self.strings.open_failed, p.as_str()),
                    StatusKind::Copied => self.strings.copied.to_string(),
                    StatusKind::CopyFailed(e) => tpl(self.strings.copy_failed, e.as_str()),
                    StatusKind::CopyNoPhoto => self.strings.copy_no_photo.to_string(),
                    StatusKind::DefaultSet => self.strings.default_done.to_string(),
                    StatusKind::DefaultFailed(e) => tpl(self.strings.default_failed, e.as_str()),
                    StatusKind::ConvertSaved(p) => tpl(self.strings.convert_saved, p.as_str()),
                    StatusKind::ConvertFailed(e) => tpl(self.strings.convert_failed, e.as_str()),
                };
                ui.label(text);
            } else {
                let mut s = tpl(self.strings.total_photos, self.photos.len());
                if !self.filter.is_empty() {
                    s.push_str(&tpl(self.strings.shown, self.visible.len()));
                }
                ui.label(s);
            }
        });
    }

    // Нижняя панель: кнопки управления, язык и поиск.
    fn show_bottom_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            // Иконки: обновить, добавить папку, копировать изображение.
            if Self::icon_button(ui, "↻", self.strings.refresh).clicked() {
                let ctx = ui.ctx().clone();
                self.start_scan(None, ctx);
            }
            if Self::folder_plus_button(ui, self.strings.add_folder).clicked() {
                let ctx = ui.ctx().clone();
                self.add_folder_with(ctx);
            }
            if Self::icon_button(ui, "⧉", self.strings.copy_image_tip).clicked() {
                self.copy_current_image();
            }
            // Язык — остаётся текстом (как и сортировка).
            if Self::rect_button(ui, self.strings.language).clicked() {
                self.lang = (self.lang + 1) % 3;
                self.strings = Strings::for_lang(self.lang);
                self.save_config();
            }
            ui.label(egui::RichText::new(self.strings.lang_name).weak());
            // Справа: сортировка (текстом) и поиск.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let edit = egui::TextEdit::singleline(&mut self.filter)
                    .hint_text(self.strings.search_hint)
                    .desired_width(260.0);
                if ui.add(edit).changed() {
                    self.list_dirty = true;
                }
                if Self::rect_button(ui, &tpl(self.strings.sort, self.strings.sorts[self.sort]))
                    .clicked()
                {
                    self.sort = (self.sort + 1) % self.strings.sorts.len();
                    self.list_dirty = true;
                }
            });
        });
    }

    fn scan_all_drives_with(&mut self, ctx: egui::Context) {
        for letter in b'A'..=b'Z' {
            let path = PathBuf::from(format!("{}:\\", letter as char));
            if !path.is_dir() {
                continue;
            }
            let s = path.to_string_lossy().into_owned();
            match self.folders.iter_mut().find(|f| f.path == s) {
                Some(f) => f.enabled = true,
                None => self.folders.push(FolderCfg { path: s, enabled: true }),
            }
        }
        self.save_config();
        self.start_scan(None, ctx);
    }

    fn add_folder_with(&mut self, ctx: egui::Context) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title(self.strings.pick_folder)
            .pick_folder()
        {
            let s = path.to_string_lossy().into_owned();
            if !self.folders.iter().any(|f| f.path == s) {
                self.folders.push(FolderCfg {
                    path: s,
                    enabled: true,
                });
                self.save_config();
                self.start_scan(Some(path), ctx);
            }
        }
    }

    fn show_sidebar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.strong(self.strings.folders);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("+").on_hover_text(self.strings.add_folder).clicked() {
                    let ctx = ui.ctx().clone();
                    self.add_folder_with(ctx);
                }
            });
        });
        ui.separator();
        let mut remove: Option<usize> = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            let mut changed = false;
            for i in 0..self.folders.len() {
                let full = self.folders[i].path.clone();
                ui.horizontal(|ui| {
                    let enabled = &mut self.folders[i].enabled;
                    if ui
                        .checkbox(enabled, short_name(&full))
                        .on_hover_text(&full)
                        .changed()
                    {
                        changed = true;
                    }
                    if ui.small_button("✕").on_hover_text(self.strings.remove_folder).clicked() {
                        remove = Some(i);
                    }
                });
            }
            if changed {
                self.save_config();
            }
        });
        // «Сканировать все диски» — перенесено сюда, к списку дисков и папок.
        ui.separator();
        if ui.button(self.strings.scan_all).clicked() {
            let ctx = ui.ctx().clone();
            self.scan_all_drives_with(ctx);
        }
        // Делает Mapo программой по умолчанию для форматов изображений.
        if ui
            .button(self.strings.set_default)
            .on_hover_text(self.strings.set_default_tip)
            .clicked()
        {
            match register_as_default() {
                Ok(()) => self.status = Some(StatusKind::DefaultSet),
                Err(e) => self.status = Some(StatusKind::DefaultFailed(e)),
            }
        }
        if let Some(i) = remove {
            if i < self.folders.len() {
                self.folders.remove(i);
                self.save_config();
            }
        }
        ui.separator();
        ui.label(
            egui::RichText::new(self.strings.tip_scan).weak(),
        );
    }

    fn show_gallery(&mut self, ui: &mut egui::Ui) {
        if self.list_dirty {
            self.rebuild_visible();
        }
        if self.photos.is_empty() && !self.scanning {
            ui.add_space(30.0);
            ui.label(
                egui::RichText::new(self.strings.not_found).heading(),
            );
            return;
        }
        if self.visible.is_empty() {
            ui.add_space(30.0);
            ui.label(self.strings.filter_empty);
            return;
        }
        let width = ui.available_width();
        let cols = ((width / CELL).max(1.0)) as usize;
        let indices: Vec<usize> = self.visible.clone();
        for chunk in indices.chunks(cols) {
            ui.horizontal(|ui| {
                for &idx in chunk {
                    self.draw_cell(ui, idx);
                }
            });
        }
    }

    fn draw_cell(&mut self, ui: &mut egui::Ui, idx: usize) {
        let path = self.photos[idx].path.clone();
        let (id, rect) = ui.allocate_space(egui::vec2(CELL, CELL_H));
        let resp = ui.interact(rect, id, egui::Sense::click());
        if !ui.is_rect_visible(rect) {
            return;
        }
        let img = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 6.0, rect.top() + 6.0),
            egui::vec2(THUMB_SIZE as f32, THUMB_SIZE as f32),
        );
        // Карточка под миниатюру.
        ui.painter()
            .rect_filled(rect, 10.0, egui::Color32::from_gray(28));
        if let Some(tex) = self.thumbnails.get(&path) {
            ui.painter().image(
                tex.id(),
                img,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        } else {
            ui.painter()
                .rect_filled(img, 8.0, egui::Color32::from_gray(45));
            if !self.pending_thumbs.contains(&path) {
                self.pending_thumbs.insert(path.clone());
                let _ = self.thumb_tx.send(path.clone());
            }
        }
        if resp.hovered() {
            ui.painter().rect_stroke(
                rect,
                10.0,
                (2.0, ACCENT),
                egui::StrokeKind::Inside,
            );
        }
        // Подпись с именем файла под миниатюрой.
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        ui.painter().text(
            egui::pos2(rect.left() + 8.0, rect.bottom() - 7.0),
            egui::Align2::LEFT_BOTTOM,
            &truncate_name(&name, 22),
            egui::FontId::proportional(12.0),
            egui::Color32::from_gray(190),
        );
        let tip = format!(
            "{}  •  {}",
            file_name(&path),
            human_size(self.strings.units, self.photos[idx].size)
        );
        let resp = resp.on_hover_text(tip);
        resp.context_menu(|ui| {
            if ui.button(self.strings.show_in_explorer).clicked() {
                open_in_explorer(&path);
                ui.close();
            }
        });
        if resp.clicked() {
            self.open_photo(idx);
        }
    }

    // Сохраняет открытое фото в выбранном формате: диалог «Сохранить как»
    // (имя файла и папка), затем конвертация в новый файл.
    fn save_photo_as(&mut self, format: image::ImageFormat, label: &str) {
        let src = match self.viewer.clone() {
            Some(p) => p,
            None => return,
        };
        let ext = match format {
            image::ImageFormat::Jpeg => "jpg",
            image::ImageFormat::WebP => "webp",
            image::ImageFormat::Bmp => "bmp",
            image::ImageFormat::Tiff => "tiff",
            image::ImageFormat::Gif => "gif",
            _ => "png",
        };
        let stem = src
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "photo".to_string());
        let initial_name = format!("{}.{}", stem, ext);

        // Диалог Windows «Сохранить как» (rfd): имя файла, папка и фильтр.
        let dst = match rfd::FileDialog::new()
            .set_title(self.strings.save_title)
            .set_file_name(&initial_name)
            .add_filter(label, &[ext])
            .add_filter(self.strings.convert_all_files, &["*"])
            .save_file()
        {
            Some(p) => p,
            None => return, // диалог отменён
        };

        let img = match open_image(&src) {
            Some(i) => i,
            None => {
                self.status = Some(StatusKind::OpenFailed(src.display().to_string()));
                self.toast_message(tpl(self.strings.open_failed, src.display()));
                return;
            }
        };
        match convert_image(&img, &dst, format) {
            Ok(()) => {
                self.status = Some(StatusKind::ConvertSaved(dst.display().to_string()));
                self.toast_message(tpl(self.strings.convert_saved, dst.display()));
            }
            Err(e) => {
                self.status = Some(StatusKind::ConvertFailed(e.clone()));
                self.toast_message(tpl(self.strings.convert_failed, e));
            }
        }
    }

    // Короткое сообщение внизу просмотрщика (исчезает через 5 секунд).
    fn toast_message(&mut self, text: String) {
        self.toast = Some((text, Instant::now() + Duration::from_secs(5)));
    }

    fn show_viewer(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let fullscreen = self.fullscreen;
        egui::Frame::new()
            .fill(egui::Color32::from_gray(16))
            .show(ui, |ui| {
                if !fullscreen {
                    ui.horizontal(|ui| {
                        let w = egui::Stroke::new(1.6, egui::Color32::WHITE);
                        // Уменьшить: лупа с минусом.
                        let (r, c) = Self::icon_btn(ui, self.strings.zoom_out);
                        Self::draw_zoom(ui.painter(), c, w, false);
                        if r.clicked() {
                            self.zoom = (self.zoom / 1.3).max(0.05);
                        }
                        // Увеличить: лупа с плюсом.
                        let (r, c) = Self::icon_btn(ui, self.strings.zoom_in);
                        Self::draw_zoom(ui.painter(), c, w, true);
                        if r.clicked() {
                            self.zoom = (self.zoom * 1.3).min(30.0);
                        }
                        // Вписать: рамка.
                        let (r, c) = Self::icon_btn(ui, self.strings.fit);
                        Self::draw_fit(ui.painter(), c, w);
                        if r.clicked() {
                            self.zoom = 1.0;
                            self.pan = egui::vec2(0.0, 0.0);
                        }
                        ui.separator();
                        // Слайд-шоу: треугольник «play»; активное состояние — синий.
                        let color = if self.slideshow {
                            ACCENT
                        } else {
                            egui::Color32::WHITE
                        };
                        let (r, c) = Self::icon_btn(ui, self.strings.slideshow_tip);
                        Self::draw_play(ui.painter(), c, color);
                        if r.clicked() {
                            self.slideshow = !self.slideshow;
                            self.last_slide = Instant::now();
                        }
                        ui.separator();
                        // Во весь экран: стрелки, расходящиеся наружу.
                        let (r, c) = Self::icon_btn(ui, self.strings.fullscreen_tip);
                        Self::draw_fullscreen(ui.painter(), c, w);
                        if r.clicked() {
                            self.set_fullscreen(true, ctx);
                        }
                        // Закрыть: крест.
                        let (r, c) = Self::icon_btn(ui, self.strings.close);
                        ui.painter().line_segment(
                            [egui::pos2(c.x - 5.0, c.y - 5.0), egui::pos2(c.x + 5.0, c.y + 5.0)],
                            w,
                        );
                        ui.painter().line_segment(
                            [egui::pos2(c.x - 5.0, c.y + 5.0), egui::pos2(c.x + 5.0, c.y - 5.0)],
                            w,
                        );
                        if r.clicked() {
                            self.close_viewer();
                        }
                        // Показать в Проводнике: папка.
                        let (r, c) = Self::icon_btn(ui, self.strings.show_in_explorer_tip);
                        Self::draw_folder(ui.painter(), c, w);
                        if r.clicked() {
                            if let Some(p) = self.viewer.clone() {
                                open_in_explorer(&p);
                            }
                        }
                        // Инфо: кружок с «i»; открытая панель — синяя иконка.
                        let color = if self.info_open {
                            ACCENT
                        } else {
                            egui::Color32::WHITE
                        };
                        let (r, c) = Self::icon_btn(ui, self.strings.info);
                        Self::draw_info(ui.painter(), c, w, color);
                        if r.clicked() {
                            self.info_open = !self.info_open;
                        }
                        // Конвертация формата: две встречные стрелки; открытое
                        // меню выбора формата — синяя иконка.
                        let convert_color = if self.convert_open {
                            ACCENT
                        } else {
                            egui::Color32::WHITE
                        };
                        let (r, c) = Self::icon_btn(ui, self.strings.convert_tip);
                        Self::draw_convert(ui.painter(), c, w, convert_color);
                        if r.clicked() {
                            self.convert_open = !self.convert_open;
                            if self.convert_open {
                                self.info_open = false;
                            }
                        }
                        // Имя файла справа.
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(p) = self.viewer.as_ref() {
                                ui.strong(file_name(p));
                            }
                        });
                    });
                    ui.separator();
                }

                if self.viewer_tex.is_some() {
                    let area_size = ui.available_size();
                    let (area_id, area_rect) = ui.allocate_space(area_size);
                    let resp =
                        ui.interact(area_rect, area_id, egui::Sense::click_and_drag());
                    if let Some(tex) = self.viewer_tex.clone() {
                        let img_size = tex.resolution_vec2();
                        let base = (area_rect.width() / img_size.x)
                            .min(area_rect.height() / img_size.y)
                            .max(0.0001);
                        let scale = base * self.zoom;
                        let disp = img_size * scale;
                        let max_pan = (disp - area_rect.size()).max(egui::vec2(0.0, 0.0)) * 0.5;
                        self.pan.x = self.pan.x.clamp(-max_pan.x - 40.0, max_pan.x + 40.0);
                        self.pan.y = self.pan.y.clamp(-max_pan.y - 40.0, max_pan.y + 40.0);
                        let center = area_rect.center() + self.pan;
                        let draw_rect = egui::Rect::from_center_size(center, disp);
                        ui.painter().image(
                            tex.id(),
                            draw_rect,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                        if resp.dragged() {
                            self.pan += resp.drag_delta();
                        }
                        let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
                        if scroll != 0.0 && resp.contains_pointer() {
                            self.zoom = (self.zoom * (-scroll * 0.002).exp()).clamp(0.05, 30.0);
                        }
                        // Двойной клик — выйти из полноэкранного режима.
                        if fullscreen && resp.double_clicked() {
                            self.set_fullscreen(false, ctx);
                        }
                        // Подсказка о выходе (исчезает через 4 секунды).
                        if fullscreen && Instant::now() < self.fs_hint_until {
                            ui.painter().text(
                                egui::pos2(area_rect.center().x, area_rect.bottom() - 20.0),
                                egui::Align2::CENTER_CENTER,
                                self.strings.fs_hint,
                                egui::FontId::proportional(14.0),
                                egui::Color32::from_gray(210),
                            );
                        }
                        // Сообщение о конвертации (исчезает через 5 секунд).
                        if let Some((msg, until)) = self.toast.clone() {
                            if Instant::now() < until {
                                ui.painter().text(
                                    egui::pos2(area_rect.center().x, area_rect.bottom() - 44.0),
                                    egui::Align2::CENTER_CENTER,
                                    msg.as_str(),
                                    egui::FontId::proportional(14.0),
                                    egui::Color32::from_gray(210),
                                );
                            }
                        }
                    }
                } else {
                    ui.vertical_centered(|ui| {
                        ui.add_space(((ui.available_height() - 60.0).max(0.0)) / 2.0);
                        ui.spinner();
                        ui.label(self.strings.loading);
                    });
                }
            });

            // Всплывающая панель с иконками (без текста): назад / вперёд /
            // поворот на 90° / отражение по горизонтали. Видна и в полноэкранном
            // режиме — привязана к низу экрана.
            if self.viewer.is_some() {
                let area = egui::Area::new(egui::Id::unique("viewer_tools"))
                    .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -56.0))
                    .order(egui::Order::Foreground);
                area.show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(egui::Color32::from_gray(24))
                        .stroke(egui::Stroke::new(1.0, egui::Color32::from_gray(80)))
                        .corner_radius(egui::CornerRadius::same(6))
                        .inner_margin(egui::Margin::same(6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let icon = |ui: &mut egui::Ui, glyph: &str, tip: &str| {
                                    ui.add(
                                        egui::Button::new(
                                            egui::RichText::new(glyph)
                                                .color(egui::Color32::WHITE)
                                                .size(18.0),
                                        )
                                        .frame(true)
                                        .min_size(egui::vec2(36.0, 30.0)),
                                    )
                                    .on_hover_text(tip)
                                };
                                if icon(ui, "←", self.strings.back).clicked() {
                                    self.step(-1);
                                }
                                if icon(ui, "→", self.strings.forward).clicked() {
                                    self.step(1);
                                }
                                ui.separator();
                                if icon(ui, "↻", self.strings.rotate).clicked() {
                                    self.rotate_current(ctx);
                                }
                                // Воспроизведение/пауза анимации GIF — только
                                // для анимированных GIF, рядом с поворотом.
                                // Иконки рисуются линиями (как в верхней
                                // панели), а не символами шрифта.
                                if self
                                    .gif_frames
                                    .as_ref()
                                    .map(|(f, _)| f.len() > 1)
                                    .unwrap_or(false)
                                {
                                    let tip = if self.gif_playing {
                                        self.strings.gif_pause
                                    } else {
                                        self.strings.gif_play
                                    };
                                    let r = ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(" ")
                                                    .color(egui::Color32::WHITE)
                                                    .size(18.0),
                                            )
                                            .frame(true)
                                            .min_size(egui::vec2(36.0, 30.0)),
                                        )
                                        .on_hover_text(tip);
                                    let c = r.rect.center();
                                    if self.gif_playing {
                                        Self::draw_pause(ui.painter(), c);
                                    } else {
                                        Self::draw_play(ui.painter(), c, egui::Color32::WHITE);
                                    }
                                    if r.clicked() {
                                        self.gif_playing = !self.gif_playing;
                                        self.gif_frame_start = Instant::now();
                                    }
                                }
                                if icon(ui, "⇄", self.strings.flip).clicked() {
                                    self.flip_current(ctx);
                                }
                            });
                        });
                });
            }
    }
}

impl eframe::App for PhotoApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.process_messages(&ctx);
        self.handle_hotkeys(&ctx);
        self.tick_slideshow();
        self.tick_gif(&ctx);

        let fullscreen_mode = self.viewer.is_some() && self.fullscreen;

        if !fullscreen_mode {
            // Верхняя панель со статусом — только в галерее; при открытом
            // фото она скрыта, чтобы больше места было у снимка.
            if self.viewer.is_none() {
                egui::Panel::top("status_bar").show(ui, |ui| {
                    self.show_status_bar(ui);
                });
            }

            // Папки — боковая панель слева; в просмотрщике она скрыта.
            if self.viewer.is_none() {
                egui::Panel::left("folders_panel")
                    .resizable(false)
                    .exact_size(260.0)
                    .show(ui, |ui| self.show_sidebar(ui));
            }

            // Нижняя панель: кнопки управления и поиск.
            egui::Panel::bottom("controls_bar").show(ui, |ui| {
                self.show_bottom_bar(ui);
            });
        }

        egui::CentralPanel::default().show(ui, |ui| {
            if self.viewer.is_some() {
                self.show_viewer(ui, &ctx);
            } else {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.show_gallery(ui));
            }
        });

        // Всплывающая панель «Информация о фото» — справа сверху,
        // под верхней панелью. Открывается кнопкой «Инфо».
        if self.info_open && self.viewer.is_some() {
            let mut rows: Vec<(String, String)> = Vec::new();
            if let Some(p) = self.viewer.clone() {
                let meta = std::fs::metadata(&p).ok();
                if let Some(m) = &meta {
                    rows.push((
                        self.strings.info_size.to_string(),
                        human_size(self.strings.units, m.len()),
                    ));
                }
                if let Some((_, w, h)) = &self.viewer_rgba {
                    rows.push((
                        self.strings.info_resolution.to_string(),
                        format!("{} × {}", w, h),
                    ));
                }
                let ext = p
                    .extension()
                    .map(|e| e.to_string_lossy().to_uppercase())
                    .unwrap_or_default();
                rows.push((self.strings.info_format.to_string(), ext));
                // Дата создания; если недоступна — дата изменения.
                let created = meta
                    .as_ref()
                    .and_then(|m| m.created().ok())
                    .or_else(|| meta.as_ref().and_then(|m| m.modified().ok()));
                if let Some(t) = created {
                    let secs = t
                        .duration_since(UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    rows.push((self.strings.info_created.to_string(), format_created(secs)));
                }
            }

            let area = egui::Area::new(egui::Id::unique("info_panel"))
                .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-12.0, 12.0))
                .order(egui::Order::Foreground);
            area.show(&ctx, |ui| {
                egui::Frame::new()
                    .fill(egui::Color32::from_gray(24))
                    .stroke(egui::Stroke::new(1.0, egui::Color32::from_gray(80)))
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::same(14))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.strong(self.strings.info_title);
                            ui.add_space(8.0);
                            for (label, value) in &rows {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(label).weak());
                                    ui.label(egui::RichText::new(value).monospace());
                                });
                            }
                            ui.add_space(10.0);
                            // Кнопка закрытия панели.
                            if ui.button(self.strings.close).clicked() {
                                self.info_open = false;
                            }
                        });
                    });
            });
        }

        // Меню выбора формата для сохранения фото — справа сверху, под
        // верхней панелью. Открывается кнопкой справа от «Инфо».
        if self.convert_open && self.viewer.is_some() {
            let area = egui::Area::new(egui::Id::unique("convert_menu"))
                .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-12.0, 12.0))
                .order(egui::Order::Foreground);
            area.show(&ctx, |ui| {
                egui::Frame::new()
                    .fill(egui::Color32::from_gray(24))
                    .stroke(egui::Stroke::new(1.0, egui::Color32::from_gray(80)))
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::same(14))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.strong(self.strings.convert_title);
                            ui.add_space(8.0);
                            let formats: [(&str, image::ImageFormat); 6] = [
                                ("PNG", image::ImageFormat::Png),
                                ("JPG", image::ImageFormat::Jpeg),
                                ("WEBP", image::ImageFormat::WebP),
                                ("BMP", image::ImageFormat::Bmp),
                                ("TIFF", image::ImageFormat::Tiff),
                                ("GIF", image::ImageFormat::Gif),
                            ];
                            for (name, fmt) in formats {
                                if ui.button(name).clicked() {
                                    self.convert_open = false;
                                    self.save_photo_as(fmt, name);
                                }
                            }
                            ui.add_space(6.0);
                            if ui.button(self.strings.close).clicked() {
                                self.convert_open = false;
                            }
                        });
                    });
            });
        }

        let hint_active = fullscreen_mode && Instant::now() < self.fs_hint_until;
        if self.scanning || self.slideshow || hint_active {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }
}

// Подставляет один аргумент в шаблон с "{}" (шаблоны берутся из Strings).
fn tpl(template: &str, arg: impl std::fmt::Display) -> String {
    template.replacen("{}", &arg.to_string(), 1)
}

// Открывает изображение любым поддерживаемым способом:
// HEIC/HEIF (фото с iPhone) декодирует чисторустовый крейт heifer.
fn open_image(path: &Path) -> Option<image::DynamicImage> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if ext == "heic" || ext == "heif" {
        let bytes = std::fs::read(path).ok()?;
        // decode_srgb — цвета конвертируются в sRGB из профиля файла
        // (важно для фото iPhone с Display P3).
        let img = heifer::decode_srgb(&bytes).ok()?;
        let buf = image::RgbaImage::from_raw(img.width, img.height, img.to_rgba8())?;
        return Some(image::DynamicImage::ImageRgba8(buf));
    }
    image::open(path).ok()
}

// Декодирует анимированный GIF покадрово. Крейт image уже склеивает кадры
// с учётом метода утилизации, поэтому каждый кадр — полное изображение
// в этот момент времени. Возвращает None, если в GIF меньше двух кадров
// (такой файл открывается как обычное изображение).
fn decode_gif_frames(path: &Path) -> Option<(Vec<image::RgbaImage>, Vec<u32>)> {
    use image::AnimationDecoder;
    let file = std::fs::File::open(path).ok()?;
    let decoder = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(file)).ok()?;
    let mut frames: Vec<image::RgbaImage> = Vec::new();
    let mut delays: Vec<u32> = Vec::new();
    for frame in decoder.into_frames() {
        let frame = frame.ok()?;
        let delay = frame.delay();
        frames.push(frame.into_buffer());
        let (num, den) = delay.numer_denom_ms();
        let ms = if den > 0 {
            (num as u64 / den as u64) as u32
        } else {
            100
        };
        delays.push(ms.clamp(20, 5000));
        if frames.len() >= MAX_GIF_FRAMES {
            break;
        }
    }
    if frames.len() < 2 {
        return None;
    }
    Some((frames, delays))
}

// Конвертирует изображение в формат format и сохраняет новым файлом в dst.
fn convert_image(img: &image::DynamicImage, dst: &Path, format: image::ImageFormat) -> Result<(), String> {
    match format {
        image::ImageFormat::Jpeg => {
            // JPEG не поддерживает прозрачность — сохраняем плоский RGB.
            let rgb = img.to_rgb8();
            let flat = rgb.as_flat_samples();
            image::save_buffer_with_format(
                dst,
                flat.samples,
                rgb.width(),
                rgb.height(),
                image::ColorType::Rgb8,
                format,
            )
            .map_err(|e| e.to_string())?;
        }
        _ => {
            let rgba = img.to_rgba8();
            let flat = rgba.as_flat_samples();
            image::save_buffer_with_format(
                dst,
                flat.samples,
                rgba.width(),
                rgba.height(),
                image::ColorType::Rgba8,
                format,
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

// Короткое имя для подписи под миниатюрой.
fn truncate_name(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let head: String = s.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{}…", head)
}

// Современная тёмная тема с синим акцентом.
fn apply_theme(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = egui::Color32::from_rgb(18, 18, 22);
    v.window_fill = egui::Color32::from_rgb(18, 18, 22);
    v.window_stroke = egui::Stroke::NONE;
    v.extreme_bg_color = egui::Color32::from_rgb(10, 10, 13);
    v.faint_bg_color = egui::Color32::from_rgb(34, 34, 42);
    v.selection.bg_fill = ACCENT;
    v.selection.stroke = egui::Stroke::new(1.0, ACCENT);
    v.hyperlink_color = ACCENT;
    v.widgets.hovered.weak_bg_fill = egui::Color32::from_rgb(45, 50, 64);
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(120, 160, 255));
    v.widgets.active.bg_fill = egui::Color32::from_rgb(58, 74, 110);
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(10.0, 8.0);
    });
}

// Открывает в Проводнике папку с файлом и выделяет сам файл.
// Через ShellExecuteW — стабильный системный вызов: параметр
// «/select,"путь"» передаётся Проводнику в документированном виде.
fn open_in_explorer(p: &Path) {
    use std::os::raw::c_void;

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut c_void,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    // Параметр передаётся как есть: /select,"C:\путь\файл.jpg"
    let params = format!("/select,\"{}\"", p.display());
    let op = wide("open");
    let file = wide("explorer.exe");
    let prm = wide(&params);

    let ok = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            prm.as_ptr(),
            std::ptr::null(),
            1, // SW_SHOWNORMAL
        ) > 32
    };

    if !ok {
        // Запасной вариант: просто открыть папку с файлом.
        if let Some(folder) = p.parent() {
            let _ = std::process::Command::new("explorer").arg(folder).spawn();
        }
    }
}

// Делает Mapo программой по умолчанию для форматов изображений.
// Пишет в реестр текущего пользователя (HKCU) — права администратора
// не нужны. Запись идёт через системную утилиту reg.exe (.reg-файл):
// антивирусы и политики Windows могут блокировать прямые записи в
// реестр из сторонних программ, а reg.exe — доверенная часть системы.

// Временный отладочный лог (шифровать нечего — только ASCII-служебные строки).
fn dbg(msg: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(std::env::temp_dir().join("mapo-debug.log"))
    {
        let _ = writeln!(f, "{}", msg);
    }
}

fn hexs(b: &[u8]) -> String {
    b.iter()
        .map(|x| format!("{:02x}", x))
        .collect::<Vec<_>>()
        .join(" ")
}

fn register_as_default() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe_str = exe.to_string_lossy().into_owned();
    let prog_id = "Mapo.Image";

    // Экранирование строк для .reg: обратные слэши удваиваются,
    // внутренние кавычки — «\»».
    fn esc(s: &str) -> String {
        let mut out = String::new();
        for ch in s.chars() {
            match ch {
                '\\' => out.push_str("\\\\"),
                '"' => out.push_str("\\\""),
                _ => out.push(ch),
            }
        }
        out
    }

    // SID пользователя и строка-«соль» нужны для хеша UserChoice.
    let sid = current_user_sid()?;
    let seed = user_experience_seed()?;

    // Хеш привязан к минуте, в которую будет записан ключ UserChoice:
    // ждём, пока в минуте останется достаточно времени на запись и импорт.
    let mut now = Local::now();
    while now.second() >= 50 {
        thread::sleep(Duration::from_millis(200));
        now = Local::now();
    }
    let nd = now
        .naive_local()
        .with_second(0)
        .ok_or_else(|| "ошибка времени".to_string())?
        .with_nanosecond(0)
        .ok_or_else(|| "ошибка времени".to_string())?;
    let dt = Local
        .from_local_datetime(&nd)
        .single()
        .ok_or_else(|| "ошибка времени".to_string())?;
    let filetime = (dt.with_timezone(&chrono::Utc).timestamp() + 11_644_473_600) * 10_000_000;

    let mut reg = String::from("Windows Registry Editor Version 5.00\r\n\r\n");

    // 1) ProgID: имя программы, иконка и команда запуска.
    reg.push_str(&format!(
        "[HKEY_CURRENT_USER\\Software\\Classes\\{}]\r\n",
        prog_id
    ));
    reg.push_str("@=\"Mapo\"\r\n");
    reg.push_str("\"FriendlyTypeName\"=\"Mapo\"\r\n");
    reg.push_str(&format!(
        "\"DefaultIcon\"=\"{}\"\r\n",
        esc(&format!("\"{}\"", exe_str))
    ));
    reg.push_str(&format!(
        "[HKEY_CURRENT_USER\\Software\\Classes\\{}\\shell\\open\\command]\r\n",
        prog_id
    ));
    reg.push_str(&format!("@=\"{}\"\r\n", esc(&format!("\"{}\" \"%1\"", exe_str))));

    // 2) Для каждого формата: программа по умолчанию и пункт
    // «Открыть с помощью» в контекстном меню Проводника.
    for ext in EXTENSIONS {
        reg.push_str(&format!(
            "[HKEY_CURRENT_USER\\Software\\Classes\\.{ext}]\r\n@=\"{}\"\r\n",
            prog_id
        ));
        reg.push_str(&format!(
            "[HKEY_CURRENT_USER\\Software\\Classes\\.{ext}\\OpenWithProgIDs]\r\n\"{}\"=\"\"\r\n",
            prog_id
        ));
        // Привязка «по умолчанию» (UserChoice) с валидным Hash. Значения
        // пишутся через .reg-файл, без прослойки cmd: раньше Hash записывался
        // через cmd-цепочку, и в значение попадали лишние кавычки
        // (Hash = «"хеш="») — Windows считала привязку недействительной и
        // тут же восстанавливала прежнюю программу по умолчанию.
        let base_info =
            format!(".{}{}{}{:016x}{}", ext, sid, prog_id, filetime, seed).to_lowercase();
        let hash = userchoice_hash(&base_info);
        dbg(&format!("userchoice: ext={} hash={}", ext, hash));
        reg.push_str(&format!(
            "[HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\.{ext}\\UserChoice]\r\n\"Hash\"=\"{}\"\r\n\"ProgId\"=\"{}\"\r\n",
            hash,
            prog_id
        ));
    }

    // Удаляем старые ключи UserChoice, чтобы новые ключи были созданы в момент
    // импорта файла — хеш привязан к минуте создания ключа.
    for ext in EXTENSIONS {
        delete_user_choice(ext, &sid)?;
    }

    // Пишем .reg-файл в UTF-16 LE с BOM — формат regedit.
    let path = std::env::temp_dir().join("mapo-defaults.reg");
    let mut bytes: Vec<u8> = vec![0xFF, 0xFE];
    for u in reg.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;

    // Импортируем файл через reg.exe (через прослойку cmd.exe — см. reg_run).
    let path_str = path.to_string_lossy().into_owned();
    dbg(&format!("import file: {}", path_str));
    reg_run(&["import", &path_str])?;
    dbg("import OK");
    let _ = std::fs::remove_file(&path);

    // 3) Проверяем, что привязка записалась правильно: значения без лишних
    // кавычек и с нужным ProgId. Иначе Windows игнорирует UserChoice и
    // восстанавливает прежнюю программу по умолчанию.
    verify_user_choice("jpg", prog_id)?;

    // Сообщаем Проводнику, что ассоциации изменились.
    notify_associations_changed();

    Ok(())
}

// декодирует вывод reg.exe из OEM-кодировки консоли (иначе кириллица
// в сообщениях об ошибках превращается в «кракозябры»).
fn oem_to_string(bytes: &[u8]) -> String {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetOEMCP() -> u32;
        fn MultiByteToWideChar(
            cp: u32,
            flags: u32,
            multi: *const u8,
            n: i32,
            wide: *mut u16,
            wc: i32,
        ) -> u32;
    }
    if bytes.is_empty() {
        return String::new();
    }
    unsafe {
        let cp = GetOEMCP();
        let len = MultiByteToWideChar(cp, 0, bytes.as_ptr(), bytes.len() as i32, std::ptr::null_mut(), 0);
        if len <= 0 {
            return String::from_utf8_lossy(bytes).into_owned();
        }
        let mut buf = vec![0u16; len as usize];
        MultiByteToWideChar(cp, 0, bytes.as_ptr(), bytes.len() as i32, buf.as_mut_ptr(), len as i32);
        String::from_utf16_lossy(&buf)
    }
}

// Запускает reg.exe через прослойку cmd /c без окна консоли, с повторными
// попытками (на случай временных отказов). Так импорт .reg-файла проходил
// стабильно на всех проверенных сборках Windows.
fn reg_run(args: &[&str]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    dbg(&format!("reg_run: {:?}", args));
    let mut full: Vec<&str> = vec!["/c", "reg"];
    full.extend_from_slice(args);
    let mut last_err = String::from("reg не запущен");
    for attempt in 0..5 {
        let out = std::process::Command::new("cmd")
            .args(&full)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string());
        match out {
            Ok(o) if o.status.success() => {
                dbg(&format!("reg_run OK (попытка {}): code={:?}", attempt + 1, o.status.code()));
                return Ok(());
            }
            Ok(o) => {
                let mut err = oem_to_string(&o.stdout);
                let e2 = oem_to_string(&o.stderr);
                if !e2.trim().is_empty() {
                    if !err.trim().is_empty() {
                        err.push(' ');
                    }
                    err.push_str(e2.trim());
                }
                last_err = format!(
                    "reg {} (код {}): {}",
                    args[0],
                    o.status.code().unwrap_or(-1),
                    err.trim()
                );
                dbg(&format!(
                    "reg_run FAILED (попытка {}): code={:?} stderr=[{}]",
                    attempt + 1,
                    o.status.code(),
                    hexs(&o.stderr)
                ));
            }
            Err(e) => {
                last_err = e.to_string();
                dbg(&format!("reg_run launch error (попытка {}): {}", attempt + 1, e));
            }
        }
        thread::sleep(Duration::from_millis(800));
    }
    Err(last_err)
}

// Текущий SID пользователя строкой в нижнем регистре (нужен для хеша UserChoice).
fn current_user_sid() -> Result<String, String> {
    #[link(name = "advapi32")]
    extern "system" {
        fn OpenProcessToken(token: isize, access: u32, out: *mut isize) -> i32;
        fn GetTokenInformation(token: isize, class: u32, info: *mut u8, len: u32, out_len: *mut u32) -> i32;
        fn ConvertSidToStringSidW(sid: *const u8, out: *mut *mut u16) -> i32;
        fn LocalFree(mem: *mut u8) -> isize;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
    }
    unsafe {
        let mut token: isize = 0;
        // TOKEN_QUERY = 0x0008
        if OpenProcessToken(GetCurrentProcess(), 0x0008, &mut token) == 0 {
            return Err("OpenProcessToken не сработал".to_string());
        }
        let mut len: u32 = 0;
        // TokenUser = 1; сначала узнаём размер структуры.
        GetTokenInformation(token, 1, std::ptr::null_mut(), 0, &mut len);
        if len == 0 {
            return Err("GetTokenInformation не сработал".to_string());
        }
        let mut buf = vec![0u8; len as usize];
        if GetTokenInformation(token, 1, buf.as_mut_ptr(), len, &mut len) == 0 {
            return Err("GetTokenInformation не сработал".to_string());
        }
        // TOKEN_USER: указатель на SID (8 байт) + атрибуты.
        let sid = std::ptr::read_unaligned(buf.as_ptr() as *const *const u8);
        if sid.is_null() {
            return Err("SID пуст".to_string());
        }
        let mut s: *mut u16 = std::ptr::null_mut();
        if ConvertSidToStringSidW(sid, &mut s) == 0 || s.is_null() {
            return Err("ConvertSidToStringSidW не сработал".to_string());
        }
        let mut out = String::new();
        let mut p = s;
        while *p != 0 {
            out.push(*p as u8 as char); // SID — это ASCII
            p = p.add(1);
        }
        LocalFree(s as *mut u8);
        if out.is_empty() {
            return Err("SID пуст".to_string());
        }
        Ok(out.to_lowercase())
    }
}

// Строка-«соль» из shell32.dll: "User Choice set via Windows User Experience {GUID}".
// В новых сборках Windows она лежит глубже 5 МБ — читаем весь файл.
fn user_experience_seed() -> Result<String, String> {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
    let path = format!("{}\\System32\\shell32.dll", root);
    let data = std::fs::read(&path).map_err(|e| format!("{}: {}", path, e))?;
    let needle: Vec<u16> = "User Choice set via Windows User Experience".encode_utf16().collect();
    let mut pos = None;
    let limit = data.len().saturating_sub(needle.len() * 2);
    for i in (0..limit).step_by(2) {
        if data[i] != needle[0] as u8 || data[i + 1] != 0 {
            continue;
        }
        let mut ok = true;
        for (j, w) in needle.iter().enumerate() {
            let a = data[i + j * 2];
            let b = data[i + j * 2 + 1];
            if a != (*w & 0xFF) as u8 || b != (*w >> 8) as u8 {
                ok = false;
                break;
            }
        }
        if ok {
            pos = Some(i);
            break;
        }
    }
    let pos = pos.ok_or_else(|| "строка user experience не найдена в shell32.dll".to_string())?;
    let words: Vec<u16> = data[pos..]
        .chunks(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let end = words
        .iter()
        .position(|&w| w == 0x7D) // '}'
        .ok_or_else(|| "закрывающая скобка не найдена".to_string())?;
    Ok(words[..=end].iter().map(|&w| w as u8 as char).collect())
}

// Запускает reg.exe через прослойку cmd /c: прямой запуск reg.exe из
// стороннего приложения блокируется («Отказано в доступе» при работе с
// UserChoice), а через cmd те же команды проходят. Пути ключей не содержат
// пробелов, поэтому кавычки не нужны — в значения ничего лишнего не попадёт
// (именно лишние кавычки из-за прослойки раньше ломали привязку).
fn reg_direct(args: &[&str]) -> std::io::Result<std::process::Output> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut full: Vec<&str> = vec!["/c", "reg"];
    full.extend_from_slice(args);
    std::process::Command::new("cmd")
        .args(&full)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
}

// Удаляет ключ UserChoice расширения через regini.exe. Обычное удаление
// (reg delete) на защищённых ключах блокируется: когда по умолчанию стоит
// приложение из Microsoft Store (например «Фотографии»), Windows вешает на
// ключ UserChoice DENY-правило в ACL — ни запись, ни удаление не проходят
// даже от имени самого пользователя. regini.exe — системная утилита, она
// такой ключ удаляет (этот же метод использует PDF-XChange Editor).
// Новый ключ, созданный после удаления, защиты не имеет.
fn delete_user_choice(ext: &str, sid: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let key = format!(
        r"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.{ext}\UserChoice"
    );
    // Ключ может отсутствовать — тогда удалять нечего.
    match reg_direct(&["query", &key]) {
        Ok(o) if !o.status.success() => return Ok(()),
        Err(e) => return Err(format!("reg query: {}", e)),
        Ok(_) => {}
    }
    // .ini для regini: путь через \Registry\User\<SID> и команда [DELETE].
    let ini = format!(
        "\\Registry\\User\\{}\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\.{ext}\\UserChoice [DELETE]\r\n",
        sid
    );
    let path = std::env::temp_dir().join(format!("mapo-del-{}.ini", ext));
    std::fs::write(&path, &ini).map_err(|e| e.to_string())?;
    let path_str = path.to_string_lossy().into_owned();
    let out = std::process::Command::new("regini.exe")
        .arg(&path_str)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&path);
    if out.status.success() {
        return Ok(());
    }
    // regini может возвращать ошибку, если ключа нет — проверяем ещё раз.
    match reg_direct(&["query", &key]) {
        Ok(o) if !o.status.success() => Ok(()),
        _ => Err(format!(
            "regini .{}: {}",
            ext,
            oem_to_string(&out.stderr).trim()
        )),
    }
}

// Читает обратно привязку UserChoice: убеждается, что значения записаны без
// лишних кавычек и с нужным ProgId (иначе Windows игнорирует такую привязку).
fn verify_user_choice(ext: &str, prog_id: &str) -> Result<(), String> {
    let key = format!(
        r"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.{ext}\UserChoice"
    );
    let out = reg_direct(&["query", &key]).map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("привязка UserChoice не записана".to_string());
    }
    let text = oem_to_string(&out.stdout);
    let mut ok_prog = false;
    let mut ok_hash = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("ProgId") && !t.contains('"') && t.ends_with(prog_id) {
            ok_prog = true;
        }
        if t.starts_with("Hash") && !t.contains('"') && t.ends_with('=') {
            ok_hash = true;
        }
    }
    if !ok_prog || !ok_hash {
        return Err(
            "Windows не принял привязку: значения записаны неверно".to_string(),
        );
    }
    Ok(())
}

// Вычисляет значение Hash для UserChoice (алгоритм Windows: MD5 от строки,
// два смешивающих раунда, итоговые 8 байт → base64).
// base_info должен быть уже в нижнем регистре.
fn userchoice_hash(base_info: &str) -> String {
    let mut data: Vec<u8> = Vec::new();
    for u in base_info.encode_utf16() {
        data.extend_from_slice(&u.to_le_bytes());
    }
    data.push(0);
    data.push(0);
    use digest::{Digest, FixedOutput};
    let mut hasher = md5::Md5::new();
    hasher.update(&data);
    let md5 = hasher.finalize_fixed();

    fn get_long(bytes: &[u8], idx: usize) -> i32 {
        if idx + 4 <= bytes.len() {
            i32::from_le_bytes([bytes[idx], bytes[idx + 1], bytes[idx + 2], bytes[idx + 3]])
        } else {
            0
        }
    }
    fn conv32(v: i64) -> i32 {
        v as i32
    }
    // Сдвиг Windows: если задан бит 31, результат дополняется 0xFFFF0000.
    fn shr_w(v: i64, count: u32) -> i64 {
        if v & 0x8000_0000 != 0 {
            (v >> count) ^ 0xFFFF_0000
        } else {
            v >> count
        }
    }

    let len_base = (base_info.encode_utf16().count() as i64) * 2 + 2;
    let length = (if len_base & 4 == 0 { 1 } else { 0 }) + shr_w(len_base, 2) - 1;
    if length <= 1 {
        return String::new();
    }
    let counter0 = shr_w(length - 2, 1) + 1;

    let md5_1 = ((get_long(&md5[..], 0) | 1) as i64).wrapping_add(0x69FB_0000);
    let md5_2 = ((get_long(&md5[..], 4) | 1) as i64).wrapping_add(0x13DB_0000);

    // Первый раунд: смешивание с константами из MD5 и поправками.
    let mut pdata: i64 = 0;
    let mut cache: i64 = 0;
    let mut out1: i32 = 0;
    let mut out2: i32 = 0;
    let mut counter = counter0;
    while counter != 0 {
        let r0 = conv32((get_long(&data, pdata as usize) as i64).wrapping_add(out1 as i64));
        let r1 = get_long(&data, (pdata + 4) as usize);
        pdata += 8;
        let r2a = conv32(
            (r0 as i64)
                .wrapping_mul(md5_1)
                .wrapping_sub((0x10FA_9605i64).wrapping_mul(shr_w(r0 as i64, 16))),
        );
        let r2b = conv32(
            (0x79F8_A395i64).wrapping_mul(r2a as i64)
                .wrapping_add((0x689B_6B9Fi64).wrapping_mul(shr_w(r2a as i64, 16))),
        );
        let r3 = conv32(
            (0xEA97_0001i64).wrapping_mul(r2b as i64)
                .wrapping_sub((0x3C10_1569i64).wrapping_mul(shr_w(r2b as i64, 16))),
        );
        let r4 = conv32((r3 as i64).wrapping_add(r1 as i64));
        let r5 = conv32(cache.wrapping_add(r3 as i64));
        let r6a = conv32(
            (r4 as i64)
                .wrapping_mul(md5_2)
                .wrapping_sub((0x3CE8_EC25i64).wrapping_mul(shr_w(r4 as i64, 16))),
        );
        let r6b = conv32(
            (0x59C3_AF2Di64).wrapping_mul(r6a as i64)
                .wrapping_sub((0x2232_E0F1i64).wrapping_mul(shr_w(r6a as i64, 16))),
        );
        out1 = conv32(
            (0x1EC9_0001i64).wrapping_mul(r6b as i64)
                .wrapping_add((0x35BD_1EC9i64).wrapping_mul(shr_w(r6b as i64, 16))),
        );
        out2 = conv32((r5 as i64).wrapping_add(out1 as i64));
        cache = out2 as i64;
        counter -= 1;
    }

    let mut out_hash = [0u8; 16];
    out_hash[0..4].copy_from_slice(&out1.to_le_bytes());
    out_hash[4..8].copy_from_slice(&out2.to_le_bytes());

    // Второй раунд: чистые константы из MD5. OUTHASH1/CACHE сбрасываются в ноль.
    let md5_1b = (get_long(&md5[..], 0) | 1) as i64;
    let md5_2b = (get_long(&md5[..], 4) | 1) as i64;
    pdata = 0;
    cache = 0;
    out1 = 0;
    out2 = 0;
    counter = counter0;
    while counter != 0 {
        let r0 = conv32((get_long(&data, pdata as usize) as i64).wrapping_add(out1 as i64));
        pdata += 8;
        let r1 = conv32((r0 as i64).wrapping_mul(md5_1b));
        let r1b = conv32(
            (0xB111_0000i64).wrapping_mul(r1 as i64)
                .wrapping_sub((0x3067_4EEFi64).wrapping_mul(shr_w(r1 as i64, 16))),
        );
        let r2a = conv32(
            (0x5B9F_0000i64).wrapping_mul(r1b as i64)
                .wrapping_sub((0x78F7_A461i64).wrapping_mul(shr_w(r1b as i64, 16))),
        );
        let r2b = conv32(
            (0x12CE_B96Di64).wrapping_mul(shr_w(r2a as i64, 16))
                .wrapping_sub((0x4693_0000i64).wrapping_mul(r2a as i64)),
        );
        let r3 = conv32(
            (0x1D83_0000i64).wrapping_mul(r2b as i64)
                .wrapping_add((0x257E_1D83i64).wrapping_mul(shr_w(r2b as i64, 16))),
        );
        let r4 = conv32(
            md5_2b.wrapping_mul((r3 as i64).wrapping_add(get_long(&data, (pdata - 4) as usize) as i64)),
        );
        let r4b = conv32(
            (0x16F5_0000i64).wrapping_mul(r4 as i64)
                .wrapping_sub((0x5D8B_E90Bi64).wrapping_mul(shr_w(r4 as i64, 16))),
        );
        let r5a = conv32(
            (0x96FF_0000i64).wrapping_mul(r4b as i64)
                .wrapping_sub((0x2C7C_6901i64).wrapping_mul(shr_w(r4b as i64, 16))),
        );
        let r5b = conv32(
            (0x2B89_0000i64).wrapping_mul(r5a as i64)
                .wrapping_add((0x7C93_2B89i64).wrapping_mul(shr_w(r5a as i64, 16))),
        );
        out1 = conv32(
            (0x9F69_0000i64).wrapping_mul(r5b as i64)
                .wrapping_sub((0x405B_6097i64).wrapping_mul(shr_w(r5b as i64, 16))),
        );
        out2 = conv32((out1 as i64).wrapping_add(cache).wrapping_add(r3 as i64));
        cache = out2 as i64;
        counter -= 1;
    }
    out_hash[8..12].copy_from_slice(&out1.to_le_bytes());
    out_hash[12..16].copy_from_slice(&out2.to_le_bytes());

    // Итог: 8 байт (XOR половин) → base64.
    let h1 = get_long(&out_hash, 8) ^ get_long(&out_hash, 0);
    let h2 = get_long(&out_hash, 12) ^ get_long(&out_hash, 4);
    let mut final_bytes = [0u8; 8];
    final_bytes[0..4].copy_from_slice(&h1.to_le_bytes());
    final_bytes[4..8].copy_from_slice(&h2.to_le_bytes());
    base64_encode(&final_bytes)
}

// base64-кодирование (стандартный алфавит, с '=' для добивки).
fn base64_encode(bytes: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(A[(n >> 18) as usize] as char);
        out.push(A[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(A[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(A[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

// Уведомляет Проводник об изменении ассоциаций файлов.
fn notify_associations_changed() {
    use std::os::raw::c_void;

    #[link(name = "shell32")]
    extern "system" {
        fn SHChangeNotify(event: u32, flags: u32, item1: *mut c_void, item2: *mut c_void);
    }

    unsafe {
        // SHCNE_ASSOCCHANGED | SHCNF_FLUSH
        SHChangeNotify(0x0800_0000, 0x1000, std::ptr::null_mut(), std::ptr::null_mut());
    }
}

fn short_name(p: &str) -> String {
    let comp: Vec<&str> = p.split(['\\', '/']).filter(|s| !s.is_empty()).collect();
    if comp.len() >= 2 {
        format!("{}\\{}", comp[comp.len() - 2], comp[comp.len() - 1])
    } else {
        p.to_string()
    }
}

fn human_size(units: [&'static str; 4], bytes: u64) -> String {
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u < units.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{} {}", bytes, units[0])
    } else {
        format!("{:.1} {}", v, units[u])
    }
}

// Форматирует секунды UNIX в дату и время в местном часовом поясе.
fn format_created(unix_secs: u64) -> String {
    match Local.timestamp_opt(unix_secs as i64, 0).single() {
        Some(dt) => dt.format("%Y-%m-%d %H:%M").to_string(),
        None => unix_secs.to_string(),
    }
}

fn is_skipped(e: &walkdir::DirEntry) -> bool {
    if e.file_type().is_dir() {
        let name = e.file_name().to_string_lossy().to_lowercase();
        SKIP_DIRS.contains(&name.as_str())
    } else {
        false
    }
}

fn config_dir() -> PathBuf {
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(base).join("PhotoViewer")
}

fn load_config(path: &Path) -> AppConfig {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<AppConfig>(&s).ok())
        .unwrap_or_default()
}

fn save_config(path: &Path, cfg: &AppConfig) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(s) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write(path, s);
    }
}

fn default_folders() -> Vec<FolderCfg> {
    let mut v = Vec::new();
    if let Ok(profile) = std::env::var("USERPROFILE") {
        for sub in ["Pictures", "Desktop"] {
            let p = PathBuf::from(&profile).join(sub);
            if p.is_dir() {
                v.push(FolderCfg {
                    path: p.to_string_lossy().into_owned(),
                    enabled: true,
                });
            }
        }
    }
    v
}

fn main() -> eframe::Result<()> {
    // Служебный режим: зарегистрировать Mapo программой по умолчанию и
    // сразу выйти (без окна). Код возврата: 0 — успех, 1 — ошибка.
    if std::env::args().any(|a| a == "--set-defaults") {
        let res = register_as_default();
        let msg = match &res {
            Ok(()) => "ok".to_string(),
            Err(e) => format!("error: {}", e),
        };
        let _ = std::fs::write(std::env::temp_dir().join("mapo-setdefaults.txt"), msg);
        std::process::exit(if res.is_ok() { 0 } else { 1 });
    }
    // Диагностика: голые операции reg.exe из процесса photoviewer.
    // (служебные режимы удалены)
    let mut native_options = eframe::NativeOptions::default();
    native_options.viewport = egui::ViewportBuilder::default()
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([900.0, 550.0])
        .with_title("Mapo")
        .with_icon(app_icon());
    eframe::run_native(
        "Mapo",
        native_options,
        Box::new(|cc| Ok(Box::new(PhotoApp::new(cc.egui_ctx.clone())))),
    )
}

// Иконка приложения для окна и панели задач.
const ICON_PNG: &[u8] = include_bytes!("../icon.png");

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