//! Frame statistics. `frame` is called once per presented frame; the result is
//! written as JSON to $SPIKE_OUT after $SPIKE_SECONDS.

use std::time::Instant;

pub struct Stats {
    start: Instant,
    last: Option<Instant>,
    seconds: f32,
    warmup: f32,
    intervals: Vec<f32>,
    work: Vec<f32>,
    size: (u32, u32),
    sizes_seen: Vec<(u32, u32)>,
    pub info: String,
    done: bool,
}

impl Stats {
    pub fn new() -> Self {
        let seconds = std::env::var("SPIKE_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(1e9);
        Self {
            start: Instant::now(),
            last: None,
            seconds,
            warmup: 8.0,
            intervals: Vec::new(),
            work: Vec::new(),
            size: (0, 0),
            sizes_seen: Vec::new(),
            info: String::new(),
            done: false,
        }
    }

    pub fn elapsed(&self) -> f32 {
        self.start.elapsed().as_secs_f32()
    }

    /// `work_ms`: CPU time this program spent preparing the 3D frame.
    /// Returns true once, when the run is over and the program should close.
    pub fn frame(&mut self, size: (u32, u32), work_ms: f32) -> bool {
        let now = Instant::now();
        let elapsed = self.elapsed();
        if let Some(last) = self.last
            && elapsed > self.warmup
            && !self.done
        {
            self.intervals.push((now - last).as_secs_f32() * 1000.0);
            self.work.push(work_ms);
            self.size = size;
            if !self.sizes_seen.contains(&size) {
                self.sizes_seen.push(size);
            }
        }
        self.last = Some(now);
        if !self.done && elapsed > self.warmup + self.seconds {
            self.done = true;
            self.write();
            return true;
        }
        false
    }

    fn write(&self) {
        let summary = |v: &[f32]| {
            let mut s = v.to_vec();
            s.sort_by(f32::total_cmp);
            let mean = s.iter().sum::<f32>() / s.len().max(1) as f32;
            let p = |q: f32| s.get(((s.len() as f32 * q) as usize).min(s.len().saturating_sub(1))).copied().unwrap_or(0.0);
            format!(
                "{{\"mean\":{mean:.3},\"p50\":{:.3},\"p99\":{:.3},\"p999\":{:.3},\"max\":{:.3}}}",
                p(0.5), p(0.99), p(0.999), p(1.0)
            )
        };
        let late = self.intervals.iter().filter(|&&i| i > 25.0).count();
        let json = format!(
            "{{\"frames\":{},\"late_over_25ms\":{late},\"interval_ms\":{},\"work_ms\":{},\"size\":[{},{}],\"sizes_seen\":{},\"info\":\"{}\"}}\n",
            self.intervals.len(),
            summary(&self.intervals),
            summary(&self.work),
            self.size.0,
            self.size.1,
            self.sizes_seen.len(),
            self.info.replace('"', "'"),
        );
        match std::env::var("SPIKE_OUT") {
            Ok(path) => {
                if let Err(e) = std::fs::write(path, json) {
                    eprintln!("cannot write results: {e}");
                }
            }
            Err(_) => eprint!("{json}"),
        }
    }
}
