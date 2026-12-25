use prost::Message;
use std::io;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const MAX_FRAME: usize = 1024 * 1024;
pub async fn read<R: AsyncRead + Unpin, M: Message + Default>(r: &mut R) -> io::Result<Option<M>> {
    let mut header = [0; 4];
    if r.read(&mut header[..1]).await? == 0 {
        return Ok(None);
    }
    r.read_exact(&mut header[1..]).await?;
    let len = u32::from_be_bytes(header) as usize;
    if len == 0 || len > MAX_FRAME {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid frame length"));
    }
    let mut buf = vec![0; len];
    r.read_exact(&mut buf).await?;
    M::decode(buf.as_slice()).map(Some).map_err(|_| {
        io::Error::new(io::ErrorKind::InvalidData, "invalid protobuf frame")
    })
}
pub async fn write<W: AsyncWrite + Unpin, M: Message>(w: &mut W, message: &M) -> io::Result<()> {
    let len = message.encoded_len();
    if len == 0 || len > MAX_FRAME {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid frame length"));
    }
    w.write_all(&(len as u32).to_be_bytes()).await?;
    w.write_all(&message.encode_to_vec()).await?;
    w.flush().await
}
