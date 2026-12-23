//! `coach scan`.

use std::time::Duration;

use coach_devices::select::scan_for;
use coach_devices::transport::Transport;

use super::{say, unless_interrupted};
use crate::interrupt::Interrupt;
use crate::{Result, describe};

pub(crate) async fn run(
    transport: &dyn Transport,
    seconds: u64,
    interrupt: &mut Interrupt,
) -> Result<()> {
    say(format_args!("scanning for {seconds} s..."))?;
    let search = scan_for(transport, Duration::from_secs(seconds), |_| None);
    let Some(found) = unless_interrupted(search, interrupt).await else {
        return Ok(());
    };
    let mut found = found?;
    // Strongest first; devices only remembered by the system last.
    found.sort_by_key(|d| std::cmp::Reverse(d.rssi.unwrap_or(i16::MIN)));
    for device in &found {
        let rssi = device
            .rssi
            .map_or_else(|| "not heard".to_owned(), |r| format!("{r} dBm"));
        say(format_args!(
            "{}  {}  {rssi}",
            device.id,
            device.name.as_deref().unwrap_or("(no name)")
        ))?;
        for &uuid in &device.services {
            say(format_args!("    {}", describe::service(uuid)))?;
        }
    }
    say(format_args!("{} device(s)", found.len()))?;
    Ok(())
}
