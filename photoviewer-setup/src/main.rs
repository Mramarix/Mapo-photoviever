// Установщик «Mapo».
// Копирует приложение в %LOCALAPPDATA%\PhotoViewer (без прав администратора),
// создаёт ярлыки в «Пуске» и (по желанию) на рабочем столе,
// записывает запись в «Приложения и возможности» и поддерживает удаление (--uninstall).
// Интерфейс установщика на трёх языках: английский (по умолчанию), русский, китайский.

use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

const APP_EXE: &[u8] = include_bytes!("../../photoviewer/target/release/photoviewer.exe");
const APP_BIN: &str = "photoviewer.exe";
const APP_ICON: &[u8] = include_bytes!("../../photoviewer/icon.ico");
const DISPLAY_NAME: &str = "Mapo";
const VERSION: &str = "1.0.2";
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\PhotoViewer";

// ---------- строки интерфейса ----------

struct Strings {
    install_title: &'static str,
    install_folder: &'static str,
    folder_failed: &'static str,
    copying: &'static str,
    done_word: &'static str,
    error_word: &'static str,
    shortcut_ok: &'static str,
    shortcut_failed: &'static str,
    desktop_q: &'static str,
    desktop_ok: &'static str,
    desktop_failed: &'static str,
    registry_added: &'static str,
    installed: &'static str,
    uninstalling: &'static str,
    uninstalled: &'static str,
    exit_hint: &'static str,
    wscript_err: &'static str,
}

impl Strings {
    fn for_lang(lang: usize) -> Self {
        match lang {
            2 => Self {
                install_title: "安装 “{}” {}",
                install_folder: "安装文件夹：{}",
                folder_failed: "无法创建安装文件夹：{}",
                copying: "正在复制程序… ",
                done_word: "完成",
                error_word: "错误：{}",
                shortcut_ok: "开始菜单快捷方式已创建",
                shortcut_failed: "无法创建开始菜单快捷方式：{}",
                desktop_q: "创建桌面快捷方式？(Y/N)：",
                desktop_ok: "桌面快捷方式已创建",
                desktop_failed: "无法创建桌面快捷方式：{}",
                registry_added: "程序已添加到应用列表",
                installed: "完成！“{}”已安装。",
                uninstalling: "正在卸载“{}”…",
                uninstalled: "卸载完成。",
                exit_hint: "按回车键退出…",
                wscript_err: "wscript 运行出错",
            },
            1 => Self {
                install_title: "Installing “{}” {}",
                install_folder: "Install folder: {}",
                folder_failed: "Failed to create install folder: {}",
                copying: "Copying application… ",
                done_word: "done",
                error_word: "error: {}",
                shortcut_ok: "Start Menu shortcut created",
                shortcut_failed: "Failed to create Start Menu shortcut: {}",
                desktop_q: "Create a desktop shortcut? (Y/N): ",
                desktop_ok: "Desktop shortcut created",
                desktop_failed: "Failed to create desktop shortcut: {}",
                registry_added: "Program added to the apps list",
                installed: "Done! “{}” is installed.",
                uninstalling: "Uninstalling “{}”…",
                uninstalled: "Uninstall complete.",
                exit_hint: "Press Enter to exit…",
                wscript_err: "wscript exited with an error",
            },
            _ => Self {
                install_title: "Установка «{}» {}",
                install_folder: "Папка установки: {}",
                folder_failed: "Не удалось создать папку установки: {}",
                copying: "Копирование приложения… ",
                done_word: "готово",
                error_word: "ошибка: {}",
                shortcut_ok: "Ярлык в меню «Пуск» создан",
                shortcut_failed: "Не удалось создать ярлык в «Пуске»: {}",
                desktop_q: "Создать ярлык на рабочем столе? (Y/N): ",
                desktop_ok: "Ярлык на рабочем столе создан",
                desktop_failed: "Не удалось создать ярлык на рабочем столе: {}",
                registry_added: "Программа добавлена в список приложений",
                installed: "Готово! «{}» установлена.",
                uninstalling: "Удаление «{}»…",
                uninstalled: "Удаление завершено.",
                exit_hint: "Нажмите Enter для выхода…",
                wscript_err: "wscript завершился с ошибкой",
            },
        }
    }
}

fn main() {
    // Переводим консоль в UTF-8, чтобы нерусские тексты отображались корректно.
    let _ = Command::new("cmd").args(["/c", "chcp 65001 >nul"]).status();

    let args: Vec<String> = env::args().collect();
    let uninstall = args.iter().any(|a| a == "--uninstall");

    // Выбор языка: 1 — английский (по умолчанию), 2 — русский, 3 — китайский.
    let lang = if uninstall { 1 } else { ask_language() };
    let s = Strings::for_lang(lang);

    if uninstall {
        run_uninstall(&s);
    } else {
        run_install(&s);
    }

    println!();
    print!("{}", s.exit_hint);
    let _ = std::io::stdout().flush();
    let mut buf = String::new();
    let _ = std::io::stdin().read_line(&mut buf);
}

fn ask_language() -> usize {
    println!("Language / Язык / 语言:");
    println!("  1) English  (default)");
    println!("  2) Русский");
    println!("  3) 中文");
    print!("Choice [1]: ");
    let _ = std::io::stdout().flush();
    let mut buf = String::new();
    let _ = std::io::stdin().read_line(&mut buf);
    match buf.trim() {
        "2" => 0,
        "3" => 2,
        _ => 1,
    }
}

// Подстановка аргументов в шаблон:println! требует литерал,
// поэтому текст собираем заранее.
fn tpl(template: &str, arg: impl std::fmt::Display) -> String {
    template.replacen("{}", &arg.to_string(), 1)
}

