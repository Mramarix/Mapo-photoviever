// Встраивает иконку приложения в exe (ресурс), чтобы файл показывал
// свой значок в Проводнике и на рабочем столе.
fn main() {
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("icon.ico");
        if let Err(e) = res.compile() {
            println!("cargo:warning=не удалось встроить иконку: {}", e);
        }
    }
}