//! Safe ownership around Win32 object security and local named-pipe operations.

#![deny(unsafe_op_in_unsafe_fn)]

#[cfg(all(feature = "host-service", any(windows, test)))]
pub mod host_publisher;
#[cfg(all(windows, feature = "host-service"))]
pub mod host_service;
#[cfg(all(feature = "independent-start", any(windows, test)))]
pub mod independent_start;
#[cfg(windows)]
pub mod named_pipe;

/// Whether this process has an associated console window (including a hidden
/// pseudoconsole window). This does not describe the validity of stdio handles.
#[cfg(windows)]
pub fn has_console_window() -> bool {
    // SAFETY: this process-local query takes no arguments or ownership.
    !unsafe { windows_sys::Win32::System::Console::GetConsoleWindow() }.is_null()
}

#[cfg(windows)]
mod imp {
    #[cfg(feature = "test-support")]
    pub(super) mod af_unix_test_fixture;
    pub(super) mod retained_link;

    use std::{
        fs::{File, OpenOptions},
        io, mem,
        os::windows::{
            ffi::{OsStrExt, OsStringExt},
            fs::OpenOptionsExt,
            io::{AsRawHandle, FromRawHandle, OwnedHandle},
        },
        path::{Path, PathBuf},
        ptr,
    };

