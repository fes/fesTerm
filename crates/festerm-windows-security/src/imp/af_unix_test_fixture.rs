//! One native socket-file fixture for the production Files refusal test.
use super::*;
use windows_sys::Win32::{
    Networking::WinSock::{
        bind, closesocket, socket, WSACleanup, WSAGetLastError, WSAStartup, AF_UNIX,
        INVALID_SOCKET, SOCKADDR, SOCKADDR_UN, SOCKET, SOCKET_ERROR, SOCK_STREAM, WSADATA,
    },
    Storage::FileSystem::{
        FileAttributeTagInfo, GetFileInformationByHandleEx, FILE_ATTRIBUTE_TAG_INFO,
    },
    System::SystemServices::IO_REPARSE_TAG_AF_UNIX,
};

struct Winsock;
impl Winsock {
    fn start() -> io::Result<Self> {
        let mut data = WSADATA::default();
        // SAFETY: writable SDK structure; this reference is balanced by Drop.
        let code = unsafe { WSAStartup(0x0202, &raw mut data) };
        if code != 0 {
            return Err(io::Error::from_raw_os_error(code));
        }
        Ok(Self)
    }
}
impl Drop for Winsock {
    fn drop(&mut self) {
        // SAFETY: balances only this helper's successful startup reference.
        unsafe { WSACleanup() };
    }
}
struct BoundSocket(SOCKET);
impl BoundSocket {
    fn close(&mut self) -> io::Result<()> {
        if self.0 != INVALID_SOCKET {
            // SAFETY: exclusively owned, never connected/listening or used concurrently.
            if unsafe { closesocket(self.0) } == SOCKET_ERROR {
                return Err(io::Error::from_raw_os_error(unsafe { WSAGetLastError() }));
            }
            self.0 = INVALID_SOCKET;
        }
        Ok(())
    }
}
impl Drop for BoundSocket {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

/// Test-only fixture. No listener, connection, data, external helper or ACL change.
pub struct AfUnixFixture {
    parent: File,
    _ancestors: Vec<File>,
    name: PathBuf,
    file: Option<File>,
    identity: (u32, u64),
}
impl AfUnixFixture {
    pub fn create(directory: &Path) -> io::Result<Self> {
        let name = Path::new("socket");
        let (observed, ancestors) = open_absolute_data_directory(directory)?;
        let parent = lock_directory_path_without_delete_sharing(directory)?;
        if !same_file_identity(&observed, &parent)? || !is_current_user_only(&parent)? {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let path = directory.join(name);
        match std::fs::symlink_metadata(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            _ => return Err(io::ErrorKind::AlreadyExists.into()),
        }
        let bytes = path.to_str().ok_or(io::ErrorKind::InvalidInput)?.as_bytes();
        let mut address = SOCKADDR_UN::default();
        if bytes.is_empty() || bytes.len() >= address.sun_path.len() || bytes.contains(&0) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        address.sun_family = AF_UNIX;
        for (target, byte) in address.sun_path.iter_mut().zip(bytes) {
            *target = *byte as i8;
        }
        let winsock = Winsock::start()?;
        // SAFETY: SDK scalar parameters; returned socket receives one owner.
        let raw = unsafe { socket(i32::from(AF_UNIX), SOCK_STREAM, 0) };
        if raw == INVALID_SOCKET {
            return Err(io::Error::from_raw_os_error(unsafe { WSAGetLastError() }));
        }
        let mut socket = BoundSocket(raw);
        // SAFETY: initialized, null-terminated SDK sockaddr; size is its exact layout.
        if unsafe {
            bind(
                socket.0,
                (&raw const address).cast::<SOCKADDR>(),
                mem::size_of::<SOCKADDR_UN>() as i32,
            )
        } == SOCKET_ERROR
        {
            return Err(io::Error::from_raw_os_error(unsafe { WSAGetLastError() }));
        }
        // If the initial no-follow capture fails, retain the created name rather
        // than adopting an unobserved replacement for pathname cleanup. That
        // setup error fails the test; it is never native qualification credit.
        let file = Self::open(&parent, name, FILE_READ_ATTRIBUTES | DELETE)?;
        let mut fixture = Self {
            identity: file_identity(&file)?,
            parent,
            _ancestors: ancestors,
            name: name.into(),
            file: Some(file),
        };
        socket.close()?;
        drop(winsock);
        // Capture is checked again after native close: no assumption of persistence.
        fixture.check()?;
        Ok(fixture)
    }
    fn open(parent: &File, name: &Path, access: u32) -> io::Result<File> {
        open_relative(
            parent,
            name,
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            FILE_OPEN,
            FILE_NON_DIRECTORY_FILE,
            ptr::null(),
        )
    }
    pub fn check(&mut self) -> io::Result<()> {
        let file = self.file.as_ref().ok_or(io::ErrorKind::NotFound)?;
        let current = Self::open(&self.parent, &self.name, FILE_READ_ATTRIBUTES)?;
        if file_identity(file)? != self.identity
            || file_identity(&current)? != self.identity
            || file_link_count(file)? != 1
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let mut tag = FILE_ATTRIBUTE_TAG_INFO::default();
        // SAFETY: live no-follow attributes-only handle and exact writable SDK structure.
        if unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle() as HANDLE,
                FileAttributeTagInfo,
                (&raw mut tag).cast(),
                mem::size_of_val(&tag) as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        if tag.ReparseTag != IO_REPARSE_TAG_AF_UNIX
            || tag.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT == 0
            || tag.FileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    }
    pub fn cleanup(mut self) -> io::Result<()> {
        let result = self.remove();
        if result.is_err() {
            // Preserve the explicit cleanup failure; Drop must not replay it.
            drop(self.file.take());
        }
        result
    }
    fn remove(&mut self) -> io::Result<()> {
        self.check()?;
        remove_private_staging_file(self.file.as_ref().unwrap())?;
        drop(self.file.take());
        Ok(())
    }
}
impl Drop for AfUnixFixture {
    fn drop(&mut self) {
        if self.file.is_some() {
            let _ = self.remove();
        }
    }
}
