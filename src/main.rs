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
use std::sync::Arc;
use std::time::{Duration, Instant};

struct AntiAfkApp {
    settings: AppSettings,
    settings_path: PathBuf,
    settings_loaded: bool,
    worker: Option<PressWorker>,
    started_at: Option<Instant>,
    windows: Vec<WindowTarget>,
    target: Option<WindowTarget>,
    _hotkey_manager: Option<GlobalHotKeyManager>,
    hotkey_id: Option<u32>,
    hotkey_error: Option<String>,
    reset_armed: Option<Instant>,
    status: String,
    status_is_error: bool,
}

impl AntiAfkApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_fonts(&cc.egui_ctx);
        configure_styles(&cc.egui_ctx);
        let settings_path = default_settings_path();
        let mut errors = Vec::new();
        let settings = load_settings(&settings_path).unwrap_or_else(|error| {
            errors.push(error);
            AppSettings::default()
        });
        let settings_loaded = errors.is_empty();
        apply_theme(&cc.egui_ctx, settings.dark_theme.unwrap_or(true));

        let mut hotkey_error = None;
        let (hotkey_manager, hotkey_id) = match register_f8() {
            Ok((manager, id)) => (Some(manager), Some(id)),
            Err(error) => {
                hotkey_error = Some(error);
                (None, None)
            }
        };

        let (status, status_is_error) = if !errors.is_empty() {
            (errors.join("\n"), true)
        } else if let Some(error) = &hotkey_error {
            (error.clone(), false)
        } else {
            ("Готово к запуску.".to_owned(), false)
        };

        let mut app = Self {
            settings,
            settings_path,
            settings_loaded,
            worker: None,
            started_at: None,
            windows: Vec::new(),
            target: None,
            _hotkey_manager: hotkey_manager,
            hotkey_id,
            hotkey_error,
            reset_armed: None,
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
        self.status = match &self.hotkey_error {
            Some(error) => error.clone(),
            None => "Готово к запуску.".to_owned(),
        };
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

    fn reset_settings(&mut self, ctx: &egui::Context) {
        if self.is_running() {
            self.set_error("Сначала остановите автонажатие.");
            return;
        }

        self.settings = AppSettings::default();
        apply_theme(ctx, true);
        if let Err(error) = save_settings(&self.settings_path, &self.settings) {
            self.set_error(error);
            return;
        }
        self.refresh_windows();
        self.status = "Настройки сброшены.".to_owned();
        self.status_is_error = false;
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
            "{key_name} · каждые {} с · {mode_name}",
            self.settings.interval.trim()
        );

        if let Some(error) = &self.hotkey_error {
            self.status
                .push_str(&format!("\n{error} Окно не свёрнуто."));
        } else if mode != InputMode::Background {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }

        self.status_is_error = false;
    }

    fn next_press_in(&self) -> Option<Duration> {
        let interval = parse_interval(&self.settings.interval).ok()?;
        let worker = self.worker.as_ref()?;
        Some(remaining_until_next(
            interval,
            worker.last_press(),
            self.started_at?,
            Instant::now(),
        ))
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
        let p = palette(root_ui);

        egui::Panel::top("header")
            .frame(
                egui::Frame::NONE
                    .fill(p.bg)
                    .inner_margin(egui::Margin::symmetric(16, 0)),
            )
            .show_inside(root_ui, |ui| {
                ui.add_space(12.0);
                if header(ui, &p) {
                    let dark = !ui.visuals().dark_mode;
                    apply_theme(&ctx, dark);
                    self.settings.dark_theme = Some(dark);
                    if let Err(error) = save_settings(&self.settings_path, &self.settings) {
                        self.set_error(error);
                    }
                }
                ui.add_space(10.0);
                self.status_card(ui, &p);
                ui.add_space(8.0);
            });

        egui::Panel::bottom("controls")
            .frame(
                egui::Frame::NONE
                    .fill(p.card)
                    .inner_margin(egui::Margin::symmetric(16, 10)),
            )
            .show_inside(root_ui, |ui| {
                let rect = ui.max_rect();
                ui.painter().hline(
                    rect.x_range(),
                    rect.top(),
                    egui::Stroke::new(1.0_f32, p.line),
                );
                if self.primary_action(ui, &p) {
                    self.toggle(&ctx);
                }
                ui.add_space(6.0);
                ui.add_enabled_ui(!self.is_running(), |ui| {
                    self.secondary_actions(ui, &p, &ctx);
                });
                ui.add_space(4.0);
                self.footer(ui, &p);
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(p.bg)
                    .inner_margin(egui::Margin::symmetric(16, 0)),
            )
            .show_inside(root_ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space(8.0);
                        ui.add_enabled_ui(!self.is_running(), |ui| {
                            self.key_card(ui, &p);
                            ui.add_space(6.0);
                            self.timing_card(ui, &p);
                            ui.add_space(6.0);
                            self.mode_card(ui, &p);
                            ui.add_space(6.0);
                            self.window_card(ui, &p);
                        });

                        ui.add_space(10.0);
                    });
            });
    }
}

