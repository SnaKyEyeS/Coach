//! A ride in a few lines of text.

use coach_session::format::{clock, countdown};
use coach_session::{Alert, PauseCause, RideSnapshot, RideState, Step, StepTarget, Zone};

fn or_dash(value: Option<impl std::fmt::Display>) -> String {
    value.map_or_else(|| "-".to_owned(), |value| value.to_string())
}

fn state(snapshot: &RideSnapshot) -> &'static str {
    match snapshot.state {
        RideState::Ready => "READY: start pedalling, or press space",
        RideState::Riding => "RIDING",
        RideState::Paused(PauseCause::Rider) => "PAUSED: space to go on",
        RideState::Paused(PauseCause::NotPedalling) => "PAUSED: pedal to go on",
        RideState::Paused(PauseCause::TrainerLost) => "PAUSED: waiting for the trainer",
        RideState::Finished => "FINISHED",
    }
}

fn target(snapshot: &RideSnapshot, step: &Step) -> String {
    match step.target {
        StepTarget::FreeRide => "free ride".to_owned(),
        StepTarget::Power { from, to } => {
            let (from, to) = (snapshot.at_intensity(from), snapshot.at_intensity(to));
            if from == to {
                format!("{} W", from.0)
            } else {
                format!("{} to {} W", from.0, to.0)
            }
        }
    }
}

fn zone(zone: Option<Zone>) -> String {
    zone.map_or_else(String::new, |zone| format!(" {}", zone.label()))
}

fn position(snapshot: &RideSnapshot) -> String {
    match (snapshot.step, snapshot.current_step()) {
        (Some(position), Some(step)) => format!(
            "step {}/{} {}, {} left",
            position.index + 1,
            snapshot.steps.len(),
            step.name,
            countdown(position.remaining)
        ),
        _ => "ride over".to_owned(),
    }
}

/// The live view, redrawn in place.
pub(super) fn lines(snapshot: &RideSnapshot, width: usize) -> Vec<String> {
    let mut lines = vec![
        format!("{} | {}", snapshot.workout_name, state(snapshot)),
        format!(
            "{} ridden, {} left, intensity {} %, FTP {} W",
            clock(snapshot.elapsed),
            countdown(snapshot.remaining),
            snapshot.intensity_percent,
            snapshot.ftp.0
        ),
        match snapshot.next_step() {
            Some(next) => format!(
                "{} (next: {}, {}, {})",
                position(snapshot),
                next.name,
                clock(next.duration),
                target(snapshot, next)
            ),
            None => position(snapshot),
        },
        String::new(),
        format!(
            "  target {:>4} W{}   power 3 s {:>4} W{} ({})",
            or_dash(snapshot.target.map(|w| w.0)),
            zone(snapshot.target_zone()),
            or_dash(snapshot.power_3s.map(|w| w.0)),
            zone(snapshot.power_zone()),
            snapshot.power.source,
        ),
    ];
    if let Some(second) = &snapshot.second_power {
        let watts = or_dash(second.watts.map(|w| w.0));
        lines.push(format!("  {}: {watts} W", second.source));
    }
    lines.push(format!(
        "  cadence {:>3} rpm   heart rate {:>3} bpm   {} km/h",
        or_dash(snapshot.cadence.map(|c| c.0.round())),
        or_dash(snapshot.heart_rate.map(|h| h.0)),
        format_args!("{:.1}", snapshot.speed.0 * 3.6),
    ));
    if let Some(control) = &snapshot.control {
        lines.push(format!(
            "  resistance {:>4} W, {} ({:+.0} W)",
            or_dash(control.commanded.map(|w| w.0)),
            control.describe(),
            control.correction
        ));
    }
    let batteries: Vec<String> = snapshot
        .devices
        .iter()
        .filter_map(|device| Some(format!("{} {} %", device.name, device.battery?)))
        .collect();
    if !batteries.is_empty() {
        lines.push(format!("  battery: {}", batteries.join(", ")));
    }
    for alert in snapshot.alerts.iter() {
        lines.push(String::new());
        lines.push(format!("! {}", alert.title()));
        lines.extend(wrap(&alert.explanation(), width.saturating_sub(4)).map(|l| format!("  {l}")));
    }
    lines.push(String::new());
    lines
}

/// One line for a terminal that is not one: a pipe or a file.
pub(super) fn line(snapshot: &RideSnapshot) -> String {
    let mut fields = vec![
        clock(snapshot.elapsed),
        state(snapshot).to_owned(),
        position(snapshot),
        format!("target {} W", or_dash(snapshot.target.map(|w| w.0))),
        format!("3 s {} W", or_dash(snapshot.power_3s.map(|w| w.0))),
    ];
    if let Some(second) = &snapshot.second_power {
        let watts = or_dash(second.watts.map(|w| w.0));
        fields.push(format!("{} {watts} W", second.source.to_lowercase()));
    }
    fields.push(format!(
        "{} rpm",
        or_dash(snapshot.cadence.map(|c| c.0.round()))
    ));
    fields.push(format!("{} bpm", or_dash(snapshot.heart_rate.map(|h| h.0))));
    if let Some(control) = &snapshot.control {
        fields.push(control.describe().to_owned());
    }
    fields.extend(snapshot.alerts.iter().map(|a| format!("! {}", a.title())));
    fields.join(" | ")
}

/// An alert in one line.
pub(super) fn alert(alert: &Alert) -> String {
    format!("! {}: {}", alert.title(), alert.explanation())
}

/// Breaks text between words into lines of at most `width` characters.
fn wrap(text: &str, width: usize) -> impl Iterator<Item = String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines.into_iter()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_wrapped_between_words() {
        let lines: Vec<String> = wrap("one two three four", 9).collect();
        assert_eq!(lines, ["one two", "three", "four"]);
        // A word longer than the line stays whole.
        assert_eq!(wrap("extraordinary", 4).count(), 1);
    }
}
