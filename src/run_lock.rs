/// Keep a single tracker instance and forward local desktop actions.
use std::io;
use std::path::PathBuf;
use std::time::Duration;

use iced::futures::{channel::mpsc::Sender, SinkExt as _};
use interprocess::local_socket::tokio::{prelude::*, Stream};
use interprocess::local_socket::{
    GenericFilePath, GenericNamespaced, ListenerOptions, Name, ToFsName,
};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

const SOCK_NAME: &str = "toggl.sock";
const SOCK_PATH: &str = "/tmp/toggl.sock";
const ACK: &[u8; 4] = b"ACK\n";
const TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug)]
pub enum Request {
    Focus,
    #[cfg(target_os = "linux")]
    ToggleWindow,
    #[cfg(target_os = "linux")]
    ToggleTimer,
}

impl Request {
    const fn bytes(self) -> [u8; 5] {
        match self {
            Self::Focus => *b"PING\n",
            #[cfg(target_os = "linux")]
            Self::ToggleWindow => *b"WNDW\n",
            #[cfg(target_os = "linux")]
            Self::ToggleTimer => *b"TIME\n",
        }
    }

    const fn from_bytes(bytes: [u8; 5], private_socket: bool) -> Option<Self> {
        #[cfg(not(target_os = "linux"))]
        let _ = private_socket;
        match &bytes {
            b"PING\n" => Some(Self::Focus),
            #[cfg(target_os = "linux")]
            b"WNDW\n" if private_socket => Some(Self::ToggleWindow),
            #[cfg(target_os = "linux")]
            b"TIME\n" if private_socket => Some(Self::ToggleTimer),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum ListenerStartError {
    AlreadyExists,
    Error,
}

impl From<io::Error> for ListenerStartError {
    fn from(error: io::Error) -> Self {
        log::warn!("Tracker socket: {error}");
        Self::Error
    }
}

pub async fn listener(
    report_to: Sender<Request>,
) -> Result<(), ListenerStartError> {
    let (path, private_socket) = socket_path();
    let name = socket_name(path.clone())?;

    let options = || ListenerOptions::new().name(name.clone());
    let listener = match options().create_tokio() {
        Err(error) if error.kind() == io::ErrorKind::AddrInUse => {
            match ping_other(name.clone(), Request::Focus).await {
                Ok(PingResult::Alive) => {
                    return Err(ListenerStartError::AlreadyExists)
                }
                Ok(PingResult::NotFound) if path.is_some() => {
                    std::fs::remove_file(path.expect("filesystem socket"))?;
                    options().create_tokio()
                }
                _ => return Err(error.into()),
            }
        }
        result => result,
    }?;

    loop {
        let mut connection = listener.accept().await?;
        let mut output = report_to.clone();
        tokio::spawn(async move {
            let exchange = async {
                let mut bytes = [0; 5];
                connection.read_exact(&mut bytes).await?;
                let Some(request) = Request::from_bytes(bytes, private_socket)
                else {
                    return Ok(());
                };
                output.send(request).await.map_err(io::Error::other)?;
                connection.write_all(ACK).await
            };
            let _ = tokio::time::timeout(TIMEOUT, exchange).await;
        });
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PingResult {
    Alive,
    Dead,
    NotFound,
    Hacked,
}

#[tokio::main]
pub async fn ping_other_sync() -> io::Result<PingResult> {
    ping_other(socket_name(socket_path().0)?, Request::Focus).await
}

#[cfg(target_os = "linux")]
#[tokio::main]
pub async fn send_action(request: Request) -> io::Result<PingResult> {
    let (path, private_socket) = socket_path();
    if !private_socket {
        return Err(io::Error::other(
            "A private XDG runtime directory is required",
        ));
    }
    ping_other(socket_name(path)?, request).await
}

async fn ping_other(
    name: Name<'_>,
    request: Request,
) -> io::Result<PingResult> {
    let mut connection =
        match tokio::time::timeout(TIMEOUT, Stream::connect(name)).await {
            Ok(Ok(connection)) => connection,
            Ok(Err(error))
                if matches!(
                    error.kind(),
                    io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
                ) =>
            {
                return Ok(PingResult::NotFound);
            }
            Ok(Err(error)) => return Err(error),
            Err(_) => return Ok(PingResult::Dead),
        };

    let mut ack = [0; 4];
    let exchange = async {
        connection.write_all(&request.bytes()).await?;
        connection.read_exact(&mut ack).await
    };
    match tokio::time::timeout(TIMEOUT, exchange).await {
        Ok(Ok(_)) if &ack == ACK => Ok(PingResult::Alive),
        Ok(Ok(_)) => Ok(PingResult::Hacked),
        Ok(Err(error)) => Err(error),
        Err(_) => Ok(PingResult::Dead),
    }
}

#[cfg(target_os = "linux")]
fn private_runtime_socket() -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt as _;

    let dirs = directories_next::BaseDirs::new()?;
    let runtime = dirs.runtime_dir()?;
    let metadata = runtime.metadata().ok()?;
    (runtime.is_absolute()
        && metadata.is_dir()
        && metadata.permissions().mode() & 0o777 == 0o700)
        .then(|| runtime.join("toggl-tracker.sock"))
}

fn socket_path() -> (Option<PathBuf>, bool) {
    #[cfg(target_os = "linux")]
    if let Some(path) = private_runtime_socket() {
        return (Some(path), true);
    }
    (
        (!GenericNamespaced::is_supported()).then(|| SOCK_PATH.into()),
        false,
    )
}

fn socket_name(path: Option<PathBuf>) -> io::Result<Name<'static>> {
    path.map_or_else(
        || SOCK_NAME.to_ns_name::<GenericNamespaced>(),
        ToFsName::to_fs_name::<GenericFilePath>,
    )
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::Request;

    #[test]
    fn only_a_private_socket_accepts_desktop_actions() {
        assert!(matches!(
            Request::from_bytes(*b"PING\n", false),
            Some(Request::Focus)
        ));
        for action in [Request::ToggleWindow, Request::ToggleTimer] {
            assert!(Request::from_bytes(action.bytes(), false).is_none());
            assert!(Request::from_bytes(action.bytes(), true).is_some());
        }
        assert!(Request::from_bytes(*b"NOPE\n", true).is_none());
    }
}