impl AntiAfkApp {
    fn status_card(&self, ui: &mut egui::Ui, p: &Palette) {
        let running = self.is_running();
        let (label, color) = if self.status_is_error {
            ("Ошибка", p.danger)
        } else if running {
            ("Работает", p.accent)
        } else if self.hotkey_error.is_some() {
            ("Внимание", p.warn)
        } else {
            ("Остановлено", p.muted)
        };
        let dot_color = if running {
            let time = ui.input(|input| input.time) as f32;
            color.gamma_multiply(0.6 + 0.4 * (time * 2.2).sin().abs())
        } else {
            color
        };

        card_frame(p, p.line).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                dot(ui, dot_color);
                ui.add_space(2.0);
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(label).size(11.0).color(color));
                    ui.label(egui::RichText::new(&self.status).size(13.5).color(p.text));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(started) = self.started_at {
                        ui.label(
                            egui::RichText::new(format_elapsed(started.elapsed().as_secs()))
                                .size(21.0)
                                .monospace()
                                .color(p.text),
                        );
                    }
                });
            });
            if running && let Some(worker) = &self.worker {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let next = match self.next_press_in() {
                        Some(remaining) if remaining.is_zero() => "нажимает…".to_owned(),
                        Some(remaining) => {
                            let seconds = remaining.as_secs_f64().ceil() as u64;
                            format!("до нажатия {}", format_elapsed(seconds))
                        }
                        None => "интервал…".to_owned(),
                    };
                    ui.label(egui::RichText::new(next).size(11.5).color(p.text));
                    ui.label(egui::RichText::new("·").size(11.5).color(p.muted));
                    ui.label(
                        egui::RichText::new(presses_label(worker.press_count()))
                            .size(11.5)
                            .color(p.muted),
                    );
                    ui.label(egui::RichText::new("·").size(11.5).color(p.muted));
                    ui.label(
                        egui::RichText::new(mode_label(self.settings.mode))
                            .size(11.5)
                            .color(p.muted),
                    );
                });
            }
        });
    }

    fn key_card(&mut self, ui: &mut egui::Ui, p: &Palette) {
        card(ui, p, |ui| {
            ui.horizontal(|ui| {
                section_title(ui, p, "Клавиша");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (preview, hint) = key_preview(&self.settings.key);
                    if hint != KeyHint::Ok {
                        let color = match hint {
                            KeyHint::Ok => p.muted,
                            KeyHint::Reserved => p.warn,
                            KeyHint::Invalid => p.danger,
                        };
                        ui.label(egui::RichText::new(preview).size(11.0).color(color));
                    }
                });
            });
            ui.add_space(6.0);
            ui.add_sized(
                [ui.available_width(), 32.0],
                egui::TextEdit::singleline(&mut self.settings.key)
                    .hint_text("space, w, e, enter, up, f1")
                    .margin(egui::Margin::symmetric(10, 6)),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                for preset in ["Space", "W", "A", "S", "D", "E", "Q", "R"] {
                    if chip(ui, preset, key_selected(&self.settings.key, preset), p) {
                        self.settings.key = preset.to_lowercase();
                    }
                }
            });
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                for preset in ["Shift", "Ctrl", "Alt", "Tab", "Enter", "1", "2", "3"] {
                    if chip(ui, preset, key_selected(&self.settings.key, preset), p) {
                        self.settings.key = preset.to_lowercase();
                    }
                }
            });
        });
    }

    fn timing_card(&mut self, ui: &mut egui::Ui, p: &Palette) {
        card(ui, p, |ui| {
            section_title(ui, p, "Темп");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Интервал, сек")
                            .size(11.0)
                            .color(p.muted),
                    );
                    ui.add_sized(
                        [104.0, 32.0],
                        egui::TextEdit::singleline(&mut self.settings.interval)
                            .hint_text("30")
                            .margin(egui::Margin::symmetric(10, 6)),
                    );
                });
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Удержание, мс")
                            .size(11.0)
                            .color(p.muted),
                    );
                    ui.add_sized(
                        [104.0, 32.0],
                        egui::DragValue::new(&mut self.settings.hold_ms)
                            .range(10..=1000)
                            .speed(5.0),
                    );
                });
            });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                for (label, value) in [
                    ("10 с", "10"),
                    ("30 с", "30"),
                    ("60 с", "60"),
                    ("5 мин", "300"),
                ] {
                    let selected = self.settings.interval.trim() == value;
                    if chip(ui, label, selected, p) {
                        self.settings.interval = value.to_owned();
                    }
                }
            });
        });
    }

    fn mode_card(&mut self, ui: &mut egui::Ui, p: &Palette) {
        card(ui, p, |ui| {
            section_title(ui, p, "Режим");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
                for (mode, label) in [
                    (InputMode::Active, "Обычный"),
                    (InputMode::Background, "Фон"),
                ] {
                    let selected = self.settings.mode == mode;
                    let button = egui::Button::new(
                        egui::RichText::new(label).size(13.5).color(if selected {
                            p.text
                        } else {
                            p.muted
                        }),
                    )
                    .fill(if selected { p.accent_faint } else { p.field })
                    .stroke(egui::Stroke::new(
                        1.0_f32,
                        if selected { p.accent } else { p.line },
                    ))
                    .corner_radius(egui::CornerRadius::same(8))
                    .min_size(egui::vec2(width, 32.0));
                    if ui.add(button).on_hover_text(mode_hint(mode)).clicked() {
                        self.settings.mode = mode;
                    }
                }
            });
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(mode_hint(self.settings.mode))
                    .size(11.5)
                    .color(p.muted),
            );
        });
    }

    fn window_card(&mut self, ui: &mut egui::Ui, p: &Palette) {
        card(ui, p, |ui| {
            ui.horizontal(|ui| {
                section_title(ui, p, "Окно игры");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Обновить").clicked() {
                        self.refresh_windows();
                    }
                    if ui
                        .small_button("Fortnite")
                        .on_hover_text("Найти и выбрать окно игры")
                        .clicked()
                    {
                        self.select_fortnite();
                    }
                });
            });
            ui.add_space(6.0);

            let (selected_text, selected_color) = match &self.target {
                Some(target) => {
                    let label = window_label(target);
                    if window_exists(target.hwnd) {
                        (label, p.text)
                    } else {
                        (format!("{label} · закрыто"), p.danger)
                    }
                }
                None => ("Не выбрано".to_owned(), p.muted),
            };
            let mut picked = None;
            egui::ComboBox::from_id_salt("target_window")
                .width(ui.available_width())
                .selected_text(
                    egui::RichText::new(selected_text)
                        .size(13.0)
                        .color(selected_color),
                )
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
        });
    }

    fn primary_action(&self, ui: &mut egui::Ui, p: &Palette) -> bool {
        let running = self.is_running();
        let base = if running {
            "Остановить"
        } else {
            "Запустить"
        };
        let text = if self.hotkey_error.is_none() {
            format!("{base} (F8)")
        } else {
            base.to_owned()
        };
        let (fill, stroke, text_color) = if running {
            (p.field, p.danger, p.danger)
        } else {
            (p.accent, p.accent, p.accent_text)
        };
        let response = ui.add_sized(
            [ui.available_width(), 44.0],
            egui::Button::new(egui::RichText::new(text).size(15.5).color(text_color))
                .fill(fill)
                .stroke(egui::Stroke::new(1.0_f32, stroke))
                .corner_radius(egui::CornerRadius::same(10)),
        );
        if response.clicked() {
            response.surrender_focus();
        }
        response.clicked()
    }

    fn secondary_actions(&mut self, ui: &mut egui::Ui, p: &Palette, ctx: &egui::Context) {
        ui.horizontal_wrapped(|ui| {
            let verify = egui::Button::new(
                egui::RichText::new("Проверить")
                    .size(13.0)
                    .color(p.accent),
            )
            .fill(p.accent_faint)
            .stroke(egui::Stroke::new(1.0_f32, p.accent.gamma_multiply(0.55)))
            .corner_radius(egui::CornerRadius::same(9));
            if ui
                .add(verify)
                .on_hover_text(
                    "Одно нажатие в выбранное окно. В обычном режиме фокус кратко переходит в игру.",
                )
                .clicked()
            {
                self.test_press();
            }

            let armed = self
                .reset_armed
                .is_some_and(|at| at.elapsed() < Duration::from_secs(4));
            let label = if armed {
                "Точно сбросить?"
            } else {
                "Сбросить настройки"
            };
            let reset = egui::Button::new(
                egui::RichText::new(label)
                    .size(13.0)
                    .color(if armed { p.danger } else { p.text }),
            )
            .fill(p.field)
            .stroke(egui::Stroke::new(
                1.0_f32,
                if armed { p.danger } else { p.line },
            ))
            .corner_radius(egui::CornerRadius::same(9));
            if ui
                .add(reset)
                .on_hover_text(if armed {
                    "Нажмите ещё раз, чтобы вернуть значения по умолчанию"
                } else {
                    "Сброс потребует повторного нажатия"
                })
                .clicked()
            {
                if armed {
                    self.reset_settings(ctx);
                    self.reset_armed = None;
                } else {
                    self.reset_armed = Some(Instant::now());
                }
            }
        });
    }

    fn footer(&self, ui: &mut egui::Ui, p: &Palette) {
        ui.horizontal(|ui| {
            egui::Frame::NONE
                .fill(p.field)
                .stroke(egui::Stroke::new(1.0_f32, p.line))
                .corner_radius(egui::CornerRadius::same(5))
                .inner_margin(egui::Margin::symmetric(6, 2))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new("F8")
                            .monospace()
                            .size(11.0)
                            .color(p.text),
                    );
                });
            let hint = if self.hotkey_error.is_some() {
                "недоступна — остановка кнопкой"
            } else {
                "старт / стоп из любого окна"
            };
            ui.label(egui::RichText::new(hint).size(11.0).color(p.muted));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                        .size(10.5)
                        .color(p.muted),
                );
            });
        });
    }
}

