// Генерирует иконку приложения: icon.png и icon.ico в каталоге photoviewer.
// Запуск: cargo run --example gen_icon --release
use image::{Rgba, RgbaImage};

fn main() {
    let size: u32 = 256;
    let mut img = RgbaImage::new(size, size);

    let top = (122.0, 170.0, 255.0);
    let bottom = (54.0, 102.0, 214.0);
    let r = 52.0;

    // Горы — замкнутый многоугольник (два пика и долина).
    let mountains: [(f32, f32); 5] = [
        (28.0, 206.0),
        (100.0, 100.0),
        (146.0, 152.0),
        (184.0, 98.0),
        (228.0, 206.0),
    ];

    for y in 0..size {
        for x in 0..size {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            if !in_rounded_square(px, py, size as f32, r) {
                continue; // вне скруглённого квадрата — прозрачно
            }
            let t = py / (size as f32 - 1.0);
            let mut col = [
                top.0 + (bottom.0 - top.0) * t,
                top.1 + (bottom.1 - top.1) * t,
                top.2 + (bottom.2 - top.2) * t,
            ];
            if dist(px, py, 178.0, 78.0) <= 24.0 {
                col = [255.0, 255.0, 255.0]; // солнце
            }
            if point_in_polygon(px, py, &mountains) {
                col = [255.0, 255.0, 255.0]; // горы
            }
            img.put_pixel(
                x,
                y,
                Rgba([col[0] as u8, col[1] as u8, col[2] as u8, 255]),
            );
        }
    }

    let dir = env!("CARGO_MANIFEST_DIR");
    let png_path = format!("{}/icon.png", dir);
    img.save(&png_path).expect("не удалось сохранить icon.png");

    // ICO с встроенным PNG (поддержка Vista и новее).
    let mut png_bytes = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut png_bytes);
    img.write_to(&mut cursor, image::ImageFormat::Png).expect("png encode");

    let mut ico: Vec<u8> = Vec::new();
    ico.extend_from_slice(&0u16.to_le_bytes()); // reserved
    ico.extend_from_slice(&1u16.to_le_bytes()); // type = icon
    ico.extend_from_slice(&1u16.to_le_bytes()); // count = 1
    ico.push(0); // ширина (256 -> 0)
    ico.push(0); // высота
    ico.push(0); // число цветов
    ico.push(0); // reserved
    ico.extend_from_slice(&1u16.to_le_bytes()); // planes
    ico.extend_from_slice(&32u16.to_le_bytes()); // bit count
    ico.extend_from_slice(&(png_bytes.len() as u32).to_le_bytes()); // размер
    ico.extend_from_slice(&22u32.to_le_bytes()); // смещение
    ico.extend_from_slice(&png_bytes);

    let ico_path = format!("{}/icon.ico", dir);
    std::fs::write(&ico_path, &ico).expect("не удалось сохранить icon.ico");

    println!("Готово: {} и {}", png_path, ico_path);
}

fn in_rounded_square(px: f32, py: f32, size: f32, r: f32) -> bool {
    let cx = px.clamp(r, size - r);
    let cy = py.clamp(r, size - r);
    let dx = px - cx;
    let dy = py - cy;
    dx * dx + dy * dy <= r * r
}

fn dist(px: f32, py: f32, cx: f32, cy: f32) -> f32 {
    let dx = px - cx;
    let dy = py - cy;
    (dx * dx + dy * dy).sqrt()
}

fn point_in_polygon(px: f32, py: f32, poly: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        if (yi > py) != (yj > py) && px < (xj - xi) * (py - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}