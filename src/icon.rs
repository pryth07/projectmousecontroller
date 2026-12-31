/// Supersample thin highlights before filtering to the physical display size.
pub fn raster(size: u32) -> image::RgbaImage {
    render(include_bytes!("../assets/orbit-logo.svg"), size)
}

pub fn render(svg: &[u8], size: u32) -> image::RgbaImage {
    let tree = resvg::usvg::Tree::from_data(svg, &Default::default()).expect("Invalid Orbit SVG");
    let side = size * 4;
    let mut canvas = resvg::tiny_skia::Pixmap::new(side, side).expect("Invalid icon size");
    let scale = side as f32 / tree.size().width();
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut canvas.as_mut(),
    );
    let image = image::RgbaImage::from_raw(side, side, canvas.take()).unwrap();
    image::imageops::resize(&image, size, size, image::imageops::FilterType::Lanczos3)
}
