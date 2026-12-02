//! Fail closed before development startup can reach personal configuration.
use std::ffi::OsString;
use std::path::PathBuf;

const REFUSAL: &str =
    "Development launch context missing or invalid; use scripts/run-macos-development.py";

pub(crate) fn enforce() {
    if requires_context(
        cfg!(target_os = "macos"),
        option_env!("FESTERM_INSTALLATION_KIND"),
    ) && !valid_context(|key| std::env::var_os(key))
    {
        eprintln!("{REFUSAL}");
        std::process::exit(1);
    }
}

fn requires_context(macos: bool, installation_kind: Option<&str>) -> bool {
    macos && installation_kind == Some("development")
}

// This checks the launch context, not supervisor liveness or OS confinement.
fn valid_context(mut value: impl FnMut(&str) -> Option<OsString>) -> bool {
    let Some(root) = value("FESTERM_DEVELOPMENT_ROOT").map(PathBuf::from) else {
        return false;
    };
    if !root.is_absolute() {
        return false;
    }
    for (key, suffix) in [
        ("HOME", "home"),
        ("XDG_CONFIG_HOME", "config"),
        ("XDG_DATA_HOME", "data"),
        ("XDG_CACHE_HOME", "cache"),
        ("XDG_STATE_HOME", "state"),
        ("XDG_RUNTIME_DIR", "runtime"),
        ("TMPDIR", "tmp"),
        ("FESTERM_SESSIOND_RUNTIME_ROOT", "sessiond"),
        ("ZDOTDIR", "home"),
        ("FESTERM_CONFIG_PATH", "config/festerm.toml"),
    ] {
        if value(key).as_deref() != Some(root.join(suffix).as_os_str()) {
            return false;
        }
    }
    for (key, expected) in [
        ("PATH", "/usr/bin:/bin:/usr/sbin:/sbin"),
        ("LANG", "en_US.UTF-8"),
        ("LC_ALL", "en_US.UTF-8"),
    ] {
        if value(key).as_deref() != Some(std::ffi::OsStr::new(expected)) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn context(root: &str) -> BTreeMap<&'static str, OsString> {
        let mut values = BTreeMap::from([("FESTERM_DEVELOPMENT_ROOT", root.into())]);
        for (key, suffix) in [
            ("HOME", "home"),
            ("XDG_CONFIG_HOME", "config"),
            ("XDG_DATA_HOME", "data"),
            ("XDG_CACHE_HOME", "cache"),
            ("XDG_STATE_HOME", "state"),
            ("XDG_RUNTIME_DIR", "runtime"),
            ("TMPDIR", "tmp"),
            ("FESTERM_SESSIOND_RUNTIME_ROOT", "sessiond"),
            ("ZDOTDIR", "home"),
            ("FESTERM_CONFIG_PATH", "config/festerm.toml"),
        ] {
            values.insert(key, PathBuf::from(root).join(suffix).into_os_string());
        }
        values.extend([
            ("PATH", "/usr/bin:/bin:/usr/sbin:/sbin".into()),
            ("LANG", "en_US.UTF-8".into()),
            ("LC_ALL", "en_US.UTF-8".into()),
        ]);
        values
    }

    #[test]
    fn development_launch_requires_exact_macos_build_mode() {
        assert!(requires_context(true, Some("development")));
        for kind in [None, Some("app"), Some("Development"), Some("")] {
            assert!(!requires_context(true, kind));
        }
        assert!(!requires_context(false, Some("development")));
    }

    #[test]
    fn development_launch_accepts_canonical_context_with_spaces_and_unicode() {
        let root = if cfg!(windows) {
            "C:/private/dev 🚀"
        } else {
            "/private/dev 🚀"
        };
        let values = context(root);
        assert!(valid_context(|key| values.get(key).cloned()));
    }

    #[test]
    fn development_launch_rejects_each_missing_or_mismatched_value() {
        let root = if cfg!(windows) {
            "C:/private/dev"
        } else {
            "/private/dev"
        };
        let values = context(root);
        for key in values.keys() {
            let mut missing = values.clone();
            missing.remove(key);
            assert!(
                !valid_context(|name| missing.get(name).cloned()),
                "missing {key}"
            );
            let mut different = values.clone();
            different.insert(key, "unexpected".into());
            assert!(
                !valid_context(|name| different.get(name).cloned()),
                "different {key}"
            );
        }
        let relative = context("relative/dev");
        assert!(!valid_context(|key| relative.get(key).cloned()));
        assert!(!valid_context(|_| None));
    }
}
