//! Process-local background warm-up of the joint model library.
use std::sync::OnceLock;
use std::time::Instant;
use tokio::task::JoinHandle;

#[derive(Clone, Copy, Debug)]
pub(crate) struct PreloadState {
    pub(crate) ready: bool,
    pub(crate) lib_id: &'static str,
    pub(crate) elapsed_ms: f64,
}

static STATE: OnceLock<PreloadState> = OnceLock::new();
#[cfg(test)]
static LOADS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub(crate) fn start() -> JoinHandle<bool> {
    tokio::task::spawn_blocking(|| {
        let state = *STATE.get_or_init(|| {
            #[cfg(test)]
            LOADS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let t0 = Instant::now();
            let ready = radar_joint::warm_up();
            PreloadState { ready, lib_id: radar_joint::LIB_ID, elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0 }
        });
        state.ready
    })
}

pub(crate) fn ready() -> bool {
    STATE.get().is_some_and(|s| s.ready)
}

pub(crate) fn stats() -> Option<PreloadState> {
    STATE.get().copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "current_thread")]
    async fn preload_is_single_flight_and_non_blocking() {
        let jobs: Vec<_> = (0..8).map(|_| start()).collect();
        tokio::task::yield_now().await;
        for job in jobs {
            assert_eq!(job.await.unwrap(), !radar_model_sys::is_stub());
        }
        assert_eq!(LOADS.load(std::sync::atomic::Ordering::Relaxed), 1);
        let st = stats().unwrap();
        assert_eq!(st.lib_id, radar_joint::PORTABLE_LIB_ID);
    }
}
