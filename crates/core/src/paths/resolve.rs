//! Pure root resolution (docs/0088 D1, D3): a function of the identity,
//! the platform, the OS folders, the runtime variable and the override,
//! so both arms and both platforms are testable on any machine.

use std::path::{Path, PathBuf};

use crate::identity::Identity;

pub(super) const APP_DIR_NAME: &str = "my-dashboard";
pub(super) const DEV_APP_DIR_NAME: &str = "my-dashboard-dev";

/// The platform conventions in force (0004 Q2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Linux,
    MacOs,
}

impl Platform {
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Platform::MacOs
        } else {
            Platform::Linux
        }
    }
}

/// What `dirs` answers, gathered in one struct. The only place the app
/// asks `dirs` for folders.
#[derive(Clone, Debug, Default)]
pub struct OsFolders {
    pub config: Option<PathBuf>,
    pub data_local: Option<PathBuf>,
    pub state: Option<PathBuf>,
    pub cache: Option<PathBuf>,
}

impl OsFolders {
    pub fn from_dirs() -> Self {
        Self {
            config: dirs::config_dir(),
            data_local: dirs::data_local_dir(),
            state: dirs::state_dir(),
            cache: dirs::cache_dir(),
        }
    }
}

/// The five resolved roots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Roots {
    pub config: PathBuf,
    pub data: PathBuf,
    pub state: PathBuf,
    pub cache: PathBuf,
    pub runtime: PathBuf,
}

/// Everything resolution depends on.
#[derive(Clone, Debug)]
pub struct Inputs<'a> {
    pub identity: Identity,
    pub platform: Platform,
    pub folders: &'a OsFolders,
    /// `XDG_RUNTIME_DIR`, when set and non-empty.
    pub runtime_var: Option<PathBuf>,
    /// `DASHBOARD_STATE_DIR`, when set and non-empty.
    pub override_dir: Option<PathBuf>,
    /// `AppPaths::use_dev_profile()` was called (sealed builds only).
    pub dev_profile: bool,
    /// The per-process test root a sealed process uses when it has no
    /// override. Only the sealed arm reads it, and only a sealed process
    /// creates one.
    pub sealed_root: Option<PathBuf>,
}

/// Roots under one directory: `{root}/{config,data,state,cache,runtime}`.
pub(super) fn under(root: &Path) -> Roots {
    Roots {
        config: root.join("config"),
        data: root.join("data"),
        state: root.join("state"),
        cache: root.join("cache"),
        runtime: root.join("runtime"),
    }
}

/// The OS roots with the app folder named `app_dir`, or what could not be
/// resolved. The guard uses this form: a process without OS folders (a
/// minimal container) simply has no real roots to protect.
pub fn try_os_roots(
    platform: Platform,
    folders: &OsFolders,
    runtime_var: Option<&Path>,
    app_dir: &str,
) -> Result<Roots, &'static str> {
    match platform {
        Platform::MacOs => {
            // Native mapping (0004 Q2): Application Support holds both
            // config and data; state has no macOS convention → data root.
            let app_support = folders
                .data_local
                .clone()
                .ok_or("failed to resolve ~/Library/Application Support")?
                .join(app_dir);
            Ok(Roots {
                config: app_support.clone(),
                data: app_support.clone(),
                state: app_support.clone(),
                cache: folders
                    .cache
                    .clone()
                    .ok_or("failed to resolve ~/Library/Caches")?
                    .join(app_dir),
                // No macOS runtime convention either — state-root fallback
                // (docs/0010 D2; macOS support is deferred anyway).
                runtime: app_support.join("runtime"),
            })
        }
        Platform::Linux => {
            // `state_dir()` is Linux-only in `dirs`, hence the data-root
            // fallback for the non-XDG remainder.
            let state = folders
                .state
                .clone()
                .or_else(|| folders.data_local.clone())
                .ok_or("failed to resolve XDG state home")?
                .join(app_dir);
            // Volatile per-user slot (docs/0010 D2): XDG runtime dir when
            // the session provides one (SSH sessions sometimes don't),
            // state root otherwise.
            let runtime = runtime_var
                .map(|v| v.join(app_dir))
                .unwrap_or_else(|| state.join("runtime"));
            Ok(Roots {
                config: folders
                    .config
                    .clone()
                    .ok_or("failed to resolve XDG config home")?
                    .join(app_dir),
                data: folders
                    .data_local
                    .clone()
                    .ok_or("failed to resolve XDG data home")?
                    .join(app_dir),
                state,
                cache: folders
                    .cache
                    .clone()
                    .ok_or("failed to resolve XDG cache home")?
                    .join(app_dir),
                runtime,
            })
        }
    }
}

/// [`try_os_roots`] for the release arm, which panics when the OS cannot
/// answer where the user's home is (as it always did).
pub fn os_roots(
    platform: Platform,
    folders: &OsFolders,
    runtime_var: Option<&Path>,
    app_dir: &str,
) -> Roots {
    try_os_roots(platform, folders, runtime_var, app_dir).unwrap_or_else(|why| panic!("{why}"))
}

