use super::*;

// ── 1.4-phonehome: phone-home flags must be absent from release/dogfood sets ──

const PHONEHOME_FLAGS: &[FeatureFlag] = &[
    FeatureFlag::Autoupdate,
    FeatureFlag::AutoupdateUIRevamp,
    FeatureFlag::CreatingSharedSessions,
    FeatureFlag::ViewingSharedSessions,
    FeatureFlag::SessionSharingAcls,
    FeatureFlag::SharedSessionWriteToLongRunningCommands,
    FeatureFlag::AgentSharedSessions,
    FeatureFlag::AmbientAgentsRTC,
    FeatureFlag::FetchChannelVersionsFromWarpServer,
    // CrashReporting + LogExpensiveFramesInSentry: add here when track 1.1 removes them (ADR-0002).
];

#[test]
fn phonehome_flags_absent_from_release_flags() {
    for flag in PHONEHOME_FLAGS {
        assert!(
            !RELEASE_FLAGS.contains(flag),
            "RELEASE_FLAGS must not contain phone-home flag {flag:?} (ADR-0002)"
        );
    }
}

#[test]
fn phonehome_flags_absent_from_dogfood_flags() {
    for flag in PHONEHOME_FLAGS {
        assert!(
            !DOGFOOD_FLAGS.contains(flag),
            "DOGFOOD_FLAGS must not contain phone-home flag {flag:?} (ADR-0002)"
        );
    }
}

#[test]
#[ignore = "CORE-3768 - need to clean up PREVIEW_FLAGS, but this is a temporary fix for the cluttered changelog"]
fn test_all_preview_flags_have_a_description() {
    for flag in PREVIEW_FLAGS {
        assert!(
            flag.flag_description()
                .is_some_and(|description| !description.is_empty()),
            "Missing description for preview-enabled flag {flag:?}"
        );
    }
}
