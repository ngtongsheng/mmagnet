use std::{
    collections::BTreeMap,
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use anyhow::Context;
use bencode::from_bytes;
use buffers::{ByteBuf, ByteBufOwned};
use bytes::Bytes;
use librqbit_core::{
    constants::CHUNK_SIZE,
    hash_id::Id20,
    lengths::{ChunkInfo, last_element_size},
    torrent_metainfo::TorrentMetaV1Info,
};
use parking_lot::{Mutex, RwLock};
use peer_binary_protocol::{
    Handshake, Message,
    extended::{
        ExtendedMessage,
        handshake::ExtendedHandshake,
        ut_metadata::{UtMetadata, UtMetadataData},
    },
};
use sha1w::{ISha1, Sha1};
use tokio::sync::mpsc::UnboundedSender;
use tracing::trace;

use crate::{
    peer_connection::{
        PeerConnection, PeerConnectionHandler, PeerConnectionOptions, WriterRequest,
    },
    spawn_utils::BlockingSpawner,
    stream_connect::{ConnectionKind, StreamConnector},
};

/// The largest metadata that is taken from a peer.
const MAX_METADATA_SIZE: u32 = 16 << 20;

/// The most bytes of metadata that all peers of one lookup hold together. Room for several peers
/// with metadata of the largest size, so some always get to the end.
const MAX_LOOKUP_BYTES: usize = 64 << 20;

/// How many metadata pieces are asked for ahead.
const REQUEST_WINDOW: usize = 16;

/// Bytes of metadata received in one lookup and still held, over all its peers.
#[derive(Default)]
pub(crate) struct LookupBytes(AtomicUsize);

/// One peer's part of [`LookupBytes`], given back on drop.
struct HeldBytes {
    lookup: Arc<LookupBytes>,
    held: usize,
}

impl HeldBytes {
    fn new(lookup: Arc<LookupBytes>) -> Self {
        Self { lookup, held: 0 }
    }

    fn add(&mut self, bytes: usize) -> anyhow::Result<()> {
        let before = self.lookup.0.fetch_add(bytes, Ordering::Relaxed);
        self.held += bytes;
        if before + bytes > MAX_LOOKUP_BYTES {
            anyhow::bail!("the peers of this lookup hold too much metadata");
        }
        Ok(())
    }
}

impl Drop for HeldBytes {
    fn drop(&mut self) {
        self.lookup.0.fetch_sub(self.held, Ordering::Relaxed);
    }
}

pub(crate) async fn read_metainfo_from_peer(
    addr: SocketAddr,
    peer_id: Id20,
    info_hash: Id20,
    peer_connection_options: Option<PeerConnectionOptions>,
    spawner: BlockingSpawner,
    connector: Arc<StreamConnector>,
    client_name_and_version: String,
    lookup: Arc<LookupBytes>,
) -> anyhow::Result<TorrentAndInfoBytes> {
    let (result_tx, result_rx) = tokio::sync::oneshot::channel::<
        Result<(TorrentMetaV1Info<ByteBufOwned>, ByteBufOwned), bencode::DeserializeError>,
    >();
    let (writer_tx, writer_rx) = tokio::sync::mpsc::unbounded_channel::<WriterRequest>();
    let handler = Handler {
        addr,
        info_hash,
        writer_tx,
        result_tx: Mutex::new(Some(result_tx)),
        locked: RwLock::new(None),
        client_name_and_version,
        lookup,
    };
    let connection = PeerConnection::new(
        addr,
        info_hash,
        peer_id,
        handler,
        peer_connection_options,
        spawner,
        connector,
    );

    let result_reader = result_rx;
    let (_, brx) = tokio::sync::broadcast::channel(1);
    let connection_runner = async move { connection.manage_peer_outgoing(writer_rx, brx).await };

    tokio::select! {
        result = result_reader => Ok(result??),
        whatever = connection_runner => match whatever {
            Ok(_) => anyhow::bail!("connection runner completed first"),
            Err(e) => Err(e.into())
        }
    }
}

struct HandlerLocked {
    metadata_size: u32,
    total_pieces: usize,
    // Only what was received: the size is just a claim.
    pieces: BTreeMap<u32, Box<[u8]>>,
    requested: usize,
    held: HeldBytes,
}

impl HandlerLocked {
    fn new(metadata_size: u32, lookup: Arc<LookupBytes>) -> anyhow::Result<Self> {
        if metadata_size > MAX_METADATA_SIZE {
            anyhow::bail!("metadata size {} is too big", metadata_size);
        }
        let total_pieces: usize = (metadata_size as u64)
            .div_ceil(CHUNK_SIZE as u64)
            .try_into()?;
        Ok(Self {
            metadata_size,
            total_pieces,
            pieces: BTreeMap::new(),
            requested: 0,
            held: HeldBytes::new(lookup),
        })
    }
    /// The next piece to ask for, if there is one left.
    fn next_request(&mut self) -> Option<u32> {
        if self.requested == self.total_pieces {
            return None;
        }
        let piece = u32::try_from(self.requested).ok()?;
        self.requested += 1;
        Some(piece)
    }
    fn into_bytes(self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.metadata_size as usize);
        for piece in self.pieces.into_values() {
            bytes.extend_from_slice(&piece);
        }
        bytes
    }
    fn piece_size(&self, index: u32) -> usize {
        if index as usize == self.total_pieces - 1 {
            last_element_size(self.metadata_size as u64, CHUNK_SIZE as u64)
                .try_into()
                .unwrap()
        } else {
            CHUNK_SIZE as usize
        }
    }
    fn record_piece(
        &mut self,
        d: &UtMetadataData<ByteBuf>,
        info_hash: &Id20,
    ) -> anyhow::Result<bool> {
        let piece = d.piece();
        if piece as usize >= self.total_pieces {
            anyhow::bail!("wrong index");
        }
        let size = self.piece_size(piece);
        if d.len() != size {
            anyhow::bail!(
                "expected length of piece {} to be {}, but got {}",
                piece,
                size,
                d.len()
            );
        }
        if self.pieces.contains_key(&piece) {
            anyhow::bail!("already received piece {}", piece);
        }
        self.held.add(size)?;
        let mut data = vec![0u8; size].into_boxed_slice();
        d.copy_to_slice(&mut data);
        self.pieces.insert(piece, data);

        if self.pieces.len() == self.total_pieces {
            // check metadata
            let mut hash = Sha1::new();
            for data in self.pieces.values() {
                hash.update(data);
            }
            if hash.finish() != info_hash.0 {
                anyhow::bail!("info checksum invalid");
            }
            Ok(true)
        } else {
            Ok(false)
        }
    }
}

