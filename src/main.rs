#![windows_subsystem = "windows"]

use anti_afk::{
    AppSettings, InputMode, PressWorker, WindowTarget, default_settings_path, find_target,
    list_windows, load_settings, parse_hold_ms, parse_interval, parse_key, post_key, press_active,
    press_with_focus, save_settings, window_exists,
};
use eframe::egui;
use enigo::{Enigo, Key, Settings as EnigoSettings};
use global_hotkey::hotkey::{Code, HotKey};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::path::PathBuf;
use std::time::{Duration, Instant};

struct AntiAfkApp {
    settings: AppSettings,
    settings_path: PathBuf,
    worker: Option<PressWorker>,
    started_at: Option<Instant>,
    windows: Vec<WindowTarget>,
    target: Option<WindowTarget>,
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

        let mut app = Self {
            settings,
            settings_path,
            worker: None,
            started_at: None,
            windows: Vec::new(),
            target: None,
            _hotkey_manager: hotkey_manager,
            hotkey_id,
            hotkey_error,
            status,
            status_is_error,
        };
        app.refresh_windows();
        app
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

    fn refresh_windows(&mut self) {
        self.windows = list_windows();

        let selected_hwnd = self.target.as_ref().map(|target| target.hwnd);
        if let Some(hwnd) = selected_hwnd {
            self.target = self
                .windows
                .iter()
                .find(|window| window.hwnd == hwnd)
                .cloned();
        }

        if self.target.is_none() && !self.settings.target_process.trim().is_empty() {
            let process = self.settings.target_process.trim();
            self.target = self
                .windows
                .iter()
                .find(|window| window.process.eq_ignore_ascii_case(process))
                .cloned();
        }

        if self.target.is_none() {
            self.target = self
                .windows
                .iter()
                .find(|window| window.process.to_lowercase().contains("fortnite"))
                .cloned();
        }
    }

    fn resolve_target(&self) -> Option<WindowTarget> {
        if let Some(target) = &self.target
            && window_exists(target.hwnd)
        {
            return Some(target.clone());
        }

        if !self.settings.target_process.trim().is_empty()
            || !self.settings.target_title.trim().is_empty()
        {
            return find_target(&self.settings.target_process, &self.settings.target_title);
        }

        None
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
        self.started_at = None;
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
        self.started_at = None;
    }

    fn select_fortnite(&mut self) {
        self.refresh_windows();
        let found = self
            .windows
            .iter()
            .find(|window| window.process.to_lowercase().contains("fortnite"))
            .cloned();
        match found {
            Some(found) => {
                self.target = Some(found);
                self.status = "Окно Fortnite выбрано.".to_owned();
                self.status_is_error = false;
            }
            None => {
                self.set_error("Окно Fortnite не найдено. Запустите игру и нажмите «Обновить».");
            }
        }
    }

    fn test_press(&mut self) {
        if self.is_running() {
            self.set_error("Сначала остановите автонажатие.");
            return;
        }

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
        let hold = match parse_hold_ms(self.settings.hold_ms) {
            Ok(hold) => hold,
            Err(error) => {
                self.set_error(error);
                return;
            }
        };
        let target = match self.resolve_target() {
            Some(target) => target,
            None => {
                self.set_error("Для проверки выберите окно игры и нажмите «Обновить».");
                return;
            }
        };

        let mode = self.settings.mode;
        let result = if mode == InputMode::Background {
            match choice.virtual_key() {
                Some(virtual_key) => post_key(target.hwnd, virtual_key, hold),
                None => Err("Эта клавиша не поддерживается в фоновом режиме.".to_owned()),
            }
        } else {
            match Enigo::new(&EnigoSettings::default()) {
                Ok(mut enigo) => press_with_focus(target.hwnd, &mut enigo, choice.key, hold),
                Err(error) => Err(format!("Не удалось подключить ввод: {error}")),
            }
        };

        match result {
            Ok(()) if mode == InputMode::Background => {
                self.status = format!(
                    "Проверка: клавиша отправлена в {}. Если игра не реагирует, режим фона не подходит.",
                    target.process
                );
                self.status_is_error = false;
            }
            Ok(()) => {
                self.status = format!("Проверка: клавиша нажата в {}.", target.process);
                self.status_is_error = false;
            }
            Err(error) => self.set_error(format!("Проверка не удалась: {error}")),
        }
    }

    fn reset_settings(&mut self) {
        if self.is_running() {
            self.set_error("Сначала остановите автонажатие.");
            return;
        }

        self.settings = AppSettings::default();
        if let Err(error) = save_settings(&self.settings_path, &self.settings) {
            self.set_error(error);
            return;
        }
        self.refresh_windows();
        self.status = "Настройки сброшены.".to_owned();
        self.status_is_error = false;
    }