    use windows_sys::Wdk::{
        Foundation::OBJECT_ATTRIBUTES,
        Storage::FileSystem::{
            FileRenameInformation, FileStreamInformation, NtCreateFile, NtQueryEaFile,
            NtQueryInformationFile, NtSetInformationFile, FILE_CREATE, FILE_DIRECTORY_FILE,
            FILE_FULL_EA_INFORMATION, FILE_NON_DIRECTORY_FILE, FILE_OPEN, FILE_OPEN_REPARSE_POINT,
            FILE_RENAME_INFORMATION, FILE_STREAM_INFORMATION, FILE_SYNCHRONOUS_IO_NONALERT,
        },
    };
    use windows_sys::Win32::{
        Foundation::{
            CloseHandle, GetLastError, LocalFree, RtlNtStatusToDosError, SetHandleInformation,
            SetLastError, ERROR_INVALID_PARAMETER, ERROR_NOT_ALL_ASSIGNED, ERROR_NOT_SUPPORTED,
            ERROR_NO_TOKEN, ERROR_SUCCESS, GENERIC_ALL, GENERIC_READ, HANDLE, HANDLE_FLAG_INHERIT,
            INVALID_HANDLE_VALUE, OBJ_CASE_INSENSITIVE, STATUS_BUFFER_OVERFLOW,
            STATUS_BUFFER_TOO_SMALL, STATUS_INFO_LENGTH_MISMATCH, STATUS_NO_EAS_ON_FILE,
            STATUS_NO_MORE_EAS, STATUS_SUCCESS, UNICODE_STRING,
        },
        Security::{
            AclSizeInformation, AddAccessAllowedAceEx, AdjustTokenPrivileges,
            Authorization::{ConvertStringSidToSidW, GetSecurityInfo, SE_FILE_OBJECT},
            CreateWellKnownSid, DuplicateTokenEx, EqualSid, GetAce, GetAclInformation,
            GetKernelObjectSecurity, GetLengthSid, GetSecurityDescriptorControl,
            GetSecurityDescriptorDacl, GetSecurityDescriptorOwner, GetTokenInformation,
            InitializeAcl, InitializeSecurityDescriptor, SecurityImpersonation,
            SetKernelObjectSecurity, SetSecurityDescriptorControl, SetSecurityDescriptorDacl,
            SetSecurityDescriptorOwner, SetTokenInformation, TokenDefaultDacl, TokenImpersonation,
            TokenUser, WinBuiltinAdministratorsSid, WinLocalSystemSid, ACCESS_ALLOWED_ACE,
            ACE_HEADER, ACL, ACL_REVISION, ACL_SIZE_INFORMATION, ATTRIBUTE_SECURITY_INFORMATION,
            DACL_SECURITY_INFORMATION, GROUP_SECURITY_INFORMATION, INHERIT_ONLY_ACE,
            LABEL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION,
            PROTECTED_DACL_SECURITY_INFORMATION, SACL_SECURITY_INFORMATION,
            SCOPE_SECURITY_INFORMATION, SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR,
            SE_DACL_PROTECTED, SE_PRIVILEGE_ENABLED, SE_SECURITY_NAME, TOKEN_ADJUST_DEFAULT,
            TOKEN_ADJUST_PRIVILEGES, TOKEN_DEFAULT_DACL, TOKEN_DUPLICATE, TOKEN_IMPERSONATE,
            TOKEN_PRIVILEGES, TOKEN_QUERY, TOKEN_USER,
        },
        Storage::FileSystem::{
            FileBasicInfo, FileDispositionInfo, GetDriveTypeW, GetFileInformationByHandle,
            GetFileInformationByHandleEx, GetFinalPathNameByHandleW, SetFileInformationByHandle,
            BY_HANDLE_FILE_INFORMATION, DELETE, FILE_ALL_ACCESS, FILE_ATTRIBUTE_DIRECTORY,
            FILE_ATTRIBUTE_ENCRYPTED, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_REPARSE_POINT,
            FILE_BASIC_INFO, FILE_DELETE_CHILD, FILE_DISPOSITION_INFO, FILE_FLAG_BACKUP_SEMANTICS,
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, FILE_READ_EA, FILE_SHARE_DELETE,
            FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_WRITE_ATTRIBUTES, READ_CONTROL, SYNCHRONIZE,
            WRITE_DAC, WRITE_OWNER,
        },
        System::{
            Console::{
                GetStdHandle, STD_ERROR_HANDLE, STD_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
            },
            SystemServices::ACCESS_SYSTEM_SECURITY,
            Threading::{
                GetCurrentProcess, GetCurrentThread, OpenProcess, OpenProcessToken,
                OpenThreadToken, SetThreadToken, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
    };

    #[cfg(test)]
    type PrivateVerificationHook = Box<dyn FnOnce(&File)>;

    #[cfg(test)]
    thread_local! {
        static BEFORE_PRIVATE_OBJECT_VERIFICATION: std::cell::RefCell<Option<PrivateVerificationHook>> =
            const { std::cell::RefCell::new(None) };
    }

    fn before_private_object_verification(_file: &File) {
        #[cfg(test)]
        BEFORE_PRIVATE_OBJECT_VERIFICATION.with(|slot| {
            if let Some(hook) = slot.borrow_mut().take() {
                hook(_file);
            }
        });
    }

    /// Restores the process token's original default DACL and closes the token.
    pub struct DefaultDaclGuard {
        token: HANDLE,
        original: Vec<usize>,
        restored: bool,
    }

    /// Restores the saving thread's prior impersonation token.
    pub struct SecurityPrivilegeGuard {
        _token: OwnedHandle,
        previous: Option<OwnedHandle>,
    }

    impl Drop for SecurityPrivilegeGuard {
        fn drop(&mut self) {
            let previous = self
                .previous
                .as_ref()
                .map_or(ptr::null_mut(), |token| token.as_raw_handle());
            if unsafe { SetThreadToken(ptr::null(), previous) } == 0 {
                let restore_error = io::Error::last_os_error();
                let removed = unsafe { SetThreadToken(ptr::null(), ptr::null_mut()) } != 0;
                tracing::error!(
                    error = %restore_error,
                    privileged_token_removed = removed,
                    "the saving thread's prior Windows security token could not be restored; aborting before privileged execution can continue"
                );
                std::process::abort();
            }
        }
    }

    /// Enables the audit-policy privilege needed to capture and reproduce a
    /// file's SACL on a saving-thread impersonation token. Existing-file
    /// replacement is refused when the process token does not hold it.
    pub fn enable_security_privilege() -> io::Result<SecurityPrivilegeGuard> {
        let mut process_token = ptr::null_mut();
        if unsafe {
            OpenProcessToken(
                GetCurrentProcess(),
                TOKEN_QUERY | TOKEN_DUPLICATE,
                &raw mut process_token,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let process_token = unsafe { OwnedHandle::from_raw_handle(process_token) };
        let mut token = ptr::null_mut();
        if unsafe {
            DuplicateTokenEx(
                process_token.as_raw_handle(),
                TOKEN_QUERY | TOKEN_ADJUST_PRIVILEGES | TOKEN_IMPERSONATE,
                ptr::null(),
                SecurityImpersonation,
                TokenImpersonation,
                &raw mut token,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        (|| {
            let mut luid = windows_sys::Win32::Foundation::LUID::default();
            if unsafe {
                windows_sys::Win32::Security::LookupPrivilegeValueW(
                    ptr::null(),
                    SE_SECURITY_NAME,
                    &raw mut luid,
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            let requested = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                Privileges: [windows_sys::Win32::Security::LUID_AND_ATTRIBUTES {
                    Luid: luid,
                    Attributes: SE_PRIVILEGE_ENABLED,
                }],
            };
            unsafe { SetLastError(ERROR_SUCCESS) };
            if unsafe {
                AdjustTokenPrivileges(
                    token.as_raw_handle(),
                    0,
                    &raw const requested,
                    0,
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            if unsafe { GetLastError() } == ERROR_NOT_ALL_ASSIGNED {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "SeSecurityPrivilege is unavailable",
                ));
            }
            let mut previous = ptr::null_mut();
            let previous = if unsafe {
                OpenThreadToken(
                    GetCurrentThread(),
                    TOKEN_QUERY | TOKEN_IMPERSONATE,
                    1,
                    &raw mut previous,
                )
            } != 0
            {
                Some(unsafe { OwnedHandle::from_raw_handle(previous) })
            } else {
                let error = io::Error::last_os_error();
                if error.raw_os_error() != Some(ERROR_NO_TOKEN as i32) {
                    return Err(error);
                }
                None
            };
            if unsafe { SetThreadToken(ptr::null(), token.as_raw_handle()) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(SecurityPrivilegeGuard {
                _token: token,
                previous,
            })
        })()
    }

    /// Access-control and attribute metadata that replacement must preserve.
    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct SecurityMetadata {
        descriptor: Vec<u8>,
        audit_sacl: Option<Vec<u8>>,
        mandatory_label: Vec<u8>,
        resource_attributes: Vec<u8>,
        scoped_policy: Vec<u8>,
        attributes: u32,
        unsupported_integrity_attributes: u32,
        encrypted: bool,
        has_named_streams: bool,
        has_extended_attributes: bool,
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct StagingParentSecurity {
        descriptor: Vec<u8>,
    }

    const FILE_ATTRIBUTE_VALID_SET_FLAGS: u32 = 0x0000_31A7;
    const FILE_ATTRIBUTE_INTEGRITY_STREAM_FLAG: u32 = 0x0000_8000;
    const FILE_ATTRIBUTE_NO_SCRUB_DATA_FLAG: u32 = 0x0002_0000;
    const UNSUPPORTED_INTEGRITY_ATTRIBUTES: u32 =
        FILE_ATTRIBUTE_INTEGRITY_STREAM_FLAG | FILE_ATTRIBUTE_NO_SCRUB_DATA_FLAG;
    type ExtendedAttributeProbe = [u32; 4];
    const _: () = {
        assert!(
            mem::size_of::<ExtendedAttributeProbe>() >= mem::size_of::<FILE_FULL_EA_INFORMATION>()
        );
        assert!(
            mem::align_of::<ExtendedAttributeProbe>()
                >= mem::align_of::<FILE_FULL_EA_INFORMATION>()
        );
    };

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub enum UnsupportedSecurityMetadata {
        EfsEncryption,
        NamedStreams,
        IntegrityPolicy,
        ExtendedAttributes,
    }

    fn settable_file_attributes(attributes: u32) -> u32 {
        attributes & FILE_ATTRIBUTE_VALID_SET_FLAGS
    }

    fn unsupported_integrity_attributes(attributes: u32) -> u32 {
        attributes & UNSUPPORTED_INTEGRITY_ATTRIBUTES
    }

    fn file_is_encrypted(attributes: u32) -> bool {
        attributes & FILE_ATTRIBUTE_ENCRYPTED != 0
    }

    impl SecurityMetadata {
        /// EFS encryption cannot be reproduced with `FILE_BASIC_INFO`.
        pub const fn is_encrypted(&self) -> bool {
            self.encrypted
        }

        /// Named streams, including Mark-of-the-Web, require exact copying.
        pub const fn has_named_streams(&self) -> bool {
            self.has_named_streams
        }

        /// Integrity-stream and no-scrub policy need dedicated filesystem
        /// controls; basic attributes cannot reproduce them exactly.
        pub const fn has_unsupported_integrity_attributes(&self) -> bool {
            self.unsupported_integrity_attributes != 0
        }

        pub const fn unsupported_reason(&self) -> Option<UnsupportedSecurityMetadata> {
            if self.encrypted {
                Some(UnsupportedSecurityMetadata::EfsEncryption)
            } else if self.has_named_streams {
                Some(UnsupportedSecurityMetadata::NamedStreams)
            } else if self.unsupported_integrity_attributes != 0 {
                Some(UnsupportedSecurityMetadata::IntegrityPolicy)
            } else if self.has_extended_attributes {
                Some(UnsupportedSecurityMetadata::ExtendedAttributes)
            } else {
                None
            }
        }
    }

    fn file_has_extended_attributes(file: &File) -> io::Result<bool> {
        let mut status = windows_sys::Win32::System::IO::IO_STATUS_BLOCK::default();
        let mut probe = ExtendedAttributeProbe::default();
        let result = unsafe {
            NtQueryEaFile(
                file.as_raw_handle() as HANDLE,
                &raw mut status,
                probe.as_mut_ptr().cast(),
                mem::size_of_val(&probe) as u32,
                false,
                ptr::null(),
                0,
                ptr::null(),
                true,
            )
        };
        match extended_attribute_query_result(result, status.Information) {
            Ok(has_attributes) => Ok(has_attributes),
            Err(status) => Err(io::Error::from_raw_os_error(unsafe {
                RtlNtStatusToDosError(status) as i32
            })),
        }
    }

    fn extended_attribute_query_result(status: i32, returned: usize) -> Result<bool, i32> {
        match status {
            STATUS_NO_EAS_ON_FILE | STATUS_NO_MORE_EAS => Ok(false),
            STATUS_SUCCESS => Ok(returned != 0),
            STATUS_BUFFER_OVERFLOW | STATUS_BUFFER_TOO_SMALL => Ok(true),
            _ => Err(status),
        }
    }

    fn file_has_named_streams(file: &File) -> io::Result<bool> {
        const INITIAL_BUFFER_SIZE: usize = 4 * 1024;
        const MAX_BUFFER_SIZE: usize = 8 * 1024 * 1024;
        let mut buffer_size = INITIAL_BUFFER_SIZE;
        loop {
            let mut storage = vec![0usize; buffer_size.div_ceil(mem::size_of::<usize>())];
            let mut status = windows_sys::Win32::System::IO::IO_STATUS_BLOCK::default();
            let result = unsafe {
                NtQueryInformationFile(
                    file.as_raw_handle() as HANDLE,
                    &raw mut status,
                    storage.as_mut_ptr().cast(),
                    buffer_size as u32,
                    FileStreamInformation,
                )
            };
            if matches!(
                result,
                STATUS_BUFFER_OVERFLOW | STATUS_BUFFER_TOO_SMALL | STATUS_INFO_LENGTH_MISMATCH
            ) {
                if buffer_size >= MAX_BUFFER_SIZE {
                    return Err(io::Error::from(io::ErrorKind::InvalidData));
                }
                buffer_size = (buffer_size * 2).min(MAX_BUFFER_SIZE);
                continue;
            }
            if result != STATUS_SUCCESS {
                return Err(io::Error::from_raw_os_error(unsafe {
                    RtlNtStatusToDosError(result) as i32
                }));
            }
            let returned = status.Information;
            if returned > buffer_size {
                return Err(io::Error::from(io::ErrorKind::InvalidData));
            }
            return stream_buffer_has_named_streams(&storage, returned);
        }
    }

    fn stream_buffer_has_named_streams(storage: &[usize], returned: usize) -> io::Result<bool> {
        const DEFAULT_DATA_STREAM: [u16; 7] = [
            b':' as u16,
            b':' as u16,
            b'$' as u16,
            b'D' as u16,
            b'A' as u16,
            b'T' as u16,
            b'A' as u16,
        ];
        let header = mem::offset_of!(FILE_STREAM_INFORMATION, StreamName);
        if returned == 0 {
            return Ok(false);
        }
        let mut offset = 0usize;
        loop {
            if returned.saturating_sub(offset) < header {
                return Err(io::Error::from(io::ErrorKind::InvalidData));
            }
            let entry = unsafe {
                &*storage
                    .as_ptr()
                    .cast::<u8>()
                    .add(offset)
                    .cast::<FILE_STREAM_INFORMATION>()
            };
            let name_bytes = entry.StreamNameLength as usize;
            if !name_bytes.is_multiple_of(mem::size_of::<u16>())
                || name_bytes > returned.saturating_sub(offset + header)
            {
                return Err(io::Error::from(io::ErrorKind::InvalidData));
            }
            let name = unsafe {
                std::slice::from_raw_parts(
                    ptr::addr_of!(entry.StreamName).cast::<u16>(),
                    name_bytes / mem::size_of::<u16>(),
                )
            };
            if name != DEFAULT_DATA_STREAM {
                return Ok(true);
            }
            let next = entry.NextEntryOffset as usize;
            if next == 0 {
                return Ok(false);
            }
            if next < header || next > returned.saturating_sub(offset) {
                return Err(io::Error::from(io::ErrorKind::InvalidData));
            }
            offset += next;
        }
    }

    fn security_descriptor(file: &File, information: u32) -> io::Result<Vec<u8>> {
        const MAX_DESCRIPTOR_SIZE: u32 = 8 * 1024 * 1024;

        let handle = file.as_raw_handle() as HANDLE;
        let mut required = 0;
        let _ = unsafe {
            GetKernelObjectSecurity(handle, information, ptr::null_mut(), 0, &raw mut required)
        };
        if required == 0 || required > MAX_DESCRIPTOR_SIZE {
            return Err(if required == 0 {
                io::Error::last_os_error()
            } else {
                io::Error::from(io::ErrorKind::InvalidData)
            });
        }

        let mut descriptor = vec![0u8; required as usize];
        if unsafe {
            GetKernelObjectSecurity(
                handle,
                information,
                descriptor.as_mut_ptr().cast(),
                required,
                &raw mut required,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        descriptor.truncate(required as usize);
        Ok(descriptor)
    }

    fn well_known_sid(kind: i32) -> io::Result<Vec<u8>> {
        const SECURITY_MAX_SID_SIZE: usize = 68;
        let mut sid = vec![0u8; SECURITY_MAX_SID_SIZE];
        let mut length = sid.len() as u32;
        if unsafe {
            CreateWellKnownSid(
                kind,
                ptr::null_mut(),
                sid.as_mut_ptr().cast(),
                &raw mut length,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        sid.truncate(length as usize);
        Ok(sid)
    }

    fn trusted_installer_sid() -> io::Result<Vec<u8>> {
        let name: Vec<u16> = "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464"
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let mut sid = ptr::null_mut();
        if unsafe { ConvertStringSidToSidW(name.as_ptr(), &raw mut sid) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let length = unsafe { GetLengthSid(sid) } as usize;
        let bytes = unsafe { std::slice::from_raw_parts(sid.cast::<u8>(), length) }.to_vec();
        unsafe { LocalFree(sid) };
        Ok(bytes)
    }

    fn trusted_parent_sid(
        sid: *mut core::ffi::c_void,
        user: *mut core::ffi::c_void,
        system: &[u8],
        administrators: &[u8],
        servicing: Option<&[u8]>,
    ) -> bool {
        (unsafe { EqualSid(sid, user) }) != 0
            || (unsafe { EqualSid(sid, system.as_ptr().cast_mut().cast()) }) != 0
            || (unsafe { EqualSid(sid, administrators.as_ptr().cast_mut().cast()) }) != 0
            || servicing.is_some_and(|servicing| {
                (unsafe { EqualSid(sid, servicing.as_ptr().cast_mut().cast()) }) != 0
            })
    }

    fn staging_parent_security(
        directory: &File,
        servicing: Option<&[u8]>,
    ) -> io::Result<Option<StagingParentSecurity>> {
        const ACCESS_ALLOWED_OBJECT_ACE_TYPE: u8 = 5;
        const ACCESS_ALLOWED_CALLBACK_ACE_TYPE: u8 = 9;
        const ACCESS_ALLOWED_CALLBACK_OBJECT_ACE_TYPE: u8 = 11;
        const DANGEROUS: u32 = FILE_DELETE_CHILD | WRITE_DAC | WRITE_OWNER | GENERIC_ALL;
        // Unlike a locked document-save parent, an absolute-path ancestor must
        // not let another user rename/delete the directory itself.
        let dangerous = DANGEROUS | if servicing.is_some() { DELETE } else { 0 };

        let mut token = ptr::null_mut();
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let user = token_information(token.as_raw_handle(), TokenUser)?;
        let user = unsafe { &*user.as_ptr().cast::<TOKEN_USER>() };
        let system = well_known_sid(WinLocalSystemSid)?;
        let administrators = well_known_sid(WinBuiltinAdministratorsSid)?;

        let descriptor = security_descriptor(
            directory,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
        )?;
        let mut owner = ptr::null_mut();
        let mut owner_defaulted = 0;
        if unsafe {
            GetSecurityDescriptorOwner(
                descriptor.as_ptr().cast_mut().cast(),
                &raw mut owner,
                &raw mut owner_defaulted,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut dacl = ptr::null_mut();
        let mut dacl_present = 0;
        let mut dacl_defaulted = 0;
        if unsafe {
            GetSecurityDescriptorDacl(
                descriptor.as_ptr().cast_mut().cast(),
                &raw mut dacl_present,
                &raw mut dacl,
                &raw mut dacl_defaulted,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }

        if owner.is_null()
            || dacl_present == 0
            || dacl.is_null()
            || !trusted_parent_sid(owner, user.User.Sid, &system, &administrators, servicing)
        {
            return Ok(None);
        }
        let mut information = ACL_SIZE_INFORMATION::default();
        if unsafe {
            GetAclInformation(
                dacl,
                (&raw mut information).cast(),
                mem::size_of::<ACL_SIZE_INFORMATION>() as u32,
                AclSizeInformation,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        for index in 0..information.AceCount {
            let mut ace = ptr::null_mut();
            if unsafe { GetAce(dacl, index, &raw mut ace) } == 0 {
                return Err(io::Error::last_os_error());
            }
            let header = unsafe { &*ace.cast::<ACE_HEADER>() };
            if header.AceFlags & INHERIT_ONLY_ACE as u8 != 0
                || ![
                    0,
                    ACCESS_ALLOWED_OBJECT_ACE_TYPE,
                    ACCESS_ALLOWED_CALLBACK_ACE_TYPE,
                    ACCESS_ALLOWED_CALLBACK_OBJECT_ACE_TYPE,
                ]
                .contains(&header.AceType)
                || usize::from(header.AceSize)
                    < mem::size_of::<ACE_HEADER>() + mem::size_of::<u32>()
            {
                continue;
            }
            let mask = unsafe {
                *ace.cast::<u8>()
                    .add(mem::size_of::<ACE_HEADER>())
                    .cast::<u32>()
            };
            if mask & dangerous == 0 {
                continue;
            }
            if header.AceType != 0
                || usize::from(header.AceSize) < mem::size_of::<ACCESS_ALLOWED_ACE>()
            {
                return Ok(None);
            }
            let allowed = unsafe { &*ace.cast::<ACCESS_ALLOWED_ACE>() };
            if !trusted_parent_sid(
                (&raw const allowed.SidStart).cast_mut().cast(),
                user.User.Sid,
                &system,
                &administrators,
                servicing,
            ) {
                return Ok(None);
            }
        }

        Ok(Some(StagingParentSecurity { descriptor }))
    }

    /// Returns the coherent owner/DACL snapshot when the parent is trusted,
    /// or `None` when its current access policy permits untrusted mutation.
    pub fn secure_staging_parent(directory: &File) -> io::Result<Option<StagingParentSecurity>> {
        staging_parent_security(directory, None)
    }

    /// Validates private-storage ancestors, including Windows servicing-owned
    /// system directories. The final private object must still be user-only.
    pub fn trusted_private_storage_ancestor(directory: &File) -> io::Result<()> {
        let servicing = trusted_installer_sid()?;
        staging_parent_security(directory, Some(&servicing))?
            .map(|_| ())
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "private storage ancestor policy refused",
                )
            })
    }

    /// Validates that an inherited legacy lock cannot be deleted or have its
    /// access policy changed by an untrusted account.
    pub fn trusted_legacy_lock_file(file: &File) -> io::Result<()> {
        if !file.metadata()?.is_file() {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        let servicing = trusted_installer_sid()?;
        staging_parent_security(file, Some(&servicing))?
            .map(|_| ())
            .ok_or_else(|| io::Error::from(io::ErrorKind::PermissionDenied))
    }

    pub fn staging_parent_matches(
        directory: &File,
        expected: &StagingParentSecurity,
    ) -> io::Result<bool> {
        Ok(secure_staging_parent(directory)?
            .as_ref()
            .is_some_and(|current| current == expected))
    }

    /// Snapshots access-control metadata and file attributes through an open handle.
    pub fn security_metadata(file: &File) -> io::Result<SecurityMetadata> {
        let descriptor = security_descriptor(
            file,
            OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
        )?;
        let audit_sacl = match security_descriptor(file, SACL_SECURITY_INFORMATION) {
            Ok(descriptor) => Some(descriptor),
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => None,
            Err(error) => return Err(error),
        };
        let mandatory_label = security_descriptor(file, LABEL_SECURITY_INFORMATION)?;
        let resource_attributes = security_descriptor(file, ATTRIBUTE_SECURITY_INFORMATION)?;
        let scoped_policy = security_descriptor(file, SCOPE_SECURITY_INFORMATION)?;

        let handle = file.as_raw_handle() as HANDLE;
        let mut information = BY_HANDLE_FILE_INFORMATION::default();
        if unsafe { GetFileInformationByHandle(handle, &raw mut information) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(SecurityMetadata {
            descriptor,
            audit_sacl,
            mandatory_label,
            resource_attributes,
            scoped_policy,
            attributes: settable_file_attributes(information.dwFileAttributes),
            unsupported_integrity_attributes: unsupported_integrity_attributes(
                information.dwFileAttributes,
            ),
            encrypted: file_is_encrypted(information.dwFileAttributes),
            has_named_streams: file_has_named_streams(file)?,
            has_extended_attributes: file_has_extended_attributes(file)?,
        })
    }

    /// Reports whether a handle still has the captured security metadata.
    pub fn security_metadata_matches(file: &File, expected: &SecurityMetadata) -> io::Result<bool> {
        let current = security_metadata(file)?;
        Ok(security_metadata_mismatch(&current, expected)?.is_none())
    }

    fn normalize_captured_descriptor(
        descriptor: &[u8],
        completed_inheritance: u16,
    ) -> io::Result<Vec<u8>> {
        use windows_sys::Win32::Security::{SECURITY_DESCRIPTOR_RELATIVE, SE_SELF_RELATIVE};
        if descriptor.len() < mem::size_of::<SECURITY_DESCRIPTOR_RELATIVE>() {
            return Err(io::Error::from(io::ErrorKind::InvalidData));
        }
        let mut control = 0;
        let mut revision = 0;
        if unsafe {
            GetSecurityDescriptorControl(
                descriptor.as_ptr().cast_mut().cast(),
                &raw mut control,
                &raw mut revision,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        if revision != 1 || control & SE_SELF_RELATIVE == 0 {
            return Err(io::Error::from(io::ErrorKind::InvalidData));
        }
        let mut normalized = descriptor.to_vec();
        // Windows drops the observed completion marker when copying otherwise identical ACL bytes.
        // Normalize only a comparison copy, never the object's access policy.
        if unsafe {
            SetSecurityDescriptorControl(normalized.as_mut_ptr().cast(), completed_inheritance, 0)
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(normalized)
    }

    fn access_descriptors_match(current: &[u8], expected: &[u8]) -> io::Result<bool> {
        use windows_sys::Win32::Security::SE_DACL_AUTO_INHERITED;
        Ok(
            normalize_captured_descriptor(current, SE_DACL_AUTO_INHERITED)?
                == normalize_captured_descriptor(expected, SE_DACL_AUTO_INHERITED)?,
        )
    }

    fn sacl_descriptors_match(current: &[u8], expected: &[u8]) -> io::Result<bool> {
        use windows_sys::Win32::Security::SE_SACL_AUTO_INHERITED;
        Ok(
            normalize_captured_descriptor(current, SE_SACL_AUTO_INHERITED)?
                == normalize_captured_descriptor(expected, SE_SACL_AUTO_INHERITED)?,
        )
    }

    fn normalize_captured_audit_descriptor(descriptor: &[u8]) -> io::Result<Vec<u8>> {
        use windows_sys::Win32::Security::{
            SECURITY_DESCRIPTOR_RELATIVE, SE_SACL_AUTO_INHERITED, SE_SACL_PRESENT,
        };
        let mut normalized = normalize_captured_descriptor(descriptor, SE_SACL_AUTO_INHERITED)?;
        let header_size = mem::size_of::<SECURITY_DESCRIPTOR_RELATIVE>();
        let sacl_offset = mem::offset_of!(SECURITY_DESCRIPTOR_RELATIVE, Sacl);
        let owner_offset = mem::offset_of!(SECURITY_DESCRIPTOR_RELATIVE, Owner);
        let dacl_offset = mem::offset_of!(SECURITY_DESCRIPTOR_RELATIVE, Dacl);
        let control = u16::from_le_bytes([normalized[2], normalized[3]]);
        const EMPTY_AUDIT_ACL: [u8; 8] = [ACL_REVISION as u8, 0, 8, 0, 0, 0, 0, 0];
        if normalized.len() == header_size + EMPTY_AUDIT_ACL.len()
            && control & SE_SACL_PRESENT != 0
            && normalized[owner_offset..sacl_offset]
                .iter()
                .all(|byte| *byte == 0)
            && normalized[dacl_offset..header_size]
                .iter()
                .all(|byte| *byte == 0)
            && normalized[sacl_offset..sacl_offset + 4] == (header_size as u32).to_le_bytes()
            && normalized[header_size..] == EMPTY_AUDIT_ACL
        {
            // A null SACL and this canonical empty audit ACL both specify no auditing.
            // This equivalence never applies to a DACL or another SACL-family selector.
            normalized[sacl_offset..sacl_offset + 4].fill(0);
            normalized.truncate(header_size);
        }
        Ok(normalized)
    }

    fn audit_descriptors_match(current: &[u8], expected: &[u8]) -> io::Result<bool> {
        Ok(normalize_captured_audit_descriptor(current)?
            == normalize_captured_audit_descriptor(expected)?)
    }

    fn queried_descriptors_match(
        current: &[u8],
        expected: &[u8],
        information: u32,
    ) -> io::Result<bool> {
        match information {
            SACL_SECURITY_INFORMATION => audit_descriptors_match(current, expected),
            LABEL_SECURITY_INFORMATION
            | ATTRIBUTE_SECURITY_INFORMATION
            | SCOPE_SECURITY_INFORMATION => sacl_descriptors_match(current, expected),
            _ => Ok(current == expected),
        }
    }

    fn audit_sacls_match(current: Option<&[u8]>, expected: Option<&[u8]>) -> io::Result<bool> {
        match (current, expected) {
            (Some(current), Some(expected)) => audit_descriptors_match(current, expected),
            (None, None) => Ok(true),
            _ => Ok(false),
        }
    }

    fn descriptor_difference_summary(current: &[u8], expected: &[u8]) -> io::Result<String> {
        use windows_sys::Win32::Security::SECURITY_DESCRIPTOR_RELATIVE;
        if current.len() < mem::size_of::<SECURITY_DESCRIPTOR_RELATIVE>()
            || expected.len() < mem::size_of::<SECURITY_DESCRIPTOR_RELATIVE>()
        {
            return Err(io::Error::from(io::ErrorKind::InvalidData));
        }
        let current_control = u16::from_le_bytes([current[2], current[3]]);
        let expected_control = u16::from_le_bytes([expected[2], expected[3]]);
        let differing_indices: Vec<_> = current
            .iter()
            .zip(expected)
            .enumerate()
            .filter(|(_, (left, right))| left != right)
            .map(|(index, _)| index)
            .take(8)
            .collect();
        Ok(format!(
            "source_bytes={} copied_bytes={} control_xor={:#06x} first_differing_indices={differing_indices:?}",
            expected.len(),
            current.len(),
            current_control ^ expected_control
        ))
    }

    const ACCESS_INFORMATION: u32 =
        OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;

    fn apply_owner_group_dacl(file: &File, descriptor: &[u8]) -> io::Result<()> {
        if unsafe {
            SetKernelObjectSecurity(
                file.as_raw_handle() as HANDLE,
                ACCESS_INFORMATION,
                descriptor.as_ptr().cast_mut().cast(),
            )
        } == 0
        {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    fn security_metadata_mismatch(
        current: &SecurityMetadata,
        expected: &SecurityMetadata,
    ) -> io::Result<Option<&'static str>> {
        Ok(
            if !access_descriptors_match(&current.descriptor, &expected.descriptor)? {
                Some("owner, group, or DACL")
            } else if !audit_sacls_match(
                current.audit_sacl.as_deref(),
                expected.audit_sacl.as_deref(),
            )? {
                Some("audit SACL")
            } else if !sacl_descriptors_match(&current.mandatory_label, &expected.mandatory_label)?
            {
                Some("mandatory label")
            } else if !queried_descriptors_match(
                &current.resource_attributes,
                &expected.resource_attributes,
                ATTRIBUTE_SECURITY_INFORMATION,
            )? {
                Some("resource attributes")
            } else if !queried_descriptors_match(
                &current.scoped_policy,
                &expected.scoped_policy,
                SCOPE_SECURITY_INFORMATION,
            )? {
                Some("central access policy")
            } else if current.attributes != expected.attributes {
                Some("file attributes")
            } else if current.unsupported_integrity_attributes
                != expected.unsupported_integrity_attributes
            {
                Some("integrity attributes")
            } else if current.encrypted != expected.encrypted {
                Some("EFS encryption state")
            } else if current.has_named_streams != expected.has_named_streams {
                Some("named streams")
            } else if current.has_extended_attributes != expected.has_extended_attributes {
                Some("extended attributes")
            } else {
                None
            },
        )
    }

    fn apply_security_descriptor_if_changed(
        file: &File,
        information: u32,
        expected: &[u8],
    ) -> io::Result<()> {
        if queried_descriptors_match(
            &security_descriptor(file, information)?,
            expected,
            information,
        )? {
            return Ok(());
        }
        if information == SCOPE_SECURITY_INFORMATION {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "the file's central access policy cannot be reproduced safely",
            ));
        }
        if unsafe {
            SetKernelObjectSecurity(
                file.as_raw_handle() as HANDLE,
                information,
                expected.as_ptr().cast_mut().cast(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let current = security_descriptor(file, information)?;
        if queried_descriptors_match(&current, expected, information)? {
            Ok(())
        } else {
            Err(io::Error::other(format!(
                "prepared Windows access-control metadata ({information:#x}) did not match its source; {}",
                descriptor_difference_summary(&current, expected)?
            )))
        }
    }

    /// Applies captured access-control metadata and file attributes to a
    /// prepared replacement before it can become visible.
    pub fn apply_security_metadata(file: &File, metadata: &SecurityMetadata) -> io::Result<()> {
        if let Some(reason) = metadata.unsupported_reason() {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                match reason {
                    UnsupportedSecurityMetadata::EfsEncryption => {
                        "NTFS EFS encryption cannot be preserved through basic file metadata"
                    }
                    UnsupportedSecurityMetadata::NamedStreams => {
                        "NTFS alternate data streams cannot be preserved through basic file metadata"
                    }
                    UnsupportedSecurityMetadata::IntegrityPolicy => {
                        "filesystem integrity or scrub attributes cannot be preserved through basic file metadata"
                    }
                    UnsupportedSecurityMetadata::ExtendedAttributes => {
                        "NTFS extended attributes cannot be preserved through basic file metadata"
                    }
                },
            ));
        }
        let audit_sacl = metadata.audit_sacl.as_ref().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::PermissionDenied,
                "the file's audit SACL was not captured",
            )
        })?;
        let handle = file.as_raw_handle() as HANDLE;
        apply_owner_group_dacl(file, &metadata.descriptor)?;
        apply_security_descriptor_if_changed(file, SACL_SECURITY_INFORMATION, audit_sacl)?;
        apply_security_descriptor_if_changed(
            file,
            LABEL_SECURITY_INFORMATION,
            &metadata.mandatory_label,
        )?;
        apply_security_descriptor_if_changed(
            file,
            ATTRIBUTE_SECURITY_INFORMATION,
            &metadata.resource_attributes,
        )?;
        apply_security_descriptor_if_changed(
            file,
            SCOPE_SECURITY_INFORMATION,
            &metadata.scoped_policy,
        )?;
        let basic = FILE_BASIC_INFO {
            FileAttributes: metadata.attributes,
            ..FILE_BASIC_INFO::default()
        };
        if unsafe {
            SetFileInformationByHandle(
                handle,
                FileBasicInfo,
                (&raw const basic).cast(),
                mem::size_of::<FILE_BASIC_INFO>() as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let current = security_metadata(file)?;
        match security_metadata_mismatch(&current, metadata)? {
            None => Ok(()),
            Some(field) => Err(io::Error::other(format!(
                "prepared Windows {field} metadata did not match its source"
            ))),
        }
    }

    /// Replaces an object's DACL with one protected full-access ACE for the
    /// current user and verifies the exact result through the same handle.
    pub fn restrict_to_current_user(file: &File) -> io::Result<()> {
        let mut token = ptr::null_mut();
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let user = token_information(token.as_raw_handle(), TokenUser)?;
        let token_user = unsafe { &*user.as_ptr().cast::<TOKEN_USER>() };
        let sid_length = unsafe { GetLengthSid(token_user.User.Sid) };
        if sid_length == 0 {
            return Err(io::Error::last_os_error());
        }

        let acl_bytes = mem::size_of::<ACL>() + mem::size_of::<ACCESS_ALLOWED_ACE>()
            - mem::size_of::<u32>()
            + sid_length as usize;
        let mut acl_storage = vec![0usize; acl_bytes.div_ceil(mem::size_of::<usize>())];
        let acl = acl_storage.as_mut_ptr().cast::<ACL>();
        if unsafe { InitializeAcl(acl, acl_bytes as u32, ACL_REVISION) } == 0 {
            return Err(io::Error::last_os_error());
        }
        if unsafe {
            AddAccessAllowedAceEx(acl, ACL_REVISION, 0, FILE_ALL_ACCESS, token_user.User.Sid)
        } == 0
        {
            return Err(io::Error::last_os_error());
        }

        let mut descriptor = SECURITY_DESCRIPTOR::default();
        if unsafe { InitializeSecurityDescriptor((&raw mut descriptor).cast(), 1) } == 0
            || unsafe {
                SetSecurityDescriptorOwner((&raw mut descriptor).cast(), token_user.User.Sid, 0)
            } == 0
            || unsafe { SetSecurityDescriptorDacl((&raw mut descriptor).cast(), 1, acl, 0) } == 0
            || unsafe {
                SetSecurityDescriptorControl(
                    (&raw mut descriptor).cast(),
                    SE_DACL_PROTECTED,
                    SE_DACL_PROTECTED,
                )
            } == 0
        {
            return Err(io::Error::last_os_error());
        }
        if unsafe {
            SetKernelObjectSecurity(
                file.as_raw_handle() as HANDLE,
                OWNER_SECURITY_INFORMATION
                    | DACL_SECURITY_INFORMATION
                    | PROTECTED_DACL_SECURITY_INFORMATION,
                (&raw mut descriptor).cast(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        if current_user_only_security(file, token_user.User.Sid)? {
            Ok(())
        } else {
            Err(io::Error::other(
                "object owner and DACL are not protected current-user-only access",
            ))
        }
    }

    /// Reports whether an exact object is owned by the current user and has a
    /// protected DACL containing only one full-access ACE for that user.
    pub fn is_current_user_only(file: &File) -> io::Result<bool> {
        is_handle_current_user_only(file)
    }

    /// Reports whether an object's owner and every DACL access grant are
    /// limited to the current user, SYSTEM, or local Administrators.
    ///
    /// This intentionally permits a normal inherited AppData DACL for existing
    /// runtime state. New private state still receives a strict protected
    /// current-user-only DACL, while a migrated object may be administered by
    /// the trusted Windows principals without admitting another ordinary user.
    pub fn is_current_user_system_and_administrators_only(file: &File) -> io::Result<bool> {
        const ACCESS_ALLOWED_ACE_TYPE: u8 = 0;
        const ACCESS_ALLOWED_COMPOUND_ACE_TYPE: u8 = 4;
        const ACCESS_ALLOWED_OBJECT_ACE_TYPE: u8 = 5;
        const ACCESS_ALLOWED_CALLBACK_ACE_TYPE: u8 = 9;
        const ACCESS_ALLOWED_CALLBACK_OBJECT_ACE_TYPE: u8 = 11;

        let mut token = ptr::null_mut();
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let user = token_information(token.as_raw_handle(), TokenUser)?;
        let user = unsafe { &*user.as_ptr().cast::<TOKEN_USER>() };
        let system = well_known_sid(WinLocalSystemSid)?;
        let administrators = well_known_sid(WinBuiltinAdministratorsSid)?;

        let mut owner = ptr::null_mut();
        let mut dacl = ptr::null_mut();
        let mut descriptor = ptr::null_mut();
        let status = unsafe {
            GetSecurityInfo(
                file.as_raw_handle(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                &raw mut owner,
                ptr::null_mut(),
                &raw mut dacl,
                ptr::null_mut(),
                &raw mut descriptor,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        let verified = (|| {
            if owner.is_null()
                || dacl.is_null()
                || !trusted_parent_sid(owner, user.User.Sid, &system, &administrators, None)
            {
                return Ok(false);
            }
            let mut information = ACL_SIZE_INFORMATION::default();
            if unsafe {
                GetAclInformation(
                    dacl,
                    (&raw mut information).cast(),
                    mem::size_of::<ACL_SIZE_INFORMATION>() as u32,
                    AclSizeInformation,
                )
            } == 0
            {
                return Ok(false);
            }
            let mut allowed = 0;
            for index in 0..information.AceCount {
                let mut raw_ace = ptr::null_mut();
                if unsafe { GetAce(dacl, index, &raw mut raw_ace) } == 0 {
                    return Ok(false);
                }
                let header = unsafe { &*raw_ace.cast::<ACE_HEADER>() };
                match header.AceType {
                    ACCESS_ALLOWED_ACE_TYPE => {
                        if usize::from(header.AceSize) < mem::size_of::<ACCESS_ALLOWED_ACE>() {
                            return Ok(false);
                        }
                        let ace = unsafe { &*raw_ace.cast::<ACCESS_ALLOWED_ACE>() };
                        if ace.Mask == 0 {
                            continue;
                        }
                        allowed += 1;
                        if !trusted_parent_sid(
                            (&raw const ace.SidStart).cast_mut().cast(),
                            user.User.Sid,
                            &system,
                            &administrators,
                            None,
                        ) {
                            return Ok(false);
                        }
                    }
                    // Complex allow ACEs cannot be classified from the plain
                    // SID prefix without parsing object/condition fields.
                    ACCESS_ALLOWED_COMPOUND_ACE_TYPE
                    | ACCESS_ALLOWED_OBJECT_ACE_TYPE
                    | ACCESS_ALLOWED_CALLBACK_ACE_TYPE
                    | ACCESS_ALLOWED_CALLBACK_OBJECT_ACE_TYPE => return Ok(false),
                    // Deny, audit, alarm and policy ACEs do not grant access.
                    _ => {}
                }
            }
            Ok(allowed > 0)
        })();
        let _ = unsafe { LocalFree(descriptor) };
        verified
    }

    pub(super) fn is_handle_current_user_only(handle: &impl AsRawHandle) -> io::Result<bool> {
        let mut token = ptr::null_mut();
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let user = token_information(token.as_raw_handle(), TokenUser)?;
        let token_user = unsafe { &*user.as_ptr().cast::<TOKEN_USER>() };
        current_user_only_security(handle, token_user.User.Sid)
    }

    /// Resolves an ordinary unelevated account and the OS system directory
    /// without trusting environment variables or invoking helper programs.
    pub fn current_user_service_context() -> io::Result<(String, PathBuf)> {
        use windows_sys::Win32::Security::{
            Authorization::ConvertSidToStringSidW, TokenElevation, WinLocalServiceSid,
            WinNetworkServiceSid, TOKEN_ELEVATION,
        };
        let mut token = ptr::null_mut();
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let elevation = token_information(token.as_raw_handle(), TokenElevation)?;
        let elevation = unsafe { &*elevation.as_ptr().cast::<TOKEN_ELEVATION>() };
        if elevation.TokenIsElevated != 0 {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        let user = token_information(token.as_raw_handle(), TokenUser)?;
        let user = unsafe { &*user.as_ptr().cast::<TOKEN_USER>() };
        for kind in [WinLocalSystemSid, WinLocalServiceSid, WinNetworkServiceSid] {
            let sid = well_known_sid(kind)?;
            if unsafe { EqualSid(user.User.Sid, sid.as_ptr().cast_mut().cast()) } != 0 {
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
        }
        let mut sid = ptr::null_mut();
        if unsafe { ConvertSidToStringSidW(user.User.Sid, &raw mut sid) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let account = (|| {
            // String SIDs have a much smaller documented bound; retain a
            // defensive cap while reading the OS-owned terminated buffer.
            let mut length = 0usize;
            while length < 256 && unsafe { *sid.add(length) } != 0 {
                length += 1;
            }
            if length == 256 {
                return Err(io::Error::from(io::ErrorKind::InvalidData));
            }
            String::from_utf16(unsafe { std::slice::from_raw_parts(sid, length) })
                .map_err(|_| io::Error::from(io::ErrorKind::InvalidData))
        })();
        unsafe { LocalFree(sid.cast()) };
        let account = account?;
        Ok((account, system_directory()?))
    }

    /// Reads the ordinary current account's profile directory and normal PATH.
    /// Only PATH leaves the native environment block; no other values are copied.
    pub fn current_user_profile_and_path() -> io::Result<(PathBuf, Option<std::ffi::OsString>)> {
        use std::os::windows::ffi::OsStringExt;
        use windows_sys::Win32::{
            Security::TOKEN_DUPLICATE,
            System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock},
            UI::Shell::GetUserProfileDirectoryW,
        };
        // Resolving account metadata grants no native service authority; the
        // caller's existing service/controller admission remains responsible.
        let mut token = ptr::null_mut();
        if unsafe {
            OpenProcessToken(
                GetCurrentProcess(),
                TOKEN_QUERY | TOKEN_DUPLICATE,
                &raw mut token,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let mut home = vec![0_u16; 32768];
        let mut size = home.len() as u32;
        if unsafe {
            GetUserProfileDirectoryW(token.as_raw_handle(), home.as_mut_ptr(), &raw mut size)
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let length = home
            .iter()
            .position(|v| *v == 0)
            .ok_or(io::ErrorKind::InvalidData)?;
        let home = PathBuf::from(std::ffi::OsString::from_wide(&home[..length]));
        if !home.is_absolute() || !home.is_dir() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut block = ptr::null_mut();
        if unsafe { CreateEnvironmentBlock(&raw mut block, token.as_raw_handle(), 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let result: io::Result<Option<std::ffi::OsString>> = (|| {
            let start = block.cast::<u16>();
            let mut offset = 0usize;
            // OS-owned environment blocks are double-NUL terminated. Bound the
            // scan and never allocate/copy arbitrary environment entries.
            while offset < 1024 * 1024 {
                if unsafe { *start.add(offset) } == 0 {
                    return Ok(None);
                }
                let first = offset;
                while offset < 1024 * 1024 && unsafe { *start.add(offset) } != 0 {
                    offset += 1;
                }
                if offset == 1024 * 1024 {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                let length = offset - first;
                if length >= 5 {
                    let prefix = unsafe { std::slice::from_raw_parts(start.add(first), 5) };
                    if prefix
                        .iter()
                        .copied()
                        .map(|c| {
                            if c <= 127 {
                                (c as u8).to_ascii_uppercase()
                            } else {
                                0
                            }
                        })
                        .eq(*b"PATH=")
                    {
                        let path =
                            unsafe { std::slice::from_raw_parts(start.add(first + 5), length - 5) };
                        return Ok(Some(std::ffi::OsString::from_wide(path)));
                    }
                }
                offset += 1;
            }
            Err(io::ErrorKind::InvalidData.into())
        })();
        // Always release the complete native block, including failure paths.
        if unsafe { DestroyEnvironmentBlock(block) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((home, result?))
    }

    /// Resolves the OS system directory without trusting environment variables
    /// or authorizing service installation. Service operations must still use
    /// [`current_user_service_context`] to reject elevated/service accounts.
    pub fn system_directory() -> io::Result<PathBuf> {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            #[link_name = "GetSystemDirectoryW"]
            fn get_system_directory_w(buffer: *mut u16, size: u32) -> u32;
        }

        let mut directory = vec![0u16; 32768];
        let length =
            unsafe { get_system_directory_w(directory.as_mut_ptr(), directory.len() as u32) };
        if length == 0 {
            return Err(io::Error::last_os_error());
        }
        if length as usize >= directory.len() {
            return Err(io::Error::from(io::ErrorKind::InvalidData));
        }
        directory.truncate(length as usize);
        let directory = PathBuf::from(std::ffi::OsString::from_wide(&directory));
        if !directory.is_absolute() {
            return Err(io::Error::from(io::ErrorKind::InvalidData));
        }
        Ok(directory)
    }

    fn current_user_only_security(
        handle: &impl AsRawHandle,
        user_sid: *mut core::ffi::c_void,
    ) -> io::Result<bool> {
        const ACCESS_ALLOWED_ACE_TYPE: u8 = 0;
        let mut owner = ptr::null_mut();
        let mut dacl = ptr::null_mut();
        let mut descriptor = ptr::null_mut();
        let status = unsafe {
            GetSecurityInfo(
                handle.as_raw_handle(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                &raw mut owner,
                ptr::null_mut(),
                &raw mut dacl,
                ptr::null_mut(),
                &raw mut descriptor,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        let verified = (|| {
            if owner.is_null() || dacl.is_null() || unsafe { EqualSid(owner, user_sid) } == 0 {
                return false;
            }
            let mut control = 0;
            let mut revision = 0;
            if unsafe {
                GetSecurityDescriptorControl(descriptor, &raw mut control, &raw mut revision)
            } == 0
                || control & SE_DACL_PROTECTED == 0
            {
                return false;
            }
            let mut information = ACL_SIZE_INFORMATION::default();
            if unsafe {
                GetAclInformation(
                    dacl,
                    (&raw mut information).cast(),
                    mem::size_of::<ACL_SIZE_INFORMATION>() as u32,
                    AclSizeInformation,
                )
            } == 0
                || information.AceCount != 1
            {
                return false;
            }
            let mut ace = ptr::null_mut();
            if unsafe { GetAce(dacl, 0, &raw mut ace) } == 0 {
                return false;
            }
            let ace = unsafe { &*ace.cast::<ACCESS_ALLOWED_ACE>() };
            ace.Header.AceType == ACCESS_ALLOWED_ACE_TYPE
                && ace.Mask == FILE_ALL_ACCESS
                && unsafe { EqualSid((&raw const ace.SidStart).cast_mut().cast(), user_sid) } != 0
        })();
        let _ = unsafe { LocalFree(descriptor) };
        Ok(verified)
    }

    impl DefaultDaclGuard {
        /// Restores the token before launching any child process that could
        /// otherwise inherit the temporary current-user-only default DACL.
        pub fn restore(mut self) -> io::Result<()> {
            let result = self.restore_inner();
            self.restored = result.is_ok();
            result
        }

        fn restore_inner(&mut self) -> io::Result<()> {
            set_token_default_dacl(self.token, self.original.as_ptr().cast())
        }
    }

    impl Drop for DefaultDaclGuard {
        fn drop(&mut self) {
            if !self.restored {
                let _ = self.restore_inner();
            }
            let _ = unsafe { CloseHandle(self.token) };
        }
    }

    /// Temporarily changes this process token's default DACL to one ACE that
    /// grants the current user full access.
    ///
    /// Win32's named-pipe API uses the token default DACL when passed null
    /// security attributes, but concurrent guards can restore a different
    /// default during creation. Private pipes should use
    /// [`crate::named_pipe::PipeListener::bind_current_user`] instead. Call
    /// [`DefaultDaclGuard::restore`] before launching a child process.
    pub fn restrict_default_dacl_to_current_user() -> io::Result<DefaultDaclGuard> {
        let mut token = ptr::null_mut();
        let opened = unsafe {
            OpenProcessToken(
                GetCurrentProcess(),
                TOKEN_QUERY | TOKEN_ADJUST_DEFAULT,
                &raw mut token,
            )
        };
        if opened == 0 {
            return Err(io::Error::last_os_error());
        }

        let result = (|| {
            let original = token_information(token, TokenDefaultDacl)?;
            let user = token_information(token, TokenUser)?;
            let token_user = unsafe { &*user.as_ptr().cast::<TOKEN_USER>() };
            let sid_length = unsafe { GetLengthSid(token_user.User.Sid) };
            if sid_length == 0 {
                return Err(io::Error::last_os_error());
            }

            let acl_bytes = mem::size_of::<ACL>()
                + mem::size_of::<windows_sys::Win32::Security::ACCESS_ALLOWED_ACE>()
                - mem::size_of::<u32>()
                + sid_length as usize;
            let mut acl_storage = vec![0usize; acl_bytes.div_ceil(mem::size_of::<usize>())];
            let acl = acl_storage.as_mut_ptr().cast::<ACL>();
            let initialized = unsafe { InitializeAcl(acl, acl_bytes as u32, ACL_REVISION) };
            if initialized == 0 {
                return Err(io::Error::last_os_error());
            }
            let added = unsafe {
                AddAccessAllowedAceEx(acl, ACL_REVISION, 0, GENERIC_ALL, token_user.User.Sid)
            };
            if added == 0 {
                return Err(io::Error::last_os_error());
            }

            let restricted = TOKEN_DEFAULT_DACL { DefaultDacl: acl };
            set_token_default_dacl(token, (&raw const restricted).cast())?;
            Ok(DefaultDaclGuard {
                token,
                original,
                restored: false,
            })
        })();

        if result.is_err() {
            let _ = unsafe { CloseHandle(token) };
        }
        result
    }

    pub(super) fn with_current_user_only_security<T>(
        create: impl FnOnce(&SECURITY_ATTRIBUTES) -> io::Result<T>,
    ) -> io::Result<T> {
        let mut token = ptr::null_mut();
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let user = token_information(token.as_raw_handle(), TokenUser)?;
        let token_user = unsafe { &*user.as_ptr().cast::<TOKEN_USER>() };
        let sid_length = unsafe { GetLengthSid(token_user.User.Sid) };
        if sid_length == 0 {
            return Err(io::Error::last_os_error());
        }

        let acl_bytes = mem::size_of::<ACL>() + mem::size_of::<ACCESS_ALLOWED_ACE>()
            - mem::size_of::<u32>()
            + sid_length as usize;
        let mut acl_storage = vec![0usize; acl_bytes.div_ceil(mem::size_of::<usize>())];
        let acl = acl_storage.as_mut_ptr().cast::<ACL>();
        if unsafe { InitializeAcl(acl, acl_bytes as u32, ACL_REVISION) } == 0
            || unsafe {
                AddAccessAllowedAceEx(acl, ACL_REVISION, 0, FILE_ALL_ACCESS, token_user.User.Sid)
            } == 0
        {
            return Err(io::Error::last_os_error());
        }

        let mut descriptor = SECURITY_DESCRIPTOR::default();
        if unsafe { InitializeSecurityDescriptor((&raw mut descriptor).cast(), 1) } == 0
            || unsafe {
                SetSecurityDescriptorOwner((&raw mut descriptor).cast(), token_user.User.Sid, 0)
            } == 0
            || unsafe { SetSecurityDescriptorDacl((&raw mut descriptor).cast(), 1, acl, 0) } == 0
            || unsafe {
                SetSecurityDescriptorControl(
                    (&raw mut descriptor).cast(),
                    SE_DACL_PROTECTED,
                    SE_DACL_PROTECTED,
                )
            } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let attributes = SECURITY_ATTRIBUTES {
            nLength: mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: (&raw mut descriptor).cast(),
            bInheritHandle: 0,
        };
        create(&attributes)
    }

    fn relative_object_name(name: &Path) -> io::Result<(Vec<u16>, UNICODE_STRING)> {
        let mut components = name.components();
        if !matches!(components.next(), Some(std::path::Component::Normal(_)))
            || components.next().is_some()
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the object name must be one path component",
            ));
        }
        let encoded: Vec<u16> = name.as_os_str().encode_wide().collect();
        let bytes = encoded
            .len()
            .checked_mul(mem::size_of::<u16>())
            .and_then(|length| u16::try_from(length).ok())
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        let name = UNICODE_STRING {
            Length: bytes,
            MaximumLength: bytes,
            Buffer: encoded.as_ptr().cast_mut(),
        };
        Ok((encoded, name))
    }

    fn open_relative(
        directory: &File,
        name: &Path,
        desired_access: u32,
        share_access: u32,
        disposition: u32,
        create_options: u32,
        security_attributes: *const SECURITY_ATTRIBUTES,
    ) -> io::Result<File> {
        let (_encoded, object_name) = relative_object_name(name)?;
        let mut attributes = OBJECT_ATTRIBUTES {
            Length: mem::size_of::<OBJECT_ATTRIBUTES>() as u32,
            RootDirectory: directory.as_raw_handle() as HANDLE,
            ObjectName: &raw const object_name,
            Attributes: OBJ_CASE_INSENSITIVE,
            SecurityDescriptor: ptr::null(),
            SecurityQualityOfService: ptr::null(),
        };
        if !security_attributes.is_null() {
            attributes.SecurityDescriptor =
                unsafe { (*security_attributes).lpSecurityDescriptor.cast() };
        }
        let mut handle = INVALID_HANDLE_VALUE;
        let mut status = windows_sys::Win32::System::IO::IO_STATUS_BLOCK::default();
        let result = unsafe {
            NtCreateFile(
                &raw mut handle,
                desired_access | SYNCHRONIZE,
                &raw const attributes,
                &raw mut status,
                ptr::null(),
                FILE_ATTRIBUTE_NORMAL,
                share_access,
                disposition,
                create_options | FILE_OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT,
                ptr::null(),
                0,
            )
        };
        if result == windows_sys::Win32::Foundation::STATUS_FILE_IS_A_DIRECTORY {
            return Err(io::Error::from(io::ErrorKind::IsADirectory));
        }
        if result != STATUS_SUCCESS {
            return Err(io::Error::from_raw_os_error(unsafe {
                RtlNtStatusToDosError(result) as i32
            }));
        }
        Ok(unsafe { File::from_raw_handle(handle) })
    }

    /// Native stable identity obtained from the supplied open handle.
    pub fn file_identity(file: &File) -> io::Result<(u32, u64)> {
        let information = file_information(file)?;
        Ok((
            information.dwVolumeSerialNumber,
            (u64::from(information.nFileIndexHigh) << 32) | u64::from(information.nFileIndexLow),
        ))
    }

    /// Number of names referring to an exact file object.
    pub fn file_link_count(file: &File) -> io::Result<u32> {
        Ok(file_information(file)?.nNumberOfLinks)
    }

    fn file_information(file: &File) -> io::Result<BY_HANDLE_FILE_INFORMATION> {
        let mut information = BY_HANDLE_FILE_INFORMATION::default();
        if unsafe {
            GetFileInformationByHandle(file.as_raw_handle() as HANDLE, &raw mut information)
        } == 0
        {
            Err(io::Error::last_os_error())
        } else {
            Ok(information)
        }
    }

    fn verify_private_object(
        object: &File,
        directory: &File,
        expect_directory: bool,
    ) -> io::Result<()> {
        let object_information = file_information(object)?;
        let directory_information = file_information(directory)?;
        let is_directory = object_information.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0;
        if object_information.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
            || is_directory != expect_directory
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the created private object has the wrong type or is a reparse point",
            ));
        }
        if object_information.dwVolumeSerialNumber != directory_information.dwVolumeSerialNumber {
            return Err(io::Error::new(
                io::ErrorKind::CrossesDevices,
                "the created private object is not on the expected volume",
            ));
        }

        let mut token = ptr::null_mut();
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let user = token_information(token.as_raw_handle(), TokenUser)?;
        let token_user = unsafe { &*user.as_ptr().cast::<TOKEN_USER>() };
        if !current_user_only_security(object, token_user.User.Sid)? {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "the created private object is not current-user-owned and current-user-only",
            ));
        }
        Ok(())
    }

    /// Creates a new file relative to the exact `directory` handle with a
    /// protected current-user-only DACL, then verifies its exact handle before
    /// returning it to a caller that may write document bytes.
    pub fn create_current_user_only_file(directory: &File, name: &Path) -> io::Result<File> {
        create_current_user_only_file_with_sharing(
            directory,
            name,
            FILE_ALL_ACCESS | DELETE,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
        )
    }

    /// Creates a movable private file with access to apply and verify an audit
    /// SACL while SeSecurityPrivilege is enabled.
    pub fn create_current_user_only_file_with_audit(
        directory: &File,
        name: &Path,
    ) -> io::Result<File> {
        create_current_user_only_file_with_sharing(
            directory,
            name,
            FILE_ALL_ACCESS | DELETE | ACCESS_SYSTEM_SECURITY,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
        )
    }

    /// Creates a private file whose retained handle permits a separate
    /// delete-only move handle but prevents every other data reader or writer.
    pub fn create_current_user_only_file_exclusive(
        directory: &File,
        name: &Path,
    ) -> io::Result<File> {
        create_current_user_only_file_with_sharing(
            directory,
            name,
            FILE_ALL_ACCESS & !DELETE,
            FILE_SHARE_DELETE,
        )
    }

    /// Creates the retained save payload with the additional system-security
    /// access needed to reproduce and verify an existing target's audit SACL.
    pub fn create_current_user_only_file_exclusive_with_audit(
        directory: &File,
        name: &Path,
    ) -> io::Result<File> {
        create_current_user_only_file_with_sharing(
            directory,
            name,
            (FILE_ALL_ACCESS & !DELETE) | ACCESS_SYSTEM_SECURITY,
            FILE_SHARE_DELETE,
        )
    }

    fn create_current_user_only_file_with_sharing(
        directory: &File,
        name: &Path,
        desired_access: u32,
        share_access: u32,
    ) -> io::Result<File> {
        let file = with_current_user_only_security(|security| {
            open_relative(
                directory,
                name,
                desired_access,
                share_access,
                FILE_CREATE,
                FILE_NON_DIRECTORY_FILE,
                security,
            )
        })?;
        before_private_object_verification(&file);
        verify_private_object(&file, directory, false)?;
        Ok(file)
    }

    /// Opens a file beneath a retained directory without traversing a final
    /// reparse point.
    pub fn open_file_no_reparse(directory: &File, name: &Path) -> io::Result<File> {
        open_file_no_reparse_with_access(directory, name, GENERIC_READ)
    }

    /// Opens one regular file for private state and lock updates without
    /// following reparse points or replacing an existing entry.
    pub fn open_file_read_write_no_reparse(directory: &File, name: &Path) -> io::Result<File> {
        open_file_no_reparse_with_access(
            directory,
            name,
            GENERIC_READ | windows_sys::Win32::Foundation::GENERIC_WRITE,
        )
    }

    /// Opens a lock for ordinary read/write sharing while pinning its name.
    pub fn open_lock_no_reparse_without_delete_sharing(
        directory: &File,
        name: &Path,
    ) -> io::Result<File> {
        open_file_no_reparse_with_access_and_sharing(
            directory,
            name,
            GENERIC_READ | windows_sys::Win32::Foundation::GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
        )
    }

    /// Retains one directory relative to an exact parent without following
    /// reparse points or crossing to another volume.
    pub fn open_directory_no_reparse(directory: &File, name: &Path) -> io::Result<File> {
        let file = open_relative(
            directory,
            name,
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            FILE_OPEN,
            FILE_DIRECTORY_FILE,
            ptr::null(),
        )?;
        let information = file_information(&file)?;
        if information.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
            || information.dwVolumeSerialNumber != file_information(directory)?.dwVolumeSerialNumber
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "a same-volume regular directory is required",
            ));
        }
        Ok(file)
    }

    /// Retains a reviewed ordinary directory for an exact move/delete. This
    /// verifies kind/reparse/volume only; it does not require or rewrite a
    /// private-staging DACL. The caller owns rooted-parent/consent admission.
    pub fn open_reviewed_directory_for_move(directory: &File, name: &Path) -> io::Result<File> {
        let file = open_relative(
            directory,
            name,
            GENERIC_READ | DELETE,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            FILE_OPEN,
            FILE_DIRECTORY_FILE,
            ptr::null(),
        )?;
        let info = file_information(&file)?;
        if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
            || info.dwVolumeSerialNumber != file_information(directory)?.dwVolumeSerialNumber
            || !file.metadata()?.is_dir()
        {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        Ok(file)
    }

    /// Kind-correct no-replace move of a retained ordinary reviewed directory.
    /// Caller must verify its exact reviewed identity; no ACL repair occurs.
    pub fn rename_reviewed_directory_noreplace(
        source: &File,
        directory: &File,
        name: &Path,
    ) -> io::Result<()> {
        if !source.metadata()?.is_dir()
            || file_information(source)?.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
        {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        rename_file(source, directory, name, false)
    }

    /// Removes the exact retained, caller-reviewed file. Never resolves its
    /// original public pathname or assumes private-staging ownership.
    pub fn remove_reviewed_file(file: &File) -> io::Result<()> {
        if !file.metadata()?.is_file()
            || file_information(file)?.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
        {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        delete_directory_by_handle(file)
    }

    /// Native directory deletion refuses nonempty state atomically. The caller
    /// must close its other retained handles before acknowledging completion.
    pub fn remove_reviewed_empty_directory(file: &File) -> io::Result<()> {
        if !file.metadata()?.is_dir()
            || file_information(file)?.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
        {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        delete_directory_by_handle(file)
    }

    /// Retains an exact owner-only directory with the access needed for a
    /// handle-relative no-replace archive. No reparse point is followed.
    pub fn open_private_directory_for_move(directory: &File, name: &Path) -> io::Result<File> {
        let file = open_relative(
            directory,
            name,
            GENERIC_READ | DELETE,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            FILE_OPEN,
            FILE_DIRECTORY_FILE,
            ptr::null(),
        )?;
        verify_private_object(&file, directory, true)?;
        Ok(file)
    }

    /// Rejects mapped network drives before a terminal hyperlink opens its root.
    pub fn require_local_disk_root(root: &Path) -> io::Result<()> {
        let root: Vec<u16> = root.as_os_str().encode_wide().chain(Some(0)).collect();
        // The root is a terminated, owned UTF-16 string for this call.
        let kind = unsafe { GetDriveTypeW(root.as_ptr()) };
        if matches!(kind, 2 | 3 | 5 | 6) {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "a local disk is required",
            ))
        }
    }

    /// Gets the canonical name of an already retained file, without reopening its pathname.
    pub fn opened_file_path(file: &File) -> io::Result<PathBuf> {
        use std::{ffi::OsString, os::windows::ffi::OsStringExt};
        let mut buffer = vec![0u16; 32_768];
        // The borrowed file handle and writable buffer remain live for this call.
        let length = unsafe {
            GetFinalPathNameByHandleW(
                file.as_raw_handle() as HANDLE,
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                0,
            )
        };
        if length == 0 {
            return Err(io::Error::last_os_error());
        }
        if length as usize >= buffer.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the file name is too long",
            ));
        }
        Ok(PathBuf::from(OsString::from_wide(
            &buffer[..length as usize],
        )))
    }

    /// Retains a no-follow file for generation, content, and security checks
    /// without holding delete access; a separate exact move handle can coexist.
    pub fn open_file_no_reparse_for_capture(directory: &File, name: &Path) -> io::Result<File> {
        open_file_no_reparse_for_capture_with_access(directory, name, 0)
    }

    /// Retains a save target with access to capture and later restore its
    /// audit SACL as well as its ordinary access metadata.
    pub fn open_file_no_reparse_for_security_capture(
        directory: &File,
        name: &Path,
    ) -> io::Result<File> {
        open_file_no_reparse_for_capture_with_access(directory, name, ACCESS_SYSTEM_SECURITY)
    }

    fn open_file_no_reparse_for_capture_with_access(
        directory: &File,
        name: &Path,
        security_access: u32,
    ) -> io::Result<File> {
        open_file_no_reparse_with_access(
            directory,
            name,
            GENERIC_READ | FILE_WRITE_ATTRIBUTES | WRITE_DAC | WRITE_OWNER | security_access,
        )
    }

    /// Opens an exact staged file with only the access needed to move it.
    pub fn open_file_no_reparse_for_move(directory: &File, name: &Path) -> io::Result<File> {
        open_file_no_reparse_with_access(directory, name, FILE_READ_ATTRIBUTES | DELETE)
    }

    /// Opens a pathname for identity and security verification without
    /// requesting data access from an exclusively retained save payload.
    /// Delete access without delete sharing pins its name; attribute-only
    /// handles do not participate in delete-sharing checks.
    pub fn open_file_no_reparse_for_verification(
        directory: &File,
        name: &Path,
    ) -> io::Result<File> {
        open_file_no_reparse_with_access_and_sharing(
            directory,
            name,
            FILE_READ_ATTRIBUTES | FILE_READ_EA | READ_CONTROL | DELETE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
        )
    }

    /// Pins a published pathname while verifying its complete access policy,
    /// including the audit SACL.
    pub fn open_file_no_reparse_for_security_verification(
        directory: &File,
        name: &Path,
    ) -> io::Result<File> {
        open_file_no_reparse_with_access_and_sharing(
            directory,
            name,
            FILE_READ_ATTRIBUTES | FILE_READ_EA | READ_CONTROL | ACCESS_SYSTEM_SECURITY | DELETE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
        )
    }

    fn open_file_no_reparse_with_access(
        directory: &File,
        name: &Path,
        access: u32,
    ) -> io::Result<File> {
        open_file_no_reparse_with_access_and_sharing(
            directory,
            name,
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
        )
    }

    fn open_file_no_reparse_with_access_and_sharing(
        directory: &File,
        name: &Path,
        access: u32,
        share_access: u32,
    ) -> io::Result<File> {
        let file = open_relative(
            directory,
            name,
            access,
            share_access,
            FILE_OPEN,
            FILE_NON_DIRECTORY_FILE,
            ptr::null(),
        )?;
        let information = file_information(&file)?;
        if information.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the file is a reparse point",
            ))
        } else if information.dwVolumeSerialNumber
            != file_information(directory)?.dwVolumeSerialNumber
        {
            Err(io::Error::new(
                io::ErrorKind::CrossesDevices,
                "the file is not on the retained directory volume",
            ))
        } else {
            Ok(file)
        }
    }

    /// Reports whether two retained handles identify the same filesystem object.
    pub fn same_file_identity(left: &File, right: &File) -> io::Result<bool> {
        let left = file_information(left)?;
        let right = file_information(right)?;
        Ok(left.dwVolumeSerialNumber == right.dwVolumeSerialNumber
            && left.nFileIndexHigh == right.nFileIndexHigh
            && left.nFileIndexLow == right.nFileIndexLow)
    }

    /// Pins an exact directory object against rename or deletion while a save
    /// publishes through a separate capability handle.
    pub fn lock_directory_path_without_delete_sharing(path: &Path) -> io::Result<File> {
        let file = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        let information = file_information(&file)?;
        if information.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0
            || information.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
        {
            Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the locked parent is not a regular directory",
            ))
        } else {
            Ok(file)
        }
    }

    /// Ordinary-data reads require an explicitly supported local volume. This
    /// does not relax any private-store, mutation or publication ACL gate.
    fn supported_data_volume(name: &str) -> bool {
        name == "NTFS"
    }
    #[test]
    fn new_data_namespace_declines_refs_legacy_identity_subset() {
        assert!(supported_data_volume("NTFS"));
        for name in ["ReFS", "FAT32", "exFAT", ""] {
            assert!(!supported_data_volume(name));
        }
    }
    fn qualified_data_volume(file: &File) -> io::Result<()> {
        let mut name = [0u16; 32];
        if unsafe {
            windows_sys::Win32::Storage::FileSystem::GetVolumeInformationByHandleW(
                file.as_raw_handle() as HANDLE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                name.as_mut_ptr(),
                name.len() as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let length = name.iter().position(|v| *v == 0).unwrap_or(name.len());
        let name = String::from_utf16(&name[..length]).map_err(|_| io::ErrorKind::InvalidData)?;
        if !supported_data_volume(&name) {
            return Err(io::ErrorKind::Unsupported.into());
        }
        Ok(())
    }
    /// New namespace only: NTFS identity qualification precedes ACL trust.
    pub fn qualify_data_mutation_ancestor(file: &File) -> io::Result<()> {
        qualified_data_volume(file)?;
        trusted_private_storage_ancestor(file)
    }
    /// Opens a relative directory chain without reparse traversal. Every
    /// ancestor remains retained without delete sharing for the full I/O lease.
    pub fn open_contained_data_directory(
        root: &File,
        path: &Path,
    ) -> io::Result<(File, Vec<File>)> {
        let mut parents = Vec::new();
        let mut current = root.try_clone()?;
        let root_volume = file_information(root)?.dwVolumeSerialNumber;
        qualified_data_volume(root)?;
        for part in path.components() {
            let std::path::Component::Normal(name) = part else {
                return Err(io::ErrorKind::InvalidInput.into());
            };
            let next = open_relative(
                &current,
                Path::new(name),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                FILE_OPEN,
                FILE_DIRECTORY_FILE,
                ptr::null(),
            )?;
            let info = file_information(&next)?;
            if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
                || info.dwVolumeSerialNumber != root_volume
                || !next.metadata()?.is_dir()
            {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            parents.push(current);
            current = next;
        }
        Ok((current, parents))
    }
    /// Acquires only an ordinary disk file relative to a retained, locked
    /// parent chain. No reparse, device alias, write or private-state authority.
    pub fn open_contained_data_file(root: &File, path: &Path) -> io::Result<(File, Vec<File>)> {
        let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
        let (parent, mut parents) =
            open_contained_data_directory(root, path.parent().unwrap_or(Path::new("")))?;
        let file = open_file_no_reparse_with_access_and_sharing(
            &parent,
            Path::new(name),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
        )?;
        if !file.metadata()?.is_file()
            || unsafe {
                windows_sys::Win32::Storage::FileSystem::GetFileType(file.as_raw_handle() as HANDLE)
            } != windows_sys::Win32::Storage::FileSystem::FILE_TYPE_DISK
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        qualified_data_volume(&file)?;
        parents.push(parent);
        Ok((file, parents))
    }
    /// The drive and every configured-root ancestor remain pinned. A changed
    /// drive/path is revalidated against this retained identity by the caller.
    pub fn open_absolute_data_directory(path: &Path) -> io::Result<(File, Vec<File>)> {
        let mut parts = path.components();
        let Some(std::path::Component::Prefix(prefix)) = parts.next() else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        if !matches!(prefix.kind(), std::path::Prefix::Disk(_))
            || parts.next() != Some(std::path::Component::RootDir)
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut drive = prefix.as_os_str().to_os_string();
        drive.push("\\");
        let drive = PathBuf::from(drive);
        require_local_disk_root(&drive)?;
        let root = lock_directory_path_without_delete_sharing(&drive)?;
        let rest = parts.collect::<PathBuf>();
        let (file, mut parents) = open_contained_data_directory(&root, &rest)?;
        parents.push(root);
        Ok((file, parents))
    }

    /// Reopens and pins the same directory with write access for durable flushes.
    pub fn lock_directory_for_sync(directory: &File) -> io::Result<File> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(opened_file_path(directory)?)?;
        let information = file_information(&file)?;
        if information.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0
            || information.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
            || !same_file_identity(directory, &file)?
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the directory changed before it could be synced",
            ));
        }
        Ok(file)
    }

    /// Returns the filesystem-maintained change time for an exact file handle.
    pub fn file_change_time(file: &File) -> io::Result<i64> {
        let mut information = FILE_BASIC_INFO::default();
        if unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle() as HANDLE,
                FileBasicInfo,
                (&raw mut information).cast(),
                mem::size_of::<FILE_BASIC_INFO>() as u32,
            )
        } == 0
        {
            Err(io::Error::last_os_error())
        } else {
            Ok(information.ChangeTime)
        }
    }

    /// Creates a directory relative to the exact `directory` handle with a
    /// protected current-user-only DACL and verifies the returned handle.
    pub fn create_current_user_only_directory(directory: &File, name: &Path) -> io::Result<File> {
        let file = with_current_user_only_security(|security| {
            open_relative(
                directory,
                name,
                FILE_ALL_ACCESS | DELETE,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                FILE_CREATE,
                FILE_DIRECTORY_FILE,
                security,
            )
        })?;
        before_private_object_verification(&file);
        verify_private_object(&file, directory, true)?;
        Ok(file)
    }

    /// Marks the exact retained directory object for deletion after its final
    /// handle closes, without resolving its parent pathname again.
    pub fn delete_directory_by_handle(directory: &File) -> io::Result<()> {
        let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
        if unsafe {
            SetFileInformationByHandle(
                directory.as_raw_handle() as HANDLE,
                FileDispositionInfo,
                (&raw const disposition).cast(),
                mem::size_of::<FILE_DISPOSITION_INFO>() as u32,
            )
        } == 0
        {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    /// Atomically publishes an open file under a target directory without
    /// replacing an existing target.
    pub fn rename_file_noreplace(
        source: &File,
        target_directory: &File,
        target: &Path,
    ) -> io::Result<()> {
        rename_file(source, target_directory, target, false)
    }

    /// Archives an exact private directory without replacement. Callers must
    /// retain their operation lock outside the directory being moved.
    pub fn rename_private_directory_noreplace(
        source: &File,
        target_directory: &File,
        target: &Path,
    ) -> io::Result<()> {
        verify_private_object(source, target_directory, true)?;
        rename_file(source, target_directory, target, false)
    }

    /// Atomically replaces a caller-verified private state entry. The caller
    /// must release existing target handles before publication.
    pub fn replace_private_file(
        source: &File,
        target_directory: &File,
        target: &Path,
    ) -> io::Result<()> {
        rename_file(source, target_directory, target, true)
    }

    /// Removes a caller-owned staging file by its exact retained handle.
    pub fn remove_private_staging_file(file: &File) -> io::Result<()> {
        delete_directory_by_handle(file)
    }

    fn rename_file(
        source: &File,
        target_directory: &File,
        target: &Path,
        replace: bool,
    ) -> io::Result<()> {
        if target.components().next().is_none()
            || target
                .components()
                .any(|component| !matches!(component, std::path::Component::Normal(_)))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the file name must stay beneath the directory",
            ));
        }
        let target: Vec<u16> = target.as_os_str().encode_wide().collect();
        let header = mem::offset_of!(FILE_RENAME_INFORMATION, FileName);
        let name_bytes = target
            .len()
            .checked_mul(mem::size_of::<u16>())
            .and_then(|length| u32::try_from(length).ok())
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        let size = header
            .checked_add(name_bytes as usize)
            .map(|size| size.max(mem::size_of::<FILE_RENAME_INFORMATION>()))
            .and_then(|size| u32::try_from(size).ok())
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        let mut storage = vec![0usize; (size as usize).div_ceil(mem::size_of::<usize>())];
        let information = storage.as_mut_ptr().cast::<FILE_RENAME_INFORMATION>();
        unsafe {
            (*information).Anonymous.ReplaceIfExists = replace;
            (*information).RootDirectory = target_directory.as_raw_handle() as HANDLE;
            (*information).FileNameLength = name_bytes;
            ptr::copy_nonoverlapping(
                target.as_ptr(),
                ptr::addr_of_mut!((*information).FileName).cast::<u16>(),
                target.len(),
            );
        }
        let mut status = windows_sys::Win32::System::IO::IO_STATUS_BLOCK::default();
        let renamed = unsafe {
            NtSetInformationFile(
                source.as_raw_handle() as HANDLE,
                &raw mut status,
                information.cast(),
                size,
                FileRenameInformation,
            )
        };
        if renamed != STATUS_SUCCESS {
            let error =
                io::Error::from_raw_os_error(unsafe { RtlNtStatusToDosError(renamed) as i32 });
            if matches!(
                error.raw_os_error(),
                Some(code)
                    if code == ERROR_INVALID_PARAMETER as i32
                        || code == ERROR_NOT_SUPPORTED as i32
            ) {
                Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "the filesystem cannot perform a no-overwrite rename",
                ))
            } else {
                Err(error)
            }
        } else {
            Ok(())
        }
    }

    fn token_information(token: HANDLE, information_class: i32) -> io::Result<Vec<usize>> {
        let mut required = 0;
        let _ = unsafe {
            GetTokenInformation(
                token,
                information_class,
                ptr::null_mut(),
                0,
                &raw mut required,
            )
        };
        if required == 0 {
            return Err(io::Error::from_raw_os_error(unsafe {
                GetLastError() as i32
            }));
        }
        let mut storage = vec![0usize; (required as usize).div_ceil(mem::size_of::<usize>())];
        let loaded = unsafe {
            GetTokenInformation(
                token,
                information_class,
                storage.as_mut_ptr().cast(),
                required,
                &raw mut required,
            )
        };
        if loaded == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(storage)
        }
    }

    pub(super) fn process_belongs_to_current_user(process_id: u32) -> io::Result<bool> {
        // SAFETY: querying a PID does not transfer or inherit any caller handle.
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id) };
        if process.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: OpenProcess returned one owned valid handle.
        let process = unsafe { OwnedHandle::from_raw_handle(process) };
        let server_user = process_user(process.as_raw_handle())?;
        // SAFETY: this pseudo-handle is borrowed, never closed.
        let own_user = process_user(unsafe { GetCurrentProcess() })?;
        // SAFETY: both aligned buffers contain TOKEN_USER records returned by
        // GetTokenInformation and remain alive throughout the SID comparison.
        let same_user = unsafe {
            let server = &*server_user.as_ptr().cast::<TOKEN_USER>();
            let own = &*own_user.as_ptr().cast::<TOKEN_USER>();
            EqualSid(server.User.Sid, own.User.Sid) != 0
        };
        Ok(same_user)
    }

    fn process_user(process: HANDLE) -> io::Result<Vec<usize>> {
        let mut token = ptr::null_mut();
        // SAFETY: process is a live borrowed process handle and token is writable.
        if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: OpenProcessToken returned one owned valid handle.
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        token_information(token.as_raw_handle(), TokenUser)
    }

    #[cfg(feature = "independent-start")]
    pub(crate) fn same_start_context(process: HANDLE) -> io::Result<bool> {
        use windows_sys::Win32::Security::{
            TokenElevation, TokenIntegrityLevel, TokenSessionId, TokenStatistics, TOKEN_ELEVATION,
            TOKEN_MANDATORY_LABEL, TOKEN_STATISTICS,
        };
        let user = process_user(process)?;
        let own_user = process_user(unsafe { GetCurrentProcess() })?;
        let user = unsafe { &*user.as_ptr().cast::<TOKEN_USER>() };
        let own_user = unsafe { &*own_user.as_ptr().cast::<TOKEN_USER>() };
        if unsafe { EqualSid(user.User.Sid, own_user.User.Sid) } == 0 {
            return Ok(false);
        }
        fn token(process: HANDLE) -> io::Result<OwnedHandle> {
            let mut token = ptr::null_mut();
            if unsafe { OpenProcessToken(process, TOKEN_QUERY, &raw mut token) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(unsafe { OwnedHandle::from_raw_handle(token) })
        }
        let own = token(unsafe { GetCurrentProcess() })?;
        let other = token(process)?;
        let a = own.as_raw_handle();
        let b = other.as_raw_handle();
        let ae = token_information(a, TokenElevation)?;
        let be = token_information(b, TokenElevation)?;
        if unsafe {
            (*ae.as_ptr().cast::<TOKEN_ELEVATION>()).TokenIsElevated
                != (*be.as_ptr().cast::<TOKEN_ELEVATION>()).TokenIsElevated
        } {
            return Ok(false);
        }
        let ass = token_information(a, TokenSessionId)?;
        let bs = token_information(b, TokenSessionId)?;
        if unsafe { *ass.as_ptr().cast::<u32>() != *bs.as_ptr().cast::<u32>() } {
            return Ok(false);
        }
        let at = token_information(a, TokenStatistics)?;
        let bt = token_information(b, TokenStatistics)?;
        let at = unsafe { &*at.as_ptr().cast::<TOKEN_STATISTICS>() };
        let bt = unsafe { &*bt.as_ptr().cast::<TOKEN_STATISTICS>() };
        if at.AuthenticationId.LowPart != bt.AuthenticationId.LowPart
            || at.AuthenticationId.HighPart != bt.AuthenticationId.HighPart
        {
            return Ok(false);
        }
        let ai = token_information(a, TokenIntegrityLevel)?;
        let bi = token_information(b, TokenIntegrityLevel)?;
        let ai = unsafe { &*ai.as_ptr().cast::<TOKEN_MANDATORY_LABEL>() };
        let bi = unsafe { &*bi.as_ptr().cast::<TOKEN_MANDATORY_LABEL>() };
        Ok(unsafe { EqualSid(ai.Label.Sid, bi.Label.Sid) } != 0)
    }

    fn set_token_default_dacl(
        token: HANDLE,
        information: *const core::ffi::c_void,
    ) -> io::Result<()> {
        let updated = unsafe {
            SetTokenInformation(
                token,
                TokenDefaultDacl,
                information,
                mem::size_of::<TOKEN_DEFAULT_DACL>() as u32,
            )
        };
        if updated == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    /// Clears `HANDLE_FLAG_INHERIT` on this process's own stdin/stdout/stderr
    /// handles, if any are set.
    ///
    /// Spawning a child process that redirects its own stdio (even to NUL)
    /// forces Windows to create it with `bInheritHandles = TRUE`, which
    /// duplicates *every* inheritable handle in this process into the
    /// child — not just the three explicitly redirected ones. If this
    /// process's own stdout or stderr was itself piped by its caller (as
    /// `festerm-sessiond start`'s is by fesTerm, which reads the pipe via
    /// `Command::output()`), that pipe's write end is inheritable by
    /// default. A long-lived, deliberately detached grandchild (fesTerm's
    /// persistence daemon) would otherwise inherit a duplicate write
    /// handle to it; since the daemon never exits, that duplicate handle
    /// would keep the pipe open forever and hang the caller's blocking
    /// read. Call this immediately before spawning such a child.
    pub fn disable_std_handle_inheritance() {
        const STD_HANDLES: [STD_HANDLE; 3] =
            [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE];
        for which in STD_HANDLES {
            let handle = unsafe { GetStdHandle(which) };
            if handle.is_null() || handle as isize == -1 {
                continue;
            }
            let _ = unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) };
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::{
            fs::{self, OpenOptions},
            io::Write,
            os::windows::fs::OpenOptionsExt,
            path::PathBuf,
            process::Command,
            sync::atomic::{AtomicU64, Ordering},
            time::{SystemTime, UNIX_EPOCH},
        };
        use windows_sys::Win32::{
            Foundation::{LocalFree, ERROR_SHARING_VIOLATION, ERROR_SUCCESS},
            Security::{
                AclSizeInformation, AddAuditAccessAceEx,
                Authorization::{GetSecurityInfo, SE_FILE_OBJECT},
                GetAce, GetAclInformation, GetSecurityDescriptorControl, SetSecurityDescriptorSacl,
                WinBuiltinUsersSid, WinNetworkServiceSid, ACCESS_ALLOWED_ACE, ACL_SIZE_INFORMATION,
                DACL_SECURITY_INFORMATION, PROTECTED_SACL_SECURITY_INFORMATION,
                SACL_SECURITY_INFORMATION, SE_DACL_PROTECTED, SE_SACL_PROTECTED, SYSTEM_AUDIT_ACE,
            },
            Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS,
        };

        #[test]
        fn system_directory_ignores_environment_and_preserves_service_authorization() {
            use windows_sys::Win32::Security::{TokenElevation, TOKEN_ELEVATION};

            let directory = system_directory().unwrap();
            assert!(directory.is_dir());
            let mut token = ptr::null_mut();
            assert_ne!(
                unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) },
                0
            );
            let token = unsafe { OwnedHandle::from_raw_handle(token) };
            let elevation = token_information(token.as_raw_handle(), TokenElevation).unwrap();
            let elevation = unsafe { &*elevation.as_ptr().cast::<TOKEN_ELEVATION>() };
            if elevation.TokenIsElevated != 0 {
                assert_eq!(
                    current_user_service_context().unwrap_err().kind(),
                    io::ErrorKind::PermissionDenied
                );
            } else if let Ok((_, authorized_directory)) = current_user_service_context() {
                assert_eq!(authorized_directory, directory);
            }

            const EXPECTED: &str = "FESTERM_SYSTEM_DIRECTORY_FIXTURE_EXPECTED";
            if let Some(expected) = std::env::var_os(EXPECTED) {
                assert_eq!(directory, PathBuf::from(expected));
                return;
            }
            // Environment overrides are confined to our own read-only child;
            // the system API must keep returning the parent's real OS path.
            let output = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "imp::tests::system_directory_ignores_environment_and_preserves_service_authorization",
                    "--nocapture",
                ])
                .env(EXPECTED, directory)
                .env("SystemRoot", r"Z:\not-the-windows-system-root")
                .env("WINDIR", r"Z:\not-the-windows-directory")
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "read-only system-directory child failed: {}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }

        struct TemporaryDirectory(PathBuf);

        impl TemporaryDirectory {
            fn new() -> Self {
                let nonce = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos();
                Self::with_nonce(nonce)
            }

            fn with_nonce(nonce: u128) -> Self {
                static NEXT: AtomicU64 = AtomicU64::new(0);
                let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
                let path = std::env::temp_dir().join(format!(
                    "festerm-windows-security-{}-{nonce}-{sequence}",
                    std::process::id()
                ));
                fs::create_dir(&path).unwrap();
                Self(path)
            }

            fn handle(&self) -> File {
                OpenOptions::new()
                    .read(true)
                    .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
                    .open(&self.0)
                    .unwrap()
            }
        }

        impl Drop for TemporaryDirectory {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        #[test]
        fn temporary_directories_remain_unique_with_concurrent_identical_clock_ticks() {
            std::thread::scope(|scope| {
                let handles: Vec<_> = (0..16)
                    .map(|_| scope.spawn(|| TemporaryDirectory::with_nonce(0)))
                    .collect();
                let directories: Vec<_> = handles
                    .into_iter()
                    .map(|handle| handle.join().unwrap())
                    .collect();
                let paths: std::collections::HashSet<_> =
                    directories.iter().map(|directory| &directory.0).collect();
                assert_eq!(paths.len(), 16);
                assert!(paths.iter().all(|path| path.is_dir()));
            });
        }

        #[test]
        fn security_snapshot_keeps_only_settable_file_attributes() {
            assert_eq!(
                settable_file_attributes(u32::MAX),
                FILE_ATTRIBUTE_VALID_SET_FLAGS
            );
            assert_eq!(settable_file_attributes(0x0000_0E10), 0);
            assert!(file_is_encrypted(FILE_ATTRIBUTE_ENCRYPTED));
            assert!(!file_is_encrypted(FILE_ATTRIBUTE_NORMAL));
            assert_eq!(
                unsupported_integrity_attributes(
                    FILE_ATTRIBUTE_INTEGRITY_STREAM_FLAG | FILE_ATTRIBUTE_NO_SCRUB_DATA_FLAG
                ),
                UNSUPPORTED_INTEGRITY_ATTRIBUTES
            );
        }

        #[test]
        fn extended_attribute_probe_distinguishes_absent_present_and_failed_queries() {
            assert_eq!(
                extended_attribute_query_result(STATUS_NO_EAS_ON_FILE, 0),
                Ok(false)
            );
            assert_eq!(
                extended_attribute_query_result(STATUS_NO_MORE_EAS, 0),
                Ok(false)
            );
            assert_eq!(
                extended_attribute_query_result(STATUS_SUCCESS, 0),
                Ok(false)
            );
            assert_eq!(extended_attribute_query_result(STATUS_SUCCESS, 1), Ok(true));
            assert_eq!(
                extended_attribute_query_result(STATUS_BUFFER_OVERFLOW, 0),
                Ok(true)
            );
            assert_eq!(
                extended_attribute_query_result(STATUS_BUFFER_TOO_SMALL, 0),
                Ok(true)
            );
            assert!(extended_attribute_query_result(STATUS_INFO_LENGTH_MISMATCH, 0).is_err());
        }

        #[test]
        fn ordinary_temp_file_has_no_extended_attributes() {
            let directory = TemporaryDirectory::new();
            let path = directory.0.join("ordinary.txt");
            fs::write(&path, b"ordinary").unwrap();
            let file = File::open(path).unwrap();

            assert!(!file_has_extended_attributes(&file).unwrap());
        }

        fn unsupported_metadata(reason: UnsupportedSecurityMetadata) -> SecurityMetadata {
            SecurityMetadata {
                descriptor: Vec::new(),
                audit_sacl: None,
                mandatory_label: Vec::new(),
                resource_attributes: Vec::new(),
                scoped_policy: Vec::new(),
                attributes: FILE_ATTRIBUTE_NORMAL,
                unsupported_integrity_attributes: if reason
                    == UnsupportedSecurityMetadata::IntegrityPolicy
                {
                    FILE_ATTRIBUTE_INTEGRITY_STREAM_FLAG
                } else {
                    0
                },
                encrypted: reason == UnsupportedSecurityMetadata::EfsEncryption,
                has_named_streams: reason == UnsupportedSecurityMetadata::NamedStreams,
                has_extended_attributes: reason == UnsupportedSecurityMetadata::ExtendedAttributes,
            }
        }

        #[test]
        fn unsupported_security_metadata_is_refused_before_application() {
            let directory = TemporaryDirectory::new();
            let directory_handle = directory.handle();
            let file =
                create_current_user_only_file(&directory_handle, Path::new("target.md")).unwrap();
            for reason in [
                UnsupportedSecurityMetadata::EfsEncryption,
                UnsupportedSecurityMetadata::NamedStreams,
                UnsupportedSecurityMetadata::IntegrityPolicy,
                UnsupportedSecurityMetadata::ExtendedAttributes,
            ] {
                let metadata = unsupported_metadata(reason);
                assert_eq!(metadata.unsupported_reason(), Some(reason));
                let error = apply_security_metadata(&file, &metadata).unwrap_err();
                assert_eq!(error.kind(), io::ErrorKind::Unsupported);
            }
        }

        #[test]
        #[ignore = "requires SeSecurityPrivilege; mandatory in the separate Windows privileged CI lane"]
        fn security_privilege_is_scoped_to_the_saving_thread() {
            let directory = TemporaryDirectory::new();
            fs::write(directory.0.join("source.md"), b"source").unwrap();
            let directory_handle = directory.handle();
            let other_directory = directory_handle.try_clone().unwrap();
            let _privilege = enable_security_privilege().unwrap();

            open_file_no_reparse_for_security_capture(&directory_handle, Path::new("source.md"))
                .unwrap();
            let error = std::thread::spawn(move || {
                open_file_no_reparse_for_security_capture(&other_directory, Path::new("source.md"))
                    .unwrap_err()
            })
            .join()
            .unwrap();

            assert_eq!(
                error.raw_os_error(),
                Some(windows_sys::Win32::Foundation::ERROR_PRIVILEGE_NOT_HELD as i32),
                "{error:?}"
            );
        }

        #[test]
        fn missing_security_privilege_refuses_capture_without_mutation() {
            const CHILD: &str = "FESTERM_TEST_WITHOUT_SECURITY_PRIVILEGE";
            // Removing a privilege is irreversible; isolate it from the other tests.
            if std::env::var_os(CHILD).is_none() {
                let output = Command::new(std::env::current_exe().unwrap())
                    .args([
                        "--exact",
                        "imp::tests::missing_security_privilege_refuses_capture_without_mutation",
                        "--nocapture",
                    ])
                    .env(CHILD, "1")
                    .output()
                    .unwrap();
                assert!(
                    output.status.success(),
                    "privilege-denial child failed: {output:?}"
                );
                assert!(
                    String::from_utf8_lossy(&output.stdout).contains("1 passed; 0 failed"),
                    "privilege-denial child did not run its assertion: {output:?}"
                );
                return;
            }
            assert_eq!(std::env::var(CHILD).as_deref(), Ok("1"));
            let mut token = ptr::null_mut();
            assert_ne!(
                unsafe {
                    OpenProcessToken(
                        GetCurrentProcess(),
                        TOKEN_QUERY | TOKEN_ADJUST_PRIVILEGES,
                        &raw mut token,
                    )
                },
                0
            );
            let token = unsafe { OwnedHandle::from_raw_handle(token) };
            let mut luid = windows_sys::Win32::Foundation::LUID::default();
            assert_ne!(
                unsafe {
                    windows_sys::Win32::Security::LookupPrivilegeValueW(
                        ptr::null(),
                        SE_SECURITY_NAME,
                        &raw mut luid,
                    )
                },
                0
            );
            let removed = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                Privileges: [windows_sys::Win32::Security::LUID_AND_ATTRIBUTES {
                    Luid: luid,
                    Attributes: windows_sys::Win32::Security::SE_PRIVILEGE_REMOVED,
                }],
            };
            unsafe { SetLastError(ERROR_SUCCESS) };
            assert_ne!(
                unsafe {
                    AdjustTokenPrivileges(
                        token.as_raw_handle(),
                        0,
                        &raw const removed,
                        0,
                        ptr::null_mut(),
                        ptr::null_mut(),
                    )
                },
                0
            );
            assert!(matches!(
                unsafe { GetLastError() },
                ERROR_SUCCESS | ERROR_NOT_ALL_ASSIGNED
            ));

            let directory = TemporaryDirectory::new();
            let root = directory.handle();
            let mut source = create_current_user_only_file(&root, Path::new("source.md")).unwrap();
            source.write_all(b"unchanged").unwrap();
            source.sync_all().unwrap();
            let before = security_descriptor(&source, ACCESS_INFORMATION).unwrap();
            let error = enable_security_privilege()
                .err()
                .expect("audit privilege must remain unavailable");
            assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
            assert_eq!(error.to_string(), "SeSecurityPrivilege is unavailable");
            let mut thread_token = ptr::null_mut();
            assert_eq!(
                unsafe {
                    OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, 1, &raw mut thread_token)
                },
                0
            );
            assert_eq!(unsafe { GetLastError() }, ERROR_NO_TOKEN);
            let error = open_file_no_reparse_for_security_capture(&root, Path::new("source.md"))
                .unwrap_err();
            assert_eq!(
                error.raw_os_error(),
                Some(windows_sys::Win32::Foundation::ERROR_PRIVILEGE_NOT_HELD as i32)
            );
            let error = create_current_user_only_file_with_audit(&root, Path::new("refused.tmp"))
                .unwrap_err();
            assert_eq!(
                error.raw_os_error(),
                Some(windows_sys::Win32::Foundation::ERROR_PRIVILEGE_NOT_HELD as i32)
            );
            assert_eq!(
                fs::metadata(directory.0.join("refused.tmp"))
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::NotFound
            );
            assert_eq!(
                fs::read(directory.0.join("source.md")).unwrap(),
                b"unchanged"
            );
            assert_eq!(
                security_descriptor(&source, ACCESS_INFORMATION).unwrap(),
                before
            );
            assert_current_user_only_dacl(&source);
        }

        fn copied_mandatory_label_fixture() -> (Vec<u8>, Vec<u8>) {
            let directory = TemporaryDirectory::new();
            let source_path = directory.0.join("source.md");
            fs::write(&source_path, b"source").unwrap();
            let output = Command::new("icacls")
                .arg(&source_path)
                .args(["/setintegritylevel", "L"])
                .output()
                .unwrap();
            assert!(output.status.success(), "icacls failed: {output:?}");
            let root = directory.handle();
            let source = open_file_no_reparse_for_capture(&root, Path::new("source.md")).unwrap();
            let target =
                create_current_user_only_file_exclusive(&root, Path::new("target.md")).unwrap();
            let expected = security_descriptor(&source, LABEL_SECURITY_INFORMATION).unwrap();
            apply_security_descriptor_if_changed(&target, LABEL_SECURITY_INFORMATION, &expected)
                .unwrap();
            for information in [ATTRIBUTE_SECURITY_INFORMATION, SCOPE_SECURITY_INFORMATION] {
                let captured = security_descriptor(&source, information).unwrap();
                let copied = security_descriptor(&target, information).unwrap();
                assert!(queried_descriptors_match(&copied, &captured, information).unwrap());
                apply_security_descriptor_if_changed(&target, information, &captured).unwrap();
                assert!(security_descriptor(&target, information).unwrap() == copied);
                assert!(security_descriptor(&source, information).unwrap() == captured);
            }
            let actual = security_descriptor(&target, LABEL_SECURITY_INFORMATION).unwrap();
            assert_eq!(
                security_descriptor(&source, LABEL_SECURITY_INFORMATION).unwrap(),
                expected
            );
            (expected, actual)
        }

        #[test]
        fn mandatory_integrity_label_copy_matches_source_without_audit_access() {
            let (expected, actual) = copied_mandatory_label_fixture();
            assert!(sacl_descriptors_match(&actual, &expected).unwrap());
        }

        #[test]
        fn mandatory_label_comparison_rejects_policy_and_integrity_mutations() {
            use windows_sys::Win32::Security::{
                SE_SACL_AUTO_INHERIT_REQ, SE_SACL_DEFAULTED, SE_SACL_PROTECTED,
            };
            let (expected, actual) = copied_mandatory_label_fixture();
            assert!(sacl_descriptors_match(&actual, &expected).unwrap());
            let sacl = u32::from_le_bytes(expected[12..16].try_into().unwrap()) as usize;
            assert_ne!(sacl, 0);
            assert_eq!(expected.len(), sacl + 28);
            for (field, at, bit) in [
                ("ACL revision", sacl, 1),
                ("inherit-only flag", sacl + 9, INHERIT_ONLY_ACE as u8),
                ("mandatory policy mask", sacl + 12, 2),
                ("integrity SID", sacl + 25, 0x30),
            ] {
                let mut changed = expected.clone();
                changed[at] ^= bit;
                assert!(
                    !sacl_descriptors_match(&changed, &expected).unwrap(),
                    "{field} mutation was accepted"
                );
                for information in [ATTRIBUTE_SECURITY_INFORMATION, SCOPE_SECURITY_INFORMATION] {
                    assert!(!queried_descriptors_match(&changed, &expected, information).unwrap());
                }
            }
            for flag in [
                SE_SACL_PROTECTED,
                SE_SACL_DEFAULTED,
                SE_SACL_AUTO_INHERIT_REQ,
            ] {
                let mut changed = expected.clone();
                let control = u16::from_le_bytes(changed[2..4].try_into().unwrap()) ^ flag;
                changed[2..4].copy_from_slice(&control.to_le_bytes());
                assert!(!sacl_descriptors_match(&changed, &expected).unwrap());
                for information in [ATTRIBUTE_SECURITY_INFORMATION, SCOPE_SECURITY_INFORMATION] {
                    assert!(!queried_descriptors_match(&changed, &expected, information).unwrap());
                }
            }
            let mut changed = expected.clone();
            changed[3] ^= 0x08;
            assert!(!queried_descriptors_match(
                &changed,
                &expected,
                SACL_SECURITY_INFORMATION | LABEL_SECURITY_INFORMATION
            )
            .unwrap());
        }

        #[test]
        #[ignore = "requires SeSecurityPrivilege; mandatory in the separate Windows privileged CI lane"]
        fn security_copy_preserves_an_explicit_mandatory_integrity_label() {
            let _privilege = enable_security_privilege().unwrap();
            let directory = TemporaryDirectory::new();
            let source_path = directory.0.join("source.md");
            fs::write(&source_path, b"source").unwrap();
            let status = Command::new("icacls")
                .arg(&source_path)
                .args(["/setintegritylevel", "L"])
                .status()
                .unwrap();
            assert!(status.success());
            let directory_handle = directory.handle();
            let source = open_file_no_reparse_for_security_capture(
                &directory_handle,
                Path::new("source.md"),
            )
            .unwrap();
            let target = create_current_user_only_file_exclusive_with_audit(
                &directory_handle,
                Path::new("target.md"),
            )
            .unwrap();
            let metadata = security_metadata(&source).unwrap();

            apply_security_metadata(&target, &metadata).unwrap();

            let copied = security_descriptor(&target, SACL_SECURITY_INFORMATION).unwrap();
            let captured = metadata.audit_sacl.as_ref().unwrap();
            eprintln!(
                "privileged low-label audit copy: {}; normalized_match={}",
                descriptor_difference_summary(&copied, captured).unwrap(),
                audit_descriptors_match(&copied, captured).unwrap()
            );
            assert!(security_metadata_matches(&target, &metadata).unwrap());
        }

        #[test]
        #[ignore = "requires SeSecurityPrivilege; mandatory in the separate Windows privileged CI lane"]
        fn security_copy_preserves_an_explicit_audit_sacl() {
            let _privilege = enable_security_privilege().unwrap();
            let directory = TemporaryDirectory::new();
            let directory_handle = directory.handle();
            let source = create_current_user_only_file_exclusive_with_audit(
                &directory_handle,
                Path::new("source.md"),
            )
            .unwrap();
            set_current_user_audit_sacl(&source);
            let target = create_current_user_only_file_exclusive_with_audit(
                &directory_handle,
                Path::new("target.md"),
            )
            .unwrap();
            let metadata = security_metadata(&source).unwrap();

            apply_security_metadata(&target, &metadata).unwrap();

            assert!(security_metadata_matches(&target, &metadata).unwrap());
        }

        fn current_user_audit_descriptor() -> Vec<u8> {
            let mut token = ptr::null_mut();
            assert_ne!(
                unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) },
                0
            );
            let token = unsafe { OwnedHandle::from_raw_handle(token) };
            let user = token_information(token.as_raw_handle(), TokenUser).unwrap();
            let user = unsafe { &*user.as_ptr().cast::<TOKEN_USER>() };
            let sid_length = unsafe { GetLengthSid(user.User.Sid) };
            assert_ne!(sid_length, 0);
            let acl_bytes = mem::size_of::<ACL>() + mem::size_of::<SYSTEM_AUDIT_ACE>()
                - mem::size_of::<u32>()
                + sid_length as usize;
            let mut acl_storage = vec![0usize; acl_bytes.div_ceil(mem::size_of::<usize>())];
            let acl = acl_storage.as_mut_ptr().cast::<ACL>();
            assert_ne!(
                unsafe { InitializeAcl(acl, acl_bytes as u32, ACL_REVISION) },
                0
            );
            assert_ne!(
                unsafe {
                    AddAuditAccessAceEx(acl, ACL_REVISION, 0, FILE_ALL_ACCESS, user.User.Sid, 1, 1)
                },
                0
            );
            let mut descriptor = SECURITY_DESCRIPTOR::default();
            assert_ne!(
                unsafe { InitializeSecurityDescriptor((&raw mut descriptor).cast(), 1) },
                0
            );
            assert_ne!(
                unsafe { SetSecurityDescriptorSacl((&raw mut descriptor).cast(), 1, acl, 0) },
                0
            );
            assert_ne!(
                unsafe {
                    SetSecurityDescriptorControl(
                        (&raw mut descriptor).cast(),
                        SE_SACL_PROTECTED,
                        SE_SACL_PROTECTED,
                    )
                },
                0
            );
            self_relative_descriptor(&mut descriptor)
        }

        fn self_relative_descriptor(descriptor: &mut SECURITY_DESCRIPTOR) -> Vec<u8> {
            let mut relative_length = 0;
            assert_eq!(
                unsafe {
                    windows_sys::Win32::Security::MakeSelfRelativeSD(
                        ptr::from_mut(descriptor).cast(),
                        ptr::null_mut(),
                        &raw mut relative_length,
                    )
                },
                0
            );
            assert_eq!(
                unsafe { GetLastError() },
                windows_sys::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER
            );
            let mut relative = vec![0; relative_length as usize];
            assert_ne!(
                unsafe {
                    windows_sys::Win32::Security::MakeSelfRelativeSD(
                        ptr::from_mut(descriptor).cast(),
                        relative.as_mut_ptr().cast(),
                        &raw mut relative_length,
                    )
                },
                0
            );
            relative
        }

        fn set_current_user_audit_sacl(file: &File) {
            let descriptor = current_user_audit_descriptor();
            assert_ne!(
                unsafe {
                    SetKernelObjectSecurity(
                        file.as_raw_handle() as HANDLE,
                        SACL_SECURITY_INFORMATION | PROTECTED_SACL_SECURITY_INFORMATION,
                        descriptor.as_ptr().cast_mut().cast(),
                    )
                },
                0
            );
        }

        #[test]
        fn audit_sacl_completion_comparison_preserves_policy_and_capture_presence() {
            use windows_sys::Win32::Security::{
                SE_SACL_AUTO_INHERITED, SE_SACL_AUTO_INHERIT_REQ, SE_SACL_DEFAULTED,
            };
            let expected = current_user_audit_descriptor();
            let mut completed = expected.clone();
            assert_ne!(
                unsafe {
                    SetSecurityDescriptorControl(
                        completed.as_mut_ptr().cast(),
                        SE_SACL_AUTO_INHERITED,
                        SE_SACL_AUTO_INHERITED,
                    )
                },
                0
            );
            assert!(
                queried_descriptors_match(&completed, &expected, SACL_SECURITY_INFORMATION)
                    .unwrap()
            );
            assert!(audit_sacls_match(Some(&completed), Some(&expected)).unwrap());
            assert!(!audit_sacls_match(None, Some(&expected)).unwrap());
            assert!(!audit_sacls_match(Some(&expected), None).unwrap());
            assert!(!queried_descriptors_match(
                &completed,
                &expected,
                SACL_SECURITY_INFORMATION | LABEL_SECURITY_INFORMATION
            )
            .unwrap());
            let sacl = u32::from_le_bytes(expected[12..16].try_into().unwrap()) as usize;
            assert_ne!(sacl, 0);
            for (field, at, bit) in [
                ("ACE type", sacl + 8, 1),
                ("audit success flag", sacl + 9, 0x40),
                ("audit inheritance flag", sacl + 9, INHERIT_ONLY_ACE as u8),
                ("audit access mask", sacl + 12, 1),
                ("audit principal SID", expected.len() - 1, 1),
            ] {
                let mut changed = expected.clone();
                changed[at] ^= bit;
                assert!(
                    !audit_sacls_match(Some(&changed), Some(&expected)).unwrap(),
                    "{field} mutation was accepted"
                );
                for information in [ATTRIBUTE_SECURITY_INFORMATION, SCOPE_SECURITY_INFORMATION] {
                    assert!(!queried_descriptors_match(&changed, &expected, information).unwrap());
                }
            }
            for flag in [
                SE_SACL_PROTECTED,
                SE_SACL_DEFAULTED,
                SE_SACL_AUTO_INHERIT_REQ,
            ] {
                let mut changed = expected.clone();
                let control = u16::from_le_bytes(changed[2..4].try_into().unwrap()) ^ flag;
                changed[2..4].copy_from_slice(&control.to_le_bytes());
                assert!(!audit_sacls_match(Some(&changed), Some(&expected)).unwrap());
                for information in [ATTRIBUTE_SECURITY_INFORMATION, SCOPE_SECURITY_INFORMATION] {
                    assert!(!queried_descriptors_match(&changed, &expected, information).unwrap());
                }
            }
        }

        #[test]
        fn empty_audit_sacl_comparison_preserves_presence_controls_and_other_selectors() {
            use windows_sys::Win32::Security::{
                SECURITY_DESCRIPTOR_RELATIVE, SE_SACL_AUTO_INHERITED, SE_SACL_AUTO_INHERIT_REQ,
                SE_SACL_DEFAULTED, SE_SACL_PRESENT,
            };
            let mut acl = ACL::default();
            assert_ne!(
                unsafe { InitializeAcl(&raw mut acl, mem::size_of::<ACL>() as u32, ACL_REVISION) },
                0
            );
            let mut descriptor = SECURITY_DESCRIPTOR::default();
            assert_ne!(
                unsafe { InitializeSecurityDescriptor((&raw mut descriptor).cast(), 1) },
                0
            );
            assert_ne!(
                unsafe {
                    SetSecurityDescriptorSacl((&raw mut descriptor).cast(), 1, &raw mut acl, 0)
                },
                0
            );
            let mut empty = self_relative_descriptor(&mut descriptor);
            assert_ne!(
                unsafe {
                    SetSecurityDescriptorControl(
                        empty.as_mut_ptr().cast(),
                        SE_SACL_AUTO_INHERITED,
                        SE_SACL_AUTO_INHERITED,
                    )
                },
                0
            );
            assert_ne!(
                unsafe {
                    SetSecurityDescriptorSacl((&raw mut descriptor).cast(), 1, ptr::null_mut(), 0)
                },
                0
            );
            let null = self_relative_descriptor(&mut descriptor);
            let original = (empty.clone(), null.clone());
            assert!(audit_descriptors_match(&empty, &null).unwrap());
            assert!(audit_descriptors_match(&null, &empty).unwrap());
            assert!(queried_descriptors_match(&empty, &null, SACL_SECURITY_INFORMATION).unwrap());
            assert!(audit_sacls_match(Some(&empty), Some(&null)).unwrap());
            assert!(!audit_sacls_match(None, Some(&null)).unwrap());
            assert!(!audit_sacls_match(Some(&empty), None).unwrap());
            for information in [
                LABEL_SECURITY_INFORMATION,
                ATTRIBUTE_SECURITY_INFORMATION,
                SCOPE_SECURITY_INFORMATION,
                SACL_SECURITY_INFORMATION | LABEL_SECURITY_INFORMATION,
            ] {
                assert!(!queried_descriptors_match(&empty, &null, information).unwrap());
            }
            assert!(!access_descriptors_match(&empty, &null).unwrap());
            assert!(!audit_descriptors_match(&current_user_audit_descriptor(), &null).unwrap());
            for flag in [
                SE_SACL_PRESENT,
                SE_SACL_PROTECTED,
                SE_SACL_DEFAULTED,
                SE_SACL_AUTO_INHERIT_REQ,
            ] {
                let mut changed = null.clone();
                let control = u16::from_le_bytes(changed[2..4].try_into().unwrap()) ^ flag;
                changed[2..4].copy_from_slice(&control.to_le_bytes());
                assert!(!audit_descriptors_match(&empty, &changed).unwrap());
            }
            let header_size = mem::size_of::<SECURITY_DESCRIPTOR_RELATIVE>();
            for at in [
                header_size,
                header_size + 1,
                header_size + 2,
                header_size + 4,
            ] {
                let mut changed = empty.clone();
                changed[at] ^= 1;
                assert!(!audit_descriptors_match(&changed, &null).unwrap());
            }
            let mut extra_layout = empty.clone();
            extra_layout.push(0);
            assert!(!audit_descriptors_match(&extra_layout, &null).unwrap());
            for offset in [
                mem::offset_of!(SECURITY_DESCRIPTOR_RELATIVE, Owner),
                mem::offset_of!(SECURITY_DESCRIPTOR_RELATIVE, Group),
                mem::offset_of!(SECURITY_DESCRIPTOR_RELATIVE, Dacl),
            ] {
                let mut changed = empty.clone();
                changed[offset] = header_size as u8;
                assert!(!audit_descriptors_match(&changed, &null).unwrap());
            }
            assert_eq!((empty, null), original);
        }

        fn resource_policy_descriptor(information: u32, mut value: u64) -> Vec<u8> {
            use windows_sys::Win32::Security::{
                AddResourceAttributeAce, AddScopedPolicyIDAce, GetSidSubAuthority, InitializeSid,
                WinWorldSid, CLAIM_SECURITY_ATTRIBUTES_INFORMATION,
                CLAIM_SECURITY_ATTRIBUTE_TYPE_UINT64, CLAIM_SECURITY_ATTRIBUTE_V1, SID,
                SID_IDENTIFIER_AUTHORITY,
            };
            let mut storage = vec![0usize; 4096usize.div_ceil(mem::size_of::<usize>())];
            let acl = storage.as_mut_ptr().cast::<ACL>();
            assert_ne!(unsafe { InitializeAcl(acl, 4096, ACL_REVISION) }, 0);
            match information {
                ATTRIBUTE_SECURITY_INFORMATION => {
                    let sid = well_known_sid(WinWorldSid).unwrap();
                    let mut name: Vec<u16> = "fesTerm.fixture\0".encode_utf16().collect();
                    let mut attribute = CLAIM_SECURITY_ATTRIBUTE_V1 {
                        Name: name.as_mut_ptr(),
                        ValueType: CLAIM_SECURITY_ATTRIBUTE_TYPE_UINT64,
                        ValueCount: 1,
                        ..Default::default()
                    };
                    attribute.Values.pUint64 = &raw mut value;
                    let mut attributes = CLAIM_SECURITY_ATTRIBUTES_INFORMATION {
                        Version: 1,
                        AttributeCount: 1,
                        ..Default::default()
                    };
                    attributes.Attribute.pAttributeV1 = &raw mut attribute;
                    let mut used = 0;
                    assert_ne!(
                        unsafe {
                            AddResourceAttributeAce(
                                acl,
                                ACL_REVISION,
                                0,
                                0,
                                sid.as_ptr().cast_mut().cast(),
                                &raw mut attributes,
                                &raw mut used,
                            )
                        },
                        0
                    );
                }
                SCOPE_SECURITY_INFORMATION => {
                    let authority = SID_IDENTIFIER_AUTHORITY {
                        Value: [0, 0, 0, 0, 0, 17],
                    };
                    let mut sid = SID::default();
                    assert_ne!(
                        unsafe { InitializeSid((&raw mut sid).cast(), &raw const authority, 1) },
                        0
                    );
                    let subauthority = unsafe { GetSidSubAuthority((&raw mut sid).cast(), 0) };
                    assert!(!subauthority.is_null());
                    unsafe { *subauthority = u32::try_from(value).unwrap() };
                    assert_ne!(
                        unsafe {
                            AddScopedPolicyIDAce(acl, ACL_REVISION, 0, 0, (&raw mut sid).cast())
                        },
                        0
                    );
                }
                _ => panic!("unexpected policy fixture selector"),
            }
            let mut descriptor = SECURITY_DESCRIPTOR::default();
            assert_ne!(
                unsafe { InitializeSecurityDescriptor((&raw mut descriptor).cast(), 1) },
                0
            );
            assert_ne!(
                unsafe { SetSecurityDescriptorSacl((&raw mut descriptor).cast(), 1, acl, 0) },
                0
            );
            self_relative_descriptor(&mut descriptor)
        }

        #[test]
        fn sacl_family_comparison_preserves_resource_claims_and_central_policy() {
            use windows_sys::Win32::Security::{
                SE_SACL_AUTO_INHERITED, SE_SACL_AUTO_INHERIT_REQ, SE_SACL_DEFAULTED,
                SE_SACL_PRESENT,
            };
            for information in [ATTRIBUTE_SECURITY_INFORMATION, SCOPE_SECURITY_INFORMATION] {
                let expected = resource_policy_descriptor(information, 1);
                let changed_policy = resource_policy_descriptor(information, 2);
                assert!(
                    !queried_descriptors_match(&changed_policy, &expected, information).unwrap()
                );
                let mut completed = expected.clone();
                assert_ne!(
                    unsafe {
                        SetSecurityDescriptorControl(
                            completed.as_mut_ptr().cast(),
                            SE_SACL_AUTO_INHERITED,
                            SE_SACL_AUTO_INHERITED,
                        )
                    },
                    0
                );
                assert!(queried_descriptors_match(&completed, &expected, information).unwrap());
                assert!(!queried_descriptors_match(
                    &completed,
                    &expected,
                    information | SACL_SECURITY_INFORMATION
                )
                .unwrap());
                for flag in [
                    SE_SACL_PRESENT,
                    SE_SACL_PROTECTED,
                    SE_SACL_DEFAULTED,
                    SE_SACL_AUTO_INHERIT_REQ,
                ] {
                    let mut changed = expected.clone();
                    let control = u16::from_le_bytes(changed[2..4].try_into().unwrap()) ^ flag;
                    changed[2..4].copy_from_slice(&control.to_le_bytes());
                    assert!(!queried_descriptors_match(&changed, &expected, information).unwrap());
                }
            }
            let directory = TemporaryDirectory::new();
            let target = create_current_user_only_file_exclusive(
                &directory.handle(),
                Path::new("target.md"),
            )
            .unwrap();
            let before = security_descriptor(&target, SCOPE_SECURITY_INFORMATION).unwrap();
            let policy = resource_policy_descriptor(SCOPE_SECURITY_INFORMATION, 1);
            let error =
                apply_security_descriptor_if_changed(&target, SCOPE_SECURITY_INFORMATION, &policy)
                    .unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
            assert!(security_descriptor(&target, SCOPE_SECURITY_INFORMATION).unwrap() == before);
        }

        #[test]
        fn alternate_data_streams_are_detected_and_refused() {
            let directory = TemporaryDirectory::new();
            let directory_handle = directory.handle();
            let mut target =
                create_current_user_only_file(&directory_handle, Path::new("target.md")).unwrap();
            target.write_all(b"content").unwrap();
            target.sync_all().unwrap();
            fs::write(
                directory.0.join("target.md:Zone.Identifier"),
                b"[ZoneTransfer]\r\nZoneId=3\r\n",
            )
            .unwrap();
            let metadata = security_metadata(&target).unwrap();
            assert!(metadata.has_named_streams());
            let replacement =
                create_current_user_only_file(&directory_handle, Path::new("replacement.md"))
                    .unwrap();

            let error = apply_security_metadata(&replacement, &metadata).unwrap_err();

            assert_eq!(error.kind(), io::ErrorKind::Unsupported);
        }

        #[test]
        fn staging_parent_rejects_a_dacl_that_allows_child_substitution() {
            let directory = TemporaryDirectory::new();
            let directory_handle = OpenOptions::new()
                .access_mode(GENERIC_READ | WRITE_DAC)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
                .open(&directory.0)
                .unwrap();
            assert!(secure_staging_parent(&directory_handle).unwrap().is_some());
            assert!(trusted_private_storage_ancestor(&directory_handle).is_ok());

            make_unprotected(&directory_handle);

            assert!(secure_staging_parent(&directory_handle).unwrap().is_none());
            assert_eq!(
                trusted_private_storage_ancestor(&directory_handle)
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::PermissionDenied
            );
        }

        #[test]
        fn staging_parent_trust_excludes_other_well_known_service_owners() {
            let mut token = ptr::null_mut();
            assert_ne!(
                unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) },
                0
            );
            let token = unsafe { OwnedHandle::from_raw_handle(token) };
            let user = token_information(token.as_raw_handle(), TokenUser).unwrap();
            let user = unsafe { &*user.as_ptr().cast::<TOKEN_USER>() };
            let system = well_known_sid(WinLocalSystemSid).unwrap();
            let administrators = well_known_sid(WinBuiltinAdministratorsSid).unwrap();
            let network_service = well_known_sid(WinNetworkServiceSid).unwrap();

            assert!(!trusted_parent_sid(
                network_service.as_ptr().cast_mut().cast(),
                user.User.Sid,
                &system,
                &administrators,
                None,
            ));
        }

        #[test]
        fn inherited_runtime_dacl_allows_only_user_system_and_administrators() {
            const INHERITED_ACE: u32 = 0x10;

            let directory = TemporaryDirectory::new();
            let handle = OpenOptions::new()
                .access_mode(GENERIC_READ | WRITE_DAC)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
                .open(&directory.0)
                .unwrap();
            let mut token = ptr::null_mut();
            assert_ne!(
                unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) },
                0
            );
            let token = unsafe { OwnedHandle::from_raw_handle(token) };
            let user = token_information(token.as_raw_handle(), TokenUser).unwrap();
            let user = unsafe { &*user.as_ptr().cast::<TOKEN_USER>() };
            let system = well_known_sid(WinLocalSystemSid).unwrap();
            let administrators = well_known_sid(WinBuiltinAdministratorsSid).unwrap();
            let ordinary_users = well_known_sid(WinBuiltinUsersSid).unwrap();

            let set_inherited_dacl = |file: &File, sids: &[*mut core::ffi::c_void]| {
                let mut storage = [0usize; 512];
                let acl = storage.as_mut_ptr().cast::<ACL>();
                assert_ne!(
                    unsafe { InitializeAcl(acl, mem::size_of_val(&storage) as u32, ACL_REVISION) },
                    0
                );
                for sid in sids {
                    assert_ne!(
                        unsafe {
                            AddAccessAllowedAceEx(
                                acl,
                                ACL_REVISION,
                                INHERITED_ACE,
                                FILE_ALL_ACCESS,
                                *sid,
                            )
                        },
                        0
                    );
                }
                let mut descriptor = SECURITY_DESCRIPTOR::default();
                assert_ne!(
                    unsafe { InitializeSecurityDescriptor((&raw mut descriptor).cast(), 1) },
                    0
                );
                assert_ne!(
                    unsafe { SetSecurityDescriptorDacl((&raw mut descriptor).cast(), 1, acl, 0) },
                    0
                );
                assert_ne!(
                    unsafe {
                        SetKernelObjectSecurity(
                            file.as_raw_handle(),
                            DACL_SECURITY_INFORMATION,
                            (&raw mut descriptor).cast(),
                        )
                    },
                    0
                );
            };

            let trusted_sids = [
                user.User.Sid,
                system.as_ptr().cast_mut().cast(),
                administrators.as_ptr().cast_mut().cast(),
            ];
            set_inherited_dacl(&handle, &trusted_sids);
            assert!(is_current_user_system_and_administrators_only(&handle).unwrap());
            assert!(
                !is_current_user_only(&handle).unwrap(),
                "the directory is accepted without claiming the exact private-DACL policy"
            );

            let path = directory.0.join("state.json");
            fs::write(&path, b"state").unwrap();
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .access_mode(GENERIC_READ | WRITE_DAC)
                .open(&path)
                .unwrap();
            set_inherited_dacl(&file, &trusted_sids);
            assert!(
                is_current_user_system_and_administrators_only(&file).unwrap(),
                "an inherited sessiond state file must remain usable"
            );
            assert!(!is_current_user_only(&file).unwrap());

            let untrusted_sids = [
                user.User.Sid,
                system.as_ptr().cast_mut().cast(),
                administrators.as_ptr().cast_mut().cast(),
                ordinary_users.as_ptr().cast_mut().cast(),
            ];
            set_inherited_dacl(&handle, &untrusted_sids);
            set_inherited_dacl(&file, &untrusted_sids);
            assert!(
                !is_current_user_system_and_administrators_only(&handle).unwrap(),
                "an ordinary user-group grant must still refuse runtime state"
            );
            assert!(
                !is_current_user_system_and_administrators_only(&file).unwrap(),
                "an ordinary user-group grant must still refuse runtime files"
            );
        }

        #[test]
        fn private_storage_ancestor_trust_adds_only_the_exact_servicing_sid() {
            let mut token = ptr::null_mut();
            assert_ne!(
                unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) },
                0
            );
            let token = unsafe { OwnedHandle::from_raw_handle(token) };
            let user = token_information(token.as_raw_handle(), TokenUser).unwrap();
            let user = unsafe { &*user.as_ptr().cast::<TOKEN_USER>() };
            let system = well_known_sid(WinLocalSystemSid).unwrap();
            let administrators = well_known_sid(WinBuiltinAdministratorsSid).unwrap();
            let servicing = trusted_installer_sid().unwrap();
            assert!(!trusted_parent_sid(
                servicing.as_ptr().cast_mut().cast(),
                user.User.Sid,
                &system,
                &administrators,
                None,
            ));
            assert!(trusted_parent_sid(
                servicing.as_ptr().cast_mut().cast(),
                user.User.Sid,
                &system,
                &administrators,
                Some(&servicing),
            ));
            for kind in [
                windows_sys::Win32::Security::WinLocalServiceSid,
                WinNetworkServiceSid,
                windows_sys::Win32::Security::WinBuiltinUsersSid,
                windows_sys::Win32::Security::WinWorldSid,
            ] {
                let sid = well_known_sid(kind).unwrap();
                assert!(!trusted_parent_sid(
                    sid.as_ptr().cast_mut().cast(),
                    user.User.Sid,
                    &system,
                    &administrators,
                    Some(&servicing),
                ));
            }
        }

        #[test]
        fn private_storage_ancestors_refuse_foreign_directory_delete_access() {
            let directory = TemporaryDirectory::new();
            let handle = OpenOptions::new()
                .access_mode(GENERIC_READ | WRITE_DAC)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
                .open(&directory.0)
                .unwrap();
            let mut token = ptr::null_mut();
            assert_ne!(
                unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) },
                0
            );
            let token = unsafe { OwnedHandle::from_raw_handle(token) };
            let user = token_information(token.as_raw_handle(), TokenUser).unwrap();
            let user = unsafe { &*user.as_ptr().cast::<TOKEN_USER>() };
            let everyone = well_known_sid(windows_sys::Win32::Security::WinWorldSid).unwrap();
            let mut storage = [0usize; 128];
            let acl = storage.as_mut_ptr().cast::<ACL>();
            assert_ne!(
                unsafe { InitializeAcl(acl, mem::size_of_val(&storage) as u32, ACL_REVISION) },
                0
            );
            for (sid, access) in [
                (user.User.Sid, FILE_ALL_ACCESS),
                (everyone.as_ptr().cast_mut().cast(), DELETE),
            ] {
                assert_ne!(
                    unsafe { AddAccessAllowedAceEx(acl, ACL_REVISION, 0, access, sid) },
                    0
                );
            }
            let mut descriptor = SECURITY_DESCRIPTOR::default();
            assert_ne!(
                unsafe { InitializeSecurityDescriptor((&raw mut descriptor).cast(), 1) },
                0
            );
            assert_ne!(
                unsafe { SetSecurityDescriptorDacl((&raw mut descriptor).cast(), 1, acl, 0) },
                0
            );
            assert_ne!(
                unsafe {
                    SetKernelObjectSecurity(
                        handle.as_raw_handle() as HANDLE,
                        DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                        (&raw mut descriptor).cast(),
                    )
                },
                0
            );
            assert!(secure_staging_parent(&handle).unwrap().is_some());
            assert_eq!(
                trusted_private_storage_ancestor(&handle)
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::PermissionDenied
            );