/// Resolve the roots for `inputs`.
///
/// The override wins in either identity. Without one, a release build
/// uses the OS folders (and ignores the dev profile). A sealed build
/// uses the `my-dashboard-dev` OS folders under the dev profile and its
/// own test root otherwise (docs/0088 D2).
pub fn resolve(inputs: &Inputs<'_>) -> Roots {
    if let Some(root) = &inputs.override_dir {
        return under(root);
    }
    match inputs.identity {
        Identity::Release => os_roots(
            inputs.platform,
            inputs.folders,
            inputs.runtime_var.as_deref(),
            APP_DIR_NAME,
        ),
        Identity::Debug if inputs.dev_profile => os_roots(
            inputs.platform,
            inputs.folders,
            inputs.runtime_var.as_deref(),
            DEV_APP_DIR_NAME,
        ),
        Identity::Debug => under(
            inputs
                .sealed_root
                .as_deref()
                .expect("a sealed process resolves roots from an override or a test root"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linux_folders() -> OsFolders {
        OsFolders {
            config: Some("/h/.config".into()),
            data_local: Some("/h/.local/share".into()),
            state: Some("/h/.local/state".into()),
            cache: Some("/h/.cache".into()),
        }
    }

    fn mac_folders() -> OsFolders {
        OsFolders {
            config: Some("/Users/u/Library/Application Support".into()),
            data_local: Some("/Users/u/Library/Application Support".into()),
            state: None,
            cache: Some("/Users/u/Library/Caches".into()),
        }
    }

    fn inputs<'a>(
        identity: Identity,
        platform: Platform,
        folders: &'a OsFolders,
        runtime: Option<&str>,
        over: Option<&str>,
    ) -> Inputs<'a> {
        Inputs {
            identity,
            platform,
            folders,
            runtime_var: runtime.map(PathBuf::from),
            override_dir: over.map(PathBuf::from),
            dev_profile: false,
            sealed_root: Some("/sealed".into()),
        }
    }

    #[test]
    fn release_linux_uses_xdg_roots_and_runtime_dir() {
        let f = linux_folders();
        let r = resolve(&inputs(
            Identity::Release,
            Platform::Linux,
            &f,
            Some("/run/user/1"),
            None,
        ));
        assert_eq!(r.config, Path::new("/h/.config/my-dashboard"));
        assert_eq!(r.data, Path::new("/h/.local/share/my-dashboard"));
        assert_eq!(r.state, Path::new("/h/.local/state/my-dashboard"));
        assert_eq!(r.cache, Path::new("/h/.cache/my-dashboard"));
        assert_eq!(r.runtime, Path::new("/run/user/1/my-dashboard"));
    }

    #[test]
    fn release_linux_without_runtime_dir_falls_back_to_state() {
        let f = linux_folders();
        let r = resolve(&inputs(Identity::Release, Platform::Linux, &f, None, None));
        assert_eq!(r.runtime, Path::new("/h/.local/state/my-dashboard/runtime"));
    }

    #[test]
    fn release_linux_without_state_dir_uses_data_root() {
        let mut f = linux_folders();
        f.state = None;
        let r = resolve(&inputs(Identity::Release, Platform::Linux, &f, None, None));
        assert_eq!(r.state, Path::new("/h/.local/share/my-dashboard"));
    }

    #[test]
    fn release_macos_uses_native_locations() {
        let f = mac_folders();
        let r = resolve(&inputs(
            Identity::Release,
            Platform::MacOs,
            &f,
            Some("/ignored"),
            None,
        ));
        let support = Path::new("/Users/u/Library/Application Support/my-dashboard");
        assert_eq!(r.config, support);
        assert_eq!(r.data, support);
        assert_eq!(r.state, support);
        assert_eq!(r.cache, Path::new("/Users/u/Library/Caches/my-dashboard"));
        assert_eq!(r.runtime, support.join("runtime"));
    }

    #[test]
    fn sealed_without_override_uses_its_own_root() {
        let f = linux_folders();
        let r = resolve(&inputs(
            Identity::Debug,
            Platform::Linux,
            &f,
            Some("/run/user/1"),
            None,
        ));
        assert_eq!(r, under(Path::new("/sealed")));
    }

    #[test]
    fn dev_profile_names_all_five_roots_my_dashboard_dev() {
        let f = linux_folders();
        let mut i = inputs(
            Identity::Debug,
            Platform::Linux,
            &f,
            Some("/run/user/1"),
            None,
        );
        i.dev_profile = true;
        let r = resolve(&i);
        assert_eq!(r.config, Path::new("/h/.config/my-dashboard-dev"));
        assert_eq!(r.data, Path::new("/h/.local/share/my-dashboard-dev"));
        assert_eq!(r.state, Path::new("/h/.local/state/my-dashboard-dev"));
        assert_eq!(r.cache, Path::new("/h/.cache/my-dashboard-dev"));
        assert_eq!(r.runtime, Path::new("/run/user/1/my-dashboard-dev"));
        i.runtime_var = None;
        assert_eq!(
            resolve(&i).runtime,
            Path::new("/h/.local/state/my-dashboard-dev/runtime")
        );
        // The override still beats the profile, and release ignores it.
        i.override_dir = Some("/o".into());
        assert_eq!(resolve(&i), under(Path::new("/o")));
        i.override_dir = None;
        i.identity = Identity::Release;
        assert_eq!(resolve(&i).config, Path::new("/h/.config/my-dashboard"));
    }

    #[test]
    fn override_wins_in_both_identities_and_platforms() {
        for identity in [Identity::Release, Identity::Debug] {
            for (platform, f) in [
                (Platform::Linux, linux_folders()),
                (Platform::MacOs, mac_folders()),
            ] {
                let r = resolve(&inputs(
                    identity,
                    platform,
                    &f,
                    Some("/run/user/1"),
                    Some("/o"),
                ));
                assert_eq!(r, under(Path::new("/o")));
            }
        }
    }
}
