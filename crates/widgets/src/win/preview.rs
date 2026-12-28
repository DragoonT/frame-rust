//! A widget drawn to a picture, with made-up data: for the gallery and for checking a widget.

use std::sync::Arc;

use super::render::{Pictures, Renderer, ViewState};
use super::surface::Surface;
use crate::backdrop::Backdrop;
use crate::config::Instance;
use crate::library::{self, Entry};
use crate::value::{Clock, HISTORY, Picture, Values};

/// Readings that show every kind of widget at its best.
#[must_use]
pub fn sample_values() -> Values {
    let mut values = Values::default();
    values.names = super::sources::names();
    values.clock = Clock {
        year: 2026,
        month: 12,
        day: 26,
        weekday: 5,
        hour: 10,
        minute: 9,
        second: 36,
    };
    for i in 0..HISTORY {
        let wave =
            |speed: f64, low: f64, range: f64| low + range * (0.5 + 0.5 * (i as f64 * speed).sin());
        values.sample("cpu.usage", wave(0.21, 12.0, 30.0));
        values.sample("memory.usage", wave(0.05, 66.0, 8.0));
        values.sample("gpu.usage", wave(0.13, 20.0, 24.0));
        values.sample("network.down", wave(0.17, 200_000.0, 4_000_000.0));
        values.sample("network.up", wave(0.29, 40_000.0, 600_000.0));
    }
    values.number("memory.used", 12.6e9);
    values.number("memory.total", 17.1e9);
    values.number("disk.usage", 58.0);
    values.number("disk.used", 540e9);
    values.number("disk.total", 930e9);
    values.number("disk.free", 390e9);
    values.number("battery.level", 82.0);
    values.flag("battery.charging", true);
    values.flag("battery.present", true);
    values.number("system.uptime", 3.0 * 3600.0 + 42.0 * 60.0);
    values.text("system.user", "frame");
    values.text("system.computer", "desktop");
    values.text("media.title", "Midnight City");
    values.text("media.artist", "M83");
    values.text("media.album", "Hurry Up, We're Dreaming");
    values.flag("media.playing", true);
    values.flag("media.present", true);
    values.number("media.position", 97.0);
    values.number("media.duration", 243.0);
    values.number("media.progress", 40.0);
    values.cover = Some(Arc::new(cover()));
    values.spectrum = (0..64)
        .map(|i| {
            let i = i as f32;
            (0.85 - i / 110.0) * (0.55 + 0.45 * (i * 0.55).sin().abs())
        })
        .collect();
    values.number("audio.left", 62.0);
    values.number("audio.right", 48.0);
    values.number("audio.level", 55.0);
    values
}

/// The weather of the same moment, in the units and words asked for.
fn sample_weather(values: &mut Values, city: &str, imperial: bool) {
    let reading = super::weather::Reading {
        city: city.to_string(),
        temperature: 7.0,
        feels: 4.0,
        humidity: 71.0,
        wind: 14.0,
        uv: 2.0,
        code: 2,
        is_day: true,
        high: 11.0,
        low: 3.0,
        sunrise: 8 * 60 + 21,
        sunset: 17 * 60 + 40,
        days: vec![
            (2, 11.0, 3.0),
            (61, 9.0, 5.0),
            (3, 8.0, 2.0),
            (71, 2.0, -3.0),
            (0, 4.0, -4.0),
            (1, 7.0, 0.0),
        ],
    };
    super::weather::write(Some(&reading), imperial, values);
}

/// The same moment with nothing playing, no weather yet and no battery: how a widget looks
/// when there is nothing to show.
fn quiet(values: &mut Values) {
    values.flag("media.present", false);
    values.flag("media.playing", false);
    for key in ["media.title", "media.artist", "media.album"] {
        values.text(key, "");
    }
    for key in ["media.position", "media.duration", "media.progress"] {
        values.number(key, 0.0);
    }
    values.cover = None;
    values.spectrum = vec![0.0; 64];
    for key in ["audio.left", "audio.right", "audio.level"] {
        values.number(key, 0.0);
    }
    values.flag("battery.present", false);
    // A desktop PC: no battery, and on mains power.
    values.flag("battery.charging", true);
    values.number("battery.level", 0.0);
    values.forget("weather.");
}