    fn open_settings_folder(&mut self) {
        let folder = self
            .settings_path
            .parent()
            .map(|parent| parent.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        if let Err(error) = std::fs::create_dir_all(&folder) {
            self.set_error(format!(
                "Не удалось создать папку настроек {}: {error}",
                folder.display()
            ));
            return;
        }
        match std::process::Command::new("explorer").arg(&folder).spawn() {
            Ok(_) => {
                self.status = format!("Открыта папка {}", folder.display());
                self.status_is_error = false;
            }
            Err(error) => self.set_error(format!("Не удалось открыть папку настроек: {error}")),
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
        let hold = match parse_hold_ms(self.settings.hold_ms) {
            Ok(hold) => hold,
            Err(error) => {
                self.set_error(error);
                return;
            }
        };

        let mode = self.settings.mode;
        let target = if mode == InputMode::Active {
            None
        } else {
            match self.resolve_target() {
                Some(target) => Some(target),
                None => {
                    self.set_error(
                        "Окно игры не выбрано или закрыто. Нажмите «Обновить» и выберите окно.",
                    );
                    return;
                }
            }
        };

        if let Some(target) = &target {
            self.target = Some(target.clone());
            self.settings.target_process = target.process.clone();
            self.settings.target_title = target.title.clone();
        }
        if let Err(error) = save_settings(&self.settings_path, &self.settings) {
            self.set_error(error);
            return;
        }

        let create_enigo = || {
            Enigo::new(&EnigoSettings::default())
                .map_err(|error| format!("Не удалось подключить ввод: {error}"))
        };

        let key_name = choice.name.clone();
        let mode_name = mode_label(mode);
        let worker = match mode {
            InputMode::Active => match create_enigo() {
                Ok(mut enigo) => PressWorker::spawn(choice, interval, move |key| {
                    press_active(&mut enigo, key, hold)
                }),
                Err(error) => {
                    self.set_error(error);
                    return;
                }
            },
            InputMode::Background => {
                let target = target.expect("target checked above");
                let virtual_key = match choice.virtual_key() {
                    Some(virtual_key) => virtual_key,
                    None => {
                        self.set_error("Эта клавиша не поддерживается в фоновом режиме.");
                        return;
                    }
                };
                PressWorker::spawn(choice, interval, move |_| {
                    post_key(target.hwnd, virtual_key, hold)
                })
            }
        };

        self.worker = Some(worker);
        self.started_at = Some(Instant::now());
        self.status = format!(
            "Работает: {key_name}, каждые {} с. Режим: {mode_name}.",
            self.settings.interval.trim()
        );

        if let Some(error) = &self.hotkey_error {
            self.status
                .push_str(&format!("\nF8 недоступна: {error}. Окно не свёрнуто."));
        } else if mode != InputMode::Background {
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
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.heading(egui::RichText::new("AntiAFK").size(28.0));
                            ui.label("Автоматические нажатия клавиш для Windows");
                        });
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if ui
                                    .button("Свернуть")
                                    .on_hover_text("Свернуть окно, не запуская нажатия")
                                    .clicked()
                                {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                                }
                                if ui
                                    .button("Тема")
                                    .on_hover_text("Переключить светлую и тёмную тему")
                                    .clicked()
                                {
                                    let next = if ui.visuals().dark_mode {
                                        egui::ThemePreference::Light
                                    } else {
                                        egui::ThemePreference::Dark
                                    };
                                    ctx.set_theme(next);
                                }
                            },
                        );
                    });
                    ui.add_space(12.0);

                    ui.add_enabled_ui(!self.is_running(), |ui| {
                        ui.group(|ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(egui::RichText::new("Клавиша и интервал").strong());
                            ui.add_space(6.0);
                            egui::Grid::new("key_settings")
                                .num_columns(2)
                                .spacing([12.0, 10.0])
                                .show(ui, |ui| {
                                    ui.label("Клавиша:");
                                    ui.add_sized(
                                        [220.0, 26.0],
                                        egui::TextEdit::singleline(&mut self.settings.key)
                                            .hint_text("space, w, e, enter, up, f1"),
                                    );
                                    ui.end_row();

                                    ui.label("");
                                    ui.horizontal_wrapped(|ui| {
                                        for preset in ["Space", "W", "A", "S", "D", "E", "Q", "R"] {
                                            if ui.small_button(preset).clicked() {
                                                self.settings.key = preset.to_lowercase();
                                            }
                                        }
                                    });
                                    ui.end_row();

                                    ui.label("");
                                    ui.horizontal_wrapped(|ui| {
                                        for preset in
                                            ["Shift", "Ctrl", "Alt", "Tab", "Enter", "1", "2", "3"]
                                        {
                                            if ui.small_button(preset).clicked() {
                                                self.settings.key = preset.to_lowercase();
                                            }
                                        }
                                    });
                                    ui.end_row();

                                    ui.label("");
                                    let (preview, preview_color) = key_preview(&self.settings.key);
                                    ui.label(
                                        egui::RichText::new(preview)
                                            .small()
                                            .color(preview_color),
                                    );
                                    ui.end_row();

                                    ui.label("Интервал, секунды:");
                                    ui.add_sized(
                                        [220.0, 26.0],
                                        egui::TextEdit::singleline(&mut self.settings.interval)
                                            .hint_text("30"),
                                    );
                                    ui.end_row();

                                    ui.label("");
                                    ui.horizontal_wrapped(|ui| {
                                        for (label, value) in [
                                            ("10 с", "10"),
                                            ("30 с", "30"),
                                            ("60 с", "60"),
                                            ("5 мин", "300"),
                                        ] {
                                            if ui.small_button(label).clicked() {
                                                self.settings.interval = value.to_owned();
                                            }
                                        }
                                    });
                                    ui.end_row();

                                    ui.label("Удержание:");
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::DragValue::new(&mut self.settings.hold_ms)
                                                .range(10..=1000)
                                                .speed(5.0)
                                                .suffix(" мс"),
                                        );
                                        ui.label(egui::RichText::new("10–1000").small().weak());
                                    });
                                    ui.end_row();
                                });
                        });

                        ui.add_space(10.0);
                        ui.group(|ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(egui::RichText::new("Режим ввода").strong());
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                for mode in InputMode::ALL {
                                    let selected = self.settings.mode == mode;
                                    if ui
                                        .selectable_label(
                                            selected,
                                            egui::RichText::new(mode_label(mode)).size(15.0),
                                        )
                                        .on_hover_text(mode_hint(mode))
                                        .clicked()
                                    {
                                        self.settings.mode = mode;
                                    }
                                }
                            });                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(mode_hint(self.settings.mode))
                                    .small()
                                    .color(egui::Color32::GRAY),
                            );
                        });

                        ui.add_space(10.0);
                        ui.group(|ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("Окно игры").strong());
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.button("Обновить").clicked() {
                                            self.refresh_windows();
                                        }
                                        if ui
                                            .button("Fortnite")
                                            .on_hover_text("Найти и выбрать окно игры")
                                            .clicked()
                                        {
                                            self.select_fortnite();
                                        }
                                    },
                                );
                            });
                            ui.add_space(4.0);

                            let selected_text = self
                                .target
                                .as_ref()
                                .map(window_label)
                                .unwrap_or_else(|| "Не выбрано".to_owned());
                            let mut picked = None;
                            egui::ComboBox::from_id_salt("target_window")
                                .width(ui.available_width())
                                .selected_text(selected_text)
                                .show_ui(ui, |ui| {
                                    if self.windows.is_empty() {
                                        ui.label("Нет доступных окон");
                                    }
                                    for (index, window) in self.windows.iter().enumerate() {
                                        let selected = self
                                            .target
                                            .as_ref()
                                            .is_some_and(|target| target.hwnd == window.hwnd);
                                        if ui
                                            .selectable_label(selected, window_label(window))
                                            .clicked()
                                        {
                                            picked = Some(index);
                                        }
                                    }
                                });
                            if let Some(index) = picked {
                                self.target = self.windows.get(index).cloned();
                            }

                            let (target_status, target_color) = match &self.target {
                                Some(target) if window_exists(target.hwnd) => (
                                    format!("Окно найдено: {}", target.process),
                                    egui::Color32::LIGHT_GREEN,
                                ),
                                Some(target) => (
                                    format!("Окно закрыто: {}", target.process),
                                    egui::Color32::LIGHT_RED,
                                ),
                                None => ("Окно не выбрано".to_owned(), egui::Color32::GRAY),
                            };
                            ui.label(egui::RichText::new(target_status).color(target_color));
                            if self.settings.mode == InputMode::Active {
                                ui.label(
                                    egui::RichText::new(
                                        "Для режима активного окна выбор не обязателен.",
                                    )
                                    .small()
                                    .weak(),
                                );
                            } else {
                                ui.label(
                                    egui::RichText::new(
                                        "Игра выбирается один раз. После перезапуска игры нажмите «Обновить».",
                                    )
                                    .small()
                                    .weak(),
                                );
                            }
                        });
                    });

                    ui.add_space(14.0);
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

                    ui.add_space(8.0);
                    ui.add_enabled_ui(!self.is_running(), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .button("Проверить")
                                .on_hover_text(
                                    "Одно нажатие в выбранное окно. В обычном режиме фокус кратко переходит в игру.",
                                )
                                .clicked()
                            {
                                self.test_press();
                            }
                            if ui
                                .button("Сбросить настройки")
                                .on_hover_text("Вернуть клавишу, интервал и режим по умолчанию")
                                .clicked()
                            {
                                self.reset_settings();
                            }
                            if ui
                                .button("Папка настроек")
                                .on_hover_text("Открыть %APPDATA%\\AntiAFK")
                                .clicked()
                            {
                                self.open_settings_folder();
                            }
                        });
                    });

                    ui.add_space(12.0);
                    let color = if self.status_is_error {
                        egui::Color32::LIGHT_RED
                    } else if self.hotkey_error.is_some() {
                        egui::Color32::YELLOW
                    } else if self.is_running() {
                        egui::Color32::LIGHT_GREEN
                    } else {
                        egui::Color32::GRAY
                    };
                    ui.group(|ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(egui::RichText::new(&self.status).color(color));
                        if let Some(worker) = &self.worker {
                            ui.label(
                                egui::RichText::new(format!("Нажатий: {}", worker.press_count()))
                                    .strong(),
                            );
                        }
                        if let Some(started) = self.started_at {
                            ui.label(format!(
                                "В работе: {}",
                                format_elapsed(started.elapsed().as_secs())
                            ));
                        }
                    });

                    ui.add_space(10.0);
                    if self.hotkey_error.is_some() {
                        ui.label("F8 недоступна — используйте кнопку.");
                        ui.label("Окно не сворачивается, чтобы остановка оставалась доступной.");
                    } else {
                        ui.label("F8 — запуск/остановка из любого окна.");
                        ui.label(footer_hint(self.settings.mode));
                    }
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(format!("Версия {}", env!("CARGO_PKG_VERSION")))
                            .small()
                            .weak(),
                    );
                });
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

