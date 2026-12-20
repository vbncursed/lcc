//! Bounds concurrent Argon2 work (each hash needs ~19 MiB and a blocking
//! thread) so unauthenticated traffic cannot exhaust memory.

use std::{sync::Arc, thread, time::Duration};

use tokio::{sync::Semaphore, time::timeout};

use crate::error::AuthError;

/// How long a request waits for a hashing slot before giving up.
pub const DEFAULT_WAIT: Duration = Duration::from_secs(2);

/// Default number of concurrent hashes: twice the available cores.
#[must_use]
pub fn default_permits() -> usize {
    thread::available_parallelism().map_or(2, |n| n.get() * 2)
}

/// A counting gate in front of `spawn_blocking` hashing work.
#[derive(Debug, Clone)]
pub struct HashGate {
    permits: Arc<Semaphore>,
    wait: Duration,
}

impl HashGate {
    /// `permits` is clamped to at least 1.
    #[must_use]
    pub fn new(permits: usize, wait: Duration) -> Self {
        Self {
            permits: Arc::new(Semaphore::new(permits.max(1))),
            wait,
        }
    }

    /// Runs `work` on the blocking pool once a slot is free.
    ///
    /// The slot is held until `work` finishes, even if the caller is dropped.
    ///
    /// # Errors
    /// [`AuthError::Busy`] if no slot frees up within the wait limit;
    /// [`AuthError::Crypto`] if the blocking task panics.
    pub async fn run<T, F>(&self, work: F) -> Result<T, AuthError>
    where
        T: Send + 'static,
        F: FnOnce() -> T + Send + 'static,
    {
        let permit = timeout(self.wait, self.permits.clone().acquire_owned())
            .await
            .map_err(|_| AuthError::Busy)?
            .map_err(|e| AuthError::Crypto(e.to_string()))?;
        tokio::task::spawn_blocking(move || {
            let out = work();
            drop(permit);
            out
        })
        .await
        .map_err(|e| AuthError::Crypto(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::excessive_nesting)] // why: test code
    #![allow(clippy::unwrap_used)]

    use std::sync::mpsc;

    use tokio::sync::oneshot;

    use super::*;

    #[tokio::test]
    async fn hash_concurrency_is_bounded() {
        let gate = HashGate::new(1, Duration::from_millis(50));
        let (started_tx, started_rx) = oneshot::channel();
        let (release_tx, release_rx) = mpsc::channel::<()>();

        // The first job occupies the only slot until we release it.
        let g = gate.clone();
        let first = tokio::spawn(async move {
            g.run(move || {
                started_tx.send(()).unwrap();
                release_rx.recv().unwrap();
                1
            })
            .await
        });
        started_rx.await.unwrap();

        // The slot is held, so a second request must give up as Busy.
        let second = gate.run(|| 2).await;
        assert!(matches!(second, Err(AuthError::Busy)), "{second:?}");

        release_tx.send(()).unwrap();
        assert_eq!(first.await.unwrap().unwrap(), 1);
        // Once released, the slot is usable again.
        assert_eq!(gate.run(|| 3).await.unwrap(), 3);
    }
}
