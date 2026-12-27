//! Draws a widget with Direct2D and DirectWrite, in software: no GPU device is created.

use std::collections::HashMap;
use std::sync::Arc;

use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Globalization::{LCMAP_LINGUISTIC_CASING, LCMAP_UPPERCASE, LCMapStringEx};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::{Interface, PCWSTR, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

use super::glyphs;
use super::surface::Surface;
use crate::bind;
use crate::format::{Align, Element, Fit, Icon, Kind, Paint, VerticalAlign, Weight, Widget};
use crate::value::{Picture, Values, days_in_month, weekday_of};

/// What is drawn that is not part of the widget or its data.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ViewState {
    /// Months the calendar is turned away from today's.
    pub month_offset: i32,
    /// Element under the pointer, drawn highlighted when it is a button.
    pub hovered: Option<usize>,
}

/// Pictures a widget's `image` elements name, ready to draw.
pub type Pictures = HashMap<String, Arc<Picture>>;

pub struct Renderer {
    factory: ID2D1Factory,
    write: IDWriteFactory,
    target: ID2D1DCRenderTarget,
    bitmaps: HashMap<usize, (Arc<Picture>, ID2D1Bitmap)>,
}

fn point(x: f32, y: f32) -> Vector2 {
    Vector2 { x, y }
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

fn rounded(area: D2D_RECT_F, radius: f32) -> D2D1_ROUNDED_RECT {
    let radius = radius
        .min((area.right - area.left) / 2.0)
        .min((area.bottom - area.top) / 2.0)
        .max(0.0);
    D2D1_ROUNDED_RECT {
        rect: area,
        radiusX: radius,
        radiusY: radius,
    }
}

/// Upper case by the rules of the user's language, so that Turkish `i` becomes `İ`.
fn uppercase(text: &str) -> String {
    let wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() {
        return String::new();
    }
    let flags = LCMAP_UPPERCASE | LCMAP_LINGUISTIC_CASING;
    let mut out = vec![0u16; wide.len() * 2];
    // SAFETY: both buffers are given with their lengths; a null locale name is the user's.
    let written = unsafe {
        LCMapStringEx(
            PCWSTR::null(),
            flags,
            &wide,
            Some(&mut out),
            None,
            None,
            LPARAM(0),
        )
    };
    if written <= 0 {
        return text.to_uppercase();
    }
    String::from_utf16_lossy(&out[..written as usize])
}

impl Renderer {
    /// # Errors
    /// When Direct2D or DirectWrite cannot be started.
    pub fn new() -> Result<Self> {
        // SAFETY: plain factory creation; the render target draws into DCs bound before use.
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let properties = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                ..Default::default()
            };
            let target = factory.CreateDCRenderTarget(&properties)?;
            Ok(Self {
                factory,
                write,
                target,
                bitmaps: HashMap::new(),
            })
        }
    }

    /// Draws `widget` into `surface`, which is `scale` pixels per design unit.
    ///
    /// # Errors
    /// When Direct2D fails; the caller draws again with a new `Renderer`.
    pub fn draw(
        &mut self,
        surface: &Surface,
        widget: &Widget,
        values: &Values,
        pictures: &Pictures,
        scale: f32,
        state: ViewState,
    ) -> Result<()> {
        let area = RECT {
            left: 0,
            top: 0,
            right: surface.width() as i32,
            bottom: surface.height() as i32,
        };
        // SAFETY: the surface's DC outlives the drawing, which ends with `EndDraw` below.
        unsafe {
            self.target.BindDC(surface.dc(), &area)?;
            self.target.SetDpi(96.0 * scale, 96.0 * scale);
            self.target.BeginDraw();
            self.target
                .SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.target.Clear(Some(&D2D1_COLOR_F::default()));
        }
        for (index, element) in widget.elements.iter().enumerate() {
            if let Some(condition) = &element.visible
                && !bind::holds(condition, values)
            {
                continue;
            }
            self.place(element, values);
            let hovered = state.hovered == Some(index);
            if let Err(err) = self.element(element, values, pictures, state, hovered) {
                tracing::debug!("widget element {index} was not drawn: {err}");
            }
        }
        // SAFETY: ends the drawing begun above.
        unsafe {
            self.target.SetTransform(&Matrix3x2::identity());
            let ended = self.target.EndDraw(None, None);
            if ended.is_err() {
                self.bitmaps.clear();
            }
            ended
        }
    }

    /// Turns the target for a rotated element.
    fn place(&self, element: &Element, values: &Values) {
        let transform = match &element.rotate {
            Some(angle) => {
                let [px, py] = element
                    .pivot
                    .unwrap_or([element.x + element.w / 2.0, element.y + element.h / 2.0]);
                Matrix3x2::rotation_around(bind::value(angle, values) as f32, point(px, py))
            }
            None => Matrix3x2::identity(),
        };
        // SAFETY: a plain state change between BeginDraw and EndDraw.
        unsafe { self.target.SetTransform(&transform) };
    }

    fn color(&self, paint: &str, values: &Values, opacity: f32) -> D2D1_COLOR_F {
        let [r, g, b, a] = bind::color(paint, values);
        D2D1_COLOR_F {
            r,
            g,
            b,
            a: a * opacity.clamp(0.0, 1.0),
        }
    }

    fn solid(&self, color: D2D1_COLOR_F) -> Result<ID2D1Brush> {
        // SAFETY: creating a brush on the render target.
        unsafe { self.target.CreateSolidColorBrush(&color, None)?.cast() }
    }

    /// A brush of `paint` over `area`.
    fn brush(
        &self,
        paint: &Paint,
        area: D2D_RECT_F,
        values: &Values,
        opacity: f32,
    ) -> Result<ID2D1Brush> {
        match paint {
            Paint::Solid(color) => self.solid(self.color(color, values, opacity)),
            Paint::Gradient { from, to, angle } => {
                let stops = [
                    D2D1_GRADIENT_STOP {
                        position: 0.0,
                        color: self.color(from, values, opacity),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.0,
                        color: self.color(to, values, opacity),
                    },
                ];
                // The line of the gradient runs through the middle, long enough to reach the
                // corners.
                let (sin, cos) = angle.to_radians().sin_cos();
                let (w, h) = (area.right - area.left, area.bottom - area.top);
                let half = (w * cos.abs() + h * sin.abs()) / 2.0;
                let (cx, cy) = (area.left + w / 2.0, area.top + h / 2.0);
                let properties = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: point(cx - cos * half, cy - sin * half),
                    endPoint: point(cx + cos * half, cy + sin * half),
                };
                // SAFETY: creating a gradient on the render target from two stops.
                unsafe {
                    let collection = self.target.CreateGradientStopCollection(
                        &stops,
                        D2D1_GAMMA_2_2,
                        D2D1_EXTEND_MODE_CLAMP,
                    )?;
                    self.target
                        .CreateLinearGradientBrush(&properties, None, &collection)?
                        .cast()
                }
            }
        }
    }

    /// A stroke with rounded ends.
    fn round_stroke(&self) -> Result<ID2D1StrokeStyle> {
        let properties = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 1.0,
            ..Default::default()
        };
        // SAFETY: creating a stroke style on the factory.
        unsafe { self.factory.CreateStrokeStyle(&properties, None) }
    }

    /// A stroke of `width` broken into dashes and gaps of the given lengths, with round ends.
    fn dashed(&self, width: f32, [on, off]: [f32; 2]) -> Result<ID2D1StrokeStyle> {
        let properties = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 1.0,
            dashStyle: D2D1_DASH_STYLE_CUSTOM,
            ..Default::default()
        };
        // Direct2D counts dashes in stroke widths.
        let width = width.max(0.1);
        let dashes = [on.max(0.0) / width, off.max(0.1) / width];
        // SAFETY: creating a stroke style on the factory; the dashes are read during the call.
        unsafe { self.factory.CreateStrokeStyle(&properties, Some(&dashes)) }
    }

    /// A path through `points`, closed and filled or open.
    fn path(&self, points: &[Vector2], closed: bool) -> Result<ID2D1PathGeometry> {
        // SAFETY: the sink is filled and closed before the geometry is used.
        unsafe {
            let geometry = self.factory.CreatePathGeometry()?;
            let sink = geometry.Open()?;
            if let Some((first, rest)) = points.split_first() {
                let begin = if closed {
                    D2D1_FIGURE_BEGIN_FILLED
                } else {
                    D2D1_FIGURE_BEGIN_HOLLOW
                };
                sink.BeginFigure(*first, begin);
                for p in rest {
                    sink.AddLine(*p);
                }
                sink.EndFigure(if closed {
                    D2D1_FIGURE_END_CLOSED
                } else {
                    D2D1_FIGURE_END_OPEN
                });
            }
            sink.Close()?;
            Ok(geometry)
        }
    }

    /// An arc from `start` over `sweep` degrees clockwise from twelve o'clock.
    fn arc(
        &self,
        center: Vector2,
        radius: f32,
        start: f32,
        sweep: f32,
    ) -> Result<ID2D1PathGeometry> {
        let at = |degrees: f32| {
            let (sin, cos) = degrees.to_radians().sin_cos();
            point(center.x + radius * sin, center.y - radius * cos)
        };
        // SAFETY: as in `path`.
        unsafe {
            let geometry = self.factory.CreatePathGeometry()?;
            let sink = geometry.Open()?;
            sink.BeginFigure(at(start), D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: at(start + sweep),
                size: D2D_SIZE_F {
                    width: radius,
                    height: radius,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if sweep > 180.0 {
                    D2D1_ARC_SIZE_LARGE
                } else {
                    D2D1_ARC_SIZE_SMALL
                },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            Ok(geometry)
        }
    }

    fn element(
        &mut self,
        element: &Element,
        values: &Values,
        pictures: &Pictures,
        state: ViewState,
        hovered: bool,
    ) -> Result<()> {
        let Element {
            x,
            y,
            w,
            h,
            opacity,
            ..
        } = *element;
        let area = rect(x, y, w, h);
        let center = point(x + w / 2.0, y + h / 2.0);
        match &element.kind {
            Kind::Rect {
                fill,
                radius,
                stroke,
                stroke_width,
            } => {
                let shape = rounded(area, *radius);
                if let Some(fill) = fill {
                    let brush = self.brush(fill, area, values, opacity)?;
                    // SAFETY: drawing on the bound target.
                    unsafe { self.target.FillRoundedRectangle(&shape, &brush) };
                }
                if let Some(stroke) = stroke {
                    let brush = self.brush(stroke, area, values, opacity)?;
                    // Inside the box, so that a border is not cut off at the widget's edge.
                    let half = stroke_width / 2.0;
                    let inner = rect(x + half, y + half, w - stroke_width, h - stroke_width);
                    // SAFETY: drawing on the bound target.
                    unsafe {
                        self.target.DrawRoundedRectangle(
                            &rounded(inner, radius - half),
                            &brush,
                            *stroke_width,
                            None,
                        );
                    }
                }
            }
            Kind::Circle {
                fill,
                stroke,
                stroke_width,
                dash,
            } => {
                let radius = w.min(h) / 2.0;
                if let Some(fill) = fill {
                    let brush = self.brush(fill, area, values, opacity)?;
                    let shape = D2D1_ELLIPSE {
                        point: center,
                        radiusX: radius,
                        radiusY: radius,
                    };
                    // SAFETY: drawing on the bound target.
                    unsafe { self.target.FillEllipse(&shape, &brush) };
                }
                if let Some(stroke) = stroke {
                    let brush = self.brush(stroke, area, values, opacity)?;
                    let inner = radius - stroke_width / 2.0;
                    let shape = D2D1_ELLIPSE {
                        point: center,
                        radiusX: inner,
                        radiusY: inner,
                    };
                    let style = dash.map(|d| self.dashed(*stroke_width, d)).transpose()?;
                    // SAFETY: drawing on the bound target.
                    unsafe {
                        self.target
                            .DrawEllipse(&shape, &brush, *stroke_width, style.as_ref());
                    };
                }
            }
            Kind::Line {
                color,
                width,
                round,
                dash,
            } => {
                let brush = self.brush(color, area, values, opacity)?;
                let style = match dash {
                    Some(dash) => Some(self.dashed(*width, *dash)?),
                    None if *round => Some(self.round_stroke()?),
                    None => None,
                };
                // SAFETY: drawing on the bound target.
                unsafe {
                    self.target.DrawLine(
                        point(x, y),
                        point(x + w, y + h),
                        &brush,
                        *width,
                        style.as_ref(),
                    );
                }
            }
            Kind::Text {
                text,
                size,
                weight,
                font,
                color,
                align,
                valign,
                spacing,
                uppercase: upper,
                wrap,
                shadow,
            } => {
                let content = if *upper {
                    bind::capitals(text, values, uppercase)
                } else {
                    bind::text(text, values)
                };
                let brush = self.brush(color, area, values, opacity)?;
                let font = bind::text(font, values);
                let layout = self.layout(
                    &content, &font, *size, *weight, w, h, *align, *valign, *wrap,
                )?;
                if *spacing != 0.0 {
                    // Between the letters only: after the last one it would push centred and
                    // right-aligned text off its place.
                    let last = content.chars().next_back().map_or(0, char::len_utf16);
                    let range = DWRITE_TEXT_RANGE {
                        startPosition: 0,
                        length: (content.encode_utf16().count() - last) as u32,
                    };
                    // SAFETY: spacing the layout just made over its whole text.
                    unsafe {
                        layout
                            .cast::<IDWriteTextLayout1>()?
                            .SetCharacterSpacing(0.0, *spacing, 0.0, range)?;
                    }
                }
                if let Some(shadow) = shadow {
                    let shade = self.brush(shadow, area, values, opacity)?;
                    let drop = (*size / 20.0).clamp(1.0, 3.0);
                    // SAFETY: drawing on the bound target.
                    unsafe {
                        self.target.DrawTextLayout(
                            point(x + drop * 0.5, y + drop),
                            &layout,
                            &shade,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        );
                    }
                }
                // SAFETY: drawing on the bound target.
                unsafe {
                    self.target.DrawTextLayout(
                        point(x, y),
                        &layout,
                        &brush,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                }
            }
            Kind::Matrix {
                text,
                color,
                off,
                align,
            } => {
                let content = bind::text(text, values);
                self.matrix(&content, area, color, off.as_ref(), *align, values, opacity)?;
            }
            Kind::Image {
                source,
                radius,
                fit,
            } => {
                let picture = if source.trim() == "{media.cover}" {
                    values.cover.clone()
                } else {
                    pictures.get(source).cloned()
                };
                if let Some(picture) = picture {
                    self.image(&picture, area, *radius, *fit, opacity)?;
                }
            }
            Kind::Ring {
                value,
                max,
                thickness,
                color,
                track,
                start,
                sweep,
                dash,
            } => {
                let radius = (w.min(h) - thickness) / 2.0;
                if radius <= 0.0 {
                    return Ok(());
                }
                let share =
                    (bind::value(value, values) as f32 / max.max(f32::EPSILON)).clamp(0.0, 1.0);
                let sweep = sweep.clamp(0.0, 360.0);
                let style = match dash {
                    Some(dash) => self.dashed(*thickness, *dash)?,
                    None => self.round_stroke()?,
                };
                let part = |paint: &Paint, degrees: f32| -> Result<()> {
                    if degrees <= 0.01 {
                        return Ok(());
                    }
                    let brush = self.brush(paint, area, values, opacity)?;
                    if degrees >= 359.9 {
                        let shape = D2D1_ELLIPSE {
                            point: center,
                            radiusX: radius,
                            radiusY: radius,
                        };
                        // SAFETY: drawing on the bound target.
                        unsafe {
                            self.target.DrawEllipse(
                                &shape,
                                &brush,
                                *thickness,
                                dash.is_some().then_some(&style),
                            );
                        };
                    } else {
                        let arc = self.arc(center, radius, *start, degrees)?;
                        // SAFETY: drawing on the bound target.
                        unsafe { self.target.DrawGeometry(&arc, &brush, *thickness, &style) };
                    }
                    Ok(())
                };
                if let Some(track) = track {
                    part(track, sweep)?;
                }
                part(color, sweep * share)?;
            }
            Kind::Bar {
                value,
                max,
                color,
                track,
                radius,
                vertical,
            } => {
                let share =
                    (bind::value(value, values) as f32 / max.max(f32::EPSILON)).clamp(0.0, 1.0);
                if let Some(track) = track {
                    let brush = self.brush(track, area, values, opacity)?;
                    // SAFETY: drawing on the bound target.
                    unsafe {
                        self.target
                            .FillRoundedRectangle(&rounded(area, *radius), &brush)
                    };
                }
                if share > 0.0 {
                    let filled = if *vertical {
                        rect(x, y + h * (1.0 - share), w, h * share)
                    } else {
                        rect(x, y, w * share, h)
                    };
                    // The gradient spans the whole bar, not only the filled part.
                    let brush = self.brush(color, area, values, opacity)?;
                    // SAFETY: drawing on the bound target.
                    unsafe {
                        self.target
                            .FillRoundedRectangle(&rounded(filled, *radius), &brush)
                    };
                }
            }
            Kind::Graph {
                source,
                max,
                floor,
                color,
                fill,
                width,
            } => {
                let Some(history) = values.history(source) else {
                    return Ok(());
                };
                if history.len() < 2 {
                    return Ok(());
                }
                let top = max
                    .unwrap_or_else(|| history.iter().copied().fold(*floor, f32::max))
                    .max(1.0);
                // A short history starts at the right and grows leftwards.
                let step = w / (crate::value::HISTORY - 1) as f32;
                let first = x + w - step * (history.len() - 1) as f32;
                let mut points: Vec<Vector2> = history
                    .iter()
                    .enumerate()
                    .map(|(i, v)| {
                        let share = (v / top).clamp(0.0, 1.0);
                        point(
                            first + step * i as f32,
                            y + h - share * (h - width) - width / 2.0,
                        )
                    })
                    .collect();
                if let Some(fill) = fill {
                    let mut closed = points.clone();
                    closed.push(point(x + w, y + h));
                    closed.push(point(first, y + h));
                    let brush = self.brush(fill, area, values, opacity)?;
                    let shape = self.path(&closed, true)?;
                    // SAFETY: drawing on the bound target.
                    unsafe { self.target.FillGeometry(&shape, &brush, None) };
                }
                let line = self.path(&std::mem::take(&mut points), false)?;
                let brush = self.brush(color, area, values, opacity)?;
                let style = self.round_stroke()?;
                // SAFETY: drawing on the bound target.
                unsafe { self.target.DrawGeometry(&line, &brush, *width, &style) };
            }
            Kind::Spectrum {
                bars,
                gap,
                color,
                radius,
                mirror,
            } => {
                let bars = (*bars).clamp(1, 128) as usize;
                let width = (w - gap * (bars - 1) as f32) / bars as f32;
                if width <= 0.0 {
                    return Ok(());
                }
                let brush = self.brush(color, area, values, opacity)?;
                let bands = &values.spectrum;
                for bar in 0..bars {
                    let from = bar * bands.len() / bars;
                    let to = ((bar + 1) * bands.len() / bars)
                        .max(from + 1)
                        .min(bands.len());
                    let loudness = bands.get(from..to).map_or(0.0, |part| {
                        part.iter().sum::<f32>() / part.len().max(1) as f32
                    });
                    // A silent bar stays a dot, so that the widget does not vanish.
                    let height = (loudness.clamp(0.0, 1.0) * h).max(width.min(3.0));
                    let left = x + bar as f32 * (width + gap);
                    let top = if *mirror {
                        center.y - height / 2.0
                    } else {
                        y + h - height
                    };
                    let shape = rounded(rect(left, top, width, height), *radius);
                    // SAFETY: drawing on the bound target.
                    unsafe { self.target.FillRoundedRectangle(&shape, &brush) };
                }
            }
            Kind::Calendar {
                color,
                muted,
                accent,
                accent_text,
                size,
                sunday_first,
            } => {
                self.calendar(
                    element,
                    values,
                    [color, muted, accent, accent_text],
                    *size,
                    *sunday_first,
                    state,
                )?;
            }
            Kind::Button { icon, color, .. } => {
                let playing = bind::holds("{media.playing}", values);
                if hovered {
                    let shade = self.solid(D2D1_COLOR_F {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 0.12,
                    })?;
                    let radius = w.min(h) / 2.0;
                    let shape = D2D1_ELLIPSE {
                        point: center,
                        radiusX: radius,
                        radiusY: radius,
                    };
                    // SAFETY: drawing on the bound target.
                    unsafe { self.target.FillEllipse(&shape, &shade) };
                }
                let brush = self.brush(color, area, values, opacity)?;
                self.icon(*icon, center, w.min(h) * 0.22, playing, &brush)?;
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn layout(
        &self,
        text: &str,
        font: &str,
        size: f32,
        weight: Weight,
        width: f32,
        height: f32,
        align: Align,
        valign: VerticalAlign,
        wrap: bool,
    ) -> Result<IDWriteTextLayout> {
        let family: Vec<u16> = if font.trim().is_empty() {
            "Segoe UI"
        } else {
            font.trim()
        }
        .encode_utf16()
        .chain(Some(0))
        .collect();
        let weight = match weight {
            Weight::Thin => DWRITE_FONT_WEIGHT_THIN,
            Weight::Light => DWRITE_FONT_WEIGHT_LIGHT,
            Weight::Regular => DWRITE_FONT_WEIGHT_REGULAR,
            Weight::Medium => DWRITE_FONT_WEIGHT_MEDIUM,
            Weight::Semibold => DWRITE_FONT_WEIGHT_SEMI_BOLD,
            Weight::Bold => DWRITE_FONT_WEIGHT_BOLD,
        };
        let content: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: the strings are nul-terminated or passed with their length, and live over the
        // calls.
        unsafe {
            let format = self.write.CreateTextFormat(
                PCWSTR(family.as_ptr()),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size.clamp(1.0, 1000.0),
                w!(""),
            )?;
            format.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            format.SetParagraphAlignment(match valign {
                VerticalAlign::Top => DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                VerticalAlign::Middle => DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                VerticalAlign::Bottom => DWRITE_PARAGRAPH_ALIGNMENT_FAR,
            })?;
            if !wrap {
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let trimming = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    ..Default::default()
                };
                let sign = self.write.CreateEllipsisTrimmingSign(&format)?;
                format.SetTrimming(&trimming, &sign)?;
            }
            self.write
                .CreateTextLayout(&content, &format, width.max(0.0), height.max(0.0))
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn matrix(
        &self,
        text: &str,
        area: D2D_RECT_F,
        color: &Paint,
        off: Option<&Paint>,
        align: Align,
        values: &Values,
        opacity: f32,
    ) -> Result<()> {
        // The dots that are lit and those that are off, by column and row.
        let (dots, columns, rows) = glyphs::dots(text);
        if columns == 0 {
            return Ok(());
        }
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        let columns = columns as f32;
        let step = (width / columns).min(height / rows as f32);
        let left = match align {
            Align::Left => area.left,
            Align::Center => area.left + (width - step * columns) / 2.0,
            Align::Right => area.right - step * columns,
        };
        let top = area.top + (height - step * rows as f32) / 2.0;
        let on = self.brush(color, area, values, opacity)?;
        let off = off
            .map(|paint| self.brush(paint, area, values, opacity))
            .transpose()?;
        for (column, row, lit) in dots {
            let brush = match (&off, lit) {
                (_, true) => &on,
                (Some(off), false) => off,
                (None, false) => continue,
            };
            let dot = D2D1_ELLIPSE {
                point: point(
                    left + column as f32 * step + step / 2.0,
                    top + row as f32 * step + step / 2.0,
                ),
                radiusX: step * 0.4,
                radiusY: step * 0.4,
            };
            // SAFETY: drawing on the bound target.
            unsafe { self.target.FillEllipse(&dot, brush) };
        }
        Ok(())
    }

    fn bitmap(&mut self, picture: &Arc<Picture>) -> Result<ID2D1Bitmap> {
        let key = Arc::as_ptr(picture) as usize;
        if let Some((_, bitmap)) = self.bitmaps.get(&key) {
            return Ok(bitmap.clone());
        }
        // Direct2D wants premultiplied BGRA.
        let mut pixels = picture.rgba.clone();
        for pixel in pixels.as_chunks_mut::<4>().0 {
            let alpha = u16::from(pixel[3]);
            let mix = |v: u8| ((u16::from(v) * alpha + 127) / 255) as u8;
            *pixel = [mix(pixel[2]), mix(pixel[1]), mix(pixel[0]), pixel[3]];
        }
        let size = D2D_SIZE_U {
            width: picture.width,
            height: picture.height,
        };
        let properties = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        // SAFETY: `pixels` holds `height` rows of `width * 4` bytes, copied during the call.
        let bitmap = unsafe {
            self.target.CreateBitmap(
                size,
                Some(pixels.as_ptr().cast()),
                picture.width * 4,
                &properties,
            )?
        };
        // Covers change with songs; a handful is all a widget shows at once.
        if self.bitmaps.len() >= 16 {
            self.bitmaps.clear();
        }
        self.bitmaps
            .insert(key, (Arc::clone(picture), bitmap.clone()));
        Ok(bitmap)
    }

    fn image(
        &mut self,
        picture: &Arc<Picture>,
        area: D2D_RECT_F,
        radius: f32,
        fit: Fit,
        opacity: f32,
    ) -> Result<()> {
        let bitmap = self.bitmap(picture)?;
        let (w, h) = (area.right - area.left, area.bottom - area.top);
        let (pw, ph) = (picture.width.max(1) as f32, picture.height.max(1) as f32);
        let scale = match fit {
            Fit::Cover => (w / pw).max(h / ph),
            Fit::Contain => (w / pw).min(h / ph),
        };
        let (dw, dh) = (pw * scale, ph * scale);
        let (left, top) = (area.left + (w - dw) / 2.0, area.top + (h - dh) / 2.0);
        let shown = match fit {
            Fit::Cover => area,
            Fit::Contain => rect(left, top, dw, dh),
        };
        // A bitmap brush, so that the corners can be rounded.
        // SAFETY: creating a brush of the bitmap and filling with it on the bound target.
        unsafe {
            let brush = self.target.CreateBitmapBrush(&bitmap, None, None)?;
            brush.SetTransform(
                &(Matrix3x2::scale(scale, scale) * Matrix3x2::translation(left, top)),
            );
            brush.SetOpacity(opacity.clamp(0.0, 1.0));
            self.target
                .FillRoundedRectangle(&rounded(shown, radius), &brush);
        }
        Ok(())
    }

    fn calendar(
        &self,
        element: &Element,
        values: &Values,
        [color, muted, accent, accent_text]: [&Paint; 4],
        size: f32,
        sunday_first: bool,
        state: ViewState,
    ) -> Result<()> {
        let Element {
            x,
            y,
            w,
            h,
            opacity,
            ..
        } = *element;
        let area = rect(x, y, w, h);
        let months = i32::from(values.clock.year) * 12 + i32::from(values.clock.month) - 1
            + state.month_offset;
        let (year, month) = (months.div_euclid(12), months.rem_euclid(12) as u32 + 1);
        let shift = u32::from(sunday_first);
        let first = (weekday_of(year, month, 1) + shift) % 7;
        let days = days_in_month(year, month);
        let (column, row) = (w / 7.0, h / 7.0);
        let brushes = [
            self.brush(color, area, values, opacity)?,
            self.brush(muted, area, values, opacity)?,
            self.brush(accent, area, values, opacity)?,
            self.brush(accent_text, area, values, opacity)?,
        ];
        let cell = |text: &str, c: u32, r: u32, weight: Weight, brush: &ID2D1Brush| -> Result<()> {
            let layout = self.layout(
                text,
                "",
                size,
                weight,
                column,
                row,
                Align::Center,
                VerticalAlign::Middle,
                false,
            )?;
            // SAFETY: drawing on the bound target.
            unsafe {
                self.target.DrawTextLayout(
                    point(x + c as f32 * column, y + r as f32 * row),
                    &layout,
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
            Ok(())
        };
        for c in 0..7u32 {
            let weekday = (c + 7 - shift) % 7;
            let name = &values.names.shortest_days[weekday as usize];
            cell(&uppercase(name), c, 0, Weight::Semibold, &brushes[1])?;
        }
        let today = (state.month_offset == 0).then_some(u32::from(values.clock.day));
        for day in 1..=days {
            let slot = first + day - 1;
            let (c, r) = (slot % 7, slot / 7 + 1);
            let weekend = (c + 7 - shift) % 7 >= 5;
            if today == Some(day) {
                let radius = column.min(row) * 0.46;
                let shape = D2D1_ELLIPSE {
                    point: point(x + (c as f32 + 0.5) * column, y + (r as f32 + 0.5) * row),
                    radiusX: radius,
                    radiusY: radius,
                };
                // SAFETY: drawing on the bound target.
                unsafe { self.target.FillEllipse(&shape, &brushes[2]) };
                cell(&day.to_string(), c, r, Weight::Bold, &brushes[3])?;
            } else {
                let brush = if weekend { &brushes[1] } else { &brushes[0] };
                cell(&day.to_string(), c, r, Weight::Regular, brush)?;
            }
        }
        Ok(())
    }

    /// Draws a button's sign, `r` being half its height.
    fn icon(
        &self,
        icon: Icon,
        c: Vector2,
        r: f32,
        playing: bool,
        brush: &ID2D1Brush,
    ) -> Result<()> {
        let triangle = |left: f32, tip: f32, half: f32| {
            self.path(
                &[
                    point(left, c.y - half),
                    point(tip, c.y),
                    point(left, c.y + half),
                ],
                true,
            )
        };
        let bar = |left: f32, width: f32| {
            let shape = rounded(rect(left, c.y - r, width, r * 2.0), width / 3.0);
            // SAFETY: drawing on the bound target.
            unsafe { self.target.FillRoundedRectangle(&shape, brush) };
        };
        let fill = |shape: ID2D1PathGeometry| {
            // SAFETY: drawing on the bound target.
            unsafe { self.target.FillGeometry(&shape, brush, None) };
        };
        let icon = match icon {
            Icon::Toggle if playing => Icon::Pause,
            Icon::Toggle => Icon::Play,
            other => other,
        };
        match icon {
            Icon::Play | Icon::Toggle => fill(triangle(c.x - r * 0.7, c.x + r, r)?),
            Icon::Pause => {
                bar(c.x - r * 0.75, r * 0.55);
                bar(c.x + r * 0.2, r * 0.55);
            }
            Icon::Next => {
                fill(triangle(c.x - r, c.x + r * 0.55, r * 0.85)?);
                bar(c.x + r * 0.55, r * 0.35);
            }
            Icon::Previous => {
                fill(triangle(c.x + r, c.x - r * 0.55, r * 0.85)?);
                bar(c.x - r * 0.9, r * 0.35);
            }
            Icon::Left | Icon::Right => {
                let toward = if icon == Icon::Left { -1.0 } else { 1.0 };
                let chevron = self.path(
                    &[
                        point(c.x - toward * r * 0.35, c.y - r * 0.7),
                        point(c.x + toward * r * 0.35, c.y),
                        point(c.x - toward * r * 0.35, c.y + r * 0.7),
                    ],
                    false,
                )?;
                let style = self.round_stroke()?;
                // SAFETY: drawing on the bound target.
                unsafe { self.target.DrawGeometry(&chevron, brush, r * 0.28, &style) };
            }
        }
        Ok(())
    }
}
