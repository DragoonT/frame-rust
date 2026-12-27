//! `{source.field:format}` bindings in the texts, colours and values of a widget.

use std::collections::BTreeSet;

use crate::format::{Kind, Paint, Widget};
use crate::value::{Value, Values};

/// The parts of a template: plain text, or a path with its format.
fn parts(template: &str) -> Vec<Result<&str, (&str, &str)>> {
    let mut parts = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}').map(|at| open + at) else {
            break;
        };
        if open > 0 {
            parts.push(Ok(&rest[..open]));
        }
        let inner = &rest[open + 1..close];
        parts.push(Err(inner.split_once(':').unwrap_or((inner, ""))));
        rest = &rest[close + 1..];
    }
    if !rest.is_empty() {
        parts.push(Ok(rest));
    }
    parts
}

/// Writes a number the way `format` asks: `0`, `0.0`, `00`, `bytes`, `rate` or `duration`.
fn number(value: f64, format: &str) -> String {
    let value = if value.is_finite() { value } else { 0.0 };
    match format {
        "bytes" | "rate" => {
            let mut amount = value.max(0.0);
            let mut unit = 0;
            while amount >= 1000.0 && unit < 4 {
                amount /= 1024.0;
                unit += 1;
            }
            let digits = usize::from(amount < 10.0 && unit > 0);
            let suffix = ["B", "KB", "MB", "GB", "TB"][unit];
            let per_second = if format == "rate" { "/s" } else { "" };
            format!("{amount:.digits$} {suffix}{per_second}")
        }
        "duration" => {
            let seconds = value.max(0.0) as u64;
            let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
            if h > 0 {
                format!("{h}:{m:02}:{s:02}")
            } else {
                format!("{m}:{s:02}")
            }
        }
        _ => {
            let (whole, decimals) = format.split_once('.').unwrap_or((format, ""));
            let width = whole.len().min(12);
            let precision = decimals.len().min(6);
            if precision > 0 {
                let total = width + precision + 1;
                format!("{value:0total$.precision$}")
            } else {
                format!("{:0width$}", value.round() as i64)
            }
        }
    }
}

fn written(path: &str, format: &str, values: &Values) -> String {
    if path == "time" {
        let pattern = if format.is_empty() { "HH:mm" } else { format };
        return values.clock.format(pattern, &values.names);
    }
    match values.get(path) {
        Some(Value::Number(n)) => number(n, format),
        Some(Value::Text(text)) => match format {
            "upper" => text.to_uppercase(),
            "lower" => text.to_lowercase(),
            _ => text,
        },
        Some(Value::Bool(flag)) => flag.to_string(),
        // Nothing yet, or no such thing: a dash reads better than the binding.
        None => "–".to_string(),
    }
}

/// `template` with every binding replaced.
#[must_use]
pub fn text(template: &str, values: &Values) -> String {
    parts(template)
        .into_iter()
        .map(|part| match part {
            Ok(plain) => plain.to_string(),
            Err((path, format)) => written(path, format, values),
        })
        .collect()
}

/// A number written out or bound, 0 when there is none.
#[must_use]
pub fn value(template: &str, values: &Values) -> f64 {
    match parts(template.trim()).as_slice() {
        [Err((path, _))] => match values.get(path) {
            Some(Value::Number(n)) if n.is_finite() => n,
            Some(Value::Bool(flag)) => f64::from(u8::from(flag)),
            Some(Value::Text(text)) => text.trim().parse().unwrap_or(0.0),
            _ => 0.0,
        },
        _ => text(template, values).trim().parse().unwrap_or(0.0),
    }
}

/// Whether a `visible` condition holds: `{path}`, or `!{path}` for its opposite.
#[must_use]
pub fn holds(condition: &str, values: &Values) -> bool {
    let condition = condition.trim();
    if let Some(rest) = condition.strip_prefix('!') {
        return !holds(rest, values);
    }
    match parts(condition).as_slice() {
        [Err((path, _))] => match values.get(path) {
            Some(Value::Bool(flag)) => flag,
            Some(Value::Number(n)) => n != 0.0,
            Some(Value::Text(text)) => !text.is_empty(),
            None => false,
        },
        _ => false,
    }
}

/// A colour as red, green, blue and opacity from 0 to 1, from `#RRGGBB`, `#RRGGBBAA` or a binding.
#[must_use]
pub fn color(template: &str, values: &Values) -> [f32; 4] {
    // A binding can stand for the whole colour or be followed by an opacity: `{settings.accent}80`.
    let written = text(template, values);
    let digits = written.trim().trim_start_matches('#');
    let byte = |at: usize| {
        digits
            .get(at..at + 2)
            .and_then(|pair| u8::from_str_radix(pair, 16).ok())
            .map(|v| f32::from(v) / 255.0)
    };
    match (byte(0), byte(2), byte(4)) {
        (Some(r), Some(g), Some(b)) => {
            // `#RRGGBBAA` with a second opacity multiplies the two.
            let first = byte(6).unwrap_or(1.0);
            let second = byte(8).unwrap_or(1.0);
            [r, g, b, first * second]
        }
        _ => [1.0, 1.0, 1.0, 1.0],
    }
}

