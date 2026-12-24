//! Bluetooth that may not be there yet, or go away and come back.

use std::pin::Pin;
use std::sync::Arc;

use async_trait::async_trait;
use coach_devices::transport::{
    BleTransport, Connection, DeviceId, Scan, Transport, TransportError,
};
use tokio::sync::Mutex;

type Opening = Pin<Box<dyn Future<Output = Result<Arc<dyn Transport>, TransportError>> + Send>>;

/// Looks for the adapter when it is first needed, and again each time until there
/// is one: the app starts without Bluetooth, and it may be switched on later. An
/// adapter that fails is given up and looked for again, since it may have been
/// unplugged, or its service started anew.
pub(crate) struct Bluetooth {
    open: Box<dyn Fn() -> Opening + Send + Sync>,
    adapter: Mutex<Option<Arc<dyn Transport>>>,
}

impl Default for Bluetooth {
    fn default() -> Self {
        Self::opened_by(|| {
            Box::pin(async {
                let adapter: Arc<dyn Transport> = Arc::new(BleTransport::new().await?);
                Ok(adapter)
            })
        })
    }
}

/// Whether it may be the adapter that fails, not a device. Looking for it once too
/// often costs little.
fn is_of_the_adapter(error: &TransportError) -> bool {
    matches!(
        error,
        TransportError::AdapterUnavailable(_)
            | TransportError::Backend(_)
            | TransportError::Timeout(_)
    )
}

impl Bluetooth {
    fn opened_by(open: impl Fn() -> Opening + Send + Sync + 'static) -> Self {
        Self {
            open: Box::new(open),
            adapter: Mutex::default(),
        }
    }

    async fn adapter(&self) -> Result<Arc<dyn Transport>, TransportError> {
        let mut adapter = self.adapter.lock().await;
        if let Some(adapter) = &*adapter {
            return Ok(Arc::clone(adapter));
        }
        let opened = (self.open)().await?;
        *adapter = Some(Arc::clone(&opened));
        Ok(opened)
    }

    /// Gives up the adapter if this is its fault. What is connected through it stays
    /// so. Returns whether it is worth trying another.
    async fn has_failed(&self, used: &Arc<dyn Transport>, error: &TransportError) -> bool {
        if !is_of_the_adapter(error) {
            return false;
        }
        let mut adapter = self.adapter.lock().await;
        // Another device may have found out first, and there is a new one already.
        if adapter.as_ref().is_some_and(|now| Arc::ptr_eq(now, used)) {
            *adapter = None;
        }
        true
    }
}

#[async_trait]
impl Transport for Bluetooth {
    async fn scan(&self) -> Result<Scan, TransportError> {
        let adapter = self.adapter().await?;
        match adapter.scan().await {
            // Somebody is waiting for this one, and will not ask again by himself.
            Err(error) if self.has_failed(&adapter, &error).await => {
                self.adapter().await?.scan().await
            }
            result => result,
        }
    }

    async fn connect(&self, id: &DeviceId) -> Result<Box<dyn Connection>, TransportError> {
        let adapter = self.adapter().await?;
        let connected = adapter.connect(id).await;
        if let Err(error) = &connected {
            // Whoever wants the device tries again.
            self.has_failed(&adapter, error).await;
        }
        connected
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use coach_devices::transport::sim::{PEDALS_ADDRESS, SimTransport};

    use super::*;

    /// An adapter that answers everything with this, or works.
    struct Adapter(SimTransport, Option<TransportError>);

    #[async_trait]
    impl Transport for Adapter {
        async fn scan(&self) -> Result<Scan, TransportError> {
            match &self.1 {
                Some(error) => Err(error.clone()),
                None => self.0.scan().await,
            }
        }

        async fn connect(&self, id: &DeviceId) -> Result<Box<dyn Connection>, TransportError> {
            match &self.1 {
                Some(error) => Err(error.clone()),
                None => self.0.connect(id).await,
            }
        }
    }

    /// Bluetooth whose first adapter fails like this, and how many were opened.
    fn failing(error: TransportError) -> (Bluetooth, Arc<AtomicUsize>) {
        let sim = SimTransport::new(1);
        let opened = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&opened);
        let bluetooth = Bluetooth::opened_by(move || {
            let is_first = count.fetch_add(1, Ordering::Relaxed) == 0;
            let fault = is_first.then(|| error.clone());
            let adapter: Arc<dyn Transport> = Arc::new(Adapter(sim.clone(), fault));
            Box::pin(std::future::ready(Ok(adapter)))
        });
        (bluetooth, opened)
    }

    #[tokio::test(start_paused = true)]
    async fn an_adapter_that_fails_is_looked_for_again() {
        let pedals = DeviceId(PEDALS_ADDRESS.to_owned());
        let gone = TransportError::Backend("no such object".to_owned());
        let (bluetooth, opened) = failing(gone.clone());
        assert!(bluetooth.connect(&pedals).await.is_err());
        assert!(bluetooth.connect(&pedals).await.is_ok());
        assert!(bluetooth.scan().await.is_ok());
        assert_eq!(opened.load(Ordering::Relaxed), 2);
        // A search does not fail for it at all.
        let (bluetooth, _) = failing(gone);
        assert!(bluetooth.scan().await.is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn a_device_that_fails_is_no_fault_of_the_adapter() {
        let pedals = DeviceId(PEDALS_ADDRESS.to_owned());
        let (bluetooth, opened) = failing(TransportError::DeviceNotFound(pedals.clone()));
        assert!(bluetooth.connect(&pedals).await.is_err());
        assert!(bluetooth.connect(&pedals).await.is_err());
        assert_eq!(opened.load(Ordering::Relaxed), 1);
    }
}
