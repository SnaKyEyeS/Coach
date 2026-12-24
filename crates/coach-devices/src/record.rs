//! A [`Connection`] that reports every byte crossing it, so that captures see
//! everything drivers and trainer control do without their knowing.

use std::sync::Arc;

use async_trait::async_trait;
use tokio::sync::mpsc;

use crate::event::{Direction, Reporter};
use crate::transport::{
    CharacteristicId, Connection, LinkState, Notifications, Service, TransportError, WriteKind,
};

struct Recorded {
    inner: Box<dyn Connection>,
    reporter: Reporter,
}

/// Wraps a connection so that its traffic is reported.
#[must_use]
pub fn recorded(inner: Box<dyn Connection>, reporter: Reporter) -> Arc<dyn Connection> {
    Arc::new(Recorded { inner, reporter })
}

impl Recorded {
    /// How the peripheral pushes this characteristic.
    fn pushed_as(&self, id: CharacteristicId) -> Direction {
        let indicates = self
            .inner
            .services()
            .iter()
            .filter(|s| s.uuid == id.service)
            .flat_map(|s| &s.characteristics)
            .any(|c| c.uuid == id.characteristic && c.properties.indicate && !c.properties.notify);
        if indicates {
            Direction::Indication
        } else {
            Direction::Notification
        }
    }
}

#[async_trait]
impl Connection for Recorded {
    fn services(&self) -> Vec<Service> {
        self.inner.services()
    }

    fn maker_data(&self, company: u16) -> Option<Vec<u8>> {
        self.inner.maker_data(company)
    }

    async fn read(&self, id: CharacteristicId) -> Result<Vec<u8>, TransportError> {
        let data = self.inner.read(id).await?;
        self.reporter.raw(Direction::Read, id, &data);
        Ok(data)
    }

    async fn write(
        &self,
        id: CharacteristicId,
        data: &[u8],
        kind: WriteKind,
    ) -> Result<(), TransportError> {
        // Before writing: the answer may arrive before the write returns. A
        // write that fails is recorded too: it was attempted.
        self.reporter.raw(Direction::Write, id, data);
        self.inner.write(id, data, kind).await
    }

    async fn subscribe(&self, id: CharacteristicId) -> Result<Notifications, TransportError> {
        let mut from = self.inner.subscribe(id).await?;
        let direction = self.pushed_as(id);
        let reporter = self.reporter.clone();
        let (to, receiver) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    () = to.closed() => break,
                    payload = from.recv() => {
                        let Some(payload) = payload else { break };
                        reporter.raw(direction, id, &payload);
                        if to.send(payload).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        Ok(receiver)
    }

    async fn disconnect(&self) -> Result<(), TransportError> {
        self.inner.disconnect().await
    }

    fn link(&self) -> LinkState {
        self.inner.link()
    }
}
