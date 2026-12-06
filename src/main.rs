#![windows_subsystem = "windows"]

use anti_afk::{
    AppSettings, PressWorker, default_settings_path, load_settings, parse_interval, parse_key,
    save_settings,
};
use eframe::egui;
use enigo::{Direction, Enigo, Key, Keyboard, Settings as EnigoSettings};
use global_hotkey::hotkey::{Code, HotKey};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

struct AntiAfkApp {
    settings: AppSettings,
    settings_path: PathBuf,
    worker: Option<PressWorker>,
    _hotkey_manager: Option<GlobalHotKeyManager>,
    hotkey_id: Option<u32>,
    hotkey_error: Option<String>,
    status: String,
    status_is_error: bool,
}

impl AntiAfkApp {
    fn new() -> Self {
        let settings_path = default_settings_path();
        let mut errors = Vec::new();
        let settings = load_settings(&settings_path).unwrap_or_else(|error| {
            errors.push(error);
            AppSettings::default()
        });

        let mut hotkey_error = None;
        let (hotkey_manager, hotkey_id) = match register_f8() {
            Ok((manager, id)) => (Some(manager), Some(id)),
            Err(error) => {
                hotkey_error = Some(error);
                (None, None)
            }
        };
        if let Some(error) = &hotkey_error {
            errors.push(error.clone());
        }

        let (status, status_is_error) = if errors.is_empty() {
            ("Остановлено".to_owned(), false)
        } else {
            (errors.join("\n"), true)
        };

        Self {
            settings,
            settings_path,
            worker: None,
            _hotkey_manager: hotkey_manager,
            hotkey_id,
            hotkey_error,
            status,
            status_is_error,
        }
    }

    fn is_running(&self) -> bool {
        self.worker.as_ref().is_some_and(PressWorker::is_running)
    }

    fn set_error(&mut self, error: impl Into<String>) {
        self.status = error.into();
        self.status_is_error = true;
    }

    fn set_stopped(&mut self) {
        self.status = "Остановлено".to_owned();
        if let Some(error) = &self.hotkey_error {
            self.status
                .push_str(&format!("\nF8 недоступна: {error}. Окно не свёрнуто."));
        }
        self.status_is_error = false;
    }

    fn reap_finished_worker(&mut self) {
        let finished = self
            .worker
            .as_ref()
            .is_some_and(|worker| !worker.is_running());
        if !finished {
            return;
        }

        let mut worker = self.worker.take().unwrap();
        let worker_error = worker.take_error();
        let stop_result = worker.stop();

        if let Some(error) = worker_error {
            self.set_error(format!("Автонажатие остановлено: {error}"));
        } else if let Err(error) = stop_result {
            self.set_error(error);
        } else {
            self.set_stopped();
        }
    }

    fn stop(&mut self) {
        if let Some(mut worker) = self.worker.take() {
            match worker.stop() {
                Ok(()) => self.set_stopped(),
                Err(error) => self.set_error(error),
            }
        }
    }