/// A plain cover to stand for a song's.
fn cover() -> Picture {
    let side = 96u32;
    let mut rgba = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let (fx, fy) = (x as f32 / side as f32, y as f32 / side as f32);
            let glow = 1.0 - ((fx - 0.65).hypot(fy - 0.35) * 1.6).min(1.0);
            rgba.extend_from_slice(&[
                (40.0 + 190.0 * glow) as u8,
                (30.0 + 60.0 * fy) as u8,
                (90.0 + 120.0 * (1.0 - fx)) as u8,
                255,
            ]);
        }
    }
    Picture {
        width: side,
        height: side,
        rgba,
    }
}

/// The pictures a widget names, read from its folder.
#[must_use]
pub fn pictures(entry: &Entry) -> Pictures {
    let Some(folder) = &entry.folder else {
        return Pictures::new();
    };
    entry
        .widget
        .elements
        .iter()
        .filter_map(|element| match &element.kind {
            crate::format::Kind::Image { source, .. } if !source.starts_with('{') => Some(source),
            _ => None,
        })
        .filter_map(|source| match library::picture(folder, source) {
            Ok(picture) => Some((source.clone(), Arc::new(picture))),
            Err(err) => {
                tracing::warn!("{}: {err}", entry.id);
                None
            }
        })
        .collect()
}

/// Draws `entry` at `scale`, with `settings` of `instance` and the sample readings, in front of
/// `backdrop` when it has glass.
///
/// # Errors
/// When Direct2D cannot draw it.
pub fn draw(
    renderer: &mut Renderer,
    entry: &Entry,
    instance: &Instance,
    scale: f32,
    idle: bool,
    language: &str,
    backdrop: Option<Backdrop>,
) -> Result<image::RgbaImage, String> {
    let [width, height] = entry.widget.size;
    let surface = Surface::new(
        (width * scale).ceil() as u32,
        (height * scale).ceil() as u32,
    )
    .map_err(|e| e.to_string())?;
    let mut values = sample_values();
    values.backdrop = backdrop;
    values.language = language.to_string();
    instance.apply_settings(&entry.widget, &mut values);
    super::sources::set_cities(&entry.widget, &mut values);
    let text = |values: &Values, key: &str| match values.get(key) {
        Some(crate::value::Value::Text(text)) => text,
        _ => String::new(),
    };
    let city = text(&values, "settings.city");
    let imperial = text(&values, "settings.units") == "imperial";
    let city = if city.is_empty() { "Istanbul" } else { &city };
    sample_weather(&mut values, city, imperial);
    renderer
        .type_
        .use_folder(entry.folder.as_deref(), &entry.widget.fonts);
    if idle {
        quiet(&mut values);
    }
    values.show_month(0);
    let target = match values.get("settings.date") {
        Some(crate::value::Value::Text(text)) => text,
        _ => String::new(),
    };
    values.count_down(&target);
    renderer
        .draw(
            &surface,
            &entry.widget,
            &values,
            &pictures(entry),
            scale,
            ViewState::default(),
        )
        .map_err(|e| e.to_string())?;
    let mut rgba = surface.pixels().to_vec();
    // Back from premultiplied BGRA to the straight RGBA that PNG keeps.
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let [b, g, r, a] = *pixel;
        let straight = |v: u8| {
            if a == 0 {
                0
            } else {
                ((u32::from(v) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8
            }
        };
        *pixel = [straight(r), straight(g), straight(b), a];
    }
    image::RgbaImage::from_raw(surface.width(), surface.height(), rgba)
        .ok_or_else(|| "picture of the wrong size".to_string())
}