pub type TorrentAndInfoBytes = (TorrentMetaV1Info<ByteBufOwned>, ByteBufOwned);

struct Handler {
    addr: SocketAddr,
    info_hash: Id20,
    writer_tx: UnboundedSender<WriterRequest>,
    result_tx: Mutex<
        Option<
            tokio::sync::oneshot::Sender<Result<TorrentAndInfoBytes, bencode::DeserializeError>>,
        >,
    >,
    locked: RwLock<Option<HandlerLocked>>,
    client_name_and_version: String,
    lookup: Arc<LookupBytes>,
}

impl Handler {
    fn request(&self, piece: u32) -> anyhow::Result<()> {
        self.writer_tx
            .send(WriterRequest::Message(Message::Extended(
                ExtendedMessage::UtMetadata(UtMetadata::Request(piece)),
            )))?;
        Ok(())
    }
}

impl PeerConnectionHandler for Handler {
    fn should_send_bitfield(&self) -> bool {
        false
    }

    fn serialize_bitfield_message_to_buf(&self, _buf: &mut [u8]) -> anyhow::Result<usize> {
        Ok(0)
    }

    fn on_handshake(&self, handshake: Handshake, _kind: ConnectionKind) -> anyhow::Result<()> {
        if !handshake.supports_extended() {
            anyhow::bail!(
                "this peer does not support extended handshaking, which is a prerequisite to download metadata"
            )
        }
        Ok(())
    }

    async fn on_received_message(&self, msg: Message<'_>) -> anyhow::Result<()> {
        trace!("{}: received message: {:?}", self.addr, msg);

        if let Message::Extended(ExtendedMessage::UtMetadata(UtMetadata::Data(utdata))) = msg {
            let (piece_ready, next) = {
                let mut locked = self.locked.write();
                let inner = locked
                    .as_mut()
                    .context("metadata piece before the extended handshake")?;
                let ready = inner.record_piece(&utdata, &self.info_hash)?;
                (ready, inner.next_request())
            };
            if let Some(piece) = next {
                self.request(piece)?;
            }
            if piece_ready {
                let buf = Bytes::from(self.locked.write().take().unwrap().into_bytes());
                let info = from_bytes::<TorrentMetaV1Info<ByteBuf>>(&buf)
                    .map(|i| {
                        use clone_to_owned::CloneToOwned;
                        i.clone_to_owned(Some(&buf))
                    })
                    .map_err(|e| {
                        trace!("error deserializing TorrentMetaV1Info: {e:#}");
                        e.into_kind()
                    })
                    .map(|i| (i, ByteBufOwned(buf)));

                self.result_tx
                    .lock()
                    .take()
                    .ok_or_else(|| anyhow::anyhow!("oneshot is consumed"))?
                    .send(info)
                    .map_err(|_| {
                        anyhow::anyhow!("torrent info deserialized, but consumer closed")
                    })?;
            }
        }
        Ok(())
    }

