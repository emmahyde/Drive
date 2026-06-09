use super::is_warp_bundle;

#[test]
fn is_warp_bundle_recognises_warp_channels() {
    assert!(is_warp_bundle("dev.drive.Drive"));
    assert!(is_warp_bundle("dev.drive.DriveDev"));
    assert!(is_warp_bundle("dev.drive.DrivePreview"));
    assert!(is_warp_bundle("dev.drive.DriveOss"));
}

#[test]
fn is_warp_bundle_rejects_other_apps() {
    assert!(!is_warp_bundle("com.microsoft.VSCode"));
    assert!(!is_warp_bundle("com.apple.TextEdit"));
    assert!(!is_warp_bundle("dev.zed.Zed"));
    assert!(!is_warp_bundle("invalid"));
    assert!(!is_warp_bundle(""));
}
