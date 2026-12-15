//! Short UI / tray feedback sounds (Freefall-style presence without TTS).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

type Slot = Rc<RefCell<Option<mocida::sound::Sound>>>;

fn load(path: &Path) -> Option<mocida::sound::Sound> {
    if !path.is_file() {
        return None;
    }
    mocida::sound::Sound::load_wav(&path.to_string_lossy()).ok()
}

fn play_slot(slot: &Slot, gain: f32) {
    if let Some(s) = slot.borrow_mut().as_mut() {
        s.set_gain(gain);
        s.play();
    }
}

#[derive(Clone)]
pub struct UiSounds {
    click: Slot,
    tray: Slot,
    ok: Slot,
}

impl UiSounds {
    pub fn load(audio_dir: &Path) -> Self {
        Self {
            click: Rc::new(RefCell::new(load(&audio_dir.join("click.wav")))),
            tray: Rc::new(RefCell::new(load(&audio_dir.join("tray.wav")))),
            ok: Rc::new(RefCell::new(load(&audio_dir.join("ok.wav")))),
        }
    }

    pub fn click(&self) {
        play_slot(&self.click, 0.45);
    }

    pub fn tray(&self) {
        play_slot(&self.tray, 0.5);
    }

    pub fn ok(&self) {
        play_slot(&self.ok, 0.45);
    }
}

pub fn audio_dir_from(root: &Path) -> PathBuf {
    let bundled = root.join("assets").join("audio");
    if bundled.is_dir() {
        return bundled;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join("audio")
}
