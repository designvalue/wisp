//! Icons of the call apps installed on this computer, for Settings and the
//! "Record this call?" window. Read from the apps themselves through
//! NSWorkspace, drawn at 64×64 and kept for the session. Nothing is fetched
//! from the network; apps that aren't installed get no icon.

use std::collections::HashMap;
use std::sync::OnceLock;

/// macOS bundle ids for each detection key (src/detection/probe.rs). The
/// first one installed wins.
const BUNDLES: &[(&str, &[&str])] = &[
    ("zoom", &["us.zoom.xos"]),
    ("teams", &["com.microsoft.teams2", "com.microsoft.teams"]),
    ("slack", &["com.tinyspeck.slackmacgap"]),
    ("webex", &["Cisco-Systems.Spark", "com.webex.meetingmanager"]),
    ("discord", &["com.hnc.Discord"]),
    ("whatsapp", &["net.whatsapp.WhatsApp", "desktop.WhatsApp"]),
    ("facetime", &["com.apple.FaceTime"]),
    ("skype", &["com.skype.skype"]),
    ("chrome", &["com.google.Chrome"]),
    ("safari", &["com.apple.Safari"]),
    ("edge", &["com.microsoft.edgemac"]),
    ("firefox", &["org.mozilla.firefox"]),
    ("arc", &["company.thebrowser.Browser"]),
    ("brave", &["com.brave.Browser"]),
    ("chromium", &["org.chromium.Chromium"]),
    ("opera", &["com.operasoftware.Opera"]),
    ("vivaldi", &["com.vivaldi.Vivaldi"]),
];

/// PNG bytes by detection key, for the apps found on this computer.
pub fn call_app_icons() -> &'static HashMap<String, Vec<u8>> {
    static ICONS: OnceLock<HashMap<String, Vec<u8>>> = OnceLock::new();
    ICONS.get_or_init(|| {
        BUNDLES
            .iter()
            .filter_map(|(key, ids)| ids.iter().find_map(|id| platform::icon_png(id, 64)).map(|png| (key.to_string(), png)))
            .collect()
    })
}

#[cfg(target_os = "macos")]
mod platform {
    use objc2::rc::autoreleasepool;
    use objc2::AnyThread;
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSDeviceRGBColorSpace, NSGraphicsContext, NSWorkspace};
    use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};

    /// The icon of the app with this bundle id, as a `size`×`size` PNG.
    pub fn icon_png(bundle_id: &str, size: isize) -> Option<Vec<u8>> {
        autoreleasepool(|_| {
            let ws = NSWorkspace::sharedWorkspace();
            let url = ws.URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle_id))?;
            let path = url.path()?;
            let image = ws.iconForFile(&path);
            // SAFETY: a null planes pointer asks AppKit to allocate the pixels;
            // the sizes describe a plain 8-bit RGBA bitmap.
            let rep = unsafe {
                NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                    NSBitmapImageRep::alloc(),
                    std::ptr::null_mut(),
                    size,
                    size,
                    8,
                    4,
                    true,
                    false,
                    NSDeviceRGBColorSpace,
                    0,
                    0,
                )
            }?;
            let ctx = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep)?;
            NSGraphicsContext::saveGraphicsState_class();
            NSGraphicsContext::setCurrentContext(Some(&ctx));
            image.drawInRect(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(size as f64, size as f64)));
            ctx.flushGraphics();
            NSGraphicsContext::restoreGraphicsState_class();
            // SAFETY: an empty properties dictionary is valid for PNG.
            let png = unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }?;
            Some(png.to_vec())
        })
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    pub fn icon_png(_bundle_id: &str, _size: isize) -> Option<Vec<u8>> {
        None
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    #[test]
    fn finds_a_built_in_app_icon() {
        // Safari ships with every Mac.
        let png = super::platform::icon_png("com.apple.Safari", 64).expect("Safari's icon");
        assert_eq!(&png[1..4], b"PNG");
        assert!(super::platform::icon_png("org.wisp.not-an-app", 64).is_none());
    }
}
