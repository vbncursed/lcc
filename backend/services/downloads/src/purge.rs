//! Background removal of expired files.

use std::time::Duration;

use tokio::{
    task::JoinHandle,
    time::{MissedTickBehavior, interval},
};

use crate::store::Store;

/// How often expired files are removed in production.
pub const PURGE_EVERY: Duration = Duration::from_hours(24);

/// The running purge loop; dropping it (with the service) stops the loop.
#[derive(Debug)]
pub struct PurgeTask(JoinHandle<()>);

impl PurgeTask {
    /// Purges right away, then once per `every`, so frequent restarts cannot skip it. A failed
    /// purge is logged and retried on the next tick.
    #[must_use]
    pub fn spawn(store: Store, every: Duration) -> Self {
        Self(tokio::spawn(async move {
            let mut tick = interval(every);
            tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
            loop {
                tick.tick().await;
                match store.purge_expired().await {
                    Ok(n) => tracing::info!(removed = n, "purged expired download files"),
                    Err(e) => tracing::warn!(error = %e, "purging expired download files failed"),
                }
            }
        }))
    }
}

impl Drop for PurgeTask {
    fn drop(&mut self) {
        self.0.abort();
    }
}
