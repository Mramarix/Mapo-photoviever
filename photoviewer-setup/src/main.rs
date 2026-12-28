// Установщик «Mapo».
// Копирует приложение в %LOCALAPPDATA%\PhotoViewer (без прав администратора),
// создаёт ярлыки в «Пуске» и (по желанию) на рабочем столе,
// записывает запись в «Приложения и возможности» и поддерживает удаление (--uninstall).

use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

const APP_EXE: &[u8] = include_bytes!("../../photoviewer/target/release/photoviewer.exe");
const APP_BIN: &str = "photoviewer.exe";
const APP_ICON: &[u8] = include_bytes!("../../photoviewer/icon.ico");
const DISPLAY_NAME: &str = "Mapo";
const VERSION: &str = "1.0.0";
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\PhotoViewer";

fn main() {
    // Переводим консоль в UTF-8, чтобы русский текст отображался корректно.
    let _ = Command::new("cmd").args(["/c", "chcp 65001 >nul"]).status();

    let args: Vec<String> = env::args().collect();
    if args.iter().any(|a| a == "--uninstall") {
        run_uninstall();
    } else {
        run_install();
    }

    println!();
    print!("Нажмите Enter для выхода…");
    let _ = std::io::stdout().flush();
    let mut buf = String::new();
    let _ = std::io::stdin().read_line(&mut buf);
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

fn run_install() {
    println!("Установка «{}» {}", DISPLAY_NAME, VERSION);
    println!("----------------------------------------------");
    let dir = install_dir();
    let app_path = dir.join(APP_BIN);
    println!("Папка установки: {}", dir.display());

    if let Err(e) = fs::create_dir_all(&dir) {
        println!("Не удалось создать папку установки: {}", e);
        return;
    }

    print!("Копирование приложения… ");
    let _ = std::io::stdout().flush();
    if let Err(e) = fs::write(&app_path, APP_EXE) {
        println!("ошибка: {}", e);
        return;
    }
    println!("готово");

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
        match make_shortcut(&lnk, &app_path, &dir, &icon_path) {
            Ok(()) => println!("Ярлык в меню «Пуск» создан"),
            Err(e) => println!("Не удалось создать ярлык в «Пуске»: {}", e),
        }
    }

    // Ярлык на рабочем столе (по желанию)
    let mut answer = String::new();
    print!("Создать ярлык на рабочем столе? (Y/N): ");
    let _ = std::io::stdout().flush();
    let _ = std::io::stdin().read_line(&mut answer);
    let a = answer.trim().to_lowercase();
    if a == "y" || a == "yes" || a == "д" || a == "да" {
        if let Some(dd) = desktop_dir() {
            let lnk = dd.join("Mapo.lnk");
            match make_shortcut(&lnk, &app_path, &dir, &icon_path) {
                Ok(()) => println!("Ярлык на рабочем столе создан"),
                Err(e) => println!("Не удалось создать ярлык на рабочем столе: {}", e),
            }
        }
    }

    // Запись в «Приложения и возможности»
    if write_registry(&registry_install_content(&app_path)) {
        println!("Программа добавлена в список приложений");
    }

    println!("----------------------------------------------");
    println!("Готово! «{}» установлена.", DISPLAY_NAME);
}

// ---------- удаление ----------

fn run_uninstall() {
    println!("Удаление «{}»…", DISPLAY_NAME);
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

    println!("Удаление завершено.");
}

// ---------- ярлыки через VBS ----------

fn make_shortcut(lnk: &Path, target: &Path, workdir: &Path, icon: &Path) -> std::io::Result<()> {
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
        Err(std::io::Error::other("wscript завершился с ошибкой"))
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