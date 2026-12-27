//! The Widgets tab: the list of widgets on the desktop, their settings, and the process that
//! draws them (`frame-tools widgets`), which runs only while there is one to show.

use std::collections::BTreeMap;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use frame_widgets::config::{self, Config, Instance, MAX_SCALE, MIN_SCALE, Paths};
use frame_widgets::library::Library;
use serde_json::{Value, json};

use super::UiApp;
use crate::ipc::{UiToast, WidgetChange};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// A process that keeps ending is not started more often than this.
const RESTART_EVERY: Duration = Duration::from_secs(10);
const LOOK_EVERY: Duration = Duration::from_secs(2);
/// Most widgets on the desktop at once.
const MAX_INSTANCES: usize = 40;

/// The widget process and the files it reads.
pub(super) struct WidgetHost {
    pub(super) paths: Paths,
    data: PathBuf,
    child: Option<Child>,
    started: Option<Instant>,
    /// When to look again whether it should be running.
    next_check: Instant,
}

impl WidgetHost {
    pub(super) fn new(data: PathBuf) -> Self {
        Self {
            paths: Paths::in_data_folder(&data),
            data,
            child: None,
            started: None,
            next_check: Instant::now(),
        }
    }

    pub(super) fn config(&self) -> Config {
        let mut config: Config = config::load(&self.paths.config);
        config.sanitize();
        config
    }

    fn running(&mut self) -> bool {
        match &mut self.child {
            Some(child) => matches!(child.try_wait(), Ok(None)),
            None => false,
        }
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.started = None;
        self.next_check = Instant::now();
    }

    /// Looks again at once: the list has changed.
    fn look_again(&mut self) {
        self.started = None;
        self.next_check = Instant::now();
    }
}

impl Drop for WidgetHost {
    fn drop(&mut self) {
        self.stop();
    }
}

impl UiApp {
    /// Starts the widget process when there is something to show and none is running.
    pub(super) fn keep_widgets_running(&mut self) {
        // Called on every turn of the event loop, so the files are not read each time.
        if Instant::now() < self.widgets.next_check || self.widgets.running() {
            return;
        }
        self.widgets.next_check = Instant::now() + LOOK_EVERY;
        if self
            .widgets
            .started
            .is_some_and(|at| at.elapsed() < RESTART_EVERY)
        {
            return;
        }
        if !self.widgets.config().instances.iter().any(|i| i.enabled) {
            return;
        }
        let exe = self.supervisor.worker_executable().to_path_buf();
        if !exe.is_file() {
            return;
        }
        let logs = crate::logs_dir();
        let _ = fs::create_dir_all(&logs);
        let log = fs::File::create(logs.join("widgets-last.log"))
            .map(Stdio::from)
            .unwrap_or_else(|_| Stdio::null());
        let mut command = Command::new(exe);
        command
            .arg("widgets")
            .arg("--data")
            .arg(&self.widgets.data)
            .arg("--language")
            .arg(&self.settings.language)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log)
            .creation_flags(CREATE_NO_WINDOW);
        self.widgets.started = Some(Instant::now());
        match command.spawn() {
            Ok(child) => {
                // It goes when the app goes, however the app goes.
                self.supervisor.adopt(&child);
                self.widgets.child = Some(child);
            }
            Err(err) => tracing::warn!("could not start the widgets: {err}"),
        }
    }

    /// Starts the process anew, for a new menu language.
    pub(super) fn restart_widgets(&mut self) {
        self.widgets.stop();
        self.keep_widgets_running();
    }

    fn save_widgets(&mut self, config: &Config) {
        if let Err(err) = config::save(&self.widgets.paths.config, config) {
            tracing::warn!("saving widgets: {err}");
            let message = self.tr_ui_fmt(
                "widgets.saveFailed",
                "The widgets could not be saved: {error}",
                &[("error", &err.to_string())],
            );
            self.push_state_to_ui(Some(UiToast {
                kind: "error".into(),
                message,
            }));
            return;
        }
        // A running process notices the file within a second.
        self.widgets.look_again();
        self.keep_widgets_running();
    }

    /// Sends the gallery and what is on the desktop to the window.
    pub(super) fn push_widgets_to_ui(&mut self) {
        let config = self.widgets.config();
        let library = Library::load(&self.widgets.paths.folder);
        let gallery: Vec<Value> = library
            .entries
            .values()
            .map(|entry| {
                let w = &entry.widget;
                json!({
                    "id": entry.id,
                    "name": w.name,
                    "description": w.description,
                    "category": w.category,
                    "size": w.size,
                    "user": entry.folder.is_some(),
                    "settings": w.settings,
                })
            })
            .collect();
        let broken: Vec<Value> = library
            .broken
            .iter()
            .map(|b| json!({ "id": b.id, "error": b.error }))
            .collect();
        let state = json!({
            "available": true,
            "folder": self.widgets.paths.folder.display().to_string(),
            "library": gallery,
            "instances": config.instances,
            "broken": broken,
        });
        if let Some(session) = &self.session {
            let _ = session.webview.evaluate_script(&format!(
                "window.__frameReceiveWidgets && window.__frameReceiveWidgets({state});"
            ));
        }
    }

    pub(super) fn add_widget(&mut self, widget: &str) {
        let library = Library::load(&self.widgets.paths.folder);
        let mut config = self.widgets.config();
        if !library.entries.contains_key(widget) || config.instances.len() >= MAX_INSTANCES {
            return;
        }
        config.instances.push(Instance {
            id: config.new_id(widget),
            widget: widget.to_string(),
            ..Instance::default()
        });
        self.save_widgets(&config);
        self.push_widgets_to_ui();
    }

    pub(super) fn change_widget(&mut self, id: &str, change: WidgetChange) {
        let mut config = self.widgets.config();
        let Some(instance) = config.instances.iter_mut().find(|i| i.id == id) else {
            return;
        };
        if let Some(scale) = change.scale.filter(|s| s.is_finite()) {
            instance.scale = scale.clamp(MIN_SCALE, MAX_SCALE);
        }
        instance.locked = change.locked.unwrap_or(instance.locked);
        instance.topmost = change.topmost.unwrap_or(instance.topmost);
        instance.enabled = change.enabled.unwrap_or(instance.enabled);
        let changed: BTreeMap<String, Value> = change.settings.unwrap_or_default();
        instance.settings.extend(changed);
        if change.reset_settings {
            instance.settings.clear();
        }
        config.sanitize();
        self.save_widgets(&config);
        self.push_widgets_to_ui();
    }

    pub(super) fn remove_widget(&mut self, id: &str) {
        let mut config = self.widgets.config();
        config.instances.retain(|i| i.id != id);
        self.save_widgets(&config);
        self.push_widgets_to_ui();
    }

    /// Forgets where the widgets were left, so that they line up again.
    pub(super) fn arrange_widgets(&mut self) {
        if let Err(err) = fs::remove_file(&self.widgets.paths.places)
            && err.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!("arranging widgets: {err}");
        }
        // Written again, so that the process reads it and finds new places.
        let config = self.widgets.config();
        self.save_widgets(&config);
    }

    pub(super) fn open_widgets_folder(&mut self) {
        let folder = &self.widgets.paths.folder;
        if let Err(err) = fs::create_dir_all(folder) {
            tracing::warn!("widgets folder: {err}");
            return;
        }
        if let Err(err) = Command::new("explorer").arg(folder).spawn() {
            tracing::warn!("opening the widgets folder: {err}");
        }
    }
}
