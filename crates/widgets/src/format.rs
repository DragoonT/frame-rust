//! The `widget.json` format. Positions and sizes are design units at 96 DPI.

use serde::{Deserialize, Serialize};

/// Largest width or height of a widget, in design units.
pub const MAX_SIZE: f32 = 2048.0;
/// Most elements one widget may have.
pub const MAX_ELEMENTS: usize = 400;

/// One widget, as written in its `widget.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Widget {
    pub name: String,
    pub description: String,
    /// Groups widgets in the gallery: `clock`, `system`, `media`, `calendar`, `weather`, ...
    pub category: String,
    pub author: String,
    /// Width and height in design units.
    pub size: [f32; 2],
    /// What the user can change, in the order the settings panel lists it.
    pub settings: Vec<Setting>,
    /// Drawn in this order, later ones on top.
    pub elements: Vec<Element>,
}

/// One entry of a widget's settings panel, read as `{settings.<key>}`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Setting {
    pub key: String,
    #[serde(default)]
    pub label: String,
    #[serde(flatten)]
    pub kind: SettingKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum SettingKind {
    Color {
        default: String,
    },
    Number {
        default: f64,
        #[serde(default)]
        min: f64,
        #[serde(default = "hundred")]
        max: f64,
        #[serde(default = "one")]
        step: f64,
    },
    Toggle {
        default: bool,
    },
    Choice {
        default: String,
        options: Vec<String>,
    },
    Text {
        default: String,
    },
    Font {
        default: String,
    },
}

fn hundred() -> f64 {
    100.0
}

fn one() -> f64 {
    1.0
}

/// One drawn thing, with its box.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Element {
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
    #[serde(default)]
    pub w: f32,
    #[serde(default)]
    pub h: f32,
    /// `{source.field}` or `!{source.field}`; drawn only while it holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<String>,
    #[serde(default = "full")]
    pub opacity: f32,
    /// Degrees clockwise about `pivot`; a number or a binding.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "text_or_number"
    )]
    pub rotate: Option<String>,
    /// Point the element turns about, in widget units. Its centre when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pivot: Option<[f32; 2]>,
    #[serde(flatten)]
    pub kind: Kind,
}

fn text_or_number<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Option<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Written {
        Text(String),
        Number(f64),
    }
    Ok(
        Option::<Written>::deserialize(from)?.map(|written| match written {
            Written::Text(text) => text,
            Written::Number(number) => number.to_string(),
        }),
    )
}

fn full() -> f32 {
    1.0
}

