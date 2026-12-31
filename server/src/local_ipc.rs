//! One-request local management framing shared with the Python supervisor.
use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::io;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const DOMAIN: &[u8] = b"common-ground-local-ipc-v1\0";
const MAX_FRAME: usize = 65_536;
const TAG_SIZE: usize = 32;
type HmacSha256 = Hmac<Sha256>;

fn mac(
    secret: &[u8; 32],
    label: &[u8],
    instance: &[u8; 16],
    client: &[u8; 32],
    server: &[u8; 32],
    payload: &[u8],
) -> HmacSha256 {
    let mut mac = HmacSha256::new_from_slice(secret).expect("fixed HMAC key length");
    for item in [
        DOMAIN,
        label,
        instance.as_slice(),
        client.as_slice(),
        server.as_slice(),
        payload,
    ] {
        mac.update(item);
    }
    mac
}

pub(crate) struct Session {
    instance: [u8; 16],
    secret: [u8; 32],
    client: [u8; 32],
    server: [u8; 32],
}

pub(crate) async fn receive(
    stream: &mut TcpStream,
    instance: [u8; 16],
    secret: [u8; 32],
) -> io::Result<(Session, Vec<u8>)> {
    let mut client = [0; 32];
    stream.read_exact(&mut client).await?;
    let server: [u8; 32] = rand::random();
    stream.write_all(&server).await?;
    stream
        .write_all(
            &mac(&secret, b"server\0", &instance, &client, &server, b"")
                .finalize()
                .into_bytes(),
        )
        .await?;
    let length = stream.read_u32().await? as usize;
    if !(TAG_SIZE..=MAX_FRAME).contains(&length) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid management frame size",
        ));
    }
    let mut frame = vec![0; length];
    stream.read_exact(&mut frame).await?;
    mac(
        &secret,
        b"request\0",
        &instance,
        &client,
        &server,
        &frame[TAG_SIZE..],
    )
    .verify_slice(&frame[..TAG_SIZE])
    .map_err(|_| {
        io::Error::new(
            io::ErrorKind::PermissionDenied,
            "invalid management authentication",
        )
    })?;
    Ok((
        Session {
            instance,
            secret,
            client,
            server,
        },
        frame[TAG_SIZE..].to_vec(),
    ))
}

impl Session {
    pub(crate) async fn reply(self, stream: &mut TcpStream, payload: &[u8]) -> io::Result<()> {
        if payload.len() > MAX_FRAME - TAG_SIZE {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "management response too large",
            ));
        }
        let tag = mac(
            &self.secret,
            b"response\0",
            &self.instance,
            &self.client,
            &self.server,
            payload,
        )
        .finalize()
        .into_bytes();
        stream.write_u32((TAG_SIZE + payload.len()) as u32).await?;
        stream.write_all(&tag).await?;
        stream.write_all(payload).await
    }
}

pub(crate) async fn request(
    port: u16,
    instance: [u8; 16],
    secret: [u8; 32],
    payload: &[u8],
) -> io::Result<Vec<u8>> {
    if port == 0 || payload.len() > MAX_FRAME - TAG_SIZE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid management request",
        ));
    }
    let mut stream = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port)).await?;
    let client: [u8; 32] = rand::random();
    stream.write_all(&client).await?;
    let mut server = [0; 32];
    let mut proof = [0; 32];
    stream.read_exact(&mut server).await?;
    stream.read_exact(&mut proof).await?;
    mac(&secret, b"server\0", &instance, &client, &server, b"")
        .verify_slice(&proof)
        .map_err(|_| {
            io::Error::new(
                io::ErrorKind::PermissionDenied,
                "invalid management server authentication",
            )
        })?;
    let tag = mac(&secret, b"request\0", &instance, &client, &server, payload)
        .finalize()
        .into_bytes();
    stream.write_u32((TAG_SIZE + payload.len()) as u32).await?;
    stream.write_all(&tag).await?;
    stream.write_all(payload).await?;
    let length = stream.read_u32().await? as usize;
    if !(TAG_SIZE..=MAX_FRAME).contains(&length) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid management response size",
        ));
    }
    let mut frame = vec![0; length];
    stream.read_exact(&mut frame).await?;
    mac(
        &secret,
        b"response\0",
        &instance,
        &client,
        &server,
        &frame[TAG_SIZE..],
    )
    .verify_slice(&frame[..TAG_SIZE])
    .map_err(|_| {
        io::Error::new(
            io::ErrorKind::PermissionDenied,
            "invalid management response authentication",
        )
    })?;
    Ok(frame[TAG_SIZE..].to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_python_request_vector() {
        let secret = std::array::from_fn(|i| i as u8);
        let instance = std::array::from_fn(|i| i as u8);
        let client = std::array::from_fn(|i| i as u8);
        let server = std::array::from_fn(|i| (i + 32) as u8);
        let tag = mac(
            &secret,
            b"request\0",
            &instance,
            &client,
            &server,
            b"status",
        )
        .finalize()
        .into_bytes();
        assert_eq!(
            format!("{tag:x}"),
            "1bdac40bb77b90447930af877a7ec82937a8bb217e20223ce8e6e49a89cc4e0c"
        );
    }
}
