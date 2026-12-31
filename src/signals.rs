//! Leaving in order when asked to from outside: `kill`, a closed terminal
//! window, a logout. The default action ended the process at once and left the
//! shell in the alternate screen with mouse reporting on.

#[cfg(unix)]
mod imp {
    use signal_hook::consts::{SIGHUP, SIGTERM};
    use signal_hook::{flag, low_level};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, OnceLock};

    struct State {
        received: Arc<AtomicUsize>,
        /// End at once, as without a handler: another program has the
        /// terminal, or a first signal did not get the event loop to stop.
        immediate: Arc<AtomicBool>,
    }

    static STATE: OnceLock<State> = OnceLock::new();

    pub fn install() -> std::io::Result<()> {
        let state = STATE.get_or_init(|| State {
            received: Arc::default(),
            immediate: Arc::default(),
        });
        for signal in [SIGTERM, SIGHUP] {
            // They run in this order.
            flag::register_conditional_default(signal, Arc::clone(&state.immediate))?;
            flag::register_usize(signal, Arc::clone(&state.received), signal as usize)?;
            flag::register(signal, Arc::clone(&state.immediate))?;
        }
        Ok(())
    }

    pub fn owns_terminal(owned: bool) {
        if let Some(state) = STATE.get()
            && !requested()
        {
            state.immediate.store(!owned, Ordering::SeqCst);
        }
    }

    pub fn requested() -> bool {
        STATE
            .get()
            .is_some_and(|s| s.received.load(Ordering::SeqCst) != 0)
    }

    /// End the way the signal would have, so that whoever sent it sees that.
    pub fn finish() {
        if let Some(state) = STATE.get() {
            let signal = state.received.load(Ordering::SeqCst);
            if signal != 0 {
                let _ = low_level::emulate_default_handler(signal as i32);
            }
        }
    }
}

#[cfg(not(unix))]
mod imp {
    pub fn install() -> std::io::Result<()> {
        Ok(())
    }
    pub fn owns_terminal(_owned: bool) {}
    pub fn requested() -> bool {
        false
    }
    pub fn finish() {}
}

pub(crate) use imp::{finish, install, owns_terminal, requested};
