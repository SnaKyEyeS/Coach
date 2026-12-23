//! Simulated time that runs faster than real time.

use std::time::Duration;

/// How long the program really waits between two leaps.
const PAUSE: Duration = Duration::from_millis(10);
/// Longest leap at once: no timer of the app is much shorter, so that nothing
/// happens noticeably late.
const LEAP: Duration = Duration::from_millis(100);
/// How often the other tasks may run after a leap, so that what it set off (a
/// notification, the ride's answer to it, the trainer's) is dealt with.
const ROUNDS: u32 = 8;

/// Runs a program on a clock `speed` times faster than real, or as fast as the
/// machine can.
///
/// # Errors
/// If the runtime cannot be made.
pub(crate) fn block_on<T>(speed: f64, program: impl Future<Output = T>) -> std::io::Result<T> {
    // Only a runtime with one thread can have its clock stopped.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .start_paused(true)
        .build()?;
    Ok(runtime.block_on(async {
        tokio::select! {
            result = program => result,
            never = drive(speed) => match never {},
        }
    }))
}

async fn drive(speed: f64) -> std::convert::Infallible {
    loop {
        // While a blocking task runs, tokio does not advance the clock by
        // itself; that leaves it to this loop.
        let _ = tokio::task::spawn_blocking(|| std::thread::sleep(PAUSE)).await;
        let mut owed = PAUSE.mul_f64(speed);
        while !owed.is_zero() {
            let leap = owed.min(LEAP);
            tokio::time::advance(leap).await;
            for _ in 0..ROUNDS {
                tokio::task::yield_now().await;
            }
            owed -= leap;
        }
    }
}
