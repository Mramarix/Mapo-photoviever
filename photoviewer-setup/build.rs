// Встраивает иконку приложения в exe установщика, чтобы файл показывал
// свой значок в Проводнике.
fn main() {
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("../photoviewer/icon.ico");
        if let Err(e) = res.compile() {
            println!("cargo:warning=не удалось встроить иконку: {}", e);
        }
    }
}