#[derive(Clone, Copy)]
struct Palette {
    bg: egui::Color32,
    card: egui::Color32,
    field: egui::Color32,
    hover: egui::Color32,
    line: egui::Color32,
    text: egui::Color32,
    muted: egui::Color32,
    accent: egui::Color32,
    accent_text: egui::Color32,
    accent_faint: egui::Color32,
    danger: egui::Color32,
    warn: egui::Color32,
}

const DARK: Palette = Palette {
    bg: egui::Color32::from_rgb(17, 18, 19),
    card: egui::Color32::from_rgb(24, 26, 28),
    field: egui::Color32::from_rgb(31, 34, 37),
    hover: egui::Color32::from_rgb(39, 43, 46),
    line: egui::Color32::from_rgb(45, 49, 52),
    text: egui::Color32::from_rgb(214, 218, 222),
    muted: egui::Color32::from_rgb(139, 145, 151),
    accent: egui::Color32::from_rgb(196, 202, 208),
    accent_text: egui::Color32::from_rgb(20, 22, 24),
    accent_faint: egui::Color32::from_rgb(36, 40, 43),
    danger: egui::Color32::from_rgb(214, 132, 126),
    warn: egui::Color32::from_rgb(210, 178, 116),
};

const LIGHT: Palette = Palette {
    bg: egui::Color32::from_rgb(237, 239, 241),
    card: egui::Color32::from_rgb(248, 249, 250),
    field: egui::Color32::from_rgb(237, 239, 241),
    hover: egui::Color32::from_rgb(228, 231, 234),
    line: egui::Color32::from_rgb(212, 216, 220),
    text: egui::Color32::from_rgb(32, 35, 38),
    muted: egui::Color32::from_rgb(99, 106, 113),
    accent: egui::Color32::from_rgb(48, 53, 58),
    accent_text: egui::Color32::from_rgb(247, 248, 249),
    accent_faint: egui::Color32::from_rgb(227, 230, 233),
    danger: egui::Color32::from_rgb(166, 76, 70),
    warn: egui::Color32::from_rgb(140, 105, 45),
};

