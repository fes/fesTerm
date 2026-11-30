//! Handle-bound Unix file-security metadata and conditional publication.

#![deny(unsafe_op_in_unsafe_fn)]

#[cfg(unix)]
mod private_diagnostic;
#[cfg(unix)]
pub use private_diagnostic::private_storage_diagnostic;

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod contained_data;
#[cfg(target_os = "linux")]
pub use contained_data::open_mutation_file_nofollow;
#[cfg(target_os = "macos")]
pub use contained_data::{
    macos_data_containment_supported, ownership_enforcing_data_filesystem,
    qualify_private_data_parent, qualify_private_data_parent_checked, PrivateDataParent,
};
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub use contained_data::{
    open_contained_data_directory, open_contained_data_file, pin_data_link,
    qualify_data_mutation_ancestor, same_data_object, RetainedDataLink,
};

#[cfg(all(unix, not(any(target_os = "macos", target_os = "linux"))))]
pub fn open_contained_data_directory(
    _: &std::fs::File,
    _: &std::path::Path,
) -> std::io::Result<std::fs::File> {
    Err(std::io::ErrorKind::Unsupported.into())
}
#[cfg(all(unix, not(any(target_os = "macos", target_os = "linux"))))]
pub fn open_contained_data_file(
    _: &std::fs::File,
    _: &std::path::Path,
) -> std::io::Result<std::fs::File> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(all(unix, not(any(target_os = "macos", target_os = "linux"))))]
pub fn qualify_data_mutation_ancestor(_: &std::fs::File) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}
#[cfg(all(unix, not(any(target_os = "macos", target_os = "linux"))))]
pub fn same_data_object(_: &std::fs::File, _: &std::fs::File) -> std::io::Result<bool> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(unix)]
mod imp {
    use crate::private_diagnostic::{private_error, private_postcondition, Operation};
    use std::{ffi::OsString, fs::File, io, os::unix::fs::MetadataExt, path::Path};
    #[cfg(not(target_os = "ios"))]
    use xattr::FileExt;

    const MAX_SECURITY_ATTRIBUTE_BYTES: usize = 8 * 1024 * 1024;

