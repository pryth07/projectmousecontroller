use super::*;
fn discord(app: &catalog::App, hash: &str, online: bool) -> Option<egui::ColorImage> {
    let path = format!("game-art/{}-{hash}.png", app.id);
    if let Some(img) = fs::read(&path).ok().and_then(|b| decode(&b)) {
        return Some(img);
    }
    if !online {
        return None;
    }
    let bytes = ureq::get(format!(
        "https://cdn.discordapp.com/app-icons/{}/{hash}.png",
        app.id
    ))
    .config()
    .timeout_global(Some(Duration::from_secs(8)))
    .build()
    .call()
    .ok()?
    .body_mut()
    .with_config()
    .limit(6_000_000)
    .read_to_vec()
    .ok()?;
    let img = decode(&bytes)?;
    let _ = fs::create_dir_all("game-art");
    let _ = fs::write(path, bytes);
    Some(img)
}
fn decode(bytes: &[u8]) -> Option<egui::ColorImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(5000);
    limits.max_image_height = Some(5000);
    reader.limits(limits);
    let img = reader
        .decode()
        .ok()?
        .resize_to_fill(480, 96, image::imageops::FilterType::Triangle)
        .to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied([480, 96], &img))
}
pub fn load(game: &Game, online: bool) -> Option<egui::ColorImage> {
    let app = game.discord.as_deref();
    app.and_then(|a| discord(a, a.cover.as_deref()?, online))
        .or_else(|| local(game))
        .or_else(|| app.and_then(|a| discord(a, a.icon.as_deref()?, online)))
}
fn local(game: &Game) -> Option<egui::ColorImage> {
    let id = game.id?;
    let cache = steam()?.join("appcache/librarycache");
    let dir = cache.join(id.to_string());
    let mut files = vec![
        cache.join(format!("{id}_library_hero.jpg")),
        dir.join("library_hero.jpg"),
        cache.join(format!("{id}_header.jpg")),
        dir.join("header.jpg"),
    ];
    for f in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = f.path();
        if p.extension().is_some_and(|x| x == "jpg")
            && image::image_dimensions(&p).is_ok_and(|(w, h)| w > 2 * h && w >= 400)
        {
            files.push(p)
        }
    }
    files.into_iter().find_map(|p| decode(&fs::read(p).ok()?))
}