    fn on_uploaded_bytes(&self, _bytes: u32) {}

    fn read_chunk(&self, _chunk: &ChunkInfo, _buf: &mut [u8]) -> anyhow::Result<()> {
        anyhow::bail!("the peer is not supposed to be requesting chunks")
    }

    fn on_extended_handshake(
        &self,
        extended_handshake: &ExtendedHandshake<ByteBuf>,
    ) -> anyhow::Result<()> {
        // The pieces were asked for after the first one; another changes nothing.
        if self.locked.read().is_some() {
            return Ok(());
        }
        let metadata_size = match extended_handshake.metadata_size {
            Some(0) => anyhow::bail!("peer gave a metadata_size of 0"),
            Some(metadata_size) => metadata_size,
            None => anyhow::bail!("peer does not have metadata_size"),
        };

        if extended_handshake.m.ut_metadata.is_none() {
            anyhow::bail!("peer does not support ut_metadata");
        }

        self.writer_tx
            .send(WriterRequest::Message(Message::Unchoke))?;
        self.writer_tx
            .send(WriterRequest::Message(Message::Interested))?;

        let mut inner = HandlerLocked::new(metadata_size, self.lookup.clone())?;
        let first: Vec<u32> = std::iter::from_fn(|| inner.next_request())
            .take(REQUEST_WINDOW)
            .collect();

        self.locked.write().replace(inner);

        for piece in first {
            self.request(piece)?;
        }
        Ok(())
    }

    fn should_transmit_have(&self, _id: librqbit_core::lengths::ValidPieceIndex) -> bool {
        false
    }

    fn client_name_and_version(&self) -> &str {
        &self.client_name_and_version
    }
}

#[cfg(test)]
mod tests {
    use buffers::ByteBuf;
    use librqbit_core::hash_id::Id20;
    use parking_lot::{Mutex, RwLock};
    use peer_binary_protocol::{
        Message,
        extended::{
            ExtendedMessage, PeerExtendedMessageIds,
            handshake::ExtendedHandshake,
            ut_metadata::{UtMetadata, UtMetadataData},
        },
    };

    use super::Handler;
    use crate::peer_connection::{PeerConnectionHandler, WriterRequest};

    fn handler() -> (Handler, tokio::sync::mpsc::UnboundedReceiver<WriterRequest>) {
        let (writer_tx, writer_rx) = tokio::sync::mpsc::unbounded_channel();
        let (result_tx, _result_rx) = tokio::sync::oneshot::channel();
        let handler = Handler {
            addr: "198.51.100.4:6881".parse().unwrap(),
            info_hash: Id20::new([7; 20]),
            writer_tx,
            result_tx: Mutex::new(Some(result_tx)),
            locked: RwLock::new(None),
            client_name_and_version: "test".to_owned(),
            lookup: Default::default(),
        };
        (handler, writer_rx)
    }

    fn data(piece: u32) -> Message<'static> {
        Message::Extended(ExtendedMessage::UtMetadata(UtMetadata::Data(
            UtMetadataData::from_bytes(piece, 100, ByteBuf(&[0u8; 100])),
        )))
    }

    fn extended_handshake(size: u32) -> ExtendedHandshake<ByteBuf<'static>> {
        ExtendedHandshake {
            metadata_size: Some(size),
            m: PeerExtendedMessageIds {
                ut_metadata: Some(3),
                ut_pex: None,
            },
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn a_metadata_piece_before_the_extended_handshake_is_an_error() {
        let (h, _rx) = handler();
        let err = h.on_received_message(data(0)).await.unwrap_err();
        assert!(
            format!("{err:#}").contains("before the extended handshake"),
            "{err:#}"
        );
    }

    #[test]
    fn a_second_extended_handshake_asks_for_nothing_more() {
        let (h, mut rx) = handler();
        h.on_extended_handshake(&extended_handshake(100)).unwrap();
        let mut sent = 0;
        while rx.try_recv().is_ok() {
            sent += 1;
        }
        // Unchoke, Interested, and the one piece.
        assert_eq!(sent, 3);
        h.on_extended_handshake(&extended_handshake(20_000_000))
            .unwrap();
        assert!(rx.try_recv().is_err());
        assert_eq!(h.locked.read().as_ref().unwrap().metadata_size, 100);
    }

    #[test]
    fn a_metadata_size_of_0_is_an_error() {
        let (h, _rx) = handler();
        assert!(h.on_extended_handshake(&extended_handshake(0)).is_err());
    }
}