            let file = create_current_user_only_file(&handle, Path::new("legacy.lock")).unwrap();
            assert!(trusted_legacy_lock_file(&file).is_ok());
            assert_ne!(
                unsafe {
                    SetKernelObjectSecurity(
                        file.as_raw_handle() as HANDLE,
                        DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                        (&raw mut descriptor).cast(),
                    )
                },
                0
            );
            assert_eq!(
                trusted_legacy_lock_file(&file).unwrap_err().kind(),
                io::ErrorKind::PermissionDenied
            );
        }

        #[test]
        fn pinned_legacy_lock_allows_ordinary_open_but_not_deletion() {
            let directory = TemporaryDirectory::new();
            let parent = directory.handle();
            drop(create_current_user_only_file(&parent, Path::new("legacy.lock")).unwrap());
            let lock =
                open_lock_no_reparse_without_delete_sharing(&parent, Path::new("legacy.lock"))
                    .unwrap();
            assert!(trusted_legacy_lock_file(&lock).is_ok());
            let ordinary = OpenOptions::new()
                .read(true)
                .write(true)
                .open(directory.0.join("legacy.lock"))
                .unwrap();
            assert!(fs::remove_file(directory.0.join("legacy.lock")).is_err());
            drop(ordinary);
            drop(lock);
            fs::remove_file(directory.0.join("legacy.lock")).unwrap();
        }

        #[test]
        fn private_state_read_write_and_replacement_preserve_protected_dacl() {
            use std::io::{Read, Seek, Write};
            let root_path = std::env::current_dir().unwrap();
            let root = lock_directory_path_without_delete_sharing(&root_path).unwrap();
            let name = format!(
                ".windows-private-state-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            );
            let directory = create_current_user_only_directory(&root, Path::new(&name)).unwrap();
            let mut first = create_current_user_only_file(&directory, Path::new("state")).unwrap();
            first.write_all(b"old").unwrap();
            let mut opened =
                open_file_read_write_no_reparse(&directory, Path::new("state")).unwrap();
            assert!(is_current_user_only(&opened).unwrap());
            opened.rewind().unwrap();
            opened.write_all(b"new").unwrap();
            opened.rewind().unwrap();
            let mut updated = Vec::new();
            opened.read_to_end(&mut updated).unwrap();
            assert_eq!(updated, b"new");
            // Match checkpoint publication: validation handles close first.
            drop(opened);
            drop(first);
            let mut second =
                create_current_user_only_file(&directory, Path::new("staging")).unwrap();
            second.write_all(b"replacement").unwrap();
            second.sync_all().unwrap();
            replace_private_file(&second, &directory, Path::new("state")).unwrap();
            let mut replaced = open_file_no_reparse(&directory, Path::new("state")).unwrap();
            let mut bytes = Vec::new();
            replaced.read_to_end(&mut bytes).unwrap();
            assert_eq!(bytes, b"replacement");
            assert!(is_current_user_only(&replaced).unwrap());
            make_unprotected(&second);
            assert!(!is_current_user_only(&second).unwrap());
            drop(replaced);
            drop(second);
            drop(directory);
            std::fs::remove_dir_all(root_path.join(name)).unwrap();
        }

        fn make_unprotected(file: &File) {
            let mut descriptor = SECURITY_DESCRIPTOR::default();
            assert_ne!(
                unsafe { InitializeSecurityDescriptor((&raw mut descriptor).cast(), 1) },
                0
            );
            assert_ne!(
                unsafe {
                    SetSecurityDescriptorDacl((&raw mut descriptor).cast(), 1, ptr::null_mut(), 0)
                },
                0
            );
            assert_ne!(
                unsafe {
                    SetKernelObjectSecurity(
                        file.as_raw_handle() as HANDLE,
                        DACL_SECURITY_INFORMATION,
                        (&raw mut descriptor).cast(),
                    )
                },
                0
            );
        }

        #[test]
        fn pathname_substitution_cannot_replace_the_native_created_directory_handle() {
            let directory = TemporaryDirectory::new();
            let directory_handle = directory.handle();
            let staging = directory.0.join("private.stage");
            let stolen = directory.0.join("stolen.stage");
            let staging_handle =
                create_current_user_only_directory(&directory_handle, Path::new("private.stage"))
                    .unwrap();
            fs::rename(&staging, &stolen).unwrap();
            fs::create_dir(&staging).unwrap();

            let child =
                create_current_user_only_file(&staging_handle, Path::new("unwritten.tmp")).unwrap();

            assert_current_user_only_dacl(&staging_handle);
            assert_current_user_only_dacl(&child);
            assert_eq!(child.metadata().unwrap().len(), 0);
            assert!(stolen.join("unwritten.tmp").is_file());
            assert!(!staging.join("unwritten.tmp").exists());
        }

        #[test]
        fn handle_bound_deletion_removes_only_the_retained_directory_object() {
            let directory = TemporaryDirectory::new();
            let directory_handle = directory.handle();
            let staging = directory.0.join("private.stage");
            let moved = directory.0.join("moved.stage");
            let staging_handle =
                create_current_user_only_directory(&directory_handle, Path::new("private.stage"))
                    .unwrap();
            fs::rename(&staging, &moved).unwrap();
            fs::create_dir(&staging).unwrap();

            delete_directory_by_handle(&staging_handle).unwrap();
            drop(staging_handle);

            assert!(!moved.exists());
            assert!(staging.is_dir());
        }

        #[test]
        fn directory_path_lock_prevents_parent_rename_until_release() {
            let directory = TemporaryDirectory::new();
            let parent = directory.0.join("parent");
            let moved = directory.0.join("moved");
            fs::create_dir(&parent).unwrap();
            let lock = lock_directory_path_without_delete_sharing(&parent).unwrap();

            let error = fs::rename(&parent, &moved).unwrap_err();
            assert!(matches!(
                error.raw_os_error(),
                Some(code) if code == ERROR_SHARING_VIOLATION as i32
            ));

            drop(lock);
            fs::rename(&parent, &moved).unwrap();
        }

        #[test]
        fn unprotected_created_directory_is_rejected_before_child_creation() {
            let directory = TemporaryDirectory::new();
            let directory_handle = directory.handle();
            BEFORE_PRIVATE_OBJECT_VERIFICATION.with(|slot| {
                *slot.borrow_mut() = Some(Box::new(make_unprotected));
            });

            let result =
                create_current_user_only_directory(&directory_handle, Path::new("private.stage"));

            assert_eq!(result.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
            assert!(
                fs::read_dir(directory.0.join("private.stage"))
                    .unwrap()
                    .next()
                    .is_none(),
                "a rejected staging handle must never be used to create a child"
            );
        }

        #[test]
        fn reviewed_ordinary_directory_move_and_delete_preserve_collision_and_refuse_new_child() {
            let directory = TemporaryDirectory::new();
            let parent = directory.handle();
            fs::create_dir(directory.0.join("reviewed")).unwrap();
            fs::create_dir(directory.0.join("foreign")).unwrap();
            fs::write(directory.0.join("foreign/owned"), b"foreign bytes").unwrap();
            fs::write(directory.0.join("file"), b"regular bytes").unwrap();
            assert!(open_reviewed_directory_for_move(&parent, Path::new("file")).is_err());
            let retained = open_directory_no_reparse(&parent, Path::new("reviewed")).unwrap();
            let mover = open_reviewed_directory_for_move(&parent, Path::new("reviewed")).unwrap();
            assert!(
                remove_reviewed_file(&mover).is_err(),
                "file removal cannot accept a directory"
            );
            assert!(
                rename_reviewed_directory_noreplace(&mover, &parent, Path::new("foreign")).is_err()
            );
            assert!(same_file_identity(&retained, &mover).unwrap());
            assert_eq!(
                fs::read(directory.0.join("foreign/owned")).unwrap(),
                b"foreign bytes"
            );
            rename_reviewed_directory_noreplace(&mover, &parent, Path::new("captured")).unwrap();
            assert!(!directory.0.join("reviewed").exists());
            fs::write(directory.0.join("captured/new-child"), b"new child bytes").unwrap();
            assert_eq!(
                remove_reviewed_empty_directory(&mover).unwrap_err().kind(),
                io::ErrorKind::DirectoryNotEmpty
            );
            assert_eq!(
                fs::read(directory.0.join("captured/new-child")).unwrap(),
                b"new child bytes"
            );
            fs::remove_file(directory.0.join("captured/new-child")).unwrap();
            remove_reviewed_empty_directory(&mover).unwrap();
            drop((mover, retained));
            assert!(!directory.0.join("captured").exists());
            assert_eq!(
                fs::read(directory.0.join("foreign/owned")).unwrap(),
                b"foreign bytes"
            );
            assert_eq!(
                fs::read(directory.0.join("file")).unwrap(),
                b"regular bytes"
            );
        }

        #[test]
        fn private_directory_archive_refuses_open_children_and_existing_target() {
            let directory = TemporaryDirectory::new();
            let parent = directory.handle();
            let source = create_current_user_only_directory(&parent, Path::new("source")).unwrap();
            let mover = open_private_directory_for_move(&parent, Path::new("source")).unwrap();
            rename_private_directory_noreplace(&mover, &parent, Path::new("empty-archive"))
                .unwrap();
            let child =
                create_current_user_only_file(&source, Path::new("installer.lock")).unwrap();
            assert!(
                rename_private_directory_noreplace(&mover, &parent, Path::new("archive")).is_err()
            );
            drop(child);
            rename_private_directory_noreplace(&mover, &parent, Path::new("archive")).unwrap();
            let collision =
                create_current_user_only_directory(&parent, Path::new("collision")).unwrap();
            assert!(
                rename_private_directory_noreplace(&mover, &parent, Path::new("collision"))
                    .is_err()
            );
            assert!(directory.0.join("archive").join("installer.lock").exists());
            assert!(same_file_identity(&source, &mover).unwrap());
            drop((mover, source, collision));
        }

        #[test]
        fn unprotected_created_child_is_rejected_before_caller_bytes_can_be_written() {
            let directory = TemporaryDirectory::new();
            let directory_handle = directory.handle();
            let staging_handle =
                create_current_user_only_directory(&directory_handle, Path::new("private.stage"))
                    .unwrap();
            BEFORE_PRIVATE_OBJECT_VERIFICATION.with(|slot| {
                *slot.borrow_mut() = Some(Box::new(make_unprotected));
            });

            let result = create_current_user_only_file(&staging_handle, Path::new("unwritten.tmp"));

            assert_eq!(result.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
            assert_eq!(
                fs::metadata(directory.0.join("private.stage/unwritten.tmp"))
                    .unwrap()
                    .len(),
                0,
                "verification must fail before a caller can receive a writable handle"
            );
        }

        #[test]
        fn exclusive_private_file_blocks_other_readers_after_its_dacl_is_broadened() {
            let directory = TemporaryDirectory::new();
            let directory_handle = directory.handle();
            let staging_handle =
                create_current_user_only_directory(&directory_handle, Path::new("private.stage"))
                    .unwrap();
            let staged =
                create_current_user_only_file_exclusive(&staging_handle, Path::new("payload"))
                    .unwrap();
            make_unprotected(&staged);

            let error = File::open(directory.0.join("private.stage/payload")).unwrap_err();

            assert_eq!(
                error.raw_os_error(),
                Some(ERROR_SHARING_VIOLATION as i32),
                "the staged payload must remain unreadable through a second handle"
            );
            restrict_to_current_user(&staged).unwrap();
        }

        #[test]
        fn exclusive_private_file_uses_a_transient_move_and_blocks_later_delete_access() {
            let directory = TemporaryDirectory::new();
            let directory_handle = directory.handle();
            let staging_handle =
                create_current_user_only_directory(&directory_handle, Path::new("private.stage"))
                    .unwrap();
            let staged =
                create_current_user_only_file_exclusive(&staging_handle, Path::new("payload"))
                    .unwrap();
            let expected = security_metadata(&staged).unwrap();
            let mover =
                open_file_no_reparse_for_move(&staging_handle, Path::new("payload")).unwrap();
            assert!(same_file_identity(&staged, &mover).unwrap());
            rename_file_noreplace(&mover, &directory_handle, Path::new("published.md")).unwrap();
            drop(mover);

            let verification =
                open_file_no_reparse_for_verification(&directory_handle, Path::new("published.md"))
                    .unwrap();

            assert!(same_file_identity(&staged, &verification).unwrap());
            assert!(security_metadata_matches(&verification, &expected).unwrap());
            let error = open_file_no_reparse_for_move(&directory_handle, Path::new("published.md"))
                .unwrap_err();
            assert_eq!(error.raw_os_error(), Some(ERROR_SHARING_VIOLATION as i32));
        }

        #[test]
        fn conditional_publication_follows_the_retained_directory_and_refuses_collisions() {
            let directory = TemporaryDirectory::new();
            let directory_handle = directory.handle();
            let staging =
                create_current_user_only_directory(&directory_handle, Path::new("stage")).unwrap();
            let destination =
                create_current_user_only_directory(&directory_handle, Path::new("destination"))
                    .unwrap();
            let retained_path = directory.0.join("retained");
            fs::rename(directory.0.join("destination"), &retained_path).unwrap();
            fs::create_dir(directory.0.join("destination")).unwrap();
            fs::write(directory.0.join("stage/payload"), b"published").unwrap();
            let mover = open_file_no_reparse_for_move(&staging, Path::new("payload")).unwrap();

            rename_file_noreplace(&mover, &destination, Path::new("x")).unwrap();

            assert_eq!(fs::read(retained_path.join("x")).unwrap(), b"published");
            assert!(!directory.0.join("destination/x").exists());
            fs::write(directory.0.join("stage/collision"), b"later").unwrap();
            let collision =
                open_file_no_reparse_for_move(&staging, Path::new("collision")).unwrap();
            let error =
                rename_file_noreplace(&collision, &destination, Path::new("x")).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
            assert_eq!(fs::read(retained_path.join("x")).unwrap(), b"published");
            assert_eq!(
                fs::read(directory.0.join("stage/collision")).unwrap(),
                b"later"
            );
            assert!(!directory.0.join("destination/x").exists());
        }

        #[test]
        fn captured_file_uses_transient_moves_and_a_final_pathname_lock() {
            let directory = TemporaryDirectory::new();
            fs::write(directory.0.join("original.md"), b"original").unwrap();
            let directory_handle = directory.handle();
            let captured =
                open_file_no_reparse_for_capture(&directory_handle, Path::new("original.md"))
                    .unwrap();
            let mover =
                open_file_no_reparse_for_move(&directory_handle, Path::new("original.md")).unwrap();
            assert!(same_file_identity(&captured, &mover).unwrap());

            let staging_handle =
                create_current_user_only_directory(&directory_handle, Path::new("private.stage"))
                    .unwrap();
            rename_file_noreplace(&mover, &staging_handle, Path::new("displaced")).unwrap();
            drop(mover);
            restrict_to_current_user(&captured).unwrap();

            let restorer =
                open_file_no_reparse_for_move(&staging_handle, Path::new("displaced")).unwrap();
            assert!(same_file_identity(&captured, &restorer).unwrap());
            rename_file_noreplace(&restorer, &directory_handle, Path::new("original.md")).unwrap();
            drop(restorer);
            let lock =
                open_file_no_reparse_for_verification(&directory_handle, Path::new("original.md"))
                    .unwrap();
            assert!(same_file_identity(&captured, &lock).unwrap());
            let error = open_file_no_reparse_for_move(&directory_handle, Path::new("original.md"))
                .unwrap_err();
            assert_eq!(error.raw_os_error(), Some(ERROR_SHARING_VIOLATION as i32));
        }

        #[test]
        fn security_capture_can_privatize_and_restore_a_displaced_original() {
            let directory = TemporaryDirectory::new();
            fs::write(directory.0.join("original.md"), b"original").unwrap();
            let directory_handle = directory.handle();
            let captured = open_file_no_reparse_for_capture_with_access(
                &directory_handle,
                Path::new("original.md"),
                0,
            )
            .unwrap();
            let information =
                OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
            let original_descriptor = security_descriptor(&captured, information).unwrap();
            let original_attributes = file_information(&captured).unwrap().dwFileAttributes;
            let staging =
                create_current_user_only_directory(&directory_handle, Path::new("private.stage"))
                    .unwrap();
            let mover =
                open_file_no_reparse_for_move(&directory_handle, Path::new("original.md")).unwrap();
            assert!(same_file_identity(&captured, &mover).unwrap());
            rename_file_noreplace(&mover, &staging, Path::new("displaced")).unwrap();
            drop(mover);

            restrict_to_current_user(&captured).unwrap();
            assert!(is_current_user_only(&captured).unwrap());
            if unsafe {
                SetKernelObjectSecurity(
                    captured.as_raw_handle() as HANDLE,
                    information,
                    original_descriptor.as_ptr().cast_mut().cast(),
                )
            } == 0
            {
                panic!(
                    "original access restoration failed: {}",
                    io::Error::last_os_error()
                );
            }
            assert_eq!(
                security_descriptor(&captured, information).unwrap(),
                original_descriptor
            );
            let attributes = FILE_BASIC_INFO {
                FileAttributes: settable_file_attributes(original_attributes),
                ..FILE_BASIC_INFO::default()
            };
            if unsafe {
                SetFileInformationByHandle(
                    captured.as_raw_handle() as HANDLE,
                    FileBasicInfo,
                    (&raw const attributes).cast(),
                    mem::size_of::<FILE_BASIC_INFO>() as u32,
                )
            } == 0
            {
                panic!(
                    "original attributes restoration failed: {}",
                    io::Error::last_os_error()
                );
            }
            assert_eq!(
                settable_file_attributes(file_information(&captured).unwrap().dwFileAttributes),
                settable_file_attributes(original_attributes)
            );

            let restorer = open_file_no_reparse_for_move(&staging, Path::new("displaced")).unwrap();
            assert!(same_file_identity(&captured, &restorer).unwrap());
            rename_file_noreplace(&restorer, &directory_handle, Path::new("original.md")).unwrap();
            drop(restorer);
            let locked =
                open_file_no_reparse_for_verification(&directory_handle, Path::new("original.md"))
                    .unwrap();
            assert!(same_file_identity(&captured, &locked).unwrap());
            let error = open_file_no_reparse_for_move(&directory_handle, Path::new("original.md"))
                .unwrap_err();
            assert_eq!(error.raw_os_error(), Some(ERROR_SHARING_VIOLATION as i32));
            assert_eq!(
                fs::read(directory.0.join("original.md")).unwrap(),
                b"original"
            );
        }

        fn copied_access_descriptor_fixture(shared_inheritance: bool) -> (Vec<u8>, Vec<u8>) {
            let directory = TemporaryDirectory::new();
            let root = directory.handle();
            let source = if shared_inheritance {
                fs::write(directory.0.join("source.md"), b"source").unwrap();
                let output = Command::new("icacls")
                    .arg(&directory.0)
                    .args(["/grant", "*S-1-1-0:(OI)(CI)(M)"])
                    .output()
                    .unwrap();
                assert!(output.status.success(), "icacls failed: {output:?}");
                open_file_no_reparse_for_capture(&root, Path::new("source.md")).unwrap()
            } else {
                create_current_user_only_file_exclusive(&root, Path::new("source.md")).unwrap()
            };
            let expected = security_descriptor(&source, ACCESS_INFORMATION).unwrap();
            let other_descriptors = [
                LABEL_SECURITY_INFORMATION,
                ATTRIBUTE_SECURITY_INFORMATION,
                SCOPE_SECURITY_INFORMATION,
            ]
            .map(|information| {
                (
                    information,
                    security_descriptor(&source, information).unwrap(),
                )
            });
            let staging =
                create_current_user_only_directory(&root, Path::new("private.stage")).unwrap();
            let payload =
                create_current_user_only_file_exclusive(&staging, Path::new("payload")).unwrap();
            apply_owner_group_dacl(&payload, &expected).unwrap();
            let actual = security_descriptor(&payload, ACCESS_INFORMATION).unwrap();
            for (information, descriptor) in &other_descriptors {
                assert_eq!(
                    security_descriptor(&payload, *information).unwrap(),
                    *descriptor,
                    "unrelated security descriptor {information:#x} changed"
                );
            }
            restrict_to_current_user(&payload).unwrap();
            assert!(is_current_user_only(&payload).unwrap());
            apply_owner_group_dacl(&payload, &expected).unwrap();
            let restored = security_descriptor(&payload, ACCESS_INFORMATION).unwrap();
            assert!(access_descriptors_match(&restored, &expected).unwrap());
            (expected, actual)
        }

        #[test]
        fn inherited_modify_access_descriptor_copy_matches_source() {
            let (expected, actual) = copied_access_descriptor_fixture(true);
            assert!(access_descriptors_match(&actual, &expected).unwrap());
        }

        #[test]
        fn protected_access_descriptor_copy_matches_source() {
            let (expected, actual) = copied_access_descriptor_fixture(false);
            assert!(access_descriptors_match(&actual, &expected).unwrap());
        }

        #[test]
        fn access_descriptor_comparison_rejects_access_bearing_mutations() {
            let (expected, actual) = copied_access_descriptor_fixture(false);
            assert!(access_descriptors_match(&actual, &expected).unwrap());
            let offset =
                |at: usize| u32::from_le_bytes(expected[at..at + 4].try_into().unwrap()) as usize;
            let owner = offset(4);
            let group = offset(8);
            let dacl = offset(16);
            assert!(owner != 0 && group != 0 && dacl != 0);
            let first_ace = dacl + 8;
            assert_eq!(expected[first_ace], 0);
            assert_eq!(
                u16::from_le_bytes(expected[dacl + 4..dacl + 6].try_into().unwrap()),
                1
            );
            for (label, position, bit) in [
                ("owner SID", owner + 8, 1u8),
                ("group SID", group + 8, 1),
                ("ACE access mask", first_ace + 4, 2),
                (
                    "ACE inherit-only flag",
                    first_ace + 1,
                    INHERIT_ONLY_ACE as u8,
                ),
                ("DACL protection", 3, (SE_DACL_PROTECTED >> 8) as u8),
                ("DACL defaulting", 2, 0x08),
                ("owner defaulting", 2, 0x01),
                ("group defaulting", 2, 0x02),
                ("auto-inheritance request", 3, 0x01),
                ("unexpected descriptor control", 2, 0x80),
            ] {
                let mut changed = expected.clone();
                changed[position] ^= bit;
                assert!(
                    !access_descriptors_match(&changed, &expected).unwrap(),
                    "{label} mutation was accepted"
                );
            }
            let mut null_dacl = expected.clone();
            null_dacl[16..20].fill(0);
            assert!(!access_descriptors_match(&null_dacl, &expected).unwrap());
            let mut changed_revision = expected.clone();
            changed_revision[dacl] = if expected[dacl] == 2 { 4 } else { 2 };
            assert!(!access_descriptors_match(&changed_revision, &expected).unwrap());
        }

        #[test]
        fn private_creation_and_conditional_publication_keep_the_current_user_only_dacl() {
            let directory = TemporaryDirectory::new();
            let directory_handle = directory.handle();
            let staging_handle =
                create_current_user_only_directory(&directory_handle, Path::new("private.stage"))
                    .unwrap();
            let _staging = TemporaryDirectory(directory.0.join("private.stage"));
            assert_current_user_only_dacl(&staging_handle);
            restrict_to_current_user(&staging_handle).unwrap();
            let mut unpublished =
                create_current_user_only_file(&staging_handle, Path::new("unpublished.tmp"))
                    .unwrap();
            unpublished.write_all(b"new").unwrap();
            unpublished.sync_all().unwrap();
            rename_file_noreplace(&unpublished, &directory_handle, Path::new("published.md"))
                .unwrap();
            assert_eq!(fs::read(directory.0.join("published.md")).unwrap(), b"new");

            let collision =
                create_current_user_only_file(&staging_handle, Path::new("collision.tmp")).unwrap();
            assert!(rename_file_noreplace(
                &collision,
                &directory_handle,
                Path::new("published.md")
            )
            .is_err());
            assert_eq!(fs::read(directory.0.join("published.md")).unwrap(), b"new");
            assert_current_user_only_dacl(&unpublished);
            let published =
                open_file_no_reparse(&directory_handle, Path::new("published.md")).unwrap();
            assert_current_user_only_dacl(&published);
        }

        #[test]
        #[ignore = "requires SeSecurityPrivilege; mandatory in the separate Windows privileged CI lane"]
        fn conditional_replacement_preserves_audit_metadata_and_private_dacl() {
            let _privilege = enable_security_privilege().unwrap();
            let directory = TemporaryDirectory::new();
            let directory_handle = directory.handle();
            let staging_handle =
                create_current_user_only_directory(&directory_handle, Path::new("private.stage"))
                    .unwrap();
            let staging = TemporaryDirectory(directory.0.join("private.stage"));
            assert_current_user_only_dacl(&staging_handle);
            let mut target =
                create_current_user_only_file_with_audit(&directory_handle, Path::new("target.md"))
                    .unwrap();
            target.write_all(b"before").unwrap();
            target.sync_all().unwrap();
            assert_current_user_only_dacl(&target);
            let target_security = security_metadata(&target).unwrap();

            let mut replacement = create_current_user_only_file_with_audit(
                &staging_handle,
                Path::new("replacement.tmp"),
            )
            .unwrap();
            replacement.write_all(b"after").unwrap();
            replacement.sync_all().unwrap();
            apply_security_metadata(&replacement, &target_security).unwrap();
            assert!(security_metadata_matches(&replacement, &target_security).unwrap());
            rename_file_noreplace(&target, &staging_handle, Path::new("original")).unwrap();
            rename_file_noreplace(&replacement, &directory_handle, Path::new("target.md")).unwrap();
            drop(replacement);

            let target = open_file_no_reparse_for_security_verification(
                &directory_handle,
                Path::new("target.md"),
            )
            .unwrap();
            assert_current_user_only_dacl(&target);
            assert!(security_metadata_matches(&target, &target_security).unwrap());
            assert!(open_file_no_reparse(&directory_handle, Path::new("target.md")).is_ok());
            assert_eq!(fs::read(directory.0.join("target.md")).unwrap(), b"after");
            assert_eq!(fs::read(staging.0.join("original")).unwrap(), b"before");
        }

        fn assert_current_user_only_dacl(file: &File) {
            let mut dacl = ptr::null_mut();
            let mut descriptor = ptr::null_mut();
            let status = unsafe {
                GetSecurityInfo(
                    file.as_raw_handle(),
                    SE_FILE_OBJECT,
                    DACL_SECURITY_INFORMATION,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    &raw mut dacl,
                    ptr::null_mut(),
                    &raw mut descriptor,
                )
            };
            assert_eq!(status, ERROR_SUCCESS);

            let mut control = 0;
            let mut revision = 0;
            assert_ne!(
                unsafe {
                    GetSecurityDescriptorControl(descriptor, &raw mut control, &raw mut revision)
                },
                0
            );
            assert_ne!(control & SE_DACL_PROTECTED, 0);

            let mut information = ACL_SIZE_INFORMATION::default();
            assert_ne!(
                unsafe {
                    GetAclInformation(
                        dacl,
                        (&raw mut information).cast(),
                        mem::size_of::<ACL_SIZE_INFORMATION>() as u32,
                        AclSizeInformation,
                    )
                },
                0
            );
            assert_eq!(information.AceCount, 1);

            let mut ace = ptr::null_mut();
            assert_ne!(unsafe { GetAce(dacl, 0, &raw mut ace) }, 0);
            let ace = unsafe { &*ace.cast::<ACCESS_ALLOWED_ACE>() };

            let mut token = ptr::null_mut();
            assert_ne!(
                unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) },
                0
            );
            let token = unsafe { OwnedHandle::from_raw_handle(token) };
            let user = token_information(token.as_raw_handle(), TokenUser).unwrap();
            let user = unsafe { &*user.as_ptr().cast::<TOKEN_USER>() };
            assert_ne!(
                unsafe { EqualSid((&raw const ace.SidStart).cast_mut().cast(), user.User.Sid) },
                0
            );
            assert!(current_user_only_security(file, user.User.Sid).unwrap());
            let _ = unsafe { LocalFree(descriptor) };
        }
    }
}

