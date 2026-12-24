//! `coach scan`.

use std::sync::Arc;
use std::time::Duration;

use coach_devices::hub::{DeviceHub, HubOptions};
use coach_devices::select::scan_for;
use coach_devices::transport::Transport;

use super::{say, unless_interrupted};
use crate::interrupt::Interrupt;
use crate::{Result, describe};

pub(crate) async fn run(
    transport: Arc<dyn Transport>,
    seconds: u64,
    interrupt: &mut Interrupt,
) -> Result<()> {
    say(format_args!("scanning for {seconds} s..."))?;
    let hub = DeviceHub::new(transport, HubOptions::default());
    let search = scan_for(hub.scan().await?, Duration::from_secs(seconds), |_| None);
    let Some(mut found) = unless_interrupted(search, interrupt).await else {
        return Ok(());
    };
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
        for (company, data) in &device.maker_data {
            say(format_args!("    maker 0x{company:04X}: {data:02X?}"))?;
        }
    }
    say(format_args!("{} device(s)", found.len()))?;
    Ok(())
}
