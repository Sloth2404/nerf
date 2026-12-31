use std::sync::Arc;

use tokio::sync::watch;

/// Small cloneable cancellation primitive used by transfer, discovery, and
/// server tasks. Built on a watch channel so a cancel cannot race with a
/// waiter that is just about to start waiting.
#[derive(Clone)]
pub struct CancelFlag {
    tx: Arc<watch::Sender<bool>>,
}

impl Default for CancelFlag {
    fn default() -> Self {
        Self::new()
    }
}

impl CancelFlag {
    pub fn new() -> Self {
        let (tx, _rx) = watch::channel(false);
        Self { tx: Arc::new(tx) }
    }

    pub fn cancel(&self) {
        self.tx.send_replace(true);
    }

    pub fn is_cancelled(&self) -> bool {
        *self.tx.borrow()
    }

    pub async fn cancelled(&self) {
        let mut rx = self.tx.subscribe();
        if *rx.borrow() {
            return;
        }
        while rx.changed().await.is_ok() {
            if *rx.borrow() {
                return;
            }
        }
    }
}

/// Reversible pause flag built on a watch channel so `wait_resumed` cannot
/// miss a resume that happens between checking and waiting.
#[derive(Clone)]
pub struct PauseFlag {
    tx: Arc<watch::Sender<bool>>,
}

impl Default for PauseFlag {
    fn default() -> Self {
        Self::new()
    }
}

impl PauseFlag {
    pub fn new() -> Self {
        let (tx, _rx) = watch::channel(false);
        Self { tx: Arc::new(tx) }
    }

    pub fn pause(&self) {
        self.tx.send_replace(true);
    }

    pub fn resume(&self) {
        self.tx.send_replace(false);
    }

    pub fn is_paused(&self) -> bool {
        *self.tx.borrow()
    }

    /// Resolves once the flag is false. If it is already false, returns
    /// immediately.
    pub async fn wait_resumed(&self) {
        let mut rx = self.tx.subscribe();
        while *rx.borrow() {
            if rx.changed().await.is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn pause_flag_round_trips_and_wakes() {
        let flag = PauseFlag::new();
        flag.wait_resumed().await; // already resumed
        flag.pause();
        assert!(flag.is_paused());
        let waiter = {
            let flag = flag.clone();
            tokio::spawn(async move { flag.wait_resumed().await })
        };
        tokio::task::yield_now().await;
        flag.resume();
        tokio::time::timeout(std::time::Duration::from_secs(1), waiter)
            .await
            .unwrap()
            .unwrap();
        assert!(!flag.is_paused());
    }

    #[tokio::test]
    async fn cancellation_is_sticky_and_wakes_waiters() {
        let flag = CancelFlag::new();
        assert!(!flag.is_cancelled());
        let waiter = {
            let flag = flag.clone();
            tokio::spawn(async move { flag.cancelled().await })
        };
        tokio::task::yield_now().await;
        flag.cancel();
        tokio::time::timeout(std::time::Duration::from_secs(1), waiter)
            .await
            .unwrap()
            .unwrap();
        assert!(flag.is_cancelled());
        flag.cancelled().await;
    }
}
