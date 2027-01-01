/// Filter the transparent 3D render in premultiplied space for egui.
pub fn raster(size: u32) -> image::RgbaImage {
    let mut logo = image::load_from_memory(include_bytes!("../assets/orbit-logo.png"))
        .expect("Invalid Orbit logo")
        .into_rgba8();
    for pixel in logo.pixels_mut() {
        let alpha = u16::from(pixel[3]);
        for c in &mut pixel.0[..3] {
            *c = ((u16::from(*c) * alpha + 127) / 255) as u8;
        }
    }
    image::imageops::resize(&logo, size, size, image::imageops::FilterType::Lanczos3)
}
