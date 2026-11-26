use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    io::{self, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    time::Duration,
};

const PROTOCOL: &[u8] = b"MOJI-NOTES/1";
const MAX_PATH_BYTES: usize = 1024 * 1024;
const IO_TIMEOUT: Duration = Duration::from_millis(500);

pub struct InstanceRequest {
    pub path: Option<PathBuf>,
}

fn address() -> SocketAddr {
    let mut hasher = DefaultHasher::new();
    dirs::config_dir().hash(&mut hasher);
    let port = 49_152 + (hasher.finish() % 16_384) as u16;
    SocketAddr::from(([127, 0, 0, 1], port))
}

pub fn forward_to_existing(path: Option<&Path>) -> bool {
    let Ok(mut stream) = TcpStream::connect_timeout(&address(), IO_TIMEOUT) else {
        return false;
    };
    if stream.set_read_timeout(Some(IO_TIMEOUT)).is_err()
        || stream.set_write_timeout(Some(IO_TIMEOUT)).is_err()
        || write_request(&mut stream, path).is_err()
    {
        return false;
    }
    let mut acknowledgement = [0];
    stream.read_exact(&mut acknowledgement).is_ok() && acknowledgement[0] == 1
}

pub fn listen() -> Option<TcpListener> {
    match TcpListener::bind(address()) {
        Ok(listener) => Some(listener),
        Err(error) => {
            eprintln!("无法监听已有窗口请求：{error}");
            None
        }
    }
}

pub fn receive(listener: &TcpListener) -> io::Result<InstanceRequest> {
    let (mut stream, _) = listener.accept()?;
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    let path = read_request(&mut stream)?;
    stream.write_all(&[1])?;
    Ok(InstanceRequest { path })
}

fn write_request(stream: &mut TcpStream, path: Option<&Path>) -> io::Result<()> {
    stream.write_all(PROTOCOL)?;
    match path {
        Some(path) => {
            let path = path.as_os_str().to_string_lossy();
            let bytes = path.as_bytes();
            if bytes.len() > MAX_PATH_BYTES {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "文件路径过长"));
            }
            stream.write_all(&[1])?;
            stream.write_all(&(bytes.len() as u64).to_be_bytes())?;
            stream.write_all(bytes)?;
        }
        None => stream.write_all(&[0])?,
    }
    stream.flush()
}

fn read_request(stream: &mut TcpStream) -> io::Result<Option<PathBuf>> {
    let mut protocol = [0; PROTOCOL.len()];
    stream.read_exact(&mut protocol)?;
    if protocol != PROTOCOL {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "已有窗口请求协议不匹配",
        ));
    }

    let mut kind = [0];
    stream.read_exact(&mut kind)?;
    match kind[0] {
        0 => Ok(None),
        1 => {
            let mut length = [0; 8];
            stream.read_exact(&mut length)?;
            let length = u64::from_be_bytes(length) as usize;
            if length > MAX_PATH_BYTES {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "文件路径过长"));
            }
            let mut path = vec![0; length];
            stream.read_exact(&mut path)?;
            let path = String::from_utf8(path)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
            Ok(Some(PathBuf::from(path)))
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "已有窗口请求类型无效",
        )),
    }
}
