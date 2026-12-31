//! Whether the thread that calls may wait for a disk.

/// Fails, in a debug build, if a task calls this on a thread that carries other tasks too:
/// they would all stand still with it. The runtime itself is asked, so nobody has to say where
/// he is and no mark can be forgotten.
///
/// Allowed are a thread without a runtime, `spawn_blocking` and `block_in_place`. So is the
/// future of `block_on`, which is no task and holds up nobody but itself where there are other
/// threads: the body of a test, the start of a program.
#[track_caller]
pub(crate) fn may_wait_here() {
    #[cfg(debug_assertions)]
    if tokio::task::try_id().is_some() {
        let (sender, ready) = tokio::sync::oneshot::channel();
        // It takes no time, for the value is there. The runtime refuses it all the same, with a
        // panic, on a thread on which its tasks run.
        let _ = sender.send(());
        let _: Result<(), _> = ready.blocking_recv();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_a_task_on_a_shared_thread_is_refused() {
        may_wait_here();
        assert!(tokio::task::spawn_blocking(may_wait_here).await.is_ok());
        assert!(std::thread::spawn(may_wait_here).join().is_ok());
        let in_a_task = tokio::spawn(async { may_wait_here() }).await;
        assert!(in_a_task.is_err_and(|error| error.is_panic()));
    }
}
