//! Clearing and listing the website data of one persistent profile.
//!
//! The call is admitted for the exact profile it names, only while that
//! profile is durable and not being erased, and reaches only that profile's
//! own engine store. A private partition, another profile and Work's own
//! store are refused or simply never addressed.

use std::collections::{HashMap, HashSet};

use zephium_core::browsing_data::{
    EngineDataCall, EngineDataCompletion, EngineDataFailure, EngineDataReply,
};
use zephium_core::ids::ProfileId;
use zephium_core::ports::engine::Partition;

use super::profiles::{bind_profile_persistence_class, ProfilePersistenceClass};
use super::EngineHost;

#[cfg(any(target_os = "windows", test))]
mod password_autosave;

#[cfg(target_os = "windows")]
pub(super) fn password_autosave_requested(directory: &std::path::Path) -> std::io::Result<bool> {
    password_autosave::requested(directory)
}

/// The profile a data call may act on, or why none.
pub(super) fn admitted_profile(
    partition: Partition,
    classes: &mut HashMap<ProfileId, ProfilePersistenceClass>,
    erasing: &HashSet<ProfileId>,
) -> Result<ProfileId, EngineDataFailure> {
    let profile = match partition {
        Partition::Default(profile) | Partition::Persistent(profile) => profile,
        Partition::Ephemeral(_) => return Err(EngineDataFailure::Unsupported),
    };
    if erasing.contains(&profile) {
        return Err(EngineDataFailure::Unavailable);
    }
    // A profile already bound private never gains a durable store here.
    if !bind_profile_persistence_class(classes, partition) {
        return Err(EngineDataFailure::Unsupported);
    }
    Ok(profile)
}

impl EngineHost {
    pub(crate) fn browsing_data_call(
        &mut self,
        partition: Partition,
        call: EngineDataCall,
        done: EngineDataCompletion,
    ) {
        let profile = match admitted_profile(
            partition,
            &mut self.profile_persistence_classes,
            &self.erasure_tombstones,
        ) {
            Ok(profile) => profile,
            Err(failure) => {
                done.finish(EngineDataReply::Failed(failure));
                return;
            }
        };
        #[cfg(target_os = "macos")]
        {
            use crate::platform::imp::browsing_data as native;
            match call {
                EngineDataCall::Clear { kinds, since } => {
                    native::clear(profile, kinds, since, done)
                }
                EngineDataCall::Sites => native::sites(profile, done),
                EngineDataCall::ForgetSite { site, .. } => native::forget_site(profile, site, done),
                EngineDataCall::ReadPasswordAutosave
                | EngineDataCall::SetPasswordAutosave { .. }
                | EngineDataCall::ClearSavedPasswords => {
                    done.finish(EngineDataReply::Failed(EngineDataFailure::Unsupported));
                }
            }
        }
        #[cfg(target_os = "windows")]
        {
            use crate::platform::imp::browsing_data as native;
            let _ = profile;
            match call {
                EngineDataCall::ReadPasswordAutosave => {
                    self.windows_password_autosave(partition, None, done);
                }
                EngineDataCall::SetPasswordAutosave { enabled } => {
                    self.windows_password_autosave(partition, Some(enabled), done);
                }
                EngineDataCall::Clear { kinds, since } => {
                    self.windows_browsing_data(partition, done, |target, done| {
                        native::clear(target, kinds, since, done);
                    });
                }
                EngineDataCall::Sites => {
                    self.windows_browsing_data(partition, done, native::sites);
                }
                EngineDataCall::ForgetSite { site, origins } => {
                    self.windows_browsing_data(partition, done, |target, done| {
                        native::forget_site(target, site, origins, done);
                    });
                }
                EngineDataCall::ClearSavedPasswords => {
                    self.windows_browsing_data(partition, done, native::clear_saved_passwords);
                }
            }
        }
    }
}

#[cfg(target_os = "windows")]
impl EngineHost {
    fn windows_browsing_data(
        &mut self,
        partition: Partition,
        done: EngineDataCompletion,
        apply: impl FnOnce(&crate::platform::imp::browsing_data::DataTarget, EngineDataCompletion),
    ) {
        use crate::platform::imp::browsing_data as native;
        let reached =
            self.reach_durable_profile(partition, |view| native::DataTarget::of(view).ok());
        let Some((target, page)) = reached else {
            done.finish(EngineDataReply::Failed(EngineDataFailure::Unavailable));
            return;
        };
        // A page opened only to reach the profile goes again once it answers.
        let done = match page {
            Some(page) => EngineDataCompletion::new(move |reply| {
                done.finish(reply);
                drop(page);
            }),
            None => done,
        };
        apply(&target, done);
    }

