//! Only the transfer owner writes this app-private, bounded snapshot.

use super::{JobError, ProfileId, TransferJob, MAX_JOBS};
use serde::{Deserialize, Serialize};
use std::path::Path;

const VERSION: u16 = 2;

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Snapshot {
    version: u16,
    pub jobs: Vec<TransferJob>,
}

impl Snapshot {
    pub(super) fn job_mut(&mut self, id: &ProfileId) -> Result<&mut TransferJob, JobError> {
        self.jobs
            .iter_mut()
            .find(|job| job.id == *id)
            .ok_or(JobError::Stale)
    }

    #[cfg(unix)]
    fn valid(&self) -> bool {
        let mut ids = std::collections::HashSet::with_capacity(MAX_JOBS);
        self.version == VERSION
            && self.jobs.len() <= MAX_JOBS
            && self
                .jobs
                .iter()
                .all(|job| ids.insert(&job.id) && job.valid())
    }
}

#[cfg(unix)]
mod platform {
    use super::*;
    use crate::transfer_jobs::{LocalIdentity, LocalSource};
    use festerm_unix_security as unix;
    use std::{
        fs::File,
        io::{self, Read, Write},
        os::unix::fs::MetadataExt,
    };

    const CHILD: &str = "transfer-jobs";
    const FILE: &str = "jobs.json";
    const MAX_BYTES: u64 = 4 * 1024 * 1024;
    // Leave room for all four retained stages and the bounded phase, attempt,
    // and cleanup fields of each job before admitting any immutable metadata.
    const CHECKPOINT_HEADROOM_PER_JOB: u64 = 4 * 1024;

    pub(in crate::transfer_jobs) struct Journal {
        root: File,
        directory: File,
        current: Option<LocalSource>,
        #[cfg(test)]
        pub(in crate::transfer_jobs) fail_directory_sync: bool,
    }

    impl Journal {
        pub(in crate::transfer_jobs) fn open(root: &Path) -> Result<(Self, Snapshot), JobError> {
            Self::open_checked(root).map_err(|_| JobError::Storage)
        }

        fn open_checked(root: &Path) -> io::Result<(Self, Snapshot)> {
            let root = open_profile_root(root)?;
            validate_root(&root)?;
            let name = Path::new(CHILD);
            let directory = match unix::open_directory_read_nofollow(&root, name) {
                Ok(directory) => directory,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    let directory = unix::create_private_directory(&root, name)?;
                    root.sync_all()?;
                    directory
                }
                Err(error) => return Err(error),
            };
            if !unix::is_current_user_only(&directory, true)? {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            let (current, snapshot) = match open_current(&directory)? {
                Some((mut file, stamp)) => {
                    let mut bytes = Vec::new();
                    (&mut file).take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
                    if bytes.len() as u64 > MAX_BYTES || file_stamp(&file)? != stamp {
                        return Err(io::ErrorKind::InvalidData.into());
                    }
                    let mut snapshot: Snapshot =
                        serde_json::from_slice(&bytes).map_err(|_| io::ErrorKind::InvalidData)?;
                    if snapshot.version == 1 {
                        // V1 could not own a resumable prefix. Never interpret
                        // injected checkpoint metadata as an old-format grant.
                        if snapshot
                            .jobs
                            .iter()
                            .any(|job| job.download_resume.is_some())
                        {
                            return Err(io::ErrorKind::InvalidData.into());
                        }
                        for job in &mut snapshot.jobs {
                            // V1 did not retain whether an earlier attempt had
                            // streamed before cleaning its stage and requeueing.
                            // Only never-attempted work is known to be fresh.
                            job.restart_required = job.attempt != 0
                                && !matches!(
                                    job.phase,
                                    crate::transfer_jobs::JobPhase::Completed
                                        | crate::transfer_jobs::JobPhase::Cancelled
                                );
                        }
                        snapshot.version = VERSION;
                    }
                    if !snapshot.valid() {
                        return Err(io::ErrorKind::InvalidData.into());
                    }
                    (Some(stamp), snapshot)
                }
                None => (
                    None,
                    Snapshot {
                        version: VERSION,
                        jobs: Vec::new(),
                    },
                ),
            };
            Ok((
                Self {
                    root,
                    directory,
                    current,
                    #[cfg(test)]
                    fail_directory_sync: false,
                },
                snapshot,
            ))
        }

