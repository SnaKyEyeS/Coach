//! Battery level of a connected device, for display.

use std::sync::Arc;
use std::time::Duration;

use coach_core::codec::battery::BatteryLevel;
use coach_core::gatt::{characteristic as ch, service as svc};

use crate::event::Reporter;
use crate::transport::{CharacteristicId, Connection, TransportError};

/// How often it is read. It takes hours to change.
const PERIOD: Duration = Duration::from_secs(600);

/// Reads the battery level now and then until the link drops. Does nothing for
/// a device without a battery service: that is not worth a notice.
pub(crate) async fn report(connection: Arc<dyn Connection>, reporter: Reporter) {
    let Some(id) = CharacteristicId::find(&connection.services(), svc::BATTERY, ch::BATTERY_LEVEL)
    else {
        return;
    };
    let mut link = connection.link();
    loop {
        match connection.read(id).await {
            Ok(data) => {
                if let Ok(level) = BatteryLevel::parse(&data) {
                    reporter.battery(level.percent);
                }
            }
            Err(TransportError::NotConnected) => return,
            // Optional: tried again next time.
            Err(_) => {}
        }
        tokio::select! {
            _ = link.wait_for(|&up| !up) => return,
            () = tokio::time::sleep(PERIOD) => {}
        }
    }
}
