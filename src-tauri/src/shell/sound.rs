//! The chime, embedded in the binary. `npm run sound:build` regenerates it.

use tauri::AppHandle;

#[cfg(target_os = "macos")]
const CHIME: &[u8] = include_bytes!("../../../misc/notification-sound.wav");

/// One chime per call: several processes ending together are heard together.
#[cfg(target_os = "macos")]
pub fn chime(app: &AppHandle) {
    let _ = app.run_on_main_thread(play);
}

#[cfg(target_os = "macos")]
fn play() {
    use objc2::{rc::Retained, AnyThread};
    use objc2_app_kit::NSSound;
    use objc2_foundation::NSData;
    use std::cell::RefCell;

    thread_local! {
        // A sound released while it plays falls silent.
        static PLAYING: RefCell<Vec<Retained<NSSound>>> = const { RefCell::new(Vec::new()) };
    }

    let Some(sound) = NSSound::initWithData(NSSound::alloc(), &NSData::with_bytes(CHIME)) else {
        eprintln!("WatchMe: the chime could not be read");
        return;
    };
    if !sound.play() {
        eprintln!("WatchMe: the chime could not be played");
        return;
    }
    PLAYING.with_borrow_mut(|playing| {
        playing.retain(|sound| sound.isPlaying());
        playing.push(sound);
    });
}

#[cfg(not(target_os = "macos"))]
pub fn chime(_: &AppHandle) {}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use objc2::AnyThread;
    use objc2_app_kit::NSSound;
    use objc2_foundation::NSData;

    #[test]
    fn the_embedded_chime_is_a_sound_macos_reads() {
        let data = NSData::with_bytes(super::CHIME);
        let sound = NSSound::initWithData(NSSound::alloc(), &data).unwrap();
        assert!(sound.duration() > 0.1);
    }
}