    fn windows_password_autosave(
        &mut self,
        partition: Partition,
        enabled: Option<bool>,
        done: EngineDataCompletion,
    ) {
        let Ok(directory) =
            crate::erasure::prepare_profile_directory(&self.profiles_root, partition.profile())
        else {
            done.finish(EngineDataReply::Failed(EngineDataFailure::Unavailable));
            return;
        };
        let reached = self.reach_durable_profile(partition, |view| {
            crate::platform::windows::human_password_profile(view).ok()
        });
        if enabled.is_some() && reached.is_none() {
            done.finish(EngineDataReply::Failed(EngineDataFailure::Unavailable));
            return;
        }
        let requested = match enabled {
            Some(enabled) => password_autosave::set(&directory, enabled),
            None => password_autosave::requested(&directory),
        };
        let Ok(requested) = requested else {
            done.finish(EngineDataReply::Failed(EngineDataFailure::Failed));
            return;
        };
        let native = reached.as_ref().and_then(|(profile, _page)| {
            match enabled {
                Some(_) => crate::platform::windows::apply_password_autosave(profile, requested),
                None => crate::platform::windows::read_password_autosave(profile),
            }
            .ok()
        });
        if let (Some(_), Some(actual)) = (enabled, native) {
            let mut failed = false;
            for (id, view) in &self.views {
                if self.partitions.get(id) == Some(&partition) {
                    failed |=
                        crate::platform::windows::apply_view_password_autosave(&view.view, actual)
                            .is_err();
                }
            }
            if failed {
                done.finish(EngineDataReply::Failed(EngineDataFailure::Failed));
                return;
            }
        }
        done.finish(EngineDataReply::PasswordAutosave { requested, native });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bound(
        profile: ProfileId,
        class: ProfilePersistenceClass,
    ) -> HashMap<ProfileId, ProfilePersistenceClass> {
        HashMap::from([(profile, class)])
    }

    #[test]
    fn a_durable_profile_is_admitted_as_itself_and_no_other() {
        let profile = ProfileId::generate();
        let other = ProfileId::generate();
        let mut classes = bound(other, ProfilePersistenceClass::Durable);
        let erasing = HashSet::new();
        for partition in [Partition::Persistent(profile), Partition::Default(profile)] {
            assert_eq!(
                admitted_profile(partition, &mut classes, &erasing),
                Ok(profile)
            );
        }
        assert_eq!(
            classes.get(&profile),
            Some(&ProfilePersistenceClass::Durable)
        );
        assert_eq!(classes.get(&other), Some(&ProfilePersistenceClass::Durable));
    }

    #[test]
    fn a_private_partition_is_refused_and_binds_nothing() {
        let profile = ProfileId::generate();
        let mut classes = HashMap::new();
        assert_eq!(
            admitted_profile(Partition::Ephemeral(profile), &mut classes, &HashSet::new()),
            Err(EngineDataFailure::Unsupported)
        );
        assert!(classes.is_empty());
    }

    #[test]
    fn a_profile_bound_private_never_gets_a_durable_store() {
        let profile = ProfileId::generate();
        let mut classes = bound(profile, ProfilePersistenceClass::Ephemeral);
        assert_eq!(
            admitted_profile(
                Partition::Persistent(profile),
                &mut classes,
                &HashSet::new()
            ),
            Err(EngineDataFailure::Unsupported)
        );
        assert_eq!(
            classes.get(&profile),
            Some(&ProfilePersistenceClass::Ephemeral)
        );
    }

    #[test]
    fn an_erasing_profile_is_refused() {
        let profile = ProfileId::generate();
        let mut classes = HashMap::new();
        let erasing = HashSet::from([profile]);
        assert_eq!(
            admitted_profile(Partition::Persistent(profile), &mut classes, &erasing),
            Err(EngineDataFailure::Unavailable)
        );
        assert!(classes.is_empty());
    }
}