/// The paths `widget` reads, such as `cpu.usage`, so that only those are collected.
#[must_use]
pub fn paths(widget: &Widget) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut scan = |template: &str| {
        for part in parts(template) {
            if let Err((path, _)) = part {
                found.insert(path.to_string());
            }
        }
    };
    for element in &widget.elements {
        for template in [&element.visible, &element.rotate].into_iter().flatten() {
            scan(template.trim_start_matches('!'));
        }
        let mut paints: Vec<&Paint> = Vec::new();
        match &element.kind {
            Kind::Rect { fill, stroke, .. } | Kind::Circle { fill, stroke, .. } => {
                paints.extend(fill.iter().chain(stroke));
            }
            Kind::Line { color, .. } => paints.push(color),
            Kind::Button { action, color, .. } => {
                // The buttons work only while the player is listened to.
                if action.is_media() {
                    scan("{media.present}");
                }
                paints.push(color);
            }
            Kind::Text { text, color, .. } => {
                scan(text);
                paints.push(color);
            }
            Kind::Matrix {
                text, color, off, ..
            } => {
                scan(text);
                paints.push(color);
                paints.extend(off);
            }
            Kind::Image { source, .. } => scan(source),
            Kind::Ring {
                value,
                color,
                track,
                ..
            }
            | Kind::Bar {
                value,
                color,
                track,
                ..
            } => {
                scan(value);
                paints.push(color);
                paints.extend(track);
            }
            Kind::Graph {
                source,
                color,
                fill,
                ..
            } => {
                scan(&format!("{{{source}}}"));
                paints.push(color);
                paints.extend(fill);
            }
            Kind::Spectrum { color, .. } => {
                scan("{audio.spectrum}");
                paints.push(color);
            }
            Kind::Calendar {
                color,
                muted,
                accent,
                accent_text,
                ..
            } => {
                scan("{time.day}");
                paints.extend([color, muted, accent, accent_text]);
            }
        }
        for paint in paints {
            match paint {
                Paint::Solid(color) => scan(color),
                Paint::Gradient { from, to, .. } => {
                    scan(from);
                    scan(to);
                }
            }
        }
    }
    found
}

/// The finest step of time a widget shows: a second, or else a minute.
#[must_use]
pub fn shows_seconds(widget: &Widget) -> bool {
    let templates = widget.elements.iter().flat_map(|element| {
        let text = match &element.kind {
            Kind::Text { text, .. } | Kind::Matrix { text, .. } => Some(text.as_str()),
            Kind::Ring { value, .. } | Kind::Bar { value, .. } => Some(value.as_str()),
            _ => None,
        };
        text.into_iter().chain(element.rotate.as_deref())
    });
    templates.flat_map(parts).any(|part| match part {
        Err(("time", pattern)) => pattern.contains("ss"),
        Err((path, _)) => matches!(path, "time.second" | "time.secondAngle"),
        Ok(_) => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::Clock;

    fn values() -> Values {
        let mut values = Values::default();
        values.clock = Clock {
            year: 2026,
            month: 12,
            day: 27,
            weekday: 6,
            hour: 9,
            minute: 5,
            second: 30,
        };
        values.number("cpu.usage", 7.4);
        values.number("network.down", 1_572_864.0);
        values.number("media.position", 75.0);
        values.text("media.title", "Song");
        values.flag("media.playing", false);
        values.text("settings.accent", "#ff8000");
        values
    }

    #[test]
    fn bindings_are_replaced_and_formatted() {
        let v = values();
        assert_eq!(text("{time} · {time:dddd}", &v), "09:05 · Sunday");
        assert_eq!(
            text("CPU {cpu.usage:0}%  {cpu.usage:00.0}", &v),
            "CPU 7%  07.4"
        );
        assert_eq!(text("{network.down:rate}", &v), "1.5 MB/s");
        assert_eq!(
            text("{media.position:duration} {media.title:upper}", &v),
            "1:15 SONG"
        );
        assert_eq!(text("{gpu.usage} {", &v), "– {");
    }

    #[test]
    fn values_conditions_and_colours() {
        let v = values();
        assert_eq!(value("{cpu.usage}", &v), 7.4);
        assert_eq!(value("42", &v), 42.0);
        assert!(!holds("{media.playing}", &v));
        assert!(holds("!{media.playing}", &v));
        assert!(holds("{media.title}", &v));
        assert_eq!(
            color("{settings.accent}", &v),
            [1.0, 128.0 / 255.0, 0.0, 1.0]
        );
        assert_eq!(color("{settings.accent}00", &v)[3], 0.0);
        assert_eq!(color("#000000", &v), [0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn only_what_a_widget_reads_is_listed() {
        let widget = Widget::parse(
            r##"{"name":"x","size":[10,10],"elements":[
            {"type":"text","text":"{cpu.usage}%","color":"{settings.accent}"},
            {"type":"graph","source":"memory.usage"},
            {"type":"rect","visible":"!{media.playing}"}]}"##,
        )
        .unwrap();
        let paths: Vec<String> = paths(&widget).into_iter().collect();
        assert_eq!(
            paths,
            [
                "cpu.usage",
                "media.playing",
                "memory.usage",
                "settings.accent"
            ]
        );
        assert!(!shows_seconds(&widget));
    }
}
