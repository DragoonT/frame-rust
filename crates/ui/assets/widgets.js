// The Widgets tab: what is on the desktop, and the gallery to add from.
(() => {
  "use strict";

  const widgetsState = { library: [], instances: [], broken: [], category: "all", open: null, seen: 0 };
  const CATEGORIES = ["clock", "calendar", "system", "media", "weather", "misc"];
  const SIZES = [0.75, 1, 1.25, 1.5, 1.75, 2];
  const FONTS = [
    "Segoe UI", "Segoe UI Variable Display", "Bahnschrift", "Georgia", "Cambria", "Consolas",
    "Palatino Linotype", "Times New Roman", "Arial", "Impact", "Trebuchet MS", "Verdana",
  ];

  const post = (payload) => {
    if (window.ipc && typeof window.ipc.postMessage === "function") {
      window.ipc.postMessage(JSON.stringify(payload));
    }
  };
  const el = (id) => document.getElementById(id);
  const t = (key, fallback) =>
    typeof window.__frameT === "function" ? window.__frameT(key, fallback) : fallback;

  // Built from nodes, never from markup: names and labels come from files the user can edit.
  function node(tag, props, ...children) {
    const made = document.createElement(tag);
    for (const [key, value] of Object.entries(props || {})) {
      if (key === "class") made.className = value;
      else if (key === "text") made.textContent = value;
      else if (key.startsWith("on")) made.addEventListener(key.slice(2), value);
      else if (value !== false && value != null) made.setAttribute(key, value === true ? "" : value);
    }
    made.append(...children.filter(Boolean));
    return made;
  }

  const categoryName = (category) => {
    const names = {
      all: ["widgets.catAll", "All"],
      clock: ["widgets.catClock", "Clocks"],
      calendar: ["widgets.catCalendar", "Calendar"],
      system: ["widgets.catSystem", "System"],
      media: ["widgets.catMedia", "Music"],
      weather: ["widgets.catWeather", "Weather"],
      misc: ["widgets.catMisc", "Other"],
    };
    const [key, fallback] = names[category] || names.misc;
    return t(key, fallback);
  };
  const categoryOf = (widget) => (CATEGORIES.includes(widget.category) ? widget.category : "misc");

  function preview(path, size) {
    const [width, height] = size || [1, 1];
    return node("div", { class: "widget-shot" },
      node("img", {
        src: `${path}?v=${widgetsState.seen}`,
        alt: "",
        loading: "lazy",
        draggable: "false",
        style: `max-width:min(100%, ${Math.round(width)}px);max-height:${Math.min(Math.round(height), 190)}px`,
      }));
  }

  const change = (id, fields) => post({ cmd: "widgetChange", id, ...fields });
  const setSetting = (id, key, value) => change(id, { settings: { [key]: value } });

  function toggle(checked, label, onChange) {
    const input = node("input", { type: "checkbox", "aria-label": label, onchange: (e) => onChange(e.target.checked) });
    input.checked = checked;
    return node("label", { class: "win-toggle", title: label }, input, node("span", { class: "win-toggle-track" }));
  }

  // `#RRGGBB` or `#RRGGBBAA` as a colour and, for the latter, how solid it is.
  function colourField(id, setting, value) {
    const text = /^#[0-9a-f]{6}([0-9a-f]{2})?$/i.test(value) ? value : "#ffffff";
    const colour = node("input", { type: "color", class: "widget-colour", value: text.slice(0, 7) });
    const alpha = node("input", {
      type: "range", min: "0", max: "255", class: "widget-alpha",
      "aria-label": t("widgets.opacity", "Opacity"), title: t("widgets.opacity", "Opacity"),
      value: text.length === 9 ? String(parseInt(text.slice(7), 16)) : "255",
    });
    const send = () => {
      const a = Number(alpha.value);
      setSetting(id, setting.key, colour.value + (a >= 255 ? "" : a.toString(16).padStart(2, "0")));
    };
    colour.addEventListener("change", send);
    alpha.addEventListener("change", send);
    return node("div", { class: "widget-colour-row" }, colour, alpha);
  }

  function field(instance, setting) {
    const saved = instance.settings ? instance.settings[setting.key] : undefined;
    const value = saved === undefined ? setting.default : saved;
    const id = instance.id;
    if (setting.type === "color") return colourField(id, setting, String(value));
    if (setting.type === "toggle") {
      return toggle(Boolean(value), setting.label || setting.key, (on) => setSetting(id, setting.key, on));
    }
    if (setting.type === "choice") {
      const select = node("select", { class: "win-select", onchange: (e) => setSetting(id, setting.key, e.target.value) },
        ...(setting.options || []).map((option) => node("option", { value: option, text: option })));
      select.value = String(value);
      return select;
    }
    if (setting.type === "number") {
      const shown = node("span", { class: "widget-number", text: String(value) });
      const range = node("input", {
        type: "range", min: setting.min, max: setting.max, step: setting.step, value,
        oninput: (e) => { shown.textContent = e.target.value; },
        onchange: (e) => setSetting(id, setting.key, Number(e.target.value)),
      });
      return node("div", { class: "widget-colour-row" }, range, shown);
    }
    const font = setting.type === "font";
    const input = node("input", {
      type: "text", class: "widget-text", value: String(value), maxlength: "500",
      list: font ? "widget-fonts" : null,
      onchange: (e) => setSetting(id, setting.key, e.target.value),
    });
    return input;
  }

  function settingsPanel(instance, widget) {
    const row = (label, control) =>
      node("div", { class: "widget-field" }, node("span", { text: label }), control);
    const sizes = node("select", { class: "win-select", onchange: (e) => change(instance.id, { scale: Number(e.target.value) }) },
      ...SIZES.map((size) => node("option", { value: String(size), text: `${Math.round(size * 100)}%` })));
    sizes.value = String(instance.scale);
    const weather = widget.category === "weather";
    return node("div", { class: "widget-panel" },
      ...widget.settings.map((setting) => row(setting.label || setting.key, field(instance, setting))),
      row(t("widgets.size", "Size"), sizes),
      row(t("widgets.locked", "Lock in place"), toggle(instance.locked, t("widgets.locked", "Lock in place"), (on) => change(instance.id, { locked: on }))),
      row(t("widgets.onTop", "Keep on top of windows"), toggle(instance.topmost, t("widgets.onTop", "Keep on top of windows"), (on) => change(instance.id, { topmost: on }))),
      weather ? node("p", { class: "widget-note", text: t("widgets.weatherSource", "Weather data by Open-Meteo.com (CC BY 4.0).") }) : null,
      node("button", { class: "win-btn", text: t("widgets.resetSettings", "Reset to defaults"), onclick: () => change(instance.id, { resetSettings: true }) }));
  }

  function renderShown() {
    const list = el("widgets-shown");
    const byId = new Map(widgetsState.library.map((w) => [w.id, w]));
    el("widgets-empty").hidden = widgetsState.instances.length > 0;
    el("widgets-arrange").hidden = widgetsState.instances.length === 0;
    list.replaceChildren(...widgetsState.instances.map((instance) => {
      const widget = byId.get(instance.widget);
      const open = widgetsState.open === instance.id;
      const remove = node("button", {
        class: "win-btn", text: t("widgets.remove", "Remove"),
        onclick: () => post({ cmd: "widgetRemove", id: instance.id }),
      });
      const head = node("div", { class: "widget-row-head" },
        node("div", { class: "widget-row-name" },
          node("strong", { text: widget ? widget.name : instance.widget }),
          widget ? null : node("span", { text: t("widgets.missing", "This widget's files are missing or broken.") })),
        widget ? node("button", {
          class: "win-btn", "aria-expanded": open ? "true" : "false",
          text: open ? t("widgets.done", "Done") : t("widgets.customize", "Customize"),
          onclick: () => { widgetsState.open = open ? null : instance.id; renderShown(); },
        }) : null,
        remove,
        toggle(instance.enabled, t("widgets.show", "Show on desktop"), (on) => change(instance.id, { enabled: on })));
      return node("section", { class: "win-card widget-row" },
        widget ? preview(`widget-instance/${encodeURIComponent(instance.id)}`, widget.size) : null,
        node("div", { class: "widget-row-main" }, head, open && widget ? settingsPanel(instance, widget) : null));
    }));
  }

  function renderGallery() {
    const used = new Set(widgetsState.library.map(categoryOf));
    const categories = ["all", ...CATEGORIES.filter((c) => used.has(c))];
    if (!categories.includes(widgetsState.category)) widgetsState.category = "all";
    el("widgets-categories").replaceChildren(...categories.map((category) =>
      node("button", {
        class: `win-seg${category === widgetsState.category ? " is-active" : ""}`,
        text: categoryName(category),
        onclick: () => { widgetsState.category = category; renderGallery(); },
      })));
    const shown = widgetsState.library
      .filter((w) => widgetsState.category === "all" || categoryOf(w) === widgetsState.category)
      .sort((a, b) => CATEGORIES.indexOf(categoryOf(a)) - CATEGORIES.indexOf(categoryOf(b)) || a.name.localeCompare(b.name));
    el("widgets-gallery").replaceChildren(...shown.map((widget) =>
      node("article", { class: "widget-card" },
        preview(`widget/${encodeURIComponent(widget.id)}`, widget.size),
        node("div", { class: "widget-card-foot" },
          node("div", { class: "widget-row-name" },
            node("strong", { text: widget.name }),
            node("span", { text: widget.user ? t("widgets.yours", "Yours") : widget.description })),
          node("button", {
            class: "win-btn-accent", text: t("widgets.add", "Add"),
            onclick: () => post({ cmd: "widgetAdd", widget: widget.id }),
          })))));
  }

  function renderBroken() {
    const box = el("widgets-broken");
    box.hidden = widgetsState.broken.length === 0;
    box.replaceChildren(
      node("strong", { text: t("widgets.broken", "Some widgets in your folder could not be read:") }),
      ...widgetsState.broken.map((b) => node("p", { text: `${b.id}: ${b.error}` })));
  }

  function render() {
    renderShown();
    renderGallery();
    renderBroken();
  }

  window.__frameReceiveWidgets = function (state) {
    widgetsState.library = state.library || [];
    widgetsState.instances = state.instances || [];
    widgetsState.broken = state.broken || [];
    widgetsState.seen += 1;
    // Only Windows answers, so the tab stays hidden elsewhere.
    for (const tab of document.querySelectorAll('[data-view="widgets"]')) tab.hidden = false;
    const count = el("nav-widget-count");
    if (count) count.textContent = String(widgetsState.instances.length);
    if (el("view-widgets").classList.contains("is-active")) render();
  };

  window.__frameWidgetsOpened = () => {
    render();
    // The folder and the desktop may have changed since.
    post({ cmd: "widgetsState" });
  };
  window.__frameWidgetsRedraw = render;

  el("widgets-folder").addEventListener("click", () => post({ cmd: "widgetsOpenFolder" }));
  el("widgets-arrange").addEventListener("click", () => post({ cmd: "widgetsArrange" }));
  el("widgets-reload").addEventListener("click", () => post({ cmd: "widgetsState" }));
  el("widget-fonts").replaceChildren(...FONTS.map((font) => node("option", { value: font })));
  post({ cmd: "widgetsState" });
})();