fn mode_label(mode: InputMode) -> &'static str {
    match mode {
        InputMode::Active => "Обычный",
        InputMode::Background => "Фон: без активации",
    }
}

fn mode_hint(mode: InputMode) -> &'static str {
    match mode {
        InputMode::Active => {
            "Нажатие получает окно, которое сейчас в фокусе. Игра должна быть на переднем плане."
        }
        InputMode::Background => {
            "Сообщение клавиши отправляется прямо в окно игры. Игры с Raw Input могут его игнорировать."
        }
    }
}

fn footer_hint(mode: InputMode) -> &'static str {
    match mode {
        InputMode::Active => "При запуске окно приложения сворачивается.",
        InputMode::Background => "Окно игры не активируется; окно приложения остаётся открытым.",
    }
}

fn key_preview(input: &str) -> (String, egui::Color32) {
    match parse_key(input) {
        Ok(choice) if choice.key == Key::F8 => (
            "F8 зарезервирована для старта и остановки".to_owned(),
            egui::Color32::YELLOW,
        ),
        Ok(choice) => (
            format!("Клавиша: {}", choice.name),
            egui::Color32::LIGHT_GREEN,
        ),
        Err(_) => ("Неизвестная клавиша".to_owned(), egui::Color32::LIGHT_RED),
    }
}

