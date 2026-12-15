//! The "being controlled" notice on Hyprland (EXT-218): the node won't hold a grant on a machine with no
//! Pointman app to show a banner, so on Hyprland the extension shows its own, with `hyprctl notify`. It is
//! renewed while the grant holds and dismissed when it ends. A grant is refused if it can't be shown.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{bail, Result};

use crate::hypr::Session;

/// How long one notification shows, and how often it's shown again: the renewal beats the expiry.
const SHOWN_MS: u32 = 6000;
const RENEW_MS: u64 = 4000;
/// SCREEN_NOTICE_RENEW_MS: the renewal's period, for tests.
const RENEW_ENV: &str = "SCREEN_NOTICE_RENEW_MS";

/// What it says: who controls this machine.
pub fn message(by: &str) -> String {
    let who: String = by.chars().filter(|c| !c.is_control()).take(60).collect();
    let who = who.trim();
    format!("{} is controlling this machine", if who.is_empty() { "Someone" } else { who })
}

/// A shown notice, kept up until `end` (or drop), or until `until` (unix seconds).
pub struct Notice {
    session: Session,
    stop: Arc<AtomicBool>,
    renewer: Option<JoinHandle<()>>,
}

impl Notice {
    /// Shows it now (an error says why not), and keeps it showing until the grant's `until`.
    pub fn show(session: &Session, by: &str, until: u64, log: impl Fn(String) + Send + 'static) -> Result<Notice> {
        let text = message(by);
        session.notify(&text, SHOWN_MS)?;
        let stop = Arc::new(AtomicBool::new(false));
        let period = std::env::var(RENEW_ENV).ok().and_then(|v| v.parse().ok()).unwrap_or(RENEW_MS);
        let renewer = {
            let (session, stop) = (session.clone(), stop.clone());
            thread::spawn(move || {
                let now = || SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
                'run: loop {
                    let mut waited = 0;
                    while waited < period {
                        if stop.load(Ordering::SeqCst) {
                            return;
                        }
                        thread::sleep(Duration::from_millis(50));
                        waited += 50;
                    }
                    if stop.load(Ordering::SeqCst) {
                        return;
                    }
                    if now() >= until {
                        break 'run;
                    }
                    let shown = session.dismiss(1).and_then(|()| session.notify(&text, SHOWN_MS));
                    if let Err(e) = shown {
                        log(format!("the control notice couldn't be renewed: {e}"));
                    }
                }
                let _ = session.dismiss(1); // the grant ran out
            })
        };
        Ok(Notice { session: session.clone(), stop, renewer: Some(renewer) })
    }

    /// Takes it down.
    pub fn end(mut self) {
        self.finish();
    }

    fn finish(&mut self) {
        if let Some(renewer) = self.renewer.take() {
            self.stop.store(true, Ordering::SeqCst);
            let _ = renewer.join();
            let _ = self.session.dismiss(1);
        }
    }
}

impl Drop for Notice {
    fn drop(&mut self) {
        self.finish();
    }
}

impl Session {
    /// `hyprctl notify`: a warning with `text`, for `ms`.
    pub fn notify(&self, text: &str, ms: u32) -> Result<()> {
        // icon 0 is a warning; the colour is its red
        self.dispatch(&["notify", "0", &ms.to_string(), "rgb(e5484d)", text])
    }

    /// `hyprctl dismissnotify`: the oldest `n` notifications.
    pub fn dismiss(&self, n: u32) -> Result<()> {
        self.dispatch(&["dismissnotify", &n.to_string()])
    }

    fn dispatch(&self, args: &[&str]) -> Result<()> {
        let ran = crate::proc::run(self.command("hyprctl").args(args), Duration::from_secs(5), &|| false)
            .map_err(|e| anyhow::anyhow!("hyprctl {} failed: {e}", args[0]))?;
        if !ran.status.success() {
            bail!("hyprctl {} failed: {}", args[0], ran.why());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_who() {
        assert_eq!(message("James"), "James is controlling this machine");
        assert_eq!(message(""), "Someone is controlling this machine");
        assert_eq!(message("  \n "), "Someone is controlling this machine");
        assert_eq!(message("Ja\nmes"), "James is controlling this machine");
    }
}
