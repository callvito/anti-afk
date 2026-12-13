use anti_afk::{KeyChoice, PressWorker, parse_hold_ms, parse_interval, parse_key};
use enigo::Key;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

#[test]
fn parses_common_keys_and_aliases() {
    assert_eq!(parse_key("space").unwrap().key, Key::Space);
    assert_eq!(parse_key("Пробел").unwrap().key, Key::Space);
    assert_eq!(parse_key("W").unwrap().key, Key::Other(0x57));
    assert_eq!(parse_key("1").unwrap().key, Key::Other(0x31));
    assert_eq!(parse_key("enter").unwrap().key, Key::Return);
    assert_eq!(parse_key("up").unwrap().key, Key::UpArrow);
    assert_eq!(parse_key("F12").unwrap().key, Key::F12);
}

#[test]
fn returns_canonical_key_names() {
    assert_eq!(parse_key(" Пробел ").unwrap().name, "space");
    assert_eq!(parse_key("Esc").unwrap().name, "escape");
    assert_eq!(parse_key("W").unwrap().name, "w");
}

#[test]
fn rejects_unknown_or_empty_keys() {
    for value in ["", "not-a-key", "ww", " "] {
        assert!(parse_key(value).is_err(), "Клавиша принята: {value:?}");
    }
}

#[test]
fn parses_decimal_interval() {
    assert_eq!(parse_interval("2,5").unwrap(), Duration::from_millis(2500));
    assert_eq!(parse_interval("0.1").unwrap(), Duration::from_millis(100));
}

#[test]
fn rejects_invalid_intervals() {
    for value in ["", "abc", "0", "-1", "0.01", "3601", "NaN", "inf"] {
        assert!(parse_interval(value).is_err(), "Интервал принят: {value:?}");
    }
}

#[test]
fn parses_hold_range() {
    assert_eq!(parse_hold_ms(10).unwrap(), Duration::from_millis(10));
    assert_eq!(parse_hold_ms(1000).unwrap(), Duration::from_millis(1000));

    for value in [0, 9, 1001, u32::MAX] {
        assert!(parse_hold_ms(value).is_err(), "Удержание принято: {value}");
    }
}

#[test]
fn maps_virtual_keys_for_background_input() {
    assert_eq!(parse_key("space").unwrap().virtual_key(), Some(0x20));
    assert_eq!(parse_key("W").unwrap().virtual_key(), Some(0x57));
    assert_eq!(parse_key("up").unwrap().virtual_key(), Some(0x26));
    assert_eq!(parse_key("f5").unwrap().virtual_key(), Some(0x74));
}

#[test]
fn parses_extended_keys() {
    assert_eq!(parse_key("capslock").unwrap().key, Key::Other(0x14));
    assert_eq!(parse_key("num7").unwrap().key, Key::Other(0x67));
    assert_eq!(parse_key("-").unwrap().key, Key::Other(0xBD));
    assert_eq!(parse_key(";").unwrap().key, Key::Other(0xBA));
    assert_eq!(parse_key("numadd").unwrap().virtual_key(), Some(0x6B));
    assert_eq!(parse_key("printscreen").unwrap().virtual_key(), Some(0x2C));
}

fn receive_two_presses(worker: &PressWorker, receiver: &mpsc::Receiver<()>) {
    receiver
        .recv_timeout(Duration::from_secs(1))
        .expect("Первое нажатие не выполнено");
    receiver
        .recv_timeout(Duration::from_secs(1))
        .expect("Второе нажатие не выполнено");
    assert!(worker.is_running());
}

#[test]
fn worker_presses_repeatedly_and_stops_without_extra_presses() {
    let (pressed_tx, pressed_rx) = mpsc::channel();
    let mut worker = PressWorker::spawn(
        KeyChoice::new("space", Key::Space),
        Duration::from_millis(10),
        move |_| {
            pressed_tx.send(()).unwrap();
            Ok(())
        },
    );

    receive_two_presses(&worker, &pressed_rx);
    worker.stop().unwrap();
    assert!(!worker.is_running());
    while pressed_rx.try_recv().is_ok() {}
    thread::sleep(Duration::from_millis(40));
    assert!(pressed_rx.try_recv().is_err());
}

#[test]
fn worker_stop_interrupts_interval_wait() {
    let (pressed_tx, pressed_rx) = mpsc::channel();
    let mut worker = PressWorker::spawn(
        KeyChoice::new("space", Key::Space),
        Duration::from_secs(60),
        move |_| {
            pressed_tx.send(()).unwrap();
            Ok(())
        },
    );

    thread::sleep(Duration::from_millis(20));
    assert!(pressed_rx.try_recv().is_err());
    assert!(worker.last_press().is_none());

    let started = Instant::now();
    worker.stop().unwrap();
    assert!(started.elapsed() < Duration::from_secs(1));
    assert!(pressed_rx.try_recv().is_err());
}

#[test]
fn worker_counts_successful_presses() {
    let (pressed_tx, pressed_rx) = mpsc::channel();
    let mut worker = PressWorker::spawn(
        KeyChoice::new("space", Key::Space),
        Duration::from_millis(10),
        move |_| {
            pressed_tx.send(()).unwrap();
            Ok(())
        },
    );

    receive_two_presses(&worker, &pressed_rx);
    let deadline = Instant::now() + Duration::from_secs(1);
    while worker.press_count() < 2 && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }

    assert!(worker.press_count() >= 2);
    let last_press = worker.last_press().expect("Время нажатия не записано");
    assert!(last_press.elapsed() < Duration::from_secs(1));
    worker.stop().unwrap();
}

#[test]
fn worker_reports_sender_errors() {
    let mut worker = PressWorker::spawn(
        KeyChoice::new("space", Key::Space),
        Duration::from_millis(10),
        |_| Err("test failure".to_owned()),
    );

    let deadline = Instant::now() + Duration::from_secs(1);
    while worker.is_running() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }

    assert!(!worker.is_running());
    assert_eq!(worker.take_error().as_deref(), Some("test failure"));
    worker.stop().unwrap();
}
