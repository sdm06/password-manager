//! The window icon decoded from the same SVG-derived PNG used by the desktop
//! entry. Keeping one asset avoids the window and launcher disagreeing.

use eframe::egui;

const ICON_PNG: &[u8] = include_bytes!("../../assets/pm-icon.png");

pub(super) fn app_icon() -> egui::IconData {
    decode_png(ICON_PNG).unwrap_or_else(fallback_icon)
}

fn decode_png(bytes: &[u8]) -> Option<egui::IconData> {
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    let pixels = &buffer[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => pixels.to_vec(),
        png::ColorType::Rgb => pixels
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|pixel| [pixel[0], pixel[1], pixel[2], 0xff])
            .collect(),
        _ => return None,
    };
    Some(egui::IconData {
        rgba,
        width: info.width,
        height: info.height,
    })
}

fn fallback_icon() -> egui::IconData {
    const SIZE: u32 = 32;
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for _ in 0..SIZE * SIZE {
        rgba.extend_from_slice(&[0xe0, 0xaf, 0x68, 0xff]);
    }
    egui::IconData {
        rgba,
        width: SIZE,
        height: SIZE,
    }
}
