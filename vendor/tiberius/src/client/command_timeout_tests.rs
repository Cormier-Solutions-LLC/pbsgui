use super::{Client, Connection};
use crate::tds::codec::{Encode, Packet, PacketHeader, PacketStatus};
use crate::SqlReadBytes;
use bytes::BytesMut;
use futures_util::io::{AsyncRead, AsyncWrite};
use std::{
    collections::VecDeque,
    future::Future,
    io,
    pin::Pin,
    task::{Context, Poll},
    time::Duration,
};

// Feed complete server responses over the real Client/TokenStream path. Delays
// are scaled down from the production 30-second bound to keep tests fast.
struct Responses {
    packets: VecDeque<(Duration, Vec<u8>)>,
    delay: Option<futures_timer::Delay>,
    offset: usize,
}
impl AsyncRead for Responses {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut [u8],
    ) -> Poll<io::Result<usize>> {
        let Some((duration, _)) = self.packets.front() else {
            return Poll::Pending;
        };
        let duration = *duration;
        let delay = self
            .delay
            .get_or_insert_with(|| futures_timer::Delay::new(duration));
        if Pin::new(delay).poll(cx).is_pending() {
            return Poll::Pending;
        }
        let bytes = &self.packets.front().unwrap().1;
        let count = (bytes.len() - self.offset).min(buf.len());
        buf[..count].copy_from_slice(&bytes[self.offset..self.offset + count]);
        self.offset += count;
        if self.offset == self.packets.front().unwrap().1.len() {
            self.packets.pop_front();
            self.offset = 0;
            self.delay = None;
        }
        Poll::Ready(Ok(count))
    }
}
impl AsyncWrite for Responses {
    fn poll_write(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Poll::Ready(Ok(buf.len()))
    }
    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
    fn poll_close(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}
fn done() -> Vec<u8> {
    let mut bytes = vec![0xfd];
    bytes.extend_from_slice(&[0; 12]);
    bytes
}
fn packet(payload: &[u8]) -> Vec<u8> {
    let mut header = PacketHeader::batch(1);
    header.set_status(PacketStatus::EndOfMessage);
    let packet = Packet::new(header, BytesMut::from(payload));
    let mut bytes = BytesMut::new();
    packet.encode(&mut bytes).unwrap();
    bytes.to_vec()
}
fn client(responses: Vec<(Duration, Vec<u8>)>) -> Client<Responses> {
    let io = Responses {
        packets: std::iter::once((Duration::ZERO, packet(&done())))
            .chain(
                responses
                    .into_iter()
                    .map(|(delay, bytes)| (delay, packet(&bytes))),
            )
            .collect(),
        delay: None,
        offset: 0,
    };
    let mut connection = Connection::test_over(io, false);
    connection
        .context_mut()
        .set_command_timeout(Some(Duration::from_millis(25)));
    Client { connection }
}
fn timed_out(error: &crate::Error) -> bool {
    matches!(
        error,
        crate::Error::Io {
            kind: io::ErrorKind::TimedOut,
            ..
        }
    )
}

#[tokio::test]
async fn unbounded_backup_survives_silence_but_next_metadata_query_keeps_its_bound() {
    let delay = Duration::from_millis(100);
    let mut client = client(vec![(delay, done()), (delay, done())]);
    tokio::time::timeout(
        Duration::from_secs(2),
        client.simple_query_with_timeout("BACKUP DATABASE [fixture] TO DISK=N'fixture.bak'", None),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        client.connection.context().command_timeout(),
        Some(Duration::from_millis(25))
    );
    let error = match client.simple_query("SELECT metadata").await {
        Ok(stream) => stream.into_results().await.unwrap_err(),
        Err(error) => error,
    };
    assert!(
        timed_out(&error),
        "bounded metadata query returned {error:?}"
    );
    assert!(
        client.connection.ensure_not_poisoned().is_err(),
        "a timeout must still discard the desynchronized connection"
    );
}

#[tokio::test]
async fn ordinary_backup_would_fail_on_the_same_silent_response() {
    let mut client = client(vec![(Duration::from_millis(100), done())]);
    let error = match client.simple_query("BACKUP DATABASE [fixture]").await {
        Ok(stream) => stream.into_results().await.unwrap_err(),
        Err(error) => error,
    };
    assert!(timed_out(&error));
}

#[tokio::test]
async fn server_error_restores_timeout_and_is_not_reclassified_as_a_client_timeout() {
    let mut body = Vec::new();
    body.extend_from_slice(&3201u32.to_le_bytes());
    body.extend_from_slice(&[1, 16]);
    let message: Vec<_> = "Cannot open backup device".encode_utf16().collect();
    body.extend_from_slice(&(message.len() as u16).to_le_bytes());
    for unit in message {
        body.extend_from_slice(&unit.to_le_bytes());
    }
    body.extend_from_slice(&[0, 0]);
    body.extend_from_slice(&1u32.to_le_bytes());
    let mut error_token = vec![0xaa];
    error_token.extend_from_slice(&(body.len() as u16).to_le_bytes());
    error_token.extend(body);
    error_token.extend(done());
    let mut client = client(vec![(Duration::from_millis(100), error_token)]);
    let error = client
        .simple_query_with_timeout("BACKUP DATABASE [fixture]", None)
        .await
        .unwrap_err();
    assert!(matches!(error, crate::Error::Server(_)), "{error:?}");
    assert_eq!(
        client.connection.context().command_timeout(),
        Some(Duration::from_millis(25))
    );
}

#[tokio::test]
async fn unbounded_backup_remains_cancellable_by_the_owner() {
    let mut client = client(vec![(Duration::from_secs(60), done())]);
    let result = tokio::time::timeout(
        Duration::from_millis(75),
        client.simple_query_with_timeout("BACKUP DATABASE [fixture]", None),
    )
    .await;
    assert!(result.is_err());
    drop(client); // The engine discards this connection and preserves its journal.
}
