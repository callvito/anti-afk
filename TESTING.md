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

Результат: **17 passed, 0 failed**.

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
- «Сбросить настройки» сразу сохраняет defaults, «Папка настроек» создаёт каталог и открывает его в Проводнике.
- «Свернуть» не запускает нажатия и не меняет настройки.
- Строка проверки клавиши использует тот же `parse_key`, что и запуск.
- «Fortnite» перечитывает список и выбирает первое окно с `fortnite` в имени процесса.
- Тема переключается через `ctx.set_theme` и не сохраняется между запусками.
- Время сеанса считается от `Instant` при старте и сбрасывается при остановке.

## Release и target acceptance

- `.\build.ps1`: PASS; тесты повторно пройдены, release собран.
- EXE: `dist\AntiAFK.exe`.
- Размер: **5 330 944 bytes (5,08 MiB)**.
- SHA-256: `30151558F47760E28EEC9B53C5DBED4957CD565DA14A108BE893B86FF7546DE5`.
- `.\smoke.ps1`: PASS; процесс запущен, окно `AntiAFK` создано, размер 636×819.
- `artifacts\AntiAFK-smoke.png` проверен визуально: два режима, 16 пресетов клавиш, проверка клавиши, кнопки «Fortnite», «Проверить», «Сбросить настройки», «Папка настроек», «Тема», «Свернуть» и версия 1.3.0 отображаются правильно.
- Target acceptance: **VERIFIED для локального Windows GUI**. Ввод в Fortnite не проверялся.

## Ограничения проверки

Процент code coverage не измерялся. Реальный ввод в Fortnite не выполнялся, чтобы не вмешиваться в запущенную игру. Нажатия проверены через mock-sender; `enigo` и Win32-вызовы используются в release, но совместимость с Fortnite требует пользовательской проверки. Фоновый режим зависит от того, принимает ли игра `PostMessage`; при игнорировании используйте обычный режим. Кнопка «Проверить» проверена сборкой и smoke-скриншотом; фактическое нажатие требует запущенной игры.