    fn start(&mut self, ctx: &egui::Context) {
        let choice = match parse_key(&self.settings.key) {
            Ok(choice) => choice,
            Err(error) => {
                self.set_error(error);
                return;
            }
        };
        if choice.key == Key::F8 {
            self.set_error("F8 зарезервирована для запуска и остановки. Выберите другую клавишу.");
            return;
        }
        let interval = match parse_interval(&self.settings.interval) {
            Ok(interval) => interval,
            Err(error) => {
                self.set_error(error);
                return;
            }
        };
        if let Err(error) = save_settings(&self.settings_path, &self.settings) {
            self.set_error(error);
            return;
        }

        let mut enigo = match Enigo::new(&EnigoSettings::default()) {
            Ok(enigo) => enigo,
            Err(error) => {
                self.set_error(format!("Не удалось подключить ввод: {error}"));
                return;
            }
        };

        let key_name = choice.name.clone();
        self.worker = Some(PressWorker::spawn(choice, interval, move |key| {
            enigo
                .key(key, Direction::Press)
                .map_err(|error| format!("Не удалось нажать клавишу: {error}"))?;
            // Короткое удержание нужно, чтобы игра успела заметить нажатие.
            thread::sleep(Duration::from_millis(50));
            enigo
                .key(key, Direction::Release)
                .map_err(|error| format!("Не удалось отпустить клавишу: {error}"))
        }));
        self.status = format!("Работает: {key_name}, каждые {} с.", self.settings.interval);
        if let Some(error) = &self.hotkey_error {
            self.status
                .push_str(&format!("\nF8 недоступна: {error}. Окно не свёрнуто."));
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        self.status_is_error = false;
    }

    fn toggle(&mut self, ctx: &egui::Context) {
        self.reap_finished_worker();
        if self.worker.is_some() {
            self.stop();
        } else {
            self.start(ctx);
        }
    }

    fn process_hotkeys(&mut self, ctx: &egui::Context) {
        while let Ok(event) = GlobalHotKeyEvent::receiver().try_recv() {
            if Some(event.id) == self.hotkey_id && event.state == HotKeyState::Pressed {
                self.toggle(ctx);
            }
        }
    }
}

impl eframe::App for AntiAfkApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.reap_finished_worker();
        self.process_hotkeys(ctx);
        ctx.request_repaint_after(Duration::from_millis(100));
    }

    fn ui(&mut self, root_ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root_ui.ctx().clone();

        egui::CentralPanel::default().show_inside(root_ui, |ui| {
            ui.add_space(8.0);
            ui.heading(egui::RichText::new("AntiAFK").size(28.0));
            ui.label("Автоматические нажатия для активного окна игры");
            ui.add_space(18.0);

            ui.add_enabled_ui(!self.is_running(), |ui| {
                egui::Grid::new("settings_grid")
                    .num_columns(2)
                    .spacing([14.0, 12.0])
                    .show(ui, |ui| {
                        ui.label("Клавиша:");
                        ui.add_sized(
                            [220.0, 26.0],
                            egui::TextEdit::singleline(&mut self.settings.key)
                                .hint_text("space, w, e, enter, up, f1"),
                        );
                        ui.end_row();

                        ui.label("Интервал, секунды:");
                        ui.add_sized(
                            [220.0, 26.0],
                            egui::TextEdit::singleline(&mut self.settings.interval).hint_text("30"),
                        );
                        ui.end_row();
                    });
            });

            ui.add_space(20.0);
            let button_text = if self.is_running() {
                "Остановить"
            } else {
                "Запустить"
            };
            let response = ui.add_sized(
                [ui.available_width(), 38.0],
                egui::Button::new(egui::RichText::new(button_text).size(17.0)),
            );
            if response.clicked() {
                response.surrender_focus();
                self.toggle(&ctx);
            }

            ui.add_space(14.0);
            let color = if self.status_is_error {
                egui::Color32::LIGHT_RED
            } else if self.hotkey_error.is_some() {
                egui::Color32::YELLOW
            } else if self.is_running() {
                egui::Color32::LIGHT_GREEN
            } else {
                egui::Color32::GRAY
            };
            ui.label(egui::RichText::new(&self.status).color(color));
            ui.add_space(10.0);
            ui.separator();
            if self.hotkey_error.is_some() {
                ui.label("F8 недоступна — используйте кнопку");
                ui.label("Окно приложения не сворачивается, чтобы остановка оставалась доступной.");
            } else {
                ui.label("F8 — запуск/остановка из любого окна");
                ui.label(
                    "Нажатия получает активное окно. Окно приложения сворачивается при запуске.",
                );
            }
        });
    }
}

impl Drop for AntiAfkApp {
    fn drop(&mut self) {
        if let Some(mut worker) = self.worker.take() {
            let _ = worker.stop();
        }
    }
}

fn register_f8() -> Result<(GlobalHotKeyManager, u32), String> {
    let manager =
        GlobalHotKeyManager::new().map_err(|error| format!("Не удалось включить F8: {error}"))?;
    let hotkey = HotKey::new(None, Code::F8);
    manager
        .register(hotkey)
        .map_err(|error| format!("F8 уже занята другим приложением: {error}"))?;
    Ok((manager, hotkey.id()))
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([440.0, 330.0])
            .with_resizable(false)
            .with_maximize_button(false),
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "AntiAFK",
        options,
        Box::new(|_| Ok(Box::new(AntiAfkApp::new()))),
    )
}