        pub(in crate::transfer_jobs) fn save(
            &mut self,
            snapshot: &Snapshot,
            admitting: bool,
        ) -> Result<(), JobError> {
            if !snapshot.valid() {
                return Err(JobError::Storage);
            }
            let bytes = serde_json::to_vec(snapshot).map_err(|_| JobError::Storage)?;
            if admitting
                && bytes.len() as u64 + CHECKPOINT_HEADROOM_PER_JOB * snapshot.jobs.len() as u64
                    > MAX_BYTES
            {
                return Err(JobError::QueueFull);
            }
            if bytes.len() as u64 > MAX_BYTES {
                return Err(JobError::Storage);
            }
            self.write_snapshot(&bytes).map_err(|_| JobError::Storage)
        }

        fn write_snapshot(&mut self, bytes: &[u8]) -> io::Result<()> {
            self.check_current()?;
            let name = format!(".checkpoint-{}", ProfileId::generate());
            let name = Path::new(&name);
            let mut staging = unix::open_private_file(&self.directory, name, true)?;
            let mut published = false;
            let result = (|| {
                staging.write_all(bytes)?;
                staging.sync_all()?;
                file_stamp(&staging)?;
                self.check_current()?;
                if !unix::download_file_matches(&self.directory, name, &staging)? {
                    return Err(io::ErrorKind::PermissionDenied.into());
                }
                if self.current.is_none() {
                    unix::rename_noreplace(
                        &self.directory,
                        name,
                        &self.directory,
                        Path::new(FILE),
                    )?;
                } else {
                    unix::replace_private_file(&self.directory, name, Path::new(FILE))?;
                }
                published = true;
                #[cfg(test)]
                if self.fail_directory_sync {
                    return Err(io::Error::other("directory sync failed"));
                }
                self.directory.sync_all()?;
                self.current = Some(file_stamp(&staging)?);
                Ok(())
            })();
            if !published
                && unix::download_file_matches(&self.directory, name, &staging).unwrap_or(false)
            {
                let _ = unix::remove_private_staging_file(&self.directory, name);
            }
            result
        }

        fn check_current(&self) -> io::Result<()> {
            validate_root(&self.root)?;
            let current = unix::open_directory_read_nofollow(&self.root, Path::new(CHILD))?;
            if !unix::is_current_user_only(&current, true)?
                || LocalIdentity::capture(&self.directory)? != LocalIdentity::capture(&current)?
                || open_current(&self.directory)?.map(|(_, stamp)| stamp) != self.current
            {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            Ok(())
        }
    }

    fn validate_root(root: &File) -> io::Result<()> {
        let metadata = root.metadata()?;
        if metadata.uid() != unix::current_user_id()? || metadata.nlink() == 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        unix::trusted_private_storage_ancestor(root)
    }

    fn file_stamp(file: &File) -> io::Result<LocalSource> {
        if !unix::is_current_user_only(file, false)? || file.metadata()?.nlink() != 1 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let stamp = LocalSource::capture(file)?;
        if stamp.size > MAX_BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(stamp)
    }

    fn open_current(directory: &File) -> io::Result<Option<(File, LocalSource)>> {
        match unix::open_private_file(directory, Path::new(FILE), false) {
            Ok(file) => {
                let stamp = file_stamp(&file)?;
                Ok(Some((file, stamp)))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn open_profile_root(root: &Path) -> io::Result<File> {
        #[cfg(any(target_os = "ios", target_os = "macos"))]
        if let Ok(relative) = root.strip_prefix("/var") {
            // Apple's fixed /var alias is the only symlink normalization.
            let target = std::fs::read_link("/var")?;
            if target != Path::new("private/var") && target != Path::new("/private/var") {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            return unix::open_absolute_directory_read_nofollow(
                &Path::new("/private/var").join(relative),
            );
        }
        unix::open_absolute_directory_read_nofollow(root)
    }
}

#[cfg(unix)]
pub(super) use platform::Journal;

#[cfg(not(unix))]
pub(super) struct Journal;

#[cfg(not(unix))]
impl Journal {
    pub(super) fn open(_: &Path) -> Result<(Self, Snapshot), JobError> {
        Err(JobError::Storage)
    }

    pub(super) fn save(&mut self, _: &Snapshot, _admitting: bool) -> Result<(), JobError> {
        Err(JobError::Storage)
    }
}
