//! A [`Connection`] over which only what is allowed is written, whoever writes.

use std::sync::Arc;

use async_trait::async_trait;

use crate::transport::{
    CharacteristicId, Connection, LinkState, Notifications, Service, TransportError, WriteKind,
};

/// Says of a write why it may not be made now, if it may not.
pub type Refusal = Arc<dyn Fn(CharacteristicId, &[u8]) -> Option<String> + Send + Sync>;

struct Gated {
    inner: Arc<dyn Connection>,
    refusal: Refusal,
}

/// Wraps a connection so that every write is asked about at the moment it is made. One that
/// is refused fails and does not reach the device.
#[must_use]
pub fn gated(inner: Arc<dyn Connection>, refusal: Refusal) -> Arc<dyn Connection> {
    Arc::new(Gated { inner, refusal })
}

#[async_trait]
impl Connection for Gated {
    fn services(&self) -> Vec<Service> {
        self.inner.services()
    }

    fn maker_data(&self, company: u16) -> Option<Vec<u8>> {
        self.inner.maker_data(company)
    }

    async fn read(&self, id: CharacteristicId) -> Result<Vec<u8>, TransportError> {
        self.inner.read(id).await
    }

    async fn write(
        &self,
        id: CharacteristicId,
        data: &[u8],
        kind: WriteKind,
    ) -> Result<(), TransportError> {
        if let Some(why) = (self.refusal)(id, data) {
            return Err(TransportError::Backend(why));
        }
        self.inner.write(id, data, kind).await
    }

    async fn subscribe(&self, id: CharacteristicId) -> Result<Notifications, TransportError> {
        self.inner.subscribe(id).await
    }

    async fn disconnect(&self) -> Result<(), TransportError> {
        self.inner.disconnect().await
    }

    fn link(&self) -> LinkState {
        self.inner.link()
    }
}
