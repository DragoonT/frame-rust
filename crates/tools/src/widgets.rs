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

/// `render-widget <id>... --out <png> [--scale N] [--folder <dir>] [--idle]`: draws one widget, or several
/// side by side on a wallpaper-like background.
pub(crate) fn cmd_render_widget(args: &[String]) -> Result<(), String> {
    let mut ids = Vec::new();
    let (mut out, mut scale, mut folder, mut idle) = (None, 2.0f32, None, false);
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let mut value = || rest.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--out" => out = Some(PathBuf::from(value()?)),
            "--scale" => scale = value()?.parse().map_err(|_| "--scale needs a number")?,
            "--folder" => folder = Some(PathBuf::from(value()?)),
            "--idle" => idle = true,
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
            &Instance::default(),
            scale.clamp(0.25, 4.0),
            idle,
        )?;
        drawn.push(picture);
    }
    let sheet = sheet(&drawn);
    sheet.save(&out).map_err(|e| e.to_string())?;
    println!("{} widget(s) drawn to {}", drawn.len(), out.display());
    Ok(())
}

/// The pictures in rows on a dim gradient, so that translucent cards can be judged.
fn sheet(pictures: &[image::RgbaImage]) -> image::RgbaImage {
    const MARGIN: u32 = 24;
    let width = pictures
        .iter()
        .map(image::RgbaImage::width)
        .max()
        .unwrap_or(1);
    let row_width = (width + MARGIN) * (pictures.len().min(3) as u32) + MARGIN;
    let mut positions = Vec::new();
    let (mut x, mut y, mut row_height) = (MARGIN, MARGIN, 0);
    for picture in pictures {
        if x + picture.width() + MARGIN > row_width.max(width + 2 * MARGIN) {
            x = MARGIN;
            y += row_height + MARGIN;
            row_height = 0;
        }
        positions.push((x, y));
        x += picture.width() + MARGIN;
        row_height = row_height.max(picture.height());
    }
    let size = (row_width.max(width + 2 * MARGIN), y + row_height + MARGIN);
    let mut sheet = image::RgbaImage::from_fn(size.0, size.1, |px, py| {
        let (fx, fy) = (px as f32 / size.0 as f32, py as f32 / size.1 as f32);
        image::Rgba([
            (34.0 + 50.0 * fx) as u8,
            (44.0 + 30.0 * fy) as u8,
            (66.0 + 60.0 * (1.0 - fx)) as u8,
            255,
        ])
    });
    for (picture, (x, y)) in pictures.iter().zip(positions) {
        image::imageops::overlay(&mut sheet, picture, i64::from(x), i64::from(y));
    }
    sheet
}
