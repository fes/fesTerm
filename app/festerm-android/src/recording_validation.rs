//! Available only in explicitly requested native-validation builds.

use std::{
    fs::{self, DirBuilder, Permissions},
    os::unix::fs::{symlink, DirBuilderExt, MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    thread,
    time::{Duration, Instant},
};

use festerm_core::{Dimensions, Terminal};
use festerm_recording::{Completion, FinishReason, LocalStart, NameTemplates, Pacing, Recorder};
use festerm_recording_export::{
    delete_source_after_provider_publication, publish_to_provider, stage_recording,
    AndroidEncoderFactory, AndroidRecordingProvider, ExportOptions, ProviderJournal,
    StagedRecording,
};
use festerm_ui_egui::RecordingFrameSize;
use jni_legacy::{
    objects::{JClass, JString},
    sys::{jint, jstring},
    JNIEnv,
};

#[unsafe(no_mangle)]
extern "system" fn Java_io_github_fes_festerm_RecordingNativeTest_applicationPrivateRoot(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jint {
    let result = std::panic::catch_unwind(|| {
        let first = festerm_secret_store::NativeAppPrivateRoot::current().map_err(|_| ())?;
        let second = festerm_secret_store::NativeAppPrivateRoot::current().map_err(|_| ())?;
        if !first.same_root(&second) {
            return Err(());
        }
        let created = first
            .open_host_approval_directory(true)
            .map_err(|_| ())?
            .metadata()
            .map_err(|_| ())?;
        let reopened = second
            .open_host_approval_directory(false)
            .map_err(|_| ())?
            .metadata()
            .map_err(|_| ())?;
        if (created.dev(), created.ino()) != (reopened.dev(), reopened.ino()) {
            return Err(());
        }
        Ok(())
    });
    match result {
        Ok(Ok(())) => 0,
        Ok(Err(())) => 1,
        Err(_) => 2,
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_github_fes_festerm_RecordingNativeTest_processStorageAfterActivity(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    reference: JString<'_>,
) -> jint {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        use festerm_android_platform as native;
        if native::request_repaint() != Err("Android activity is unavailable") {
            return Err(());
        }
        let path = native::storage_directory().map_err(|_| ())?;
        let expected = path.metadata().map_err(|_| ())?;
        let root = native::application_private_directory().map_err(|_| ())?;
        let held = root.metadata().map_err(|_| ())?;
        if (held.dev(), held.ino()) != (expected.dev(), expected.ino()) {
            return Err(());
        }
        let reference: String = env.get_string(&reference).map_err(|_| ())?.into();
        let fixture = b"process-scoped native storage fixture";
        if !native::secret_write(&reference, fixture, false).map_err(|_| ())? {
            return Err(());
        }
        let observed = native::secret_read(&reference);
        let removed = native::secret_delete(&reference);
        if !matches!(&observed, Ok(Some(bytes)) if bytes == fixture) || removed != Ok(true) {
            return Err(());
        }
        Ok(())
    }));
    match result {
        Ok(Ok(())) => 0,
        Ok(Err(())) => 1,
        Err(_) => 2,
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_github_fes_festerm_RecordingNativeTest_nativeIndexForget(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jint {
    match std::panic::catch_unwind(
        festerm_tunnel_bridge::host_client::originals::testing::native_index_forget,
    ) {
        Ok(Ok(())) => 0,
        Ok(Err(_)) => 1,
        Err(_) => 2,
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_github_fes_festerm_RecordingNativeTest_encode(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    directory: JString<'_>,
) -> jint {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let directory: String = env
            .get_string(&directory)
            .map_err(|error| error.to_string())?
            .into();
        encode(Path::new(&directory))
    }));
    match result {
        Ok(Ok(())) => 0,
        Ok(Err(error)) => {
            eprintln!("fesTerm: Android native recording validation failed: {error}");
            1
        }
        Err(_) => {
            eprintln!("fesTerm: Android native recording validation panicked");
            2
        }
    }
}

fn encode(directory: &Path) -> Result<(), String> {
    let _ = stage_fixture(directory)?;
    Ok(())
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_github_fes_festerm_RecordingNativeTest_publish(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    directory: JString<'_>,
    tree_uri: JString<'_>,
    name: JString<'_>,
) -> jstring {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let directory: String = env
            .get_string(&directory)
            .map_err(|error| error.to_string())?
            .into();
        let tree_uri: String = env
            .get_string(&tree_uri)
            .map_err(|error| error.to_string())?
            .into();
        let name: String = env
            .get_string(&name)
            .map_err(|error| error.to_string())?
            .into();
        publish_fixture(Path::new(&directory), &tree_uri, &name)
    }));
    match result {
        Ok(Ok(uri)) => match env.new_string(uri) {
            Ok(uri) => uri.into_raw(),
            Err(_) => std::ptr::null_mut(),
        },
        Ok(Err(error)) => {
            eprintln!("fesTerm: Android provider recording validation failed: {error}");
            std::ptr::null_mut()
        }
        Err(_) => {
            eprintln!("fesTerm: Android provider recording validation panicked");
            std::ptr::null_mut()
        }
    }
}

fn stage_fixture(directory: &Path) -> Result<(StagedRecording, PathBuf), String> {
    LocalStart::now().map_err(|error| error.to_string())?;
    let source_directory = directory.join("sources");
    let staging_directory = directory.join("staging");
    for path in [&source_directory, &staging_directory] {
        DirBuilder::new()
            .mode(0o700)
            .create(path)
            .map_err(|error| error.to_string())?;
    }
    let dimensions = Dimensions::new(30, 8).map_err(|error| error.to_string())?;
    let mut red = Terminal::new(dimensions).map_err(|error| error.to_string())?;
    let mut green = Terminal::new(dimensions).map_err(|error| error.to_string())?;
    verify_collision(&source_directory, &red)?;
    let (mut recorder, streams) = Recorder::start(&source_directory, &[&red, &green], || {})
        .map_err(|error| error.to_string())?;
    for (terminal, stream, bytes) in [
        (&mut red, streams[0], b"\x1b[31mRED ONE\x1b[0m".as_slice()),
        (
            &mut green,
            streams[1],
            b"\x1b[32mGREEN TWO\x1b[0m".as_slice(),
        ),
    ] {
        recorder
            .ingest_output(stream, terminal, bytes)
            .map_err(|error| error.to_string())?;
    }
    thread::sleep(Duration::from_millis(150));
    recorder
        .stop(FinishReason::User)
        .map_err(|error| error.to_string())?;
    let source = match await_completion(&mut recorder)? {
        Completion::Complete { path, .. } => path,
        Completion::Incomplete { .. } => return Err("capture was incomplete".to_owned()),
        Completion::Failed { message, .. } => return Err(message),
    };
    let mut factory = AndroidEncoderFactory;
    let options = ExportOptions {
        pacing: Pacing::default(),
        size: RecordingFrameSize::new(256, 128).map_err(|error| error.to_string())?,
        font_size: 16.0,
    };
    let stage = |source: &Path, factory: &mut AndroidEncoderFactory| {
        stage_recording(
            source,
            &staging_directory,
            options,
            factory,
            &AtomicBool::new(false),
            |_| {},
        )
    };
    fs::set_permissions(&staging_directory, Permissions::from_mode(0o755))
        .map_err(|error| error.to_string())?;
    if stage(&source, &mut factory).is_ok() {
        return Err("non-private video staging was accepted".to_owned());
    }
    fs::set_permissions(&staging_directory, Permissions::from_mode(0o700))
        .map_err(|error| error.to_string())?;
    fs::set_permissions(&source, Permissions::from_mode(0o644))
        .map_err(|error| error.to_string())?;
    if stage(&source, &mut factory).is_ok() {
        return Err("a non-private recording source was accepted".to_owned());
    }
    fs::set_permissions(&source, Permissions::from_mode(0o600))
        .map_err(|error| error.to_string())?;
    let link = source_directory.join("linked.fstrec");
    symlink(&source, &link).map_err(|error| error.to_string())?;
    if stage(&link, &mut factory).is_ok() {
        return Err("a symlink recording source was accepted".to_owned());
    }
    fs::remove_file(link).map_err(|error| error.to_string())?;
    let staged = stage(&source, &mut factory).map_err(|error| error.to_string())?;
    if staged.videos().len() != 2 || !source.is_file() {
        return Err("the staged video set or retained source is missing".to_owned());
    }
    Ok((staged, source))
}

fn publish_fixture(directory: &Path, tree_uri: &str, name: &str) -> Result<String, String> {
    let (staged, source) = stage_fixture(directory)?;
    let mut provider =
        AndroidRecordingProvider::new(tree_uri).map_err(|error| error.to_string())?;
    let templates = NameTemplates::new(name, "session-{session_index}.mp4")
        .map_err(|error| error.to_string())?;
    let start = LocalStart::new(2026, 2, 28, 9, 6, 5).map_err(|error| error.to_string())?;
    let mut journal = ProviderJournal::begin(directory, &staged, tree_uri, &templates, start)
        .map_err(|error| error.to_string())?;
    let pending = ProviderJournal::recover(directory).map_err(|error| error.to_string())?;
    if pending.len() != 1 || pending[0].record().directory().is_some() {
        return Err("provider export intent was not recoverable".to_owned());
    }
    let mut published = publish_to_provider(
        &staged,
        &mut provider,
        &templates,
        journal.record().recording_id(),
        start,
        &AtomicBool::new(false),
        |entry| journal.remember_directory(entry),
    )
    .map_err(|error| error.to_string())?;
    let partial = ProviderJournal::recover(directory).map_err(|error| error.to_string())?;
    if !source.is_file()
        || published.videos.len() != 2
        || partial.len() != 1
        || partial[0].record().directory() != Some(&published.directory)
        || partial[0].record().published_videos().is_some()
    {
        return Err("provider publication did not preserve the source or journal".to_owned());
    }
    journal
        .mark_published(&published)
        .map_err(|error| error.to_string())?;
    let complete = ProviderJournal::recover(directory).map_err(|error| error.to_string())?;
    if complete.len() != 1
        || complete[0].record().published_videos() != Some(published.videos.as_slice())
    {
        return Err("completed provider export was not recoverable".to_owned());
    }
    delete_source_after_provider_publication(&staged, &mut published)
        .map_err(|error| error.to_string())?;
    if source.exists() {
        return Err("published source was not removed".to_owned());
    }
    journal.remove().map_err(|error| error.to_string())?;
    if !ProviderJournal::recover(directory)
        .map_err(|error| error.to_string())?
        .is_empty()
    {
        return Err("completed provider journal was not removed".to_owned());
    }
    Ok(published.directory.id)
}

fn verify_collision(directory: &Path, terminal: &Terminal) -> Result<(), String> {
    let (mut recorder, _) =
        Recorder::start(directory, &[terminal], || {}).map_err(|error| error.to_string())?;
    let existing = directory.join(format!("recording-{}.fstrec", recorder.id()));
    fs::write(&existing, b"existing recording").map_err(|error| error.to_string())?;
    recorder
        .stop(FinishReason::User)
        .map_err(|error| error.to_string())?;
    let partial = match await_completion(&mut recorder)? {
        Completion::Failed { path, .. } => path,
        _ => return Err("a source collision did not fail".to_owned()),
    };
    if !partial.is_file()
        || fs::read(&existing).map_err(|error| error.to_string())? != b"existing recording"
    {
        return Err("a source collision did not preserve both files".to_owned());
    }
    fs::remove_file(partial).map_err(|error| error.to_string())?;
    fs::remove_file(existing).map_err(|error| error.to_string())?;
    Ok(())
}

fn await_completion(recorder: &mut Recorder) -> Result<Completion, String> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match recorder.poll_completion() {
            Some(completion) => return Ok(completion),
            None if Instant::now() >= deadline => return Err("capture timed out".to_owned()),
            None => thread::sleep(Duration::from_millis(10)),
        }
    }
}