    /// Returns an ordinary user's OS identity, refusing elevated/setuid setup.
    pub fn current_user_id() -> io::Result<u32> {
        let effective = nix::unistd::Uid::effective();
        if effective.is_root() || effective != nix::unistd::Uid::current() {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        Ok(effective.as_raw())
    }

    /// Resolves the current user's home from the OS account database, not HOME.
    pub fn current_user_home() -> io::Result<std::path::PathBuf> {
        let uid = nix::unistd::Uid::from_raw(current_user_id()?);
        let user = nix::unistd::User::from_uid(uid)
            .map_err(io::Error::from)?
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        if !user.dir.is_absolute() {
            return Err(io::Error::from(io::ErrorKind::InvalidData));
        }
        Ok(user.dir)
    }

    /// Resolves the ordinary user's login shell from the OS account database.
    pub fn current_user_shell() -> io::Result<std::path::PathBuf> {
        let uid = nix::unistd::Uid::from_raw(current_user_id()?);
        let user = nix::unistd::User::from_uid(uid)
            .map_err(io::Error::from)?
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        if !user.shell.is_absolute() {
            return Err(io::Error::from(io::ErrorKind::InvalidData));
        }
        Ok(user.shell)
    }

    /// Resolves Apple's account-scoped cache location without trusting TMPDIR.
    /// The public confstr API may initialize the OS base directory. This helper
    /// creates no application/generation child and never repairs permissions.
    #[cfg(target_os = "macos")]
    pub fn current_user_cache_directory() -> io::Result<std::path::PathBuf> {
        use std::os::unix::ffi::OsStringExt;
        current_user_id()?;
        let mut bytes = [0_u8; 4096];
        // SAFETY: bytes is writable for its stated length; confstr returns the
        // required NUL-inclusive size, checked before interpreting the buffer.
        let length = unsafe {
            nix::libc::confstr(
                nix::libc::_CS_DARWIN_USER_CACHE_DIR,
                bytes.as_mut_ptr().cast(),
                bytes.len(),
            )
        };
        if length == 0
            || length > bytes.len()
            || bytes[length - 1] != 0
            || bytes[..length - 1].contains(&0)
        {
            return Err(io::Error::from(io::ErrorKind::InvalidData));
        }
        let path = std::path::PathBuf::from(OsString::from_vec(bytes[..length - 1].to_vec()));
        if !path.is_absolute() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        // Normalize the OS-provided /var alias once. Callers still validate
        // the resulting path through no-follow, owner/ACL-checked directory FDs.
        std::fs::canonicalize(path)
    }

    /// Checks effective write/search access without creating entries or reopening a path.
    pub fn writable_directory(directory: &File) -> io::Result<()> {
        current_user_id()?;
        // Android's faccessat lacks AT_EACCESS; use real credentials only
        // after confirming that both real and effective IDs are identical.
        #[cfg(target_os = "android")]
        let flags = {
            if nix::unistd::Gid::current() != nix::unistd::Gid::effective() {
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
            nix::fcntl::AtFlags::empty()
        };
        #[cfg(not(target_os = "android"))]
        let flags = nix::fcntl::AtFlags::AT_EACCESS;
        nix::unistd::faccessat(
            directory,
            ".",
            nix::unistd::AccessFlags::W_OK | nix::unistd::AccessFlags::X_OK,
            flags,
        )
        .map_err(io::Error::from)
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct SecurityMetadata {
        uid: u32,
        gid: u32,
        mode: u32,
        attributes: Vec<(OsString, Vec<u8>)>,
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        acl: Vec<u8>,
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct StagingParentSecurity {
        uid: u32,
        gid: u32,
        mode: u32,
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        acl: Vec<u8>,
    }

    pub fn security_metadata(file: &File) -> io::Result<SecurityMetadata> {
        let metadata = file.metadata()?;
        let attributes = security_attributes(file)?;
        Ok(SecurityMetadata {
            uid: metadata.uid(),
            gid: metadata.gid(),
            mode: metadata.mode() & 0o7777,
            attributes,
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            acl: apple_acl(file)?,
        })
    }

    #[cfg(not(target_os = "ios"))]
    fn security_attributes(file: &File) -> io::Result<Vec<(OsString, Vec<u8>)>> {
        let mut total = 0usize;
        let mut attributes = file
            .list_xattr()?
            .map(|name| {
                let value = file
                    .get_xattr(&name)?
                    .ok_or_else(|| io::Error::other("security attribute disappeared"))?;
                total = total
                    .checked_add(name.len())
                    .and_then(|total| total.checked_add(value.len()))
                    .ok_or_else(|| io::Error::other("security metadata is too large"))?;
                if total > MAX_SECURITY_ATTRIBUTE_BYTES {
                    return Err(io::Error::other("security metadata is too large"));
                }
                Ok((name, value))
            })
            .collect::<io::Result<Vec<_>>>()?;
        attributes.sort_by(|left, right| left.0.cmp(&right.0));
        Ok(attributes)
    }

    #[cfg(target_os = "ios")]
    fn security_attributes(file: &File) -> io::Result<Vec<(OsString, Vec<u8>)>> {
        use std::{ffi::CString, os::fd::AsRawFd, os::unix::ffi::OsStringExt};

        fn read_attribute(mut read: impl FnMut(*mut u8, usize) -> isize) -> io::Result<Vec<u8>> {
            let size = read(std::ptr::null_mut(), 0);
            if size < 0 {
                return Err(io::Error::last_os_error());
            }
            if size as usize > MAX_SECURITY_ATTRIBUTE_BYTES {
                return Err(io::Error::other("security metadata is too large"));
            }
            let mut bytes = vec![0; size as usize];
            let buffer = if bytes.is_empty() {
                std::ptr::null_mut()
            } else {
                bytes.as_mut_ptr()
            };
            let count = read(buffer, bytes.len());
            if count < 0 {
                return Err(io::Error::last_os_error());
            }
            if count as usize > bytes.len() {
                return Err(io::Error::other("security metadata changed while reading"));
            }
            bytes.truncate(count as usize);
            Ok(bytes)
        }

        let fd = file.as_raw_fd();
        let names = read_attribute(|buffer, size| {
            // SAFETY: fd is borrowed from a live file and the buffer has `size` bytes.
            unsafe { nix::libc::flistxattr(fd, buffer.cast(), size, 0) }
        })?;
        if names.is_empty() {
            return Ok(Vec::new());
        }
        if names.last() != Some(&0) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "security attribute names are malformed",
            ));
        }
        let mut total = names.len();
        let mut attributes = Vec::new();
        for name in names[..names.len() - 1].split(|byte| *byte == 0) {
            if name.is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "a security attribute name is empty",
                ));
            }
            let c_name =
                CString::new(name).map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
            let value = read_attribute(|buffer, size| {
                // SAFETY: the name is NUL-terminated and the buffer has `size` bytes.
                unsafe { nix::libc::fgetxattr(fd, c_name.as_ptr(), buffer.cast(), size, 0, 0) }
            })?;
            total = total
                .checked_add(value.len())
                .filter(|total| *total <= MAX_SECURITY_ATTRIBUTE_BYTES)
                .ok_or_else(|| io::Error::other("security metadata is too large"))?;
            attributes.push((OsString::from_vec(name.to_vec()), value));
        }
        attributes.sort_by(|left, right| left.0.cmp(&right.0));
        Ok(attributes)
    }

    pub fn security_metadata_matches(file: &File, expected: &SecurityMetadata) -> io::Result<bool> {
        Ok(&security_metadata(file)? == expected)
    }

    /// Captures the exact parent security state after refusing directories
    /// where another account can rename a newly created staging entry.
    pub fn secure_staging_parent(directory: &File) -> io::Result<StagingParentSecurity> {
        let metadata = directory.metadata()?;
        let mode = metadata.mode();
        let shared_writable = mode & 0o022 != 0;
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        let sticky = mode & u32::from(nix::libc::S_ISVTX) != 0;
        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
        let sticky = mode & nix::libc::S_ISVTX != 0;
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        let permissive_acl = apple_acl_has_allow_entry(directory)?;
        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
        let permissive_acl = false;
        if !staging_parent_security_is_safe(
            shared_writable,
            sticky,
            metadata.uid() == nix::unistd::Uid::effective().as_raw() || metadata.uid() == 0,
            permissive_acl,
        ) {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "the destination directory permits staging-name substitution",
            ));
        }
        Ok(StagingParentSecurity {
            uid: metadata.uid(),
            gid: metadata.gid(),
            mode,
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            acl: apple_acl(directory)?,
        })
    }

    pub(crate) const fn staging_parent_security_is_safe(
        shared_writable: bool,
        sticky: bool,
        owned_by_trusted_user: bool,
        permissive_acl: bool,
    ) -> bool {
        !(shared_writable && (!sticky || !owned_by_trusted_user)) && !permissive_acl
    }

    pub fn staging_parent_matches(
        directory: &File,
        expected: &StagingParentSecurity,
    ) -> io::Result<bool> {
        Ok(&secure_staging_parent(directory)? == expected)
    }

    pub fn make_private(file: &File) -> io::Result<()> {
        use nix::sys::stat::{fchmod, Mode};

        #[cfg(any(target_os = "linux", target_os = "android"))]
        if file
            .list_xattr()
            .map_err(|error| private_error(Operation::AttributeRead, error))?
            .any(|name| name == "system.posix_acl_access")
        {
            file.remove_xattr("system.posix_acl_access")
                .map_err(|error| private_error(Operation::AttributeRemove, error))?;
        }
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        clear_apple_acl(file)?;
        fchmod(file, Mode::from_bits_truncate(0o600)).map_err(private_metadata_error)?;
        let private = security_metadata(file)
            .map_err(|error| private_error(Operation::MetadataRead, error))?;
        if private.mode != 0o600 {
            return Err(private_postcondition(Operation::ModePostcondition));
        }
        let inherited_acl = {
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            {
                !private.acl.is_empty()
            }
            #[cfg(not(any(target_os = "macos", target_os = "ios")))]
            {
                false
            }
        };
        if inherited_acl {
            return Err(private_postcondition(Operation::AclPostcondition));
        }
        file.sync_all()
            .map_err(|error| private_error(Operation::FileSync, error))
    }

    pub fn make_private_directory(directory: &File) -> io::Result<()> {
        use nix::sys::stat::{fchmod, Mode};

        #[cfg(any(target_os = "linux", target_os = "android"))]
        for attribute in ["system.posix_acl_access", "system.posix_acl_default"] {
            if directory
                .list_xattr()
                .map_err(|error| private_error(Operation::AttributeRead, error))?
                .any(|name| name == attribute)
            {
                directory
                    .remove_xattr(attribute)
                    .map_err(|error| private_error(Operation::AttributeRemove, error))?;
            }
        }
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        clear_apple_acl(directory)?;
        fchmod(directory, Mode::from_bits_truncate(0o700)).map_err(private_metadata_error)?;
        let private = security_metadata(directory)
            .map_err(|error| private_error(Operation::MetadataRead, error))?;
        let inherited_acl = {
            #[cfg(any(target_os = "linux", target_os = "android"))]
            {
                private.attributes.iter().any(|(name, _)| {
                    name == "system.posix_acl_access" || name == "system.posix_acl_default"
                })
            }
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            {
                !private.acl.is_empty()
            }
            #[cfg(not(any(
                target_os = "linux",
                target_os = "android",
                target_os = "macos",
                target_os = "ios"
            )))]
            {
                false
            }
        };
        if private.mode != 0o700 {
            return Err(private_postcondition(Operation::ModePostcondition));
        }
        if inherited_acl {
            return Err(private_postcondition(Operation::AclPostcondition));
        }
        directory
            .sync_all()
            .map_err(|error| private_error(Operation::DirectorySync, error))
    }

    fn private_metadata_error(error: nix::errno::Errno) -> io::Error {
        private_error(Operation::Chmod, io::Error::from(error))
    }

    pub(super) fn one_component(name: &Path) -> io::Result<()> {
        let mut components = name.components();
        if matches!(components.next(), Some(std::path::Component::Normal(_)))
            && components.next().is_none()
        {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the name must contain exactly one normal component",
            ))
        }
    }

    /// Verifies an owner-only object without changing an existing access policy.
    #[cfg(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios"
    ))]
    pub fn is_current_user_only(file: &File, directory: bool) -> io::Result<bool> {
        current_user_only(file, directory, false)
    }

    /// Validates a privately published executable without chmod or ACL repair.
    #[cfg(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios"
    ))]
    pub fn is_current_user_only_executable(file: &File) -> io::Result<bool> {
        current_user_only(file, false, true)
    }

    #[cfg(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios"
    ))]
    fn current_user_only(file: &File, directory: bool, executable: bool) -> io::Result<bool> {
        let metadata = file.metadata()?;
        let security = security_metadata(file)?;
        let acl = {
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            {
                !security.acl.is_empty()
            }
            #[cfg(any(target_os = "linux", target_os = "android"))]
            {
                security.attributes.iter().any(|(name, _)| {
                    name == "system.posix_acl_access" || name == "system.posix_acl_default"
                })
            }
        };
        Ok(private_storage_owner_and_mode(
            metadata.uid(),
            nix::unistd::Uid::effective().as_raw(),
            if executable && security.mode == 0o700 {
                0o600
            } else {
                security.mode
            },
            directory,
        ) && metadata.is_dir() == directory
            && (directory || (metadata.is_file() && metadata.nlink() == 1))
            && (!executable || security.mode == 0o700)
            && !acl)
    }

    #[cfg(not(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios"
    )))]
    pub fn is_current_user_only(_file: &File, _directory: bool) -> io::Result<bool> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }

    #[cfg(not(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios"
    )))]
    pub fn is_current_user_only_executable(_file: &File) -> io::Result<bool> {
        Err(io::ErrorKind::Unsupported.into())
    }

    #[cfg(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios",
        test
    ))]
    pub(crate) const fn private_storage_owner_and_mode(
        actual_uid: u32,
        current_uid: u32,
        mode: u32,
        directory: bool,
    ) -> bool {
        actual_uid == current_uid && mode == if directory { 0o700 } else { 0o600 }
    }

    fn trusted_ancestor_owner_mode(metadata: &std::fs::Metadata) -> bool {
        metadata.is_dir()
            && (metadata.uid() == 0 || metadata.uid() == nix::unistd::Uid::effective().as_raw())
            && metadata.mode() & 0o022 == 0
    }
    /// Read-only qualification for selecting a data-read strategy. Native I/O
    /// errors propagate; false means the existing trust policy evaluated unsafe.
    pub fn private_storage_ancestor_qualified(directory: &File) -> io::Result<bool> {
        let metadata = directory.metadata()?;
        if !trusted_ancestor_owner_mode(&metadata) {
            return Ok(false);
        }
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        let permissive_acl = apple_acl_has_allow_entry(directory)?;
        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
        let permissive_acl = false;
        // Owner/mode qualification above already establishes a non-shared
        // trusted owner. Reuse the exact existing staging ACL decision.
        Ok(staging_parent_security_is_safe(
            false,
            false,
            true,
            permissive_acl,
        ))
    }
    /// Refuses ancestors whose entries another ordinary account can replace.
    pub fn trusted_private_storage_ancestor(directory: &File) -> io::Result<()> {
        let metadata = directory.metadata()?;
        if !trusted_ancestor_owner_mode(&metadata) {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        secure_staging_parent(directory).map(|_| ())
    }

    /// Validates executable-source ancestors, including macOS's root:admin
    /// Applications directory. Private destinations still require private ACLs.
    pub fn trusted_packaged_executable_ancestor(directory: &File) -> io::Result<()> {
        let metadata = directory.metadata()?;
        if !metadata.is_dir()
            || (metadata.uid() != 0 && metadata.uid() != nix::unistd::Uid::effective().as_raw())
        {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        #[cfg(target_os = "macos")]
        if metadata.uid() == 0
            && matches!(metadata.gid(), 0 | 80)
            && metadata.mode() & 0o1002 == 0
            && !apple_acl_has_allow_entry(directory)?
        {
            return Ok(());
        }
        secure_staging_parent(directory).map(|_| ())
    }

    /// Creates only one directory relative to a retained safe parent.
    pub fn create_private_directory(directory: &File, name: &Path) -> io::Result<File> {
        one_component(name)?;
        nix::sys::stat::mkdirat(directory, name, nix::sys::stat::Mode::S_IRWXU)
            .map_err(io::Error::from)?;
        let file = open_directory_read_nofollow(directory, name)?;
        make_private_directory(&file)?;
        Ok(file)
    }

    /// Removes only the same private, empty directory relative to its retained
    /// private parent. A replacement, symlink or nonempty directory is refused.
    pub fn remove_empty_private_directory(
        parent: &File,
        name: &Path,
        expected: &File,
    ) -> io::Result<()> {
        one_component(name)?;
        if !is_current_user_only(parent, true)? || !is_current_user_only(expected, true)? {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let current = open_directory_read_nofollow(parent, name)?;
        if !is_current_user_only(&current, true)? {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let actual = current.metadata()?;
        let expected = expected.metadata()?;
        if actual.dev() != expected.dev() || actual.ino() != expected.ino() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        nix::unistd::unlinkat(parent, name, nix::unistd::UnlinkatFlags::RemoveDir)
            .map_err(io::Error::from)
    }

    /// Checks exact native spelling without following aliases or collecting a
    /// directory listing. The bounded scan stops as soon as a match is found.
    pub fn directory_has_exact_entry(
        directory: &File,
        name: &std::ffi::OsStr,
        limit: usize,
    ) -> io::Result<bool> {
        directory_has_matching_entry(directory, limit, |entry| entry == name)
    }
    pub fn directory_is_empty(directory: &File) -> io::Result<bool> {
        directory_has_matching_entry(directory, 1, |_| true).map(|found| !found)
    }
    /// Checks native entry names in a retained directory without opening them.
    /// Returns an error if proving absence would require more than `limit` entries.
    pub fn directory_has_matching_entry(
        directory: &File,
        limit: usize,
        mut matches: impl FnMut(&std::ffi::OsStr) -> bool,
    ) -> io::Result<bool> {
        use std::os::fd::IntoRawFd;
        use std::os::unix::ffi::OsStrExt;
        let fd = reopen_directory_read(directory)?.into_raw_fd();
        // fdopendir takes ownership on success only.
        let raw = unsafe { nix::libc::fdopendir(fd) };
        if raw.is_null() {
            let error = io::Error::last_os_error();
            unsafe {
                nix::libc::close(fd);
            }
            return Err(error);
        }
        struct Entries(*mut nix::libc::DIR);
        impl Drop for Entries {
            fn drop(&mut self) {
                unsafe {
                    nix::libc::closedir(self.0);
                }
            }
        }
        let entries = Entries(raw);
        let mut count = 0;
        loop {
            nix::errno::Errno::clear();
            let entry = unsafe { nix::libc::readdir(entries.0) };
            if entry.is_null() {
                return if nix::errno::Errno::last_raw() == 0 {
                    Ok(false)
                } else {
                    Err(io::Error::last_os_error())
                };
            }
            let name = unsafe { std::ffi::CStr::from_ptr((*entry).d_name.as_ptr()) }.to_bytes();
            if name == b"." || name == b".." {
                continue;
            }
            if count >= limit {
                return Err(io::ErrorKind::InvalidData.into());
            }
            count += 1;
            if matches(std::ffi::OsStr::from_bytes(name)) {
                return Ok(true);
            }
        }
    }

    /// Empty-only removal of one ordinary directory from its retained safe
    /// parent. Unlike private staging cleanup, safe 0755 directories qualify.
    /// As with regular-file removal, same-UID replacement between the final
    /// identity check and unlinkat is outside this primitive's threat model.
    pub fn remove_empty_directory(parent: &File, name: &Path, expected: &File) -> io::Result<()> {
        one_component(name)?;
        trusted_private_storage_ancestor(parent)?;
        trusted_private_storage_ancestor(expected)?;
        let current = open_directory_read_nofollow(parent, name)?;
        let a = current.metadata()?;
        let b = expected.metadata()?;
        if a.dev() != b.dev() || a.ino() != b.ino() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        nix::unistd::unlinkat(parent, name, nix::unistd::UnlinkatFlags::RemoveDir)
            .map_err(io::Error::from)
    }

    /// Opens an ordinary selected download parent, following its existing
    /// symlink semantics but refusing non-directories without opening a FIFO.
    pub fn open_download_parent(path: &Path) -> io::Result<File> {
        nix::fcntl::open(
            path,
            nix::fcntl::OFlag::O_RDONLY
                | nix::fcntl::OFlag::O_DIRECTORY
                | nix::fcntl::OFlag::O_CLOEXEC,
            nix::sys::stat::Mode::empty(),
        )
        .map(File::from)
        .map_err(io::Error::from)
    }

    /// Creates an ordinary download without changing inherited mode or ACLs.
    /// The caller must immediately retain ownership of the returned descriptor.
    pub fn create_download_file(directory: &File, name: &Path) -> io::Result<File> {
        use nix::{
            fcntl::{openat, OFlag},
            sys::stat::Mode,
        };
        one_component(name)?;
        openat(
            directory,
            name,
            OFlag::O_WRONLY | OFlag::O_CREAT | OFlag::O_EXCL | OFlag::O_CLOEXEC | OFlag::O_NOFOLLOW,
            Mode::from_bits_truncate(0o666),
        )
        .map(File::from)
        .map_err(io::Error::from)
    }

    /// Checks the entry without opening it or following a replacement symlink.
    pub fn download_file_matches(
        directory: &File,
        name: &Path,
        expected: &File,
    ) -> io::Result<bool> {
        one_component(name)?;
        let actual =
            nix::sys::stat::fstatat(directory, name, nix::fcntl::AtFlags::AT_SYMLINK_NOFOLLOW)
                .map_err(io::Error::from)?;
        let expected = nix::sys::stat::fstat(expected).map_err(io::Error::from)?;
        Ok(expected.st_mode & nix::libc::S_IFMT == nix::libc::S_IFREG
            && actual.st_mode & nix::libc::S_IFMT == nix::libc::S_IFREG
            && actual.st_dev == expected.st_dev
            && actual.st_ino == expected.st_ino)
    }

    /// Removes only a matching regular download in a freshly trusted parent.
    /// Like other POSIX name operations, this excludes concurrent hostile writers
    /// running as the same user or root between validation and unlink.
    pub fn remove_download_file(directory: &File, name: &Path, expected: &File) -> io::Result<()> {
        trusted_private_storage_ancestor(directory)?;
        if !download_file_matches(directory, name, expected)? {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        remove_private_staging_file(directory, name)
    }

    /// Opens a regular read/write file without following its final component.
    /// Creation never replaces an existing entry.
    pub fn open_private_file(directory: &File, name: &Path, create_new: bool) -> io::Result<File> {
        use nix::{
            fcntl::{openat, OFlag},
            sys::stat::Mode,
        };
        one_component(name)?;
        let flags = OFlag::O_RDWR
            | OFlag::O_CLOEXEC
            | OFlag::O_NOFOLLOW
            | OFlag::O_NONBLOCK
            | if create_new {
                OFlag::O_CREAT | OFlag::O_EXCL
            } else {
                OFlag::empty()
            };
        let file = File::from(
            openat(directory, name, flags, Mode::S_IRUSR | Mode::S_IWUSR)
                .map_err(io::Error::from)?,
        );
        if !file.metadata()?.is_file() {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        if create_new {
            make_private(&file)?;
        }
        Ok(file)
    }

    /// Atomically replaces one entry inside an already verified private
    /// directory. Callers must validate the existing target before replacement.
    pub fn replace_private_file(directory: &File, source: &Path, target: &Path) -> io::Result<()> {
        one_component(source)?;
        one_component(target)?;
        nix::fcntl::renameat(directory, source, directory, target).map_err(io::Error::from)
    }

    /// Removes one caller-owned staging entry relative to its retained parent.
    pub fn remove_private_staging_file(directory: &File, name: &Path) -> io::Result<()> {
        one_component(name)?;
        nix::unistd::unlinkat(directory, name, nix::unistd::UnlinkatFlags::NoRemoveDir)
            .map_err(io::Error::from)
    }
    fn open_nofollow(directory: &File, name: &Path, flags: nix::fcntl::OFlag) -> io::Result<File> {
        use nix::{
            fcntl::{openat, OFlag},
            sys::stat::Mode,
        };
        one_component(name)?;
        let descriptor = openat(
            directory,
            name,
            flags | OFlag::O_CLOEXEC | OFlag::O_NOFOLLOW,
            Mode::empty(),
        )
        .map_err(|error| {
            if error == nix::errno::Errno::ELOOP {
                io::Error::new(io::ErrorKind::InvalidInput, "the file is a symbolic link")
            } else {
                io::Error::from(error)
            }
        })?;
        Ok(File::from(descriptor))
    }

    /// Opens one file relative to an exact directory handle without following
    /// the final component.
    pub fn open_file_nofollow(directory: &File, name: &Path) -> io::Result<File> {
        use nix::fcntl::OFlag;

        // A rejected FIFO must not block, and a terminal must not become controlling.
        let flags = OFlag::O_RDONLY | OFlag::O_NONBLOCK;
        #[cfg(any(
            target_os = "linux",
            target_os = "android",
            target_os = "macos",
            target_os = "ios"
        ))]
        let flags = flags | OFlag::O_NOCTTY;
        let file = open_nofollow(directory, name, flags)?;
        if file.metadata()?.is_file() {
            Ok(file)
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the path is not a regular file",
            ))
        }
    }

    /// Opens one directory relative to an exact directory handle without
    /// following the final component, retaining read access for metadata work.
    pub fn open_directory_read_nofollow(directory: &File, name: &Path) -> io::Result<File> {
        use nix::fcntl::OFlag;

        let file = open_nofollow(directory, name, OFlag::O_RDONLY | OFlag::O_DIRECTORY)?;
        if file.metadata()?.is_dir() {
            Ok(file)
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the path is not a directory",
            ))
        }
    }

    /// Opens one directory for capability traversal without requiring read
    /// permission on a search-only ancestor.
    pub fn open_directory_search_nofollow(directory: &File, name: &Path) -> io::Result<File> {
        use nix::fcntl::OFlag;

        let mut flags = OFlag::O_DIRECTORY;
        #[cfg(any(target_os = "linux", target_os = "android"))]
        {
            flags |= OFlag::O_PATH;
        }

        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            flags |= OFlag::from_bits_retain(nix::libc::O_SEARCH);
        }
        #[cfg(not(any(
            target_os = "linux",
            target_os = "android",
            target_os = "macos",
            target_os = "ios"
        )))]
        {
            flags |= OFlag::O_RDONLY;
        }
        let file = open_nofollow(directory, name, flags)?;
        if file.metadata()?.is_dir() {
            Ok(file)
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the path is not a directory",
            ))
        }
    }

    /// Opens an absolute directory without following any component. Ancestors
    /// require search access only; the final selected directory is readable.
    /// Callers normalize documented platform aliases before this operation.
    pub fn open_absolute_directory_read_nofollow(path: &Path) -> io::Result<File> {
        use nix::{
            fcntl::{open, OFlag},
            sys::stat::Mode,
        };
        use std::{os::unix::fs::MetadataExt, path::Component};
        if !path.is_absolute() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut flags = OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC;
        #[cfg(any(target_os = "linux", target_os = "android"))]
        {
            flags |= OFlag::O_PATH;
        }
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            flags |= OFlag::from_bits_retain(nix::libc::O_SEARCH);
        }
        let mut directory =
            File::from(open(Path::new("/"), flags, Mode::empty()).map_err(io::Error::from)?);
        let metadata = directory.metadata()?;
        if !metadata.is_dir() || metadata.nlink() == 0 || metadata.uid() != 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let mut components = path.components().peekable();
        while let Some(component) = components.next() {
            match component {
                Component::RootDir => {}
                Component::Normal(name) => {
                    directory = if components.peek().is_some() {
                        open_directory_search_nofollow(&directory, Path::new(name))?
                    } else {
                        open_directory_read_nofollow(&directory, Path::new(name))?
                    };
                }
                _ => return Err(io::ErrorKind::PermissionDenied.into()),
            }
        }
        // The root-only case also returns a readable capability.
        reopen_directory_read(&directory)
    }

    /// Reopens an exact directory capability with read access so its directory
    /// entries can be synchronized even when traversal used Linux `O_PATH`.
    pub fn reopen_directory_read(directory: &File) -> io::Result<File> {
        use nix::{
            fcntl::{openat, OFlag},
            sys::stat::Mode,
        };

        openat(
            directory,
            Path::new("."),
            OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_CLOEXEC,
            Mode::empty(),
        )
        .map(File::from)
        .map_err(io::Error::from)
    }

    #[cfg(target_os = "macos")]
    pub fn preserve_security_metadata(
        original: &File,
        temporary: &File,
    ) -> io::Result<SecurityMetadata> {
        use nix::{
            sys::stat::{fchmod, Mode},
            unistd::{fchown, Gid, Uid},
        };
        use std::os::{fd::AsRawFd, unix::fs::PermissionsExt};

        let expected = security_metadata(original)?;
        let actual = temporary.metadata()?;
        if expected.uid != actual.uid() || expected.gid != actual.gid() {
            fchown(
                temporary,
                Some(Uid::from_raw(expected.uid)),
                Some(Gid::from_raw(expected.gid)),
            )
            .map_err(io::Error::from)?;
        }
        let copied = unsafe {
            nix::libc::fcopyfile(
                original.as_raw_fd(),
                temporary.as_raw_fd(),
                std::ptr::null_mut(),
                nix::libc::COPYFILE_ACL | nix::libc::COPYFILE_XATTR,
            )
        };
        if copied != 0 {
            return Err(io::Error::last_os_error());
        }
        fchmod(
            temporary,
            Mode::from_bits_truncate(expected.mode as nix::libc::mode_t),
        )
        .map_err(io::Error::from)?;
        let actual = temporary.metadata()?;
        if expected.uid != actual.uid()
            || expected.gid != actual.gid()
            || expected.mode != actual.permissions().mode() & 0o7777
            || !security_metadata_matches(original, &expected)?
            || !security_metadata_matches(temporary, &expected)?
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "security metadata changed while it was copied",
            ));
        }
        temporary.sync_all()?;
        Ok(expected)
    }

    #[cfg(target_os = "linux")]
    pub fn preserve_security_metadata(
        original: &File,
        temporary: &File,
    ) -> io::Result<SecurityMetadata> {
        use nix::{
            sys::stat::{fchmod, Mode},
            unistd::{fchown, Gid, Uid},
        };

        let expected = security_metadata(original)?;
        let actual = temporary.metadata()?;
        if expected.uid != actual.uid() || expected.gid != actual.gid() {
            fchown(
                temporary,
                Some(Uid::from_raw(expected.uid)),
                Some(Gid::from_raw(expected.gid)),
            )
            .map_err(io::Error::from)?;
        }

        let inherited = temporary.list_xattr()?.collect::<Vec<_>>();
        for name in inherited {
            if linux_user_managed_attribute(&name) {
                temporary.remove_xattr(&name)?;
            }
        }
        for (name, value) in &expected.attributes {
            if linux_user_managed_attribute(name) {
                temporary.set_xattr(name, value)?;
            }
        }
        fchmod(
            temporary,
            Mode::from_bits_truncate(expected.mode as nix::libc::mode_t),
        )
        .map_err(io::Error::from)?;

        if !security_metadata_matches(original, &expected)?
            || !security_metadata_matches(temporary, &expected)?
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "security metadata changed while it was copied",
            ));
        }
        temporary.sync_all()?;
        Ok(expected)
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn linux_user_managed_attribute(name: &std::ffi::OsStr) -> bool {
        use std::os::unix::ffi::OsStrExt;

        name.as_bytes().starts_with(b"user.") || name.as_bytes() == b"system.posix_acl_access"
    }

    #[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
    pub fn preserve_security_metadata(
        _original: &File,
        _temporary: &File,
    ) -> io::Result<SecurityMetadata> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "exact security metadata preservation is unavailable on this platform",
        ))
    }

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    fn apple_acl(file: &File) -> io::Result<Vec<u8>> {
        use std::{
            ffi::c_void,
            os::fd::{AsRawFd, RawFd},
        };

        type Acl = *mut c_void;
        const ACL_TYPE_EXTENDED: i32 = 0x0000_0100;
        unsafe extern "C" {
            fn acl_get_fd_np(fd: RawFd, acl_type: i32) -> Acl;
            fn acl_get_entry(acl: Acl, entry_id: i32, entry: *mut *mut c_void) -> i32;
            fn acl_size(acl: Acl) -> isize;
            fn acl_copy_ext(buffer: *mut c_void, acl: Acl, size: isize) -> isize;
            fn acl_free(object: *mut c_void) -> i32;
        }

        let acl = unsafe { acl_get_fd_np(file.as_raw_fd(), ACL_TYPE_EXTENDED) };
        if acl.is_null() {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(nix::libc::ENOENT) {
                return Ok(Vec::new());
            }
            return Err(error);
        }
        let mut entry = std::ptr::null_mut();
        let has_entry = unsafe { acl_get_entry(acl, 0, &raw mut entry) };
        if has_entry != 0 {
            let error = io::Error::last_os_error();
            let freed = unsafe { acl_free(acl) };
            if freed == 0
                && matches!(
                    error.raw_os_error(),
                    Some(nix::libc::EINVAL) | Some(nix::libc::ENOENT)
                )
            {
                return Ok(Vec::new());
            }
            return Err(error);
        }
        let size = unsafe { acl_size(acl) };
        if size < 0 || size as usize > MAX_SECURITY_ATTRIBUTE_BYTES {
            let _ = unsafe { acl_free(acl) };
            return Err(io::Error::other("ACL metadata is too large"));
        }
        let mut bytes = vec![0u8; size as usize];
        let copied = unsafe { acl_copy_ext(bytes.as_mut_ptr().cast(), acl, size) };
        let freed = unsafe { acl_free(acl) };
        if copied < 0 || freed != 0 {
            return Err(io::Error::last_os_error());
        }
        bytes.truncate(copied as usize);
        Ok(bytes)
    }

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    fn apple_acl_has_allow_entry(file: &File) -> io::Result<bool> {
        use std::{
            ffi::c_void,
            os::fd::{AsRawFd, RawFd},
        };

        type Acl = *mut c_void;
        type AclEntry = *mut c_void;
        type AclFlagset = *mut c_void;
        type AclPermset = *mut c_void;
        const ACL_TYPE_EXTENDED: i32 = 0x0000_0100;
        const ACL_FIRST_ENTRY: i32 = 0;
        const ACL_NEXT_ENTRY: i32 = -1;
        const ACL_EXTENDED_ALLOW: i32 = 1;
        const ACL_ENTRY_ONLY_INHERIT: i32 = 1 << 8;
        const ACL_ADD_FILE: i32 = 1 << 2;
        const ACL_DELETE: i32 = 1 << 4;
        const ACL_DELETE_CHILD: i32 = 1 << 6;
        const ACL_WRITE_SECURITY: i32 = 1 << 12;
        const ACL_CHANGE_OWNER: i32 = 1 << 13;
        unsafe extern "C" {
            fn acl_get_fd_np(fd: RawFd, acl_type: i32) -> Acl;
            fn acl_get_entry(acl: Acl, entry_id: i32, entry: *mut AclEntry) -> i32;
            fn acl_get_flag_np(flagset: AclFlagset, flag: i32) -> i32;
            fn acl_get_flagset_np(entry: AclEntry, flagset: *mut AclFlagset) -> i32;
            fn acl_get_qualifier(entry: AclEntry) -> *mut c_void;
            fn acl_get_tag_type(entry: AclEntry, tag_type: *mut i32) -> i32;
            fn acl_get_permset(entry: AclEntry, permset: *mut AclPermset) -> i32;
            fn acl_get_perm_np(permset: AclPermset, permission: i32) -> i32;
            fn acl_free(object: *mut c_void) -> i32;
            fn mbr_uuid_to_id(uuid: *const u8, id: *mut u32, id_type: *mut i32) -> i32;
        }

        let acl = unsafe { acl_get_fd_np(file.as_raw_fd(), ACL_TYPE_EXTENDED) };
        if acl.is_null() {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(nix::libc::ENOENT) {
                return Ok(false);
            }
            return Err(error);
        }
        let mut entry = std::ptr::null_mut();
        let mut entry_id = ACL_FIRST_ENTRY;
        loop {
            let found = unsafe { acl_get_entry(acl, entry_id, &raw mut entry) };
            if found != 0 {
                let error = io::Error::last_os_error();
                let freed = unsafe { acl_free(acl) };
                if freed == 0
                    && matches!(
                        error.raw_os_error(),
                        Some(nix::libc::EINVAL) | Some(nix::libc::ENOENT)
                    )
                {
                    return Ok(false);
                }
                return Err(error);
            }
            let mut tag_type = 0;
            if unsafe { acl_get_tag_type(entry, &raw mut tag_type) } != 0 {
                let error = io::Error::last_os_error();
                let _ = unsafe { acl_free(acl) };
                return Err(error);
            }
            let mut flagset = std::ptr::null_mut();
            if unsafe { acl_get_flagset_np(entry, &raw mut flagset) } != 0 {
                let error = io::Error::last_os_error();
                let _ = unsafe { acl_free(acl) };
                return Err(error);
            }
            match unsafe { acl_get_flag_np(flagset, ACL_ENTRY_ONLY_INHERIT) } {
                1 => {
                    entry_id = ACL_NEXT_ENTRY;
                    continue;
                }
                0 => {}
                _ => {
                    let error = io::Error::last_os_error();
                    let _ = unsafe { acl_free(acl) };
                    return Err(error);
                }
            }
            let mut permset = std::ptr::null_mut();
            if unsafe { acl_get_permset(entry, &raw mut permset) } != 0 {
                let error = io::Error::last_os_error();
                let _ = unsafe { acl_free(acl) };
                return Err(error);
            }
            let permits_substitution = [
                ACL_ADD_FILE,
                ACL_DELETE,
                ACL_DELETE_CHILD,
                ACL_WRITE_SECURITY,
                ACL_CHANGE_OWNER,
            ]
            .into_iter()
            .any(|permission| unsafe { acl_get_perm_np(permset, permission) } == 1);
            let granted_to_current_user = if tag_type == ACL_EXTENDED_ALLOW {
                let qualifier = unsafe { acl_get_qualifier(entry) };
                if qualifier.is_null() {
                    let error = io::Error::last_os_error();
                    let _ = unsafe { acl_free(acl) };
                    return Err(error);
                }
                let mut id = 0;
                let mut id_type = -1;
                let resolved =
                    unsafe { mbr_uuid_to_id(qualifier.cast(), &raw mut id, &raw mut id_type) } == 0;
                let freed = unsafe { acl_free(qualifier) };
                if freed != 0 {
                    let error = io::Error::last_os_error();
                    let _ = unsafe { acl_free(acl) };
                    return Err(error);
                }
                resolved && id_type == 0 && id == nix::unistd::Uid::effective().as_raw()
            } else {
                false
            };
            if tag_type == ACL_EXTENDED_ALLOW && permits_substitution && !granted_to_current_user {
                if unsafe { acl_free(acl) } != 0 {
                    return Err(io::Error::last_os_error());
                }
                return Ok(true);
            }
            entry_id = ACL_NEXT_ENTRY;
        }
    }

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    fn clear_apple_acl(file: &File) -> io::Result<()> {
        // Sandboxed Apple platforms may forbid setting an already-empty ACL.
        // Read through the same descriptor; read failures remain refusals.
        if apple_acl(file)
            .map_err(|error| private_error(Operation::MetadataRead, error))?
            .is_empty()
        {
            return Ok(());
        }

        use std::{
            ffi::c_void,
            os::fd::{AsRawFd, RawFd},
        };

        type Acl = *mut c_void;
        const ACL_TYPE_EXTENDED: i32 = 0x0000_0100;
        unsafe extern "C" {
            fn acl_init(count: i32) -> Acl;
            fn acl_set_fd_np(fd: RawFd, acl: Acl, acl_type: i32) -> i32;
            fn acl_free(object: *mut c_void) -> i32;
        }

        let acl = unsafe { acl_init(0) };
        if acl.is_null() {
            return Err(private_error(
                Operation::AclInit,
                io::Error::last_os_error(),
            ));
        }
        crate::private_diagnostic::update_acl_and_free(
            || unsafe { acl_set_fd_np(file.as_raw_fd(), acl, ACL_TYPE_EXTENDED) },
            || unsafe { acl_free(acl) },
            io::Error::last_os_error,
        )
    }

    #[cfg(target_os = "linux")]
    pub fn rename_noreplace(
        source_directory: &File,
        source: &Path,
        target_directory: &File,
        target: &Path,
    ) -> io::Result<()> {
        use nix::fcntl::{renameat2, RenameFlags};

        renameat2(
            source_directory,
            source,
            target_directory,
            target,
            RenameFlags::RENAME_NOREPLACE,
        )
        .map_err(rename_error)
    }

    #[cfg(target_os = "android")]
    pub fn rename_noreplace(
        source_directory: &File,
        source: &Path,
        target_directory: &File,
        target: &Path,
    ) -> io::Result<()> {
        use std::{ffi::CString, os::fd::AsRawFd, os::unix::ffi::OsStrExt};

        one_component(source)?;
        one_component(target)?;
        let source = CString::new(source.as_os_str().as_bytes())
            .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        let target = CString::new(target.as_os_str().as_bytes())
            .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        // The syscall works on API 29, unlike bionic's API 30 renameat2
        // wrapper. The descriptors and C strings remain valid through it.
        let renamed = unsafe {
            nix::libc::syscall(
                nix::libc::SYS_renameat2,
                source_directory.as_raw_fd(),
                source.as_ptr(),
                target_directory.as_raw_fd(),
                target.as_ptr(),
                nix::libc::RENAME_NOREPLACE as nix::libc::c_uint,
            )
        };
        if renamed == 0 {
            Ok(())
        } else {
            Err(rename_error(nix::errno::Errno::last()))
        }
    }

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub fn rename_noreplace(
        source_directory: &File,
        source: &Path,
        target_directory: &File,
        target: &Path,
    ) -> io::Result<()> {
        renameatx(
            source_directory,
            source,
            target_directory,
            target,
            nix::libc::RENAME_EXCL,
        )
    }

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    fn renameatx(
        source_directory: &File,
        source: &Path,
        target_directory: &File,
        target: &Path,
        flags: u32,
    ) -> io::Result<()> {
        use std::{
            ffi::CString,
            os::{fd::AsRawFd, unix::ffi::OsStrExt},
        };

        let source = CString::new(source.as_os_str().as_bytes())
            .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        let target = CString::new(target.as_os_str().as_bytes())
            .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        let renamed = unsafe {
            nix::libc::renameatx_np(
                source_directory.as_raw_fd(),
                source.as_ptr(),
                target_directory.as_raw_fd(),
                target.as_ptr(),
                flags,
            )
        };
        if renamed == 0 {
            Ok(())
        } else {
            Err(rename_error(nix::errno::Errno::last()))
        }
    }

    #[cfg(all(
        unix,
        not(any(
            target_os = "linux",
            target_os = "macos",
            target_os = "android",
            target_os = "ios"
        ))
    ))]
    pub fn rename_noreplace(
        _source_directory: &File,
        _source: &Path,
        _target_directory: &File,
        _target: &Path,
    ) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "no-overwrite rename is unavailable on this platform",
        ))
    }

    #[cfg(any(
        target_os = "linux",
        target_os = "macos",
        target_os = "android",
        target_os = "ios",
        test
    ))]
    fn rename_error(error: nix::errno::Errno) -> io::Error {
        crate::private_diagnostic::exclusive_rename_error(error)
    }

    #[cfg(test)]
    mod error_tests {
        use super::*;

        #[test]
        fn private_storage_rejects_foreign_ownership_and_nonprivate_modes() {
            assert!(private_storage_owner_and_mode(501, 501, 0o700, true));
            assert!(private_storage_owner_and_mode(501, 501, 0o600, false));
            assert!(!private_storage_owner_and_mode(502, 501, 0o600, false));
            assert!(!private_storage_owner_and_mode(0, 501, 0o700, true));
            assert!(!private_storage_owner_and_mode(501, 501, 0o755, true));
            assert!(!private_storage_owner_and_mode(501, 501, 0o640, false));
            assert!(!private_storage_owner_and_mode(501, 501, 0o1600, false));
        }

        #[test]
        fn unsupported_no_overwrite_rename_errors_are_non_retryable() {
            for error in [
                nix::errno::Errno::EINVAL,
                nix::errno::Errno::ENOSYS,
                nix::errno::Errno::ENOTSUP,
            ] {
                assert_eq!(rename_error(error).kind(), io::ErrorKind::Unsupported);
            }
        }
    }
}

