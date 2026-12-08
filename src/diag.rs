//! Anota pausas largas en el escritorio sin escribir en el hilo de la interfaz.
use std::{
    fs::{OpenOptions, metadata, rename},
    io::Write,
    path::Path,
    sync::{Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub enum Stage {
    Tick,
    Player,
    Draw,
    WaitingForFrame,
    Idle,
}

impl Stage {
    fn description(self) -> &'static str {
        match self {
            Self::Tick => "procesando eventos",
            Self::Player => "actualizando el reproductor",
            Self::Draw => "dibujando la interfaz",
            Self::WaitingForFrame => "esperando el siguiente cuadro durante la reproducción",
            Self::Idle => "en reposo",
        }
    }
}

struct State {
    stage: Stage,
    since: Instant,
    frame_start: Instant,
    slow_frame: Option<Duration>,
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();

fn change(f: impl FnOnce(&mut State)) {
    if let Some(state) = STATE.get() {
        f(&mut state.lock().unwrap_or_else(|e| e.into_inner()));
    }
}

pub fn init(db: &Path) {
    let path = db.with_file_name("lentitud.log");
    let now = Instant::now();
    let state = State {
        stage: Stage::Idle,
        since: now,
        frame_start: now,
        slow_frame: None,
    };
    if STATE.set(Mutex::new(state)).is_err() {
        return;
    }
    let _ = thread::Builder::new()
        .name("diagnóstico".into())
        .spawn(move || {
            let mut reported = None;
            loop {
                thread::sleep(Duration::from_secs(1));
                let mut stalled = None;
                let mut slow = None;
                change(|s| {
                    slow = s.slow_frame.take();
                    let elapsed = s.since.elapsed();
                    if !matches!(s.stage, Stage::Idle)
                        && elapsed >= Duration::from_secs(3)
                        && reported != Some(s.since)
                    {
                        reported = Some(s.since);
                        stalled = Some((s.stage, elapsed));
                    }
                });
                if let Some((stage, elapsed)) = stalled {
                    note(
                        &path,
                        &format!("{:.1} s {}", elapsed.as_secs_f32(), stage.description()),
                    );
                }
                if let Some(elapsed) = slow {
                    note(
                        &path,
                        &format!("cuadro lento de {:.1} s", elapsed.as_secs_f32()),
                    );
                }
            }
        });
}

fn note(path: &Path, message: &str) {
    let time = chrono::Local::now().format("%F %T");
    let line = format!("{time} v{}: {message}\n", env!("CARGO_PKG_VERSION"));
    if metadata(path).is_ok_and(|m| m.len() + line.len() as u64 > 64 * 1024)
        && rename(path, path.with_extension("log.1")).is_err()
    {
        return;
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(line.as_bytes());
    }
}

pub fn stage(stage: Stage) {
    change(|s| {
        s.since = Instant::now();
        s.stage = stage;
        if matches!(stage, Stage::Tick) {
            s.frame_start = s.since;
        }
    });
}

pub fn end(playing: bool) {
    change(|s| {
        s.since = Instant::now();
        let elapsed = s.since.duration_since(s.frame_start);
        if elapsed >= Duration::from_millis(1500) {
            s.slow_frame = Some(elapsed);
        }
        s.stage = if playing {
            Stage::WaitingForFrame
        } else {
            Stage::Idle
        };
    });
}