/// A solid colour or a linear gradient. Colours are `#RRGGBB`, `#RRGGBBAA` or a binding.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Paint {
    Solid(String),
    Gradient {
        from: String,
        to: String,
        /// Degrees: 0 runs left to right, 90 top to bottom.
        #[serde(default)]
        angle: f32,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VerticalAlign {
    Top,
    #[default]
    Middle,
    Bottom,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Weight {
    Thin,
    Light,
    #[default]
    Regular,
    Medium,
    Semibold,
    Bold,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    #[default]
    Cover,
    Contain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Icon {
    Play,
    Pause,
    /// Play or pause, following what the media player does.
    Toggle,
    Next,
    Previous,
    Left,
    Right,
}

/// What a button does. Widgets cannot run programs or open addresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    #[serde(rename = "media.previous")]
    MediaPrevious,
    #[serde(rename = "media.toggle")]
    MediaToggle,
    #[serde(rename = "media.next")]
    MediaNext,
    #[serde(rename = "calendar.previous")]
    CalendarPrevious,
    #[serde(rename = "calendar.next")]
    CalendarNext,
    #[serde(rename = "calendar.today")]
    CalendarToday,
}

impl Action {
    #[must_use]
    pub const fn is_media(self) -> bool {
        matches!(
            self,
            Self::MediaPrevious | Self::MediaToggle | Self::MediaNext
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Kind {
    Rect {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<Paint>,
        #[serde(default)]
        radius: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<Paint>,
        #[serde(default = "one_f32")]
        stroke_width: f32,
    },
    /// The circle inscribed in the box.
    Circle {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<Paint>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<Paint>,
        #[serde(default = "one_f32")]
        stroke_width: f32,
        /// Length of the dashes and of the gaps between them; a zero length gives dots.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dash: Option<[f32; 2]>,
    },
    /// From the top left of the box to the point `w`, `h` further on.
    Line {
        color: Paint,
        #[serde(default = "one_f32")]
        width: f32,
        /// Rounded ends.
        #[serde(default)]
        round: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dash: Option<[f32; 2]>,
    },
    Text {
        text: String,
        #[serde(default = "text_size")]
        size: f32,
        #[serde(default)]
        weight: Weight,
        /// A font family installed on the system; Segoe UI when empty.
        #[serde(default)]
        font: String,
        #[serde(default = "white")]
        color: Paint,
        #[serde(default)]
        align: Align,
        #[serde(default)]
        valign: VerticalAlign,
        /// Extra space between letters.
        #[serde(default)]
        spacing: f32,
        #[serde(default)]
        uppercase: bool,
        /// Break long text into lines; else it ends in an ellipsis.
        #[serde(default)]
        wrap: bool,
        /// Drawn once behind the letters, a little lower, to stand off bright wallpapers.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shadow: Option<Paint>,
    },
    /// Text drawn as a dot matrix, 5x7 dots a character, fitted into the box.
    Matrix {
        text: String,
        #[serde(default = "white")]
        color: Paint,
        /// Dots that are off, drawn when given.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        off: Option<Paint>,
        #[serde(default)]
        align: Align,
    },
    /// An image from the widget's folder, or `{media.cover}`.
    Image {
        source: String,
        #[serde(default)]
        radius: f32,
        #[serde(default)]
        fit: Fit,
    },
    /// An arc gauge.
    Ring {
        value: String,
        #[serde(default = "hundred_f32")]
        max: f32,
        #[serde(default = "ring_thickness")]
        thickness: f32,
        #[serde(default = "white")]
        color: Paint,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        track: Option<Paint>,
        /// Degrees clockwise from twelve o'clock.
        #[serde(default)]
        start: f32,
        #[serde(default = "full_circle")]
        sweep: f32,
        /// Cuts the gauge into pieces.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dash: Option<[f32; 2]>,
    },
    Bar {
        value: String,
        #[serde(default = "hundred_f32")]
        max: f32,
        #[serde(default = "white")]
        color: Paint,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        track: Option<Paint>,
        #[serde(default)]
        radius: f32,
        #[serde(default)]
        vertical: bool,
    },
    /// The recent history of a number, newest on the right.
    Graph {
        /// A source field, such as `cpu.usage`.
        source: String,
        /// The value at the top; the largest of the history when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<f32>,
        /// Without `max`, the top is never below this, so that noise does not fill the graph.
        #[serde(default)]
        floor: f32,
        #[serde(default = "white")]
        color: Paint,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<Paint>,
        #[serde(default = "line_width")]
        width: f32,
    },
    /// Bars that move with what the system plays.
    Spectrum {
        #[serde(default = "bars")]
        bars: u32,
        #[serde(default = "gap")]
        gap: f32,
        #[serde(default = "white")]
        color: Paint,
        #[serde(default)]
        radius: f32,
        /// Grow from the middle both ways.
        #[serde(default)]
        mirror: bool,
    },
    /// The days of a month.
    Calendar {
        #[serde(default = "white")]
        color: Paint,
        /// Weekday names and weekend days.
        #[serde(default = "muted")]
        muted: Paint,
        /// Behind today.
        #[serde(default = "white")]
        accent: Paint,
        /// Today's number.
        #[serde(default = "black")]
        accent_text: Paint,
        #[serde(default = "calendar_size")]
        size: f32,
        #[serde(default)]
        sunday_first: bool,
    },
    Button {
        action: Action,
        icon: Icon,
        #[serde(default = "white")]
        color: Paint,
    },
}

fn one_f32() -> f32 {
    1.0
}
fn hundred_f32() -> f32 {
    100.0
}
fn text_size() -> f32 {
    16.0
}
fn ring_thickness() -> f32 {
    6.0
}
fn full_circle() -> f32 {
    360.0
}
fn line_width() -> f32 {
    2.0
}
fn bars() -> u32 {
    32
}
fn gap() -> f32 {
    3.0
}
fn calendar_size() -> f32 {
    13.0
}
fn white() -> Paint {
    Paint::Solid("#ffffff".into())
}
fn muted() -> Paint {
    Paint::Solid("#ffffff73".into())
}
fn black() -> Paint {
    Paint::Solid("#101216".into())
}

impl Widget {
    /// Reads and checks a `widget.json`.
    ///
    /// # Errors
    /// What is wrong with it, for the person who wrote it.
    pub fn parse(json: &str) -> Result<Self, String> {
        let widget: Self = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if widget.name.trim().is_empty() {
            return Err("the widget has no name".into());
        }
        let fits = |v: f32| v.is_finite() && (1.0..=MAX_SIZE).contains(&v);
        if !widget.size.iter().all(|&v| fits(v)) {
            return Err(format!("size must be between 1 and {MAX_SIZE}"));
        }
        if widget.elements.len() > MAX_ELEMENTS {
            return Err(format!("more than {MAX_ELEMENTS} elements"));
        }
        let mut keys = std::collections::HashSet::new();
        if let Some(twice) = widget
            .settings
            .iter()
            .find(|s| !keys.insert(s.key.as_str()))
        {
            return Err(format!("the setting `{}` is there twice", twice.key));
        }
        let numbers = widget.elements.iter().flat_map(|e| [e.x, e.y, e.w, e.h]);
        if numbers
            .into_iter()
            .any(|v| !v.is_finite() || v.abs() > MAX_SIZE * 2.0)
        {
            return Err("an element is far outside the widget".into());
        }
        Ok(widget)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_widget_is_read_with_defaults_filled_in() {
        let widget = Widget::parse(
            r##"{"name":"Clock","size":[200,100],
            "settings":[{"key":"accent","type":"color","default":"#ff0000"}],
            "elements":[{"type":"text","w":200,"h":100,"text":"{time:HH:mm}"},
                        {"type":"ring","w":10,"h":10,"value":"{cpu.usage}"}]}"##,
        )
        .unwrap();
        assert_eq!(widget.settings[0].key, "accent");
        assert!(matches!(&widget.elements[0].kind, Kind::Text { size, .. } if *size == 16.0));
        assert!(
            matches!(&widget.elements[1].kind, Kind::Ring { max, sweep, .. } if *max == 100.0 && *sweep == 360.0)
        );
        assert_eq!(widget.elements[0].opacity, 1.0);
    }

    #[test]
    fn a_broken_widget_says_why() {
        for (json, word) in [
            (r#"{"size":[10,10]}"#, "name"),
            (r#"{"name":"x","size":[0,10]}"#, "size"),
            (
                r#"{"name":"x","size":[10,10],"elements":[{"type":"movie"}]}"#,
                "movie",
            ),
            (
                r#"{"name":"x","size":[10,10],"elements":[{"type":"button","action":"run","icon":"play"}]}"#,
                "run",
            ),
        ] {
            let error = Widget::parse(json).unwrap_err();
            assert!(error.contains(word), "{json}: {error}");
        }
    }
}
