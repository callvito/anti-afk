# Проверка AntiAFK

## TDD

### RED

Команда:

```powershell
cargo check --tests
```

До реализации тесты падали с `E0432`: отсутствовали `AppSettings`, `load_settings`, `save_settings`, `KeyChoice`, `PressWorker`, `parse_interval`, `parse_key`. Отдельный сбой linker `dlltool.exe` RED не засчитывался.

### GREEN

Команда с локальным GNU binutils в PATH:

```powershell
$env:Path = "$PWD\.toolchains\mingw-binutils\bin;$env:Path"
cargo test
```

Результат: **11 passed, 0 failed**.

| Гарантия | Тест | Результат |
|---|---|---|
| Space, русский alias, WASD virtual-key, цифры, Enter, стрелки и F12 распознаются | `tests/engine.rs::parses_common_keys_and_aliases` | PASS |
| Имена клавиш нормализуются | `tests/engine.rs::returns_canonical_key_names` | PASS |
| Пустые и неизвестные клавиши отклоняются | `tests/engine.rs::rejects_unknown_or_empty_keys` | PASS |
| Десятичный интервал с запятой работает | `tests/engine.rs::parses_decimal_interval` | PASS |
| Нулевые, отрицательные, слишком малые/большие и нечисловые интервалы отклоняются | `tests/engine.rs::rejects_invalid_intervals` | PASS |
| Нажатия повторяются и прекращаются после stop | `tests/engine.rs::worker_presses_repeatedly_and_stops_without_extra_presses` | PASS |
| Stop прерывает ожидание интервала, первое нажатие не происходит раньше интервала | `tests/engine.rs::worker_stop_interrupts_interval_wait` | PASS |
| Ошибка отправки передаётся в приложение | `tests/engine.rs::worker_reports_sender_errors` | PASS |
| Настройки сохраняются и загружаются | `tests/settings.rs::settings_round_trip` | PASS |
| Отсутствующий файл настроек даёт defaults | `tests/settings.rs::missing_settings_use_defaults` | PASS |
| Повреждённый JSON возвращает ошибку | `tests/settings.rs::malformed_settings_return_error` | PASS |

## Статические проверки

- `cargo fmt --all -- --check`: PASS.
- `cargo clippy --tests -- -D warnings`: PASS.
- Security grep по `src`: секретов и `unsafe` не найдено.
- Повторный `rust-reviewer`: оставшихся CRITICAL/HIGH/MEDIUM не найдено, пункты 1–6 закрыты.

## Проверенные свойства review

- F8 обрабатывается в `App::logic`, поэтому продолжает работать при свёрнутом GUI.
- ASCII-буквы и цифры используют Windows virtual-key, а не зависящий от раскладки Unicode-fallback.
- Нажатие удерживается 50 мс для совместимости с игровым вводом.
- Первое нажатие происходит после интервала, а не во время сворачивания окна.
- При недоступной F8 предупреждение сохраняется, окно не сворачивается.
- Worker останавливается через channel + join, ошибки sender не скрываются.

## Release и target acceptance

- `.\build.ps1`: PASS; тесты повторно пройдены, release собран за 5 мин 18 с.
- EXE: `dist\AntiAFK.exe`.
- Размер: **5 152 256 bytes (4,91 MiB)**.
- SHA-256: `4BBC83495127C0BF6F590ADA24BCED2CF72CD5A02D1F4FC16C880428C0C0A4E1`.
- `.\smoke.ps1`: PASS; процесс запущен, окно `AntiAFK` создано, размер 446×359.
- `artifacts\AntiAFK-smoke.png` получен через `PrintWindow` и проверен визуально: интерфейс и русский текст отображаются правильно.
- Target acceptance: **VERIFIED для локального Windows GUI**. Это не проверка внутри Fortnite.

## Ограничения проверки

Процент code coverage не измерялся. Реальный ввод в Fortnite не выполнялся, чтобы не вмешиваться в запущенную игру. Нажатия проверены через mock-sender; `enigo` используется в release, но игровая совместимость требует пользовательской проверки.