#[cfg(windows)]
pub use imp::retained_link::{RetainedDataLink, WindowsLinkTarget};

#[cfg(windows)]
pub use imp::{
    apply_security_metadata, create_current_user_only_directory, create_current_user_only_file,
    create_current_user_only_file_exclusive, create_current_user_only_file_exclusive_with_audit,
    create_current_user_only_file_with_audit, current_user_profile_and_path,
    current_user_service_context, delete_directory_by_handle, disable_std_handle_inheritance,
    enable_security_privilege, file_change_time, file_identity, file_link_count,
    is_current_user_only, is_current_user_system_and_administrators_only, lock_directory_for_sync,
    lock_directory_path_without_delete_sharing, open_absolute_data_directory,
    open_contained_data_directory, open_contained_data_file, open_directory_no_reparse,
    open_file_no_reparse, open_file_no_reparse_for_capture, open_file_no_reparse_for_move,
    open_file_no_reparse_for_security_capture, open_file_no_reparse_for_security_verification,
    open_file_no_reparse_for_verification, open_file_read_write_no_reparse,
    open_lock_no_reparse_without_delete_sharing, open_private_directory_for_move,
    open_reviewed_directory_for_move, opened_file_path, qualify_data_mutation_ancestor,
    remove_private_staging_file, remove_reviewed_empty_directory, remove_reviewed_file,
    rename_file_noreplace, rename_private_directory_noreplace, rename_reviewed_directory_noreplace,
    replace_private_file, require_local_disk_root, restrict_default_dacl_to_current_user,
    restrict_to_current_user, same_file_identity, secure_staging_parent, security_metadata,
    security_metadata_matches, staging_parent_matches, system_directory, trusted_legacy_lock_file,
    trusted_private_storage_ancestor, DefaultDaclGuard, SecurityMetadata, SecurityPrivilegeGuard,
    StagingParentSecurity, UnsupportedSecurityMetadata,
};

#[cfg(all(windows, feature = "test-support"))]
pub use imp::af_unix_test_fixture::AfUnixFixture;
