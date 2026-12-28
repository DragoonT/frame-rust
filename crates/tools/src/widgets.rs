//! `widgets`: the widgets on the desktop. `render-widget`: a widget drawn to a PNG with sample
//! data, for authoring and checking.

use std::path::{Path, PathBuf};

use frame_scene::config::AppSettings;
use frame_widgets::config::{Instance, Paths};
use frame_widgets::library::Library;
use frame_widgets::win::render::Renderer;
use frame_widgets::win::{host, preview, sources};

/// `widgets [--data <dir>] [--language <code>] [--seconds N]`: shows the widgets listed in
/// `widgets.json` until there are none, or the process is ended.
pub(crate) fn cmd_widgets(args: &[String]) -> Result<(), String> {
    let (mut data, mut language, mut max_seconds) = (None, None, None);
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let mut value = || rest.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--data" => data = Some(PathBuf::from(value()?)),
            "--language" => language = Some(value()?.clone()),
            "--seconds" => {
                max_seconds = Some(value()?.parse().map_err(|_| "--seconds needs a number")?);
            }
            other => return Err(format!("unknown option `{other}`")),
        }
    }
    let data = data.unwrap_or_else(|| {
        let settings = AppSettings::default_path();
        settings.parent().map(Path::to_path_buf).unwrap_or_default()
    });
    host::run(host::Options {
        paths: Paths::in_data_folder(&data),
        language: language.unwrap_or_else(sources::user_language),
        max_seconds,
    })
}

/// `render-widget <id>... --out <png> [--scale N] [--folder <dir>] [--idle]
/// [--language tr] [--set key=value]... [--on <picture>] [--bare]`: draws one widget, or several
/// side by side on a wallpaper-like background.
pub(crate) fn cmd_render_widget(args: &[String]) -> Result<(), String> {
    let mut ids = Vec::new();
    let (mut out, mut scale, mut folder, mut idle) = (None, 2.0f32, None, false);
    let (mut language, mut backdrop) = (sources::user_language(), None);
    let mut instance = Instance::default();
    let mut bare = false;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let mut value = || rest.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--out" => out = Some(PathBuf::from(value()?)),
            "--scale" => scale = value()?.parse().map_err(|_| "--scale needs a number")?,
            "--folder" => folder = Some(PathBuf::from(value()?)),
            "--idle" => idle = true,
            "--bare" => bare = true,
            "--language" => language = value()?.clone(),
            "--on" => backdrop = Some(PathBuf::from(value()?)),
            "--set" => {
                let (key, chosen) = value()?.split_once('=').ok_or("--set needs key=value")?;
                let chosen = serde_json::from_str(chosen).unwrap_or_else(|_| chosen.into());
                instance.settings.insert(key.to_string(), chosen);
            }
            _ => ids.push(arg.clone()),
        }
    }
    let out = out.ok_or("render-widget needs --out <png>")?;
    let library = Library::load(folder.as_deref().unwrap_or_else(|| Path::new("")));
    for broken in &library.broken {
        eprintln!("{}: {}", broken.id, broken.error);
    }
    if ids.is_empty() {
        ids = library.entries.keys().cloned().collect();
    }
    let mut renderer = Renderer::new().map_err(|e| e.to_string())?;
    let mut drawn = Vec::new();
    for id in &ids {
        let entry = library
            .entries
            .get(id)
            .ok_or_else(|| format!("there is no widget `{id}`"))?;
        let picture = preview::draw(
            &mut renderer,
            entry,
            &instance,
            scale.clamp(0.25, 4.0),
            idle,
            &language,
        )?;
        drawn.push(picture);
    }
    if let (true, [picture]) = (bare, drawn.as_slice()) {
        picture.save(&out).map_err(|e| e.to_string())?;
        return Ok(());
    }
    let sheet = sheet(&drawn, backdrop.as_deref())?;
    sheet.save(&out).map_err(|e| e.to_string())?;
    println!("{} widget(s) drawn to {}", drawn.len(), out.display());
    Ok(())
}

/// The pictures in rows on `backdrop`, or on a plain mid grey that flatters nothing.
fn sheet(
    pictures: &[image::RgbaImage],
    backdrop: Option<&Path>,
) -> Result<image::RgbaImage, String> {
    const MARGIN: u32 = 40;
    let widest = pictures
        .iter()
        .map(image::RgbaImage::width)
        .max()
        .unwrap_or(1);
    let limit = (widest + 2 * MARGIN).max(1900);
    let mut positions = Vec::new();
    let (mut x, mut y, mut row_height, mut used) = (MARGIN, MARGIN, 0, 0);
    for picture in pictures {
        if x > MARGIN && x + picture.width() + MARGIN > limit {
            x = MARGIN;
            y += row_height + MARGIN;
            row_height = 0;
        }
        positions.push((x, y));
        x += picture.width() + MARGIN;
        used = used.max(x);
        row_height = row_height.max(picture.height());
    }
    let (width, height) = (used, y + row_height + MARGIN);
    let mut sheet = match backdrop {
        Some(path) => {
            let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
            let photo = frame_widgets::library::decode_picture(&bytes)?;
            let photo = image::RgbaImage::from_raw(photo.width, photo.height, photo.rgba)
                .ok_or("the backdrop is damaged")?;
            let scale =
                (width as f32 / photo.width() as f32).max(height as f32 / photo.height() as f32);
            let (w, h) = (
                (photo.width() as f32 * scale).ceil() as u32,
                (photo.height() as f32 * scale).ceil() as u32,
            );
            let photo =
                image::imageops::resize(&photo, w, h, image::imageops::FilterType::Triangle);
            image::imageops::crop_imm(&photo, (w - width) / 2, (h - height) / 2, width, height)
                .to_image()
        }
        None => image::RgbaImage::from_pixel(width, height, image::Rgba([92, 96, 102, 255])),
    };
    for (picture, (x, y)) in pictures.iter().zip(positions) {
        image::imageops::overlay(&mut sheet, picture, i64::from(x), i64::from(y));
    }
    Ok(sheet)
}