fn palette(ui: &egui::Ui) -> Palette {
    if ui.visuals().dark_mode { DARK } else { LIGHT }
}

fn install_fonts(ctx: &egui::Context) {
    let windir = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:\\Windows"));
    let mut fonts = egui::FontDefinitions::default();
    let mut loaded = false;

    for (name, file, family) in [
        ("segoe", "segoeui.ttf", egui::FontFamily::Proportional),
        ("consolas", "consola.ttf", egui::FontFamily::Monospace),
    ] {
        let Ok(bytes) = std::fs::read(windir.join("Fonts").join(file)) else {
            continue;
        };
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, name.to_owned());
        loaded = true;
    }

    if loaded {
        ctx.set_fonts(fonts);
    }
}

fn style_for(dark: bool) -> egui::Style {
    let p = if dark { DARK } else { LIGHT };
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.dark_mode = dark;
    visuals.panel_fill = p.bg;
    visuals.window_fill = p.bg;
    visuals.extreme_bg_color = p.field;
    visuals.faint_bg_color = p.field;
    visuals.text_edit_bg_color = Some(p.field);
    visuals.override_text_color = Some(p.text);
    visuals.selection.bg_fill = p.accent.gamma_multiply(if dark { 0.35 } else { 0.22 });
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, p.accent);
    visuals.hyperlink_color = p.accent;
    visuals.warn_fg_color = p.warn;
    visuals.error_fg_color = p.danger;

    let radius = egui::CornerRadius::same(9);
    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = radius;
        widget.expansion = 0.0;
    }
    visuals.widgets.noninteractive.bg_fill = p.card;
    visuals.widgets.noninteractive.weak_bg_fill = p.card;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, p.line);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, p.muted);

    visuals.widgets.inactive.bg_fill = p.field;
    visuals.widgets.inactive.weak_bg_fill = p.field;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, p.line);
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, p.text);

    visuals.widgets.hovered.bg_fill = p.hover;
    visuals.widgets.hovered.weak_bg_fill = p.hover;
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, p.accent.gamma_multiply(0.45));
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, p.text);

    visuals.widgets.active.bg_fill = p.accent;
    visuals.widgets.active.weak_bg_fill = p.accent;
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, p.accent);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, p.accent_text);

    visuals.widgets.open = visuals.widgets.hovered;
    visuals.window_corner_radius = egui::CornerRadius::same(12);
    visuals.menu_corner_radius = egui::CornerRadius::same(10);
    visuals.window_shadow = egui::epaint::Shadow {
        offset: [0, 8],
        blur: 26,
        spread: 0,
        color: egui::Color32::from_black_alpha(if dark { 90 } else { 30 }),
    };
    visuals.popup_shadow = visuals.window_shadow;

    let mut style = egui::Style {
        visuals,
        ..Default::default()
    };
    style.spacing.item_spacing = egui::vec2(8.0, 7.0);
    style.spacing.button_padding = egui::vec2(11.0, 6.0);
    style.spacing.interact_size.y = 30.0;
    style.animation_time = 0.16;
    style
        .text_styles
        .insert(egui::TextStyle::Heading, egui::FontId::proportional(24.0));
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
    style
        .text_styles
        .insert(egui::TextStyle::Button, egui::FontId::proportional(13.5));
    style
        .text_styles
        .insert(egui::TextStyle::Small, egui::FontId::proportional(11.5));
    style
        .text_styles
        .insert(egui::TextStyle::Monospace, egui::FontId::monospace(12.5));
    style
}

