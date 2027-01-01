//! Writes the key into a request at the last moment, below everything that logs.
//!
//! The client's protocol library writes what it sends to the log, headers included, at the
//! level of traces, and heeds no mark on a header. So the client is given a
//! [`stand_in`] of the key's length, and this layer of its transport, which lies above the
//! encryption and below the library, puts the key in its place, sends, and puts the stand-in
//! back. Only the header line is looked for: its line ends cannot stand in a body, which is
//! JSON, so nothing that is said can take the key with it.
//!
//! The transport is a part of the client that may change with a minor version of it
//! (`ureq::unversioned`); a change fails to compile, or the service refuses the stand-in.

use std::fmt;

use ureq::Error;
use ureq::unversioned::transport::{Buffers, ConnectionDetails, Connector, NextTimeout, Transport};

use super::ApiKey;

/// What the client is given where the key goes.
pub(super) fn stand_in(length: usize) -> String {
    "*".repeat(length)
}

/// Makes a transport write the key.
#[derive(Debug, Clone)]
pub(super) struct WritesKey {
    key: ApiKey,
    /// The header line up to the key.
    before: String,
}

impl WritesKey {
    pub fn new(key: ApiKey, header: &str, before: &str) -> Self {
        Self {
            key,
            before: format!("{header}: {before}"),
        }
    }
}

impl<In: Transport> Connector<In> for WritesKey {
    type Out = Keyed<In>;

    fn connect(
        &self,
        _: &ConnectionDetails,
        chained: Option<In>,
    ) -> Result<Option<Self::Out>, Error> {
        Ok(chained.map(|inner| Keyed {
            inner,
            writes: self.clone(),
        }))
    }
}

pub(super) struct Keyed<In> {
    inner: In,
    writes: WritesKey,
}

impl<In> fmt::Debug for Keyed<In> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Keyed")
    }
}

impl<In: Transport> Transport for Keyed<In> {
    fn buffers(&mut self) -> &mut dyn Buffers {
        self.inner.buffers()
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), Error> {
        let secret = self.writes.key.secret().as_bytes();
        let line = format!("{}{}\r\n", self.writes.before, stand_in(secret.len()));
        let at = self.inner.buffers().output()[..amount]
            .windows(line.len())
            .position(|window| window == line.as_bytes())
            .map(|at| at + self.writes.before.len()..at + line.len() - 2);
        if let Some(at) = at.clone() {
            self.inner.buffers().output()[at].copy_from_slice(secret);
        }
        let sent = self.inner.transmit_output(amount, timeout);
        if let Some(at) = at {
            self.inner.buffers().output()[at].fill(b'*');
        }
        sent
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, Error> {
        self.inner.await_input(timeout)
    }

    fn is_open(&mut self) -> bool {
        self.inner.is_open()
    }

    fn is_tls(&self) -> bool {
        self.inner.is_tls()
    }
}
