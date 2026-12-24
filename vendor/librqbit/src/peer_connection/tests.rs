use std::net::Ipv4Addr;

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::{broadcast, mpsc::unbounded_channel},
};

use super::*;
use crate::stream_connect::StreamConnectorArgs;

/// Of a download whose peer has all pieces: no new piece is worth telling it.
struct Downloading;

impl PeerConnectionHandler for Downloading {
    fn should_send_bitfield(&self) -> bool {
        false
    }
    fn serialize_bitfield_message_to_buf(&self, _: &mut [u8]) -> anyhow::Result<usize> {
        unreachable!("no bitfield is sent")
    }
    fn on_handshake(&self, _: Handshake, _: ConnectionKind) -> anyhow::Result<()> {
        Ok(())
    }
    fn on_extended_handshake(&self, _: &ExtendedHandshake<ByteBuf>) -> anyhow::Result<()> {
        Ok(())
    }
    async fn on_received_message(&self, _: Message<'_>) -> anyhow::Result<()> {
        Ok(())
    }
    fn should_transmit_have(&self, _: ValidPieceIndex) -> bool {
        false
    }
    fn on_uploaded_bytes(&self, _: u32) {}
    fn read_chunk(&self, _: &ChunkInfo, _: &mut [u8]) -> anyhow::Result<()> {
        unreachable!("nothing is uploaded")
    }
}

#[tokio::test]
async fn a_keepalive_is_sent_although_pieces_keep_arriving() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let info_hash = Id20::new([1; 20]);
    let connector = StreamConnectorArgs {
        enable_tcp: true,
        ..Default::default()
    };
    let options = PeerConnectionOptions {
        keep_alive_interval: Some(Duration::from_millis(500)),
        ..Default::default()
    };
    let connection = PeerConnection::new(
        addr,
        info_hash,
        Id20::new([2; 20]),
        Downloading,
        Some(options),
        BlockingSpawner::new(1),
        Arc::new(StreamConnector::new(connector).await.unwrap()),
    );
    let (_requests, outgoing) = unbounded_channel();
    let (haves, have) = broadcast::channel(16);

    let pieces_arrive = async {
        let lengths = librqbit_core::lengths::Lengths::new(1 << 14, 1 << 14).unwrap();
        let piece = lengths.validate_piece_index(0).unwrap();
        loop {
            tokio::time::sleep(Duration::from_millis(100)).await;
            haves.send(piece).unwrap();
        }
    };
    let peer = async {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut handshake = [0; 68];
        stream.read_exact(&mut handshake).await.unwrap();
        let mut ours = Handshake::new(info_hash, Id20::new([3; 20]));
        // No extension protocol.
        ours.reserved = 0;
        let length = ours.serialize_unchecked_len(&mut handshake);
        stream.write_all(&handshake[..length]).await.unwrap();
        let mut unchoke = [0; 5];
        stream.read_exact(&mut unchoke).await.unwrap();
        assert_eq!(unchoke, [0, 0, 0, 1, 1]);
        stream.read_u32().await.unwrap()
    };
    tokio::select! {
        message = timeout(Duration::from_secs(5), peer) => {
            assert_eq!(message.expect("a message in time"), 0, "a keepalive has no length");
        }
        ended = connection.manage_peer_outgoing(outgoing, have) => panic!("{ended:?}"),
        () = pieces_arrive => {}
    }
}