fn configure_styles(ctx: &egui::Context) {
    ctx.set_style_of(egui::Theme::Dark, style_for(true));
    ctx.set_style_of(egui::Theme::Light, style_for(false));
}

fn apply_theme(ctx: &egui::Context, dark: bool) {
    ctx.set_theme(if dark {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    });
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(if dark {
        egui::SystemTheme::Dark
    } else {
        egui::SystemTheme::Light
    }));
}

fn card_frame(p: &Palette, border: egui::Color32) -> egui::Frame {
    egui::Frame::NONE
        .fill(p.card)
        .stroke(egui::Stroke::new(1.0_f32, border))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin::symmetric(14, 9))
}

fn card(ui: &mut egui::Ui, p: &Palette, add: impl FnOnce(&mut egui::Ui)) {
    card_frame(p, p.line).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
}

fn header(ui: &mut egui::Ui, p: &Palette) -> bool {
    let mut toggle_theme = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("AntiAFK").size(22.0).color(p.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let theme_name = if ui.visuals().dark_mode {
                "Тема: тёмная"
            } else {
                "Тема: светлая"
            };
            let theme =
                egui::Button::new(egui::RichText::new(theme_name).size(12.5).color(p.muted))
                    .frame(false);
            if ui
                .add(theme)
                .on_hover_text("Переключить светлую и тёмную тему")
                .clicked()
            {
                toggle_theme = true;
            }
        });
    });
    toggle_theme
}