fn format_elapsed(total_seconds: u64) -> String {
    let hours = total_seconds / 3600;
    let minutes = (total_seconds % 3600) / 60;
    let seconds = total_seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

fn window_label(window: &WindowTarget) -> String {
    let title = if window.title.chars().count() > 48 {
        format!("{}...", window.title.chars().take(45).collect::<String>())
    } else {
        window.title.clone()
    };
    let process = if window.process.is_empty() {
        "unknown"
    } else {
        &window.process
    };
    format!("{process} — {title}")
}

fn register_f8() -> Result<(GlobalHotKeyManager, u32), String> {
    let manager =
        GlobalHotKeyManager::new().map_err(|error| format!("Не удалось включить F8: {error}"))?;
    let hotkey = HotKey::new(None, Code::F8);
    manager.register(hotkey).map_err(|error| {
        if error
            .to_string()
            .to_lowercase()
            .contains("already registered")
        {
            "F8 уже занята другим приложением.".to_owned()
        } else {
            format!("F8 недоступна: {error}")
        }
    })?;
    Ok((manager, hotkey.id()))
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([620.0, 780.0])
            .with_min_inner_size([560.0, 560.0]),
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "AntiAFK",
        options,
        Box::new(|_| Ok(Box::new(AntiAfkApp::new()))),
    )
}
