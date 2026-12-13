use crate::KeyChoice;
use enigo::Key;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub struct PressWorker {
    stop_sender: Option<mpsc::Sender<()>>,
    handle: Option<JoinHandle<()>>,
    error: Arc<Mutex<Option<String>>>,
    presses: Arc<AtomicU64>,
    last_press: Arc<Mutex<Option<Instant>>>,
}

impl PressWorker {
    pub fn spawn<F>(choice: KeyChoice, interval: Duration, mut sender: F) -> Self
    where
        F: FnMut(Key) -> Result<(), String> + Send + 'static,
    {
        let (stop_sender, stop_receiver) = mpsc::channel();
        let error = Arc::new(Mutex::new(None));
        let worker_error = Arc::clone(&error);
        let presses = Arc::new(AtomicU64::new(0));
        let worker_presses = Arc::clone(&presses);
        let last_press = Arc::new(Mutex::new(None));
        let worker_last_press = Arc::clone(&last_press);

        let handle = thread::spawn(move || {
            let result = (|| {
                loop {
                    match stop_receiver.recv_timeout(interval) {
                        Ok(()) | Err(RecvTimeoutError::Disconnected) => break Ok(()),
                        Err(RecvTimeoutError::Timeout) => {
                            sender(choice.key)?;
                            *worker_last_press
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                                Some(Instant::now());
                            worker_presses.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
            })();

            if let Err(message) = result {
                let mut slot = worker_error
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                *slot = Some(message);
            }
        });

        Self {
            stop_sender: Some(stop_sender),
            handle: Some(handle),
            error,
            presses,
            last_press,
        }
    }

    pub fn is_running(&self) -> bool {
        self.handle
            .as_ref()
            .is_some_and(|handle| !handle.is_finished())
    }

    pub fn press_count(&self) -> u64 {
        self.presses.load(Ordering::Relaxed)
    }

    pub fn last_press(&self) -> Option<Instant> {
        *self
            .last_press
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn take_error(&self) -> Option<String> {
        self.error
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
    }

    pub fn stop(&mut self) -> Result<(), String> {
        if let Some(sender) = self.stop_sender.take() {
            let _ = sender.send(());
        }
        if let Some(handle) = self.handle.take() {
            handle
                .join()
                .map_err(|_| "Поток автонажатий завершился с паникой".to_owned())?;
        }
        Ok(())
    }
}

impl Drop for PressWorker {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

pub fn parse_interval(input: &str) -> Result<Duration, String> {
    let seconds = input
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .map_err(|_| "Интервал должен быть числом от 0,1 до 3600 секунд".to_owned())?;

    if !seconds.is_finite() || !(0.1..=3600.0).contains(&seconds) {
        return Err("Интервал должен быть от 0,1 до 3600 секунд".to_owned());
    }

    Ok(Duration::from_secs_f64(seconds))
}

pub fn parse_hold_ms(value: u32) -> Result<Duration, String> {
    if !(10..=1000).contains(&value) {
        return Err("Удержание должно быть от 10 до 1000 миллисекунд".to_owned());
    }

    Ok(Duration::from_millis(u64::from(value)))
}