fn section_title(ui: &mut egui::Ui, p: &Palette, text: &str) {
    ui.label(egui::RichText::new(text).size(11.0).color(p.muted));
}

fn dot(ui: &mut egui::Ui, color: egui::Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(9.0, 9.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 3.5, color);
}

fn chip(ui: &mut egui::Ui, label: &str, selected: bool, p: &Palette) -> bool {
    ui.add(
        egui::Button::new(egui::RichText::new(label).size(12.0).color(if selected {
            p.text
        } else {
            p.muted
        }))
        .fill(if selected { p.accent_faint } else { p.field })
        .stroke(egui::Stroke::new(
            1.0_f32,
            if selected { p.accent } else { p.line },
        ))
        .corner_radius(egui::CornerRadius::same(7))
        .min_size(egui::vec2(0.0, 28.0))
        .small(),
    )
    .clicked()
}

fn key_selected(current: &str, preset: &str) -> bool {
    current.trim().eq_ignore_ascii_case(preset)
}

impl Drop for AntiAfkApp {
    fn drop(&mut self) {
        if let Some(mut worker) = self.worker.take() {
            let _ = worker.stop();
        }
        if self.settings_loaded {
            let _ = save_settings(&self.settings_path, &self.settings);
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

#[derive(PartialEq, Eq)]
enum KeyHint {
    Ok,
    Reserved,
    Invalid,
}

fn key_preview(input: &str) -> (String, KeyHint) {
    match parse_key(input) {
        Ok(choice) if choice.key == Key::F8 => ("F8 зарезервирована".to_owned(), KeyHint::Reserved),
        Ok(choice) => (format!("Клавиша: {}", choice.name), KeyHint::Ok),
        Err(_) => ("Неизвестная клавиша".to_owned(), KeyHint::Invalid),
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

fn presses_label(count: u64) -> String {
    let word = match count % 100 {
        11..=14 => "нажатий",
        _ => match count % 10 {
            1 => "нажатие",
            2..=4 => "нажатия",
            _ => "нажатий",
        },
    };
    format!("{count} {word}")
}

fn remaining_until_next(
    interval: Duration,
    last_press: Option<Instant>,
    started_at: Instant,
    now: Instant,
) -> Duration {
    let since = match last_press {
        Some(last) => now.saturating_duration_since(last),
        None => now.saturating_duration_since(started_at),
    };
    interval.saturating_sub(since)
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

const ICON_SIZE: u32 = 64;

fn app_icon() -> egui::IconData {
    let center = ICON_SIZE as f32 / 2.0;
    let mut rgba = Vec::with_capacity((ICON_SIZE * ICON_SIZE * 4) as usize);
    for y in 0..ICON_SIZE {
        for x in 0..ICON_SIZE {
            let pixel = icon_pixel(x as f32 + 0.5 - center, y as f32 + 0.5 - center);
            rgba.extend_from_slice(&pixel);
        }
    }
    egui::IconData {
        rgba,
        width: ICON_SIZE,
        height: ICON_SIZE,
    }
}

fn icon_pixel(dx: f32, dy: f32) -> [u8; 4] {
    const HALF: f32 = 30.0;
    const RADIUS: f32 = 13.0;
    const BG: [u8; 4] = [24, 26, 28, 255];
    const FG: [u8; 4] = [214, 218, 222, 255];

    let qx = dx.abs() - (HALF - RADIUS);
    let qy = dy.abs() - (HALF - RADIUS);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - RADIUS;
    if outside > 0.0 {
        return [0, 0, 0, 0];
    }

    let dist = (dx * dx + dy * dy).sqrt();
    if (dist - 17.0).abs() <= 2.0 || dist <= 6.0 {
        FG
    } else {
        BG
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([640.0, 860.0])
            .with_min_inner_size([560.0, 560.0])
            .with_icon(app_icon()),
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "AntiAFK",
        options,
        Box::new(|cc| Ok(Box::new(AntiAfkApp::new(cc)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_icon_is_square_rgba_with_center_dot() {
        let icon = app_icon();
        assert_eq!(icon.width, ICON_SIZE);
        assert_eq!(icon.height, ICON_SIZE);
        assert_eq!(icon.rgba.len(), (ICON_SIZE * ICON_SIZE * 4) as usize);
        let center = ((ICON_SIZE / 2 * ICON_SIZE + ICON_SIZE / 2) * 4) as usize;
        assert_eq!(&icon.rgba[center..center + 4], &[214, 218, 222, 255]);
        assert_eq!(&icon.rgba[0..4], &[0, 0, 0, 0]);
    }

    #[test]
    fn theme_preference_switches_palette() {
        let ctx = egui::Context::default();
        configure_styles(&ctx);

        apply_theme(&ctx, false);
        assert!(!ctx.global_style().visuals.dark_mode);
        assert_eq!(ctx.global_style().visuals.panel_fill, LIGHT.bg);

        apply_theme(&ctx, true);
        assert!(ctx.global_style().visuals.dark_mode);
        assert_eq!(ctx.global_style().visuals.panel_fill, DARK.bg);
    }

    #[test]
    fn pluralizes_press_counts() {
        assert_eq!(presses_label(0), "0 нажатий");
        assert_eq!(presses_label(1), "1 нажатие");
        assert_eq!(presses_label(3), "3 нажатия");
        assert_eq!(presses_label(5), "5 нажатий");
        assert_eq!(presses_label(11), "11 нажатий");
        assert_eq!(presses_label(21), "21 нажатие");
        assert_eq!(presses_label(102), "102 нажатия");
    }

    #[test]
    fn formats_elapsed_time() {
        assert_eq!(format_elapsed(0), "00:00");
        assert_eq!(format_elapsed(59), "00:59");
        assert_eq!(format_elapsed(61), "01:01");
        assert_eq!(format_elapsed(3600), "1:00:00");
        assert_eq!(format_elapsed(3725), "1:02:05");
    }

    #[test]
    fn counts_down_from_start_and_last_press() {
        let now = Instant::now();
        let interval = Duration::from_secs(10);

        assert_eq!(
            remaining_until_next(interval, None, now - Duration::from_secs(3), now),
            Duration::from_secs(7)
        );
        assert_eq!(
            remaining_until_next(interval, Some(now - Duration::from_secs(4)), now, now),
            Duration::from_secs(6)
        );
        assert_eq!(
            remaining_until_next(interval, Some(now - Duration::from_secs(12)), now, now),
            Duration::ZERO
        );
    }
}
