# Проверка AntiAFK

## TDD

### RED

Команда:

```powershell
cargo check --tests
```

До реализации тесты падали с `E0432`: отсутствовали `AppSettings`, `load_settings`, `save_settings`, `KeyChoice`, `PressWorker`, `parse_interval`, `parse_key`, `parse_hold_ms`, `virtual_key`. Отдельный сбой linker `dlltool.exe` RED не засчитывался.

### GREEN

Команда с локальным GNU binutils в PATH:

```powershell
$env:Path = "$PWD\.toolchains\mingw-binutils\bin;$env:Path"
cargo test
```

Результат: **18 passed, 0 failed**.

| Гарантия | Тест | Результат |
|---|---|---|
| Space, русский alias, WASD virtual-key, цифры, Enter, стрелки и F12 распознаются | `tests/engine.rs::parses_common_keys_and_aliases` | PASS |
| Имена клавиш нормализуются | `tests/engine.rs::returns_canonical_key_names` | PASS |
| Пустые и неизвестные клавиши отклоняются | `tests/engine.rs::rejects_unknown_or_empty_keys` | PASS |
| Десятичный интервал с запятой работает | `tests/engine.rs::parses_decimal_interval` | PASS |
| Нулевые, отрицательные, слишком малые/большие и нечисловые интервалы отклоняются | `tests/engine.rs::rejects_invalid_intervals` | PASS |
| Удержание принимается только в диапазоне 10–1000 мс | `tests/engine.rs::parses_hold_range` | PASS |
| Клавиши получают Windows virtual-key для фонового режима | `tests/engine.rs::maps_virtual_keys_for_background_input` | PASS |
| Дополнительные клавиши: CapsLock, numpad, символы | `tests/engine.rs::parses_extended_keys` | PASS |
| Нажатия повторяются и прекращаются после stop | `tests/engine.rs::worker_presses_repeatedly_and_stops_without_extra_presses` | PASS |
| Stop прерывает ожидание интервала, первое нажатие не происходит раньше интервала | `tests/engine.rs::worker_stop_interrupts_interval_wait` | PASS |
| Успешные нажатия учитываются счётчиком | `tests/engine.rs::worker_counts_successful_presses` | PASS |
| Ошибка отправки передаётся в приложение | `tests/engine.rs::worker_reports_sender_errors` | PASS |
| Настройки сохраняются и загружаются, включая режим, удержание и окно | `tests/settings.rs::settings_round_trip` | PASS |
| Старый JSON без новых полей получает defaults | `tests/settings.rs::old_settings_get_new_defaults` | PASS |
| Старый режим `alt_tab` читается как фоновый | `tests/settings.rs::legacy_alt_tab_mode_maps_to_background` | PASS |
| Отсутствующий файл настроек даёт defaults | `tests/settings.rs::missing_settings_use_defaults` | PASS |
| Повреждённый JSON возвращает ошибку | `tests/settings.rs::malformed_settings_return_error` | PASS |
| Переключение темы меняет палитру и `dark_mode` | `src/main.rs::tests::theme_preference_switches_palette` | PASS |
| Иконка 64×64 RGBA, фон прозрачный, центр — светлая точка | `src/main.rs::tests::app_icon_is_square_rgba_with_center_dot` | PASS |

Результат: **19 passed, 0 failed** (1 + 12 + 5 + 1 unit-тест иконки).

Красная фаза иконки: до реализации `cargo test --bin anti-afk` падал с `E0425` (`ICON_SIZE`, `app_icon` не найдены), затем тест стал зелёным после добавления `app_icon`.

## Статические проверки

- `cargo fmt --all -- --check`: PASS.
- `cargo clippy --all-targets -- -D warnings`: PASS.
- Security grep по `src`: секретов не найдено.
- В `src/input.rs` есть `unsafe` для Win32 API. Каждый блок помечен `SAFETY`-комментарием, дескрипторы закрываются, буферы локальные.

## Проверенные свойства review

