//! The way from the bridge to the app: a socket, or on Windows a pipe, that only the same user's
//! programs can open.

use std::fs;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub use system::{Listener, Stream};

/// What the bridge reads to find the app. It is in the app's private folder, so that another user
/// of the computer can't send the bridge to a program of their own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Whereabouts {
    pub socket: String,
    /// The program to start if the app does not run.
    pub app: PathBuf,
}

const FILE: &str = "browser.json";

impl Whereabouts {
    pub fn read(folder: &Path) -> io::Result<Self> {
        Ok(serde_json::from_slice(&fs::read(folder.join(FILE))?)?)
    }

    fn write(&self, folder: &Path) -> io::Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(folder)?;
        file.write_all(&serde_json::to_vec(self)?)?;
        file.persist(folder.join(FILE))?;
        Ok(())
    }
}

/// Opens the channel for the one app that runs. `folder` must be private to the user.
pub fn listen(folder: &Path, app: &Path) -> io::Result<Listener> {
    let (listener, socket) = system::listen(folder)?;
    Whereabouts { socket, app: app.into() }.write(folder)?;
    Ok(listener)
}

pub fn connect(folder: &Path) -> io::Result<Stream> {
    system::connect(&Whereabouts::read(folder)?.socket)
}

#[cfg(unix)]
mod system {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};

    use super::*;

    /// Both `&Stream` can be read and written at the same time.
    pub type Stream = UnixStream;

    pub struct Listener(UnixListener);

    impl Listener {
        pub fn accept(&self) -> io::Result<Stream> {
            Ok(self.0.accept()?.0)
        }
    }

    pub fn listen(folder: &Path) -> io::Result<(Listener, String)> {
        let path = folder.join("browser.sock");
        match fs::remove_file(&path) {
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        let listener = UnixListener::bind(&path)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        let name = path.into_os_string().into_string();
        Ok((Listener(listener), name.map_err(|_| ErrorKind::InvalidFilename)?))
    }

    pub fn connect(socket: &str) -> io::Result<Stream> {
        UnixStream::connect(socket)
    }
}

#[cfg(windows)]
mod system {
    use interprocess::os::windows::named_pipe::{
        DuplexPipeStream, PipeListener, PipeListenerOptions, pipe_mode::Bytes,
    };
    use interprocess::os::windows::security_descriptor::SecurityDescriptor;
    use yaksha_crypto::random_bytes;

    use super::*;

    /// Both `&Stream` can be read and written at the same time.
    pub type Stream = DuplexPipeStream<Bytes>;

    pub struct Listener(PipeListener<Bytes, Bytes>);

    impl Listener {
        pub fn accept(&self) -> io::Result<Stream> {
            self.0.accept()
        }
    }

    pub fn listen(_: &Path) -> io::Result<(Listener, String)> {
        // Nobody can guess the name and make a pipe with it first.
        let mut random = [0; 16];
        random_bytes(&mut random).map_err(|_| ErrorKind::Other)?;
        let random: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        let name = format!(r"\\.\pipe\yaksha-{random}");
        // Only the owner, who is the user that runs the app.
        let owner = widestring::u16cstr!("D:P(A;;GA;;;OW)");
        let listener = PipeListenerOptions::new()
            .path(name.as_str())
            .accept_remote(false)
            .security_descriptor(Some(SecurityDescriptor::deserialize(owner)?))
            .create_duplex::<Bytes>()?;
        Ok((Listener(listener), name))
    }

    pub fn connect(socket: &str) -> io::Result<Stream> {
        DuplexPipeStream::connect_by_path(socket)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::thread;

    use super::*;
    use crate::{read_frame, write_frame};

    /// Each side writes while it also waits for the other. On Windows that needs care.
    #[test]
    fn both_directions_at_once() {
        let folder = tempfile::tempdir().unwrap();
        assert!(connect(folder.path()).is_err(), "nobody listens yet");
        let listener = listen(folder.path(), Path::new("yaksha")).unwrap();
        assert_eq!(Whereabouts::read(folder.path()).unwrap().app, Path::new("yaksha"));
        let app = thread::spawn(move || talk(listener.accept().unwrap()));
        talk(connect(folder.path()).unwrap());
        app.join().unwrap();

        fn talk(stream: Stream) {
            let stream = Arc::new(stream);
            let reader = Arc::clone(&stream);
            let reader = thread::spawn(move || {
                for round in 0..50u8 {
                    let message = read_frame(&mut &*reader).unwrap().unwrap();
                    assert_eq!(**message, vec![round; 40_000]);
                }
            });
            // The reader waits by now.
            thread::sleep(std::time::Duration::from_millis(50));
            for round in 0..50 {
                write_frame(&mut &*stream, &vec![round; 40_000]).unwrap();
            }
            reader.join().unwrap();
        }
    }

    #[test]
    fn a_new_start_replaces_the_old_channel() {
        let folder = tempfile::tempdir().unwrap();
        let first = listen(folder.path(), Path::new("yaksha")).unwrap();
        drop(first);
        assert!(connect(folder.path()).is_err(), "the old one is gone");
        let _second = listen(folder.path(), Path::new("yaksha")).unwrap();
        connect(folder.path()).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn other_users_cannot_open_it() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let _listener = listen(folder.path(), Path::new("yaksha")).unwrap();
        for file in ["browser.sock", "browser.json"] {
            let mode = fs::metadata(folder.path().join(file)).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0, "{file}");
        }
    }
}
