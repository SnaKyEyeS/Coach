//! Bluetooth that may not be there yet.

use async_trait::async_trait;
use coach_devices::transport::{
    BleTransport, Connection, DeviceId, Scan, Transport, TransportError,
};
use tokio::sync::OnceCell;

/// Looks for the adapter when it is first needed, and again each time until there
/// is one: the app starts without Bluetooth, and it may be switched on later.
#[derive(Default)]
pub(crate) struct Bluetooth {
    adapter: OnceCell<BleTransport>,
}

impl Bluetooth {
    async fn adapter(&self) -> Result<&BleTransport, TransportError> {
        self.adapter.get_or_try_init(BleTransport::new).await
    }
}

#[async_trait]
impl Transport for Bluetooth {
    async fn scan(&self) -> Result<Scan, TransportError> {
        self.adapter().await?.scan().await
    }

    async fn connect(&self, id: &DeviceId) -> Result<Box<dyn Connection>, TransportError> {
        self.adapter().await?.connect(id).await
    }
}
