//! One profile writer across native UI recreation in the same process.

use festerm_mobile_profiles::{ProfileError, ProfileStore};
use festerm_secret_store::SecretStore;
use std::{
    fs::File,
    io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

type SharedStore = Arc<Mutex<ProfileStore>>;
const UNAVAILABLE: &str = "Profile storage is unavailable";
const CHANGED: &str = "The original profile storage changed";

#[derive(Default)]
struct ProfileCache {
    entry: Option<Entry>,
}

struct Entry {
    path: PathBuf,
    directory: File,
    store: SharedStore,
    durable_credentials: bool,
}

#[cfg(any(target_os = "android", target_os = "ios"))]
static PROCESS_STORE: Mutex<ProfileCache> = Mutex::new(ProfileCache { entry: None });

/// The caller supplies the selected native profile path and the credential
/// backend available on first open. A reattached UI gets the original backend
/// and its durability flag, even if the new native probe had a different result.
#[cfg(any(target_os = "android", target_os = "ios"))]
pub(super) fn load_or_reuse(
    directory: &Path,
    secrets: Arc<dyn SecretStore>,
    durable_credentials: bool,
    factory: impl FnOnce(&Path, Arc<dyn SecretStore>) -> Result<ProfileStore, ProfileError>,
) -> Result<(SharedStore, bool), String> {
    PROCESS_STORE
        .lock()
        .map_err(|_| UNAVAILABLE.to_owned())?
        .load_or_reuse(
            directory,
            secrets,
            durable_credentials,
            factory,
            capture_native_profile_directory,
        )
}

impl ProfileCache {
    fn load_or_reuse(
        &mut self,
        directory: &Path,
        secrets: Arc<dyn SecretStore>,
        durable_credentials: bool,
        factory: impl FnOnce(&Path, Arc<dyn SecretStore>) -> Result<ProfileStore, ProfileError>,
        capture: impl Fn(&Path) -> Result<File, String>,
    ) -> Result<(SharedStore, bool), String> {
        if let Some(entry) = &self.entry {
            // Compare the supplied path literally, before any no-follow opens.
            if entry.path.as_os_str() != directory.as_os_str() {
                return Err(CHANGED.into());
            }
            let fresh = capture(directory)?;
            if !same_directory(&entry.directory, &fresh).map_err(|_| UNAVAILABLE)? {
                return Err(CHANGED.into());
            }
            return Ok((entry.store.clone(), entry.durable_credentials));
        }

        let initial = capture(directory)?;
        let store = Arc::new(Mutex::new(
            factory(directory, secrets).map_err(|error| error.to_string())?,
        ));
        let fresh = capture(directory)?;
        if !same_directory(&initial, &fresh).map_err(|_| UNAVAILABLE)? {
            return Err(CHANGED.into());
        }
        self.entry = Some(Entry {
            path: directory.to_owned(),
            directory: initial,
            store: store.clone(),
            durable_credentials,
        });
        Ok((store, durable_credentials))
    }
}

fn same_directory(left: &File, right: &File) -> io::Result<bool> {
    let left = left.metadata()?;
    let right = right.metadata()?;
    Ok(left.is_dir()
        && right.is_dir()
        && left.nlink() != 0
        && right.nlink() != 0
        && (left.dev(), left.ino()) == (right.dev(), right.ino()))
}

fn open_profile_directory(directory: &Path) -> Result<File, String> {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    let selected = apple_profile_path(directory).map_err(|_| UNAVAILABLE)?;
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    let directory = selected.as_path();
    let file = festerm_unix_security::open_absolute_directory_read_nofollow(directory)
        .map_err(|_| UNAVAILABLE)?;
    let metadata = file.metadata().map_err(|_| UNAVAILABLE)?;
    if metadata.uid() != festerm_unix_security::current_user_id().map_err(|_| UNAVAILABLE)?
        || metadata.nlink() == 0
    {
        return Err(UNAVAILABLE.into());
    }
    festerm_unix_security::trusted_private_storage_ancestor(&file).map_err(|_| UNAVAILABLE)?;
    Ok(file)
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
fn apple_profile_path(directory: &Path) -> io::Result<PathBuf> {
    if let Ok(rest) = directory.strip_prefix("/var") {
        let metadata = std::fs::symlink_metadata("/var")?;
        if metadata.is_symlink() {
            let target = std::fs::read_link("/var")?;
            if !matches!(target.to_str(), Some("private/var" | "/private/var")) {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            return Ok(Path::new("/private/var").join(rest));
        }
    }
    Ok(directory.to_owned())
}

#[cfg(target_os = "android")]
fn capture_native_profile_directory(directory: &Path) -> Result<File, String> {
    let native =
        festerm_android_platform::application_private_directory().map_err(|_| UNAVAILABLE)?;
    let selected = open_profile_directory(directory)?;
    if !same_directory(&native, &selected).map_err(|_| UNAVAILABLE)? {
        return Err(CHANGED.into());
    }
    Ok(native)
}

#[cfg(target_os = "ios")]
fn capture_native_profile_directory(directory: &Path) -> Result<File, String> {
    let native = festerm_secret_store::NativeAppPrivateRoot::current().map_err(|_| UNAVAILABLE)?;
    let selected = open_profile_directory(directory)?;
    if !native
        .matches_profile_directory(directory)
        .map_err(|_| UNAVAILABLE)?
        || !same_directory(&selected, &open_profile_directory(directory)?)
            .map_err(|_| UNAVAILABLE)?
    {
        return Err(CHANGED.into());
    }
    Ok(selected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use festerm_secret_store::MemorySecretStore;

    #[test]
    fn reattach_reuses_the_original_arc_and_backend_durability() {
        let root = tempfile::tempdir().unwrap();
        for durable in [false, true] {
            let mut cache = ProfileCache::default();
            let (first, first_durable) = cache
                .load_or_reuse(
                    root.path(),
                    Arc::new(MemorySecretStore::new()),
                    durable,
                    ProfileStore::open,
                    open_profile_directory,
                )
                .unwrap();
            let (reattached, reattached_durable) = cache
                .load_or_reuse(
                    root.path(),
                    Arc::new(MemorySecretStore::new()),
                    !durable,
                    |_, _| panic!("a reattached UI must not reopen the profile store"),
                    open_profile_directory,
                )
                .unwrap();
            assert!(Arc::ptr_eq(&first, &reattached));
            assert_eq!(first_durable, durable);
            assert_eq!(reattached_durable, durable);
        }
    }

    #[test]
    fn reattach_refuses_path_or_directory_identity_changes_without_adopting_them() {
        let sandbox = tempfile::tempdir().unwrap();
        let root = sandbox.path().join("profiles");
        let old = sandbox.path().join("original");
        std::fs::create_dir(&root).unwrap();
        let mut cache = ProfileCache::default();
        let (store, _) = cache
            .load_or_reuse(
                &root,
                Arc::new(MemorySecretStore::new()),
                true,
                ProfileStore::open,
                open_profile_directory,
            )
            .unwrap();
        let attempt = |cache: &mut ProfileCache, path: &Path| {
            cache.load_or_reuse(
                path,
                Arc::new(MemorySecretStore::new()),
                false,
                |_, _| panic!("an existing process store must keep its original root"),
                open_profile_directory,
            )
        };
        assert!(matches!(attempt(&mut cache, &root.join(".")), Err(error) if error == CHANGED));
        std::fs::rename(&root, &old).unwrap();
        std::fs::create_dir(&root).unwrap();
        assert!(matches!(attempt(&mut cache, &root), Err(error) if error == CHANGED));
        std::fs::remove_dir(&root).unwrap();
        std::fs::rename(old, &root).unwrap();
        assert!(Arc::ptr_eq(&attempt(&mut cache, &root).unwrap().0, &store));
    }

    #[test]
    fn failed_first_load_does_not_publish_a_replaced_profile_directory() {
        let sandbox = tempfile::tempdir().unwrap();
        let root = sandbox.path().join("profiles");
        let old = sandbox.path().join("original");
        std::fs::create_dir(&root).unwrap();
        let mut cache = ProfileCache::default();
        let result = cache.load_or_reuse(
            &root,
            Arc::new(MemorySecretStore::new()),
            true,
            |directory, secrets| {
                let store = ProfileStore::open(directory, secrets)?;
                std::fs::rename(directory, &old).unwrap();
                std::fs::create_dir(directory).unwrap();
                Ok(store)
            },
            open_profile_directory,
        );
        assert!(matches!(result, Err(error) if error == CHANGED));
        assert!(cache.entry.is_none());
    }
}