#[cfg(unix)]
pub use imp::{
    create_download_file, create_private_directory, current_user_home, current_user_id,
    current_user_shell, directory_has_exact_entry, directory_has_matching_entry,
    directory_is_empty, download_file_matches, is_current_user_only,
    is_current_user_only_executable, make_private, make_private_directory,
    open_absolute_directory_read_nofollow, open_directory_read_nofollow,
    open_directory_search_nofollow, open_download_parent, open_file_nofollow, open_private_file,
    preserve_security_metadata, private_storage_ancestor_qualified, remove_download_file,
    remove_empty_directory, remove_empty_private_directory, remove_private_staging_file,
    rename_noreplace, reopen_directory_read, replace_private_file, secure_staging_parent,
    security_metadata, security_metadata_matches, staging_parent_matches,
    trusted_packaged_executable_ancestor, trusted_private_storage_ancestor, writable_directory,
    SecurityMetadata, StagingParentSecurity,
};

#[cfg(target_os = "macos")]
pub use imp::current_user_cache_directory;

#[cfg(all(test, unix))]
mod tests {
    #[test]
    #[cfg(target_os = "macos")]
    fn packaged_executable_ancestors_accept_the_native_applications_directory() {
        let applications = std::fs::File::open("/Applications").unwrap();
        super::trusted_packaged_executable_ancestor(&applications).unwrap();
    }