fn tpl2(template: &str, a: impl std::fmt::Display, b: impl std::fmt::Display) -> String {
    tpl(&tpl(template, a), b)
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

fn desktop_dir() -> Option<PathBuf> {
    let profile = env::var("USERPROFILE").ok()?;
    let p = Path::new(&profile).join("Desktop");
    if p.is_dir() {
        return Some(p);
    }
    let od = Path::new(&profile).join("OneDrive").join("Desktop");
    if od.is_dir() {
        return Some(od);
    }
    Some(p)
}

// ---------- установка ----------

fn run_install(s: &Strings) {
    println!("{}", tpl2(s.install_title, DISPLAY_NAME, VERSION));
    println!("----------------------------------------------");
    let dir = install_dir();
    let app_path = dir.join(APP_BIN);
    println!("{}", tpl(s.install_folder, dir.display()));

    if let Err(e) = fs::create_dir_all(&dir) {
        println!("{}", tpl(s.folder_failed, e));
        return;
    }

    print!("{}", s.copying);
    let _ = std::io::stdout().flush();
    if let Err(e) = fs::write(&app_path, APP_EXE) {
        println!("{}", tpl(s.error_word, e));
        return;
    }
    println!("{}", s.done_word);

    // Иконка приложения — для ярлыков и списка приложений.
    let icon_path = dir.join("icon.ico");
    let _ = fs::write(&icon_path, APP_ICON);

    // Копия установщика в папке установки — чтобы удаление работало даже,
    // если оригинальный файл будет перемещён или удалён.
    if let Ok(current) = env::current_exe() {
        let _ = fs::copy(&current, dir.join("photoviewer-setup.exe"));
    }

    // Ярлык в «Пуске»
    let sm = start_menu_dir();
    if fs::create_dir_all(&sm).is_ok() {
        let lnk = sm.join("Mapo.lnk");
        match make_shortcut(&lnk, &app_path, &dir, &icon_path, s) {
            Ok(()) => println!("{}", s.shortcut_ok),
            Err(e) => println!("{}", tpl(s.shortcut_failed, e)),
        }
    }

    // Ярлык на рабочем столе (по желанию)
    let mut answer = String::new();
    print!("{}", s.desktop_q);
    let _ = std::io::stdout().flush();
    let _ = std::io::stdin().read_line(&mut answer);
    let a = answer.trim().to_lowercase();
    if a == "y" || a == "yes" || a == "д" || a == "да" || a == "是" {
        if let Some(dd) = desktop_dir() {
            let lnk = dd.join("Mapo.lnk");
            match make_shortcut(&lnk, &app_path, &dir, &icon_path, s) {
                Ok(()) => println!("{}", s.desktop_ok),
                Err(e) => println!("{}", tpl(s.desktop_failed, e)),
            }
        }
    }

    // Запись в «Приложения и возможности»
    if write_registry(&registry_install_content(&app_path)) {
        println!("{}", s.registry_added);
    }

    println!("----------------------------------------------");
    println!("{}", tpl(s.installed, DISPLAY_NAME));
}

// ---------- удаление ----------

fn run_uninstall(s: &Strings) {
    println!("{}", tpl(s.uninstalling, DISPLAY_NAME));
    let dir = install_dir();

    // Ярлыки
    let sm = start_menu_dir();
    let _ = fs::remove_file(sm.join("Mapo.lnk"));
    let _ = fs::remove_dir(sm);
    if let Some(dd) = desktop_dir() {
        let _ = fs::remove_file(dd.join("Mapo.lnk"));
    }

    // Запись из реестра
    write_registry(&registry_removal_content());

    // Удаляем все файлы папки, кроме самого установщика (он ещё запущен).
    if let Ok(entries) = fs::read_dir(&dir) {
        let self_path = env::current_exe().ok();
        for entry in entries.flatten() {
            let path = entry.path();
            if Some(path.as_path()) == self_path.as_deref() {
                continue;
            }
            let _ = fs::remove_file(&path);
            let _ = fs::remove_dir_all(&path);
        }
    }

    // Остаток (сам установщик и папка) удаляем отложенно через cmd:
    // свой файл удалить, пока программа запущена, нельзя.
    if dir.is_dir() {
        let cmd_str = format!(
            "ping -n 4 127.0.0.1 >nul & rmdir /s /q \"{}\"",
            dir.display()
        );
        let _ = Command::new("cmd")
            .args(["/c", cmd_str.as_str()])
            .spawn();
    }

    println!("{}", s.uninstalled);
}

// ---------- ярлыки через VBS ----------

fn make_shortcut(
    lnk: &Path,
    target: &Path,
    workdir: &Path,
    icon: &Path,
    s: &Strings,
) -> std::io::Result<()> {
    let script = format!(
        "Set o = CreateObject(\"WScript.Shell\")\n\
         Set l = o.CreateShortcut(\"{}\")\n\
         l.TargetPath = \"{}\"\n\
         l.WorkingDirectory = \"{}\"\n\
         l.IconLocation = \"{}\"\n\
         l.Description = \"{}\"\n\
         l.Save\n",
        lnk.display(),
        target.display(),
        workdir.display(),
        icon.display(),
        DISPLAY_NAME
    );
    let tmp = env::temp_dir().join("photoviewer-shortcut.vbs");
    fs::write(&tmp, &script)?;
    let status = Command::new("wscript.exe")
        .args(["//B", tmp.to_string_lossy().as_ref()])
        .status()?;
    let _ = fs::remove_file(&tmp);
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(s.wscript_err))
    }
}

// ---------- реестр через reg.exe ----------

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn registry_install_content(_app_path: &Path) -> String {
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
        esc(&install_dir().to_string_lossy()),
        esc(&install_dir().join("icon.ico").to_string_lossy()),
        esc(&install_dir().join("photoviewer-setup.exe").to_string_lossy())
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