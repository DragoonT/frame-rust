# Writing a widget

A widget is a folder holding `widget.json` and, if it wants them, pictures. Its own widgets go in
`%APPDATA%\frame-rust\widgets\<id>\`; saving the file updates the desktop within a second.

```json
{
  "name": "Simple Clock",
  "description": "Hours and minutes",
  "category": "clock",
  "author": "you",
  "size": [200, 90],
  "settings": [
    { "key": "accent", "type": "color", "label": "Text", "default": "#ffffff" }
  ],
  "elements": [
    { "type": "rect", "w": 200, "h": 90, "radius": 20, "fill": "#121318a8", "stroke": "#ffffff14" },
    { "type": "text", "w": 200, "h": 90, "text": "{time:HH:mm}", "size": 48, "weight": "light",
      "color": "{settings.accent}", "align": "center" }
  ]
}
```

`category` is one of `clock`, `calendar`, `system`, `media`, `weather`, `misc`. Positions and sizes
are units at 100% scaling. Elements are drawn in order, later ones on top. No programs, scripts,
web addresses or files outside the folder.

## Every element

| Field | Meaning |
|---|---|
| `type` | which element, see below |
| `x`, `y`, `w`, `h` | its box |
| `visible` | `"{media.playing}"` or `"!{media.present}"`: drawn only while it holds |
| `opacity` | 0 to 1 |
| `rotate` | degrees clockwise, a number or a binding such as `"{time.minuteAngle}"` |
| `pivot` | `[x, y]` to turn about, in widget units (the box's centre when absent) |

A colour is `"#RRGGBB"`, `"#RRGGBBAA"`, a binding (`"{settings.accent}"`), a binding with an alpha
suffix (`"{settings.accent}80"`), or a gradient `{ "from": "#...", "to": "#...", "angle": 90 }`
(0 runs left to right, 90 top to bottom).

## Elements

| `type` | Fields (defaults) | Notes |
|---|---|---|
| `rect` | `fill`, `stroke`, `stroke_width` (1), `radius` (0) | a large radius gives a pill |
| `circle` | `fill`, `stroke`, `stroke_width` (1), `dash` | the circle inside the box |
| `line` | `color`, `width` (1), `round` (false), `dash` | from (x, y) to (x+w, y+h) |
| `text` | `text`, `size` (16), `weight`, `font` (Segoe UI), `color` (white), `align` left/center/right, `valign` top/middle/bottom (middle), `spacing` (0), `uppercase`, `wrap`, `shadow` | long unwrapped text ends in an ellipsis; `shadow` is a colour drawn a little lower |
| `matrix` | `text`, `color`, `off`, `align` | 5x7 dot letters (`0-9 A-Z : . - ° % / +`), or a picture: `@sun @moon @partly @cloudy @fog @rain @snow @storm @heart`. `@{weather.icon}` picks by the weather |
| `image` | `source`, `radius`, `fit` cover/contain | a file in the folder, or `{media.cover}`; a radius of half the box makes it round |
| `ring` | `value`, `max` (100), `thickness` (6), `color`, `track`, `start` (0 = twelve o'clock), `sweep` (360), `dash` | an arc gauge |
| `bar` | `value`, `max` (100), `color`, `track`, `radius`, `vertical` | |
| `graph` | `source` (`cpu.usage` without braces), `max` (highest seen when absent), `floor` (the lowest that highest may be), `color`, `fill`, `width` (2) | the last 90 readings |
| `spectrum` | `bars` (32), `gap` (3), `color`, `radius`, `mirror` | the sound being played |
| `calendar` | `color`, `muted`, `accent` (behind today), `accent_text`, `size` (13), `sunday_first` | weekday names and the days of a month |
| `button` | `action`, `icon`, `color` | `media.previous`, `media.toggle`, `media.next`, `calendar.previous`, `calendar.next`, `calendar.today`; icons `play pause toggle next previous left right` |

`weight` is `thin`, `light`, `regular`, `medium`, `semibold` or `bold`. `dash` is `[dash, gap]` in
units; `[0, 5]` gives a row of dots.

## Values

`{source.field:format}`. Number formats: `0`, `00`, `0.0`, `floor` (never rounded up), `bytes`,
`rate`, `duration` (`3:42:00`, `3d 3h`). Text formats: `upper`, `lower`. A missing value shows as
`–`.

| Source | Fields |
|---|---|
| time | `{time:HH:mm}` (patterns `HH H hh h mm ss tt dddd ddd dd d MMMM MMM MM M yyyy yy`, `'quoted'`); `time.hour minute second day month year hourAngle minuteAngle secondAngle dayProgress weekProgress monthProgress yearProgress` |
| calendar | `calendar.month` (name of the month shown), `calendar.year`, `calendar.current` |
| countdown | `countdown.days hours minutes ready passed`, from a `text` setting `date` (`2027-01-01`; empty means the next New Year) |
| cpu | `cpu.usage` |
| memory | `memory.usage used free total` (bytes) |
| disk | `disk.usage used free total` (the system drive) |
| network | `network.down up` (bytes per second) |
| gpu | `gpu.usage` |
| battery | `battery.present level charging` |
| system | `system.uptime` (seconds), `system.user`, `system.computer` |
| media | `media.present playing title artist album position duration progress`, `{media.cover}` |
| weather | `weather.ready city temperature feels high low humidity wind uv condition icon`, `weather.is.sun/moon/partly/cloudy/fog/rain/snow/storm`; needs a `text` setting `city` and may have a `choice` setting `units` (`metric`, `imperial`) |
| settings | `{settings.<key>}` |

Only the sources a shown widget names are read.

## Settings

```json
{ "key": "accent", "type": "color", "label": "Accent", "default": "#ffffff" }
{ "key": "size", "type": "number", "label": "Size", "default": 4, "min": 1, "max": 10, "step": 1 }
{ "key": "seconds", "type": "toggle", "label": "Seconds", "default": true }
{ "key": "units", "type": "choice", "label": "Units", "default": "metric", "options": ["metric", "imperial"] }
{ "key": "city", "type": "text", "label": "City", "default": "Istanbul" }
{ "key": "font", "type": "font", "label": "Font", "default": "Georgia" }
```

## Trying it

```
frame-tools render-widget <id> --folder <widgets folder> --out preview.png --scale 2
frame-tools render-widget <id> --folder <widgets folder> --out idle.png --idle
```

`--idle` shows the widget with nothing playing, no weather yet and no battery.