    use super::*;
    use std::{
        fs::{self, File, OpenOptions},
        path::{Path, PathBuf},
        process,
        sync::atomic::{AtomicU64, Ordering},
    };

    #[test]
    fn directory_match_requires_a_complete_bounded_scan_to_prove_absence() {
        use std::os::unix::ffi::OsStrExt;

        let fixture = TemporaryDirectory::new();
        fs::write(fixture.0.join("ordinary"), b"ordinary").unwrap();
        let found = |name: &std::ffi::OsStr| name.as_bytes().starts_with(b".festerm-");
        let directory = File::open(&fixture.0).unwrap();
        assert!(!directory_has_matching_entry(&directory, 1, found).unwrap());

        fs::write(fixture.0.join("also-ordinary"), b"ordinary").unwrap();
        assert_eq!(
            directory_has_matching_entry(&directory, 1, found)
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::InvalidData
        );
        assert!(!directory_has_matching_entry(&directory, 2, found).unwrap());

        // Check an actual directory entry, even for a dangling symlink.
        std::os::unix::fs::symlink("absent", fixture.0.join(".festerm-example.part")).unwrap();
        assert!(directory_has_matching_entry(&directory, 3, found).unwrap());
    }

    #[test]
    fn absolute_directory_walk_rejects_aliases_and_preserves_search_only_ancestors() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let directory = TemporaryDirectory::new();
        let root = fs::canonicalize(&directory.0).unwrap();
        let parent = root.join("search-only");
        let selected = parent.join("selected");
        fs::create_dir(&parent).unwrap();
        fs::create_dir(&selected).unwrap();
        let original = fs::metadata(&parent).unwrap().permissions();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o111)).unwrap();
        let opened = open_absolute_directory_read_nofollow(&selected);
        fs::set_permissions(&parent, original).unwrap();
        assert!(opened.is_ok());
        symlink(&parent, root.join("alias-parent")).unwrap();
        symlink(&selected, root.join("alias-selected")).unwrap();
        assert!(
            open_absolute_directory_read_nofollow(&root.join("alias-parent/selected")).is_err()
        );
        assert!(open_absolute_directory_read_nofollow(&root.join("alias-selected")).is_err());
        assert!(open_absolute_directory_read_nofollow(Path::new("relative")).is_err());
    }

    #[test]
    fn download_parent_refuses_non_directory_and_fifo_without_opening_them() {
        let directory = TemporaryDirectory::new();
        let ordinary = directory.0.join("ordinary");
        let fifo = directory.0.join("fifo");
        fs::write(&ordinary, b"untouched").unwrap();
        nix::unistd::mkfifo(
            &fifo,
            nix::sys::stat::Mode::S_IRUSR | nix::sys::stat::Mode::S_IWUSR,
        )
        .unwrap();
        for path in [&ordinary, &fifo] {
            assert_eq!(
                open_download_parent(path).unwrap_err().kind(),
                std::io::ErrorKind::NotADirectory
            );
        }
        assert_eq!(fs::read(&ordinary).unwrap(), b"untouched");
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn download_creation_preserves_inherited_acl_and_ordinary_mode() {
        let directory = TemporaryDirectory::new();
        let parent = directory.open();
        #[cfg(target_os = "linux")]
        {
            use xattr::FileExt;
            parent
                .set_xattr("system.posix_acl_default", &named_user_acl(65_534))
                .unwrap();
        }
        #[cfg(target_os = "macos")]
        {
            let status = std::process::Command::new("chmod")
                .args([
                    "+a",
                    "everyone allow add_file,file_inherit,directory_inherit,only_inherit",
                ])
                .arg(&directory.0)
                .status()
                .unwrap();
            assert!(status.success());
        }
        let baseline_path = directory.path("ordinary");
        let baseline = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&baseline_path)
            .unwrap();
        let download = create_download_file(&parent, Path::new("download")).unwrap();
        // Prove the fixture actually inherited an ACL, then compare the full
        // ordinary security snapshot rather than assuming a particular umask.
        #[cfg(target_os = "linux")]
        {
            use xattr::FileExt;
            assert!(baseline
                .get_xattr("system.posix_acl_access")
                .unwrap()
                .is_some());
        }
        #[cfg(target_os = "macos")]
        assert!(!acl_lines(&baseline_path).is_empty());
        assert_eq!(
            security_metadata(&download).unwrap(),
            security_metadata(&baseline).unwrap()
        );
        assert!(download_file_matches(&parent, Path::new("download"), &download).unwrap());
        // ACL inheritance is a creation contract. This fixture grants no
        // cleanup authority; parent trust is tested independently.
        assert!(directory.path("download").exists());
        assert!(baseline_path.exists());
    }

    static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);

    pub(crate) struct TemporaryDirectory(pub(crate) PathBuf);

    impl TemporaryDirectory {
        pub(crate) fn new() -> Self {
            let id = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("festerm-unix-security-{}-{id}", process::id()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn open(&self) -> File {
            File::open(&self.0).unwrap()
        }

        fn path(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for TemporaryDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn noreplace_is_atomic_within_one_directory() {
        let directory = TemporaryDirectory::new();
        let handle = directory.open();

        fs::write(directory.path("third"), b"third").unwrap();
        rename_noreplace(&handle, Path::new("third"), &handle, Path::new("fourth")).unwrap();
        assert_eq!(fs::read(directory.path("fourth")).unwrap(), b"third");
        fs::write(directory.path("third"), b"replacement").unwrap();
        assert_eq!(
            rename_noreplace(&handle, Path::new("third"), &handle, Path::new("fourth"),)
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(directory.path("fourth")).unwrap(), b"third");
    }

    #[test]
    fn security_snapshot_detects_xattr_changes_and_private_reset() {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        #[cfg(not(target_os = "ios"))]
        use xattr::FileExt;

        let directory = TemporaryDirectory::new();
        let path = directory.path("metadata");
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o644)
            .open(&path)
            .unwrap();
        #[cfg(not(target_os = "ios"))]
        let set_attribute = |value: &[u8]| file.set_xattr("user.festerm-security-test", value);
        #[cfg(target_os = "ios")]
        let set_attribute = |value: &[u8]| {
            use std::{ffi::CString, os::fd::AsRawFd};
            let name = CString::new("user.festerm-security-test").unwrap();
            // SAFETY: the live file, NUL-terminated name, and bytes remain
            // valid for this synchronous call.
            let result = unsafe {
                nix::libc::fsetxattr(
                    file.as_raw_fd(),
                    name.as_ptr(),
                    value.as_ptr().cast(),
                    value.len(),
                    0,
                    0,
                )
            };
            if result == 0 {
                Ok(())
            } else {
                Err(std::io::Error::last_os_error())
            }
        };
        set_attribute(b"before").unwrap();
        let snapshot = security_metadata(&file).unwrap();

        set_attribute(b"after").unwrap();

        assert!(!security_metadata_matches(&file, &snapshot).unwrap());
        make_private(&file).unwrap();
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn private_directory_clears_inherited_access() {
        use std::os::unix::fs::PermissionsExt;

        let directory = TemporaryDirectory::new();
        fs::set_permissions(&directory.0, fs::Permissions::from_mode(0o777)).unwrap();
        let handle = directory.open();
        #[cfg(target_os = "linux")]
        {
            use xattr::FileExt;
            handle
                .set_xattr("system.posix_acl_access", &named_user_acl(65_534))
                .unwrap();
            handle
                .set_xattr("system.posix_acl_default", &named_user_acl(65_534))
                .unwrap();
        }
        #[cfg(target_os = "macos")]
        {
            use std::process::Command;
            let status = Command::new("chmod")
                .args([
                    "+a",
                    "everyone allow read,write,execute,file_inherit,directory_inherit",
                ])
                .arg(&directory.0)
                .status()
                .unwrap();
            assert!(status.success());
        }

        make_private_directory(&handle).unwrap();

        assert_eq!(
            handle.metadata().unwrap().permissions().mode() & 0o777,
            0o700
        );
        #[cfg(target_os = "linux")]
        {
            use xattr::FileExt;
            assert!(handle
                .get_xattr("system.posix_acl_access")
                .unwrap()
                .is_none());
            assert!(handle
                .get_xattr("system.posix_acl_default")
                .unwrap()
                .is_none());
        }
        #[cfg(target_os = "macos")]
        assert!(acl_lines(&directory.0).is_empty());
    }

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    #[test]
    fn apple_empty_acl_private_file_and_directory_remain_idempotently_private() {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

        let directory = TemporaryDirectory::new();
        fs::set_permissions(&directory.0, fs::Permissions::from_mode(0o700)).unwrap();
        let handle = directory.open();
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(directory.path("private"))
            .unwrap();
        // The host's temporary directory may carry an inherited ACL. Normalize
        // this owned fixture first, then exercise the already-empty path twice.
        make_private(&file).unwrap();
        make_private_directory(&handle).unwrap();
        assert!(is_current_user_only(&file, false).unwrap());
        assert!(is_current_user_only(&handle, true).unwrap());
        for _ in 0..2 {
            make_private(&file).unwrap();
            make_private_directory(&handle).unwrap();
            assert!(is_current_user_only(&file, false).unwrap());
            assert!(is_current_user_only(&handle, true).unwrap());
        }
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(
            handle.metadata().unwrap().permissions().mode() & 0o777,
            0o700
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_security_copy_preserves_owner_mode_and_posix_acl() {
        use std::ffi::OsStr;
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
        use xattr::FileExt;

        assert!(crate::imp::linux_user_managed_attribute(OsStr::new(
            "user.note"
        )));
        assert!(crate::imp::linux_user_managed_attribute(OsStr::new(
            "system.posix_acl_access"
        )));
        assert!(!crate::imp::linux_user_managed_attribute(OsStr::new(
            "security.selinux"
        )));

        let directory = TemporaryDirectory::new();
        let original_path = directory.path("original");
        let temporary_path = directory.path("temporary");
        fs::write(&original_path, b"original").unwrap();
        fs::set_permissions(&original_path, fs::Permissions::from_mode(0o640)).unwrap();
        let original = File::open(&original_path).unwrap();
        original
            .set_xattr("user.festerm-security-test", b"kept")
            .unwrap();
        original
            .set_xattr("system.posix_acl_access", &named_user_acl(65_534))
            .unwrap();
        let temporary = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary_path)
            .unwrap();

        preserve_security_metadata(&original, &temporary).unwrap();

        let expected = original.metadata().unwrap();
        let actual = temporary.metadata().unwrap();
        assert_eq!(actual.uid(), expected.uid());
        assert_eq!(actual.gid(), expected.gid());
        assert_eq!(actual.mode() & 0o7777, expected.mode() & 0o7777);
        assert_eq!(
            temporary
                .get_xattr("system.posix_acl_access")
                .unwrap()
                .unwrap(),
            original
                .get_xattr("system.posix_acl_access")
                .unwrap()
                .unwrap()
        );
        assert_eq!(
            temporary
                .get_xattr("user.festerm-security-test")
                .unwrap()
                .as_deref(),
            Some(b"kept".as_slice())
        );
    }

    #[cfg(target_os = "linux")]
    fn named_user_acl(uid: u32) -> Vec<u8> {
        const ACL_USER_OBJ: u16 = 0x01;
        const ACL_USER: u16 = 0x02;
        const ACL_GROUP_OBJ: u16 = 0x04;
        const ACL_MASK: u16 = 0x10;
        const ACL_OTHER: u16 = 0x20;

        let mut acl = 2u32.to_ne_bytes().to_vec();
        for (tag, permissions, id) in [
            (ACL_USER_OBJ, 0o6u16, u32::MAX),
            (ACL_USER, 0o4u16, uid),
            (ACL_GROUP_OBJ, 0o0u16, u32::MAX),
            (ACL_MASK, 0o4u16, u32::MAX),
            (ACL_OTHER, 0o0u16, u32::MAX),
        ] {
            acl.extend_from_slice(&tag.to_ne_bytes());
            acl.extend_from_slice(&permissions.to_ne_bytes());
            acl.extend_from_slice(&id.to_ne_bytes());
        }
        acl
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_security_copy_preserves_extended_acl() {
        use std::fs::FileTimes;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        use std::process::Command;
        use std::time::{Duration, UNIX_EPOCH};

        let directory = TemporaryDirectory::new();
        let original_path = directory.path("original");
        let temporary_path = directory.path("temporary");
        fs::write(&original_path, b"original").unwrap();
        fs::set_permissions(&original_path, fs::Permissions::from_mode(0o640)).unwrap();
        let original = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&original_path)
            .unwrap();
        let old_modified = UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        original
            .set_times(FileTimes::new().set_modified(old_modified))
            .unwrap();
        let status = Command::new("chmod")
            .args(["+a", "everyone deny write"])
            .arg(&original_path)
            .status()
            .unwrap();
        assert!(status.success());
        let temporary = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o640)
            .open(&temporary_path)
            .unwrap();
        let original_security = security_metadata(&original).unwrap();
        assert!(!security_metadata_matches(&temporary, &original_security).unwrap());

        preserve_security_metadata(&original, &temporary).unwrap();

        assert_eq!(acl_lines(&original_path), acl_lines(&temporary_path));
        assert!(security_metadata_matches(&temporary, &original_security).unwrap());
        assert_ne!(
            temporary.metadata().unwrap().modified().unwrap(),
            old_modified
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn restrictive_parent_acl_is_allowed_but_permissive_acl_is_refused() {
        use std::process::Command;

        let directory = TemporaryDirectory::new();
        let status = Command::new("chmod")
            .args(["+a", "everyone deny delete"])
            .arg(&directory.0)
            .status()
            .unwrap();
        assert!(status.success());
        assert!(secure_staging_parent(&directory.open()).is_ok());

        let status = Command::new("chmod")
            .arg("-N")
            .arg(&directory.0)
            .status()
            .unwrap();
        assert!(status.success());
        let user = Command::new("id").arg("-un").output().unwrap();
        assert!(user.status.success());
        let user = String::from_utf8(user.stdout).unwrap();
        let status = Command::new("chmod")
            .args([
                "+a",
                &format!("user:{} allow add_file,delete_child", user.trim()),
            ])
            .arg(&directory.0)
            .status()
            .unwrap();
        assert!(status.success());
        assert!(secure_staging_parent(&directory.open()).is_ok());

        let status = Command::new("chmod")
            .arg("-N")
            .arg(&directory.0)
            .status()
            .unwrap();
        assert!(status.success());
        let status = Command::new("chmod")
            .args(["+a", "everyone allow read"])
            .arg(&directory.0)
            .status()
            .unwrap();
        assert!(status.success());
        assert!(secure_staging_parent(&directory.open()).is_ok());

        let status = Command::new("chmod")
            .arg("-N")
            .arg(&directory.0)
            .status()
            .unwrap();
        assert!(status.success());
        for permissions in ["add_file,delete_child", "writesecurity", "chown"] {
            let status = Command::new("chmod")
                .arg("-N")
                .arg(&directory.0)
                .status()
                .unwrap();
            assert!(status.success());
            let status = Command::new("chmod")
                .args(["+a", &format!("everyone allow {permissions}")])
                .arg(&directory.0)
                .status()
                .unwrap();
            assert!(status.success());
            assert_eq!(
                secure_staging_parent(&directory.open()).unwrap_err().kind(),
                std::io::ErrorKind::Unsupported
            );
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn inherit_only_parent_acl_does_not_grant_directory_substitution() {
        use std::process::Command;

        let directory = TemporaryDirectory::new();
        let status = Command::new("chmod")
            .args([
                "+a",
                "everyone allow add_file,file_inherit,directory_inherit,only_inherit",
            ])
            .arg(&directory.0)
            .status()
            .unwrap();
        assert!(status.success());

        assert!(secure_staging_parent(&directory.open()).is_ok());
    }

    #[test]
    fn sticky_shared_parent_requires_a_trusted_owner() {
        assert!(imp::staging_parent_security_is_safe(
            true, true, true, false
        ));
        assert!(!imp::staging_parent_security_is_safe(
            true, true, false, false
        ));
    }

    #[cfg(target_os = "macos")]
    fn acl_lines(path: &Path) -> Vec<String> {
        use std::process::Command;

        let output = Command::new("ls").arg("-le").arg(path).output().unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .skip(1)
            .map(str::trim)
            .map(str::to_owned)
            .collect()
    }
    #[test]
    fn ordinary_empty_directory_removal_and_bounded_exact_spelling_are_retained() {
        use std::os::unix::fs::PermissionsExt;
        let fixture = TemporaryDirectory::new();
        let parent = fixture.open();
        make_private_directory(&parent).unwrap();
        fs::create_dir(fixture.0.join("Public")).unwrap();
        fs::set_permissions(fixture.0.join("Public"), fs::Permissions::from_mode(0o755)).unwrap();
        assert!(directory_has_exact_entry(&parent, std::ffi::OsStr::new("Public"), 1).unwrap());
        assert!(!directory_has_exact_entry(&parent, std::ffi::OsStr::new("public"), 1).unwrap());
        assert!(directory_has_exact_entry(&parent, std::ffi::OsStr::new("Public"), 0).is_err());
        let child = open_directory_read_nofollow(&parent, Path::new("Public")).unwrap();
        assert!(directory_is_empty(&child).unwrap());
        fs::write(fixture.0.join("Public/canary"), b"original").unwrap();
        assert!(!directory_is_empty(&child).unwrap());
        assert!(remove_empty_directory(&parent, Path::new("Public"), &child).is_err());
        assert_eq!(
            fs::read(fixture.0.join("Public/canary")).unwrap(),
            b"original"
        );
        fs::remove_file(fixture.0.join("Public/canary")).unwrap();
        fs::rename(fixture.0.join("Public"), fixture.0.join("held")).unwrap();
        fs::create_dir(fixture.0.join("Public")).unwrap();
        assert!(remove_empty_directory(&parent, Path::new("Public"), &child).is_err());
        remove_empty_directory(&parent, Path::new("held"), &child).unwrap();
        assert!(fixture.0.join("Public").is_dir());
    }

    #[test]
    fn empty_private_directory_cleanup_refuses_nonempty_symlink_and_replacement() {
        use std::os::unix::fs::symlink;
        let fixture = TemporaryDirectory::new();
        let parent = fixture.open();
        make_private_directory(&parent).unwrap();
        let child = create_private_directory(&parent, Path::new("child")).unwrap();
        fs::write(fixture.path("child").join("sentinel"), b"preserve").unwrap();
        assert!(remove_empty_private_directory(&parent, Path::new("child"), &child).is_err());
        assert_eq!(
            fs::read(fixture.path("child").join("sentinel")).unwrap(),
            b"preserve"
        );
        fs::remove_file(fixture.path("child").join("sentinel")).unwrap();
        fs::rename(fixture.path("child"), fixture.path("original")).unwrap();
        symlink(fixture.path("original"), fixture.path("child")).unwrap();
        assert!(remove_empty_private_directory(&parent, Path::new("child"), &child).is_err());
        fs::remove_file(fixture.path("child")).unwrap();
        let replacement = create_private_directory(&parent, Path::new("child")).unwrap();
        assert!(remove_empty_private_directory(&parent, Path::new("child"), &child).is_err());
        remove_empty_private_directory(&parent, Path::new("child"), &replacement).unwrap();
        remove_empty_private_directory(&parent, Path::new("original"), &child).unwrap();
        assert!(!fixture.path("child").exists() && !fixture.path("original").exists());
    }
}

/// Narrow macOS Keychain handle operations; HOST policy remains in its caller.
#[cfg(any(target_os = "macos", test))]
pub mod macos_keychain;
