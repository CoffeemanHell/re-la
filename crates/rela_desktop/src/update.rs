//! The portable Windows exe keeps itself up to date (rela_core::update): a check soon after the start, then hourly, until
//! a new version is in place. It runs from the next start; nothing is restarted under the listener.
use crate::hub::player;
use std::path::PathBuf;
use std::time::Duration;

const VERSION: &str = env!("RELA_VERSION"); // empty in a local build: never replaced

/// The exe the launcher (crates/launcher) runs this app from; None where re-la does not update itself.
pub fn exe() -> Option<PathBuf> {
    std::env::var_os("RELA_EXE").filter(|_| !VERSION.is_empty()).map(PathBuf::from)
}

fn wanted() -> bool {
    let (tx, rx) = std::sync::mpsc::channel();
    player().call(move |c| {
        let _ = tx.send(c.opt("autoUpdate"));
    });
    rx.recv().unwrap_or(false)
}

pub fn start() {
    let Some(exe) = exe() else { return };
    let _ = std::thread::Builder::new().name("re-la-update".into()).spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("update runtime");
        std::thread::sleep(Duration::from_secs(20)); // the start has enough to load
        loop {
            if wanted() {
                match rt.block_on(rela_core::update::update(&exe, VERSION)) {
                    Ok(Some(v)) => {
                        let msg = if rela_core::i18n::english() {
                            format!("re-la {v} is ready: it starts the next time you open re-la.")
                        } else {
                            format!("re-la {v} hazır: re-la'yı yeniden açınca bu sürüm başlar.")
                        };
                        player().call(move |c| c.set_status(msg));
                        return;
                    }
                    Ok(None) => {}
                    Err(e) => eprintln!("update: {e}"), // no network, GitHub's rate limit, a folder we may not write in: next time
                }
            }
            std::thread::sleep(Duration::from_secs(3600));
        }
    });
}