- F8 обрабатывается в `App::logic`, поэтому продолжает работать при свёрнутом GUI.
- ASCII-буквы и цифры используют Windows virtual-key, а не зависящий от раскладки Unicode-fallback.
- Нажатие удерживается заданное время (по умолчанию 50 мс).
- Первое нажатие происходит после интервала, а не во время сворачивания окна.
- Список окон показывает только видимые окна с заголовком и исключает собственный процесс.
- Два режима: «Обычный» и «Фон: без активации». Режим Alt-Tab удалён; старый JSON `alt_tab` читается как фон.
- Кнопка «Проверить» в обычном режиме кратко активирует выбранное окно через `AttachThreadInput` + `SetForegroundWindow` и возвращает прежнее.
- При недоступной F8 предупреждение сохраняется, окно не сворачивается.
- Фоновый режим использует `PostMessageW` с virtual-key и scan code, без внедрения в процесс.
- Worker останавливается через channel + join, ошибки sender не скрываются.
- Кнопки-пресеты меняют только текстовые поля клавиши и интервала; парсинг остаётся общим.
- «Сбросить настройки» сразу сохраняет defaults.
- Кнопки «Свернуть» и «Папка настроек» удалены в 2.0.0; сворачивание — штатная кнопка Windows.
- Иконка окна генерируется кодом (`app_icon`) и передаётся через `ViewportBuilder::with_icon`; отдельного файла-ресурса нет.
- Строка проверки клавиши использует тот же `parse_key`, что и запуск.
- «Fortnite» перечитывает список и выбирает первое окно с `fortnite` в имени процесса.
- Тема переключает стили `Theme::Dark` и `Theme::Light`, а также заголовок окна; выбор не сохраняется между запусками.
- Палитра задана отдельно для тёмной и светлой темы; тёмная — графитовая (фон `#111213`, без ярких акцентов), выбранные пресеты и режим подсвечены светлой рамкой.
- Шрифт: Segoe UI для текста и Consolas для таймера загружаются из системы; при отсутствии используется встроенный шрифт egui.
- Кнопка запуска и дополнительные действия закреплены в нижней панели и не прокручиваются вместе с настройками.
- Статусовая карточка различает ошибку, предупреждение, работу и остановку; при занятой F8 показывается предупреждение, а не ошибка.
- Время сеанса считается от `Instant` при старте и сбрасывается при остановке.
- Клавиша `F8` в футере оформлена как клавиша-подсказка; версия берётся из `CARGO_PKG_VERSION`.

## Release и target acceptance

- `.\build.ps1`: PASS; тесты повторно пройдены, release собран.
- EXE: `dist\AntiAFK.exe`.
- Версия: **2.0.0**.
- Размер: **5 364 224 bytes (5,12 MiB)**.
- SHA-256: `EA190E68EC4949646D9F59E50369DBDCB5D0EF11F676B96A807DA452ACB41F0F`.
- `.\smoke.ps1`: PASS; процесс запущен, окно `AntiAFK` создано, размер 656×899.
- `artifacts\AntiAFK-smoke.png` проверен визуально: упрощённый экран, иконка видна в заголовке окна, карточки и нижняя панель отображаются правильно.
- Иконка `.exe` в Проводнике не встроена: в окружении нет `windres`/`rc.exe`. Видна иконка окна и панели задач во время работы.
- Светлая палитра проверена отдельной сборкой со стартом в светлой теме: контраст текста, карточек, пресетов и кнопок в порядке.
- `src/main.rs::tests::theme_preference_switches_palette` подтверждает переключение стилей и палитры без запуска окна.
- Target acceptance: **VERIFIED для локального Windows GUI**. Ввод в Fortnite не проверялся.

## Ограничения проверки

Процент code coverage не измерялся. Реальный ввод в Fortnite не выполнялся, чтобы не вмешиваться в запущенную игру. Нажатия проверены через mock-sender; `enigo` и Win32-вызовы используются в release, но совместимость с Fortnite требует пользовательской проверки. Фоновый режим зависит от того, принимает ли игра `PostMessage`; при игнорировании используйте обычный режим. Кнопка «Проверить» проверена сборкой и smoke-скриншотом; фактическое нажатие требует запущенной игры. Во время финального smoke-теста `F8` была занята другим запущенным экземпляром AntiAFK, поэтому проверена ветка предупреждения и запуск кнопкой, а не глобальная горячая клавиша.
