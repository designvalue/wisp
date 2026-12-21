//! Which inputs are real microphones.
//!
//! Call apps install virtual audio devices to share your computer's sound
//! into a call ("Microsoft Teams Audio", Zoom's "ZoomAudioDevice"). They show
//! up as inputs but never carry your voice, so choosing one records silence.
//! Those are hidden. Other virtual inputs (Krisp, Loopback, BlackHole…) may
//! carry a real voice, so they are only marked.

/// Virtual devices that call apps use to share sound; never a microphone.
const SHARE_DEVICES: &[&str] = &["microsoft teams audio", "zoomaudiodevice", "zoom audio device"];

/// True for an input that is a call app's sound-sharing device.
pub fn is_share_device(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    SHARE_DEVICES.iter().any(|d| n == *d)
}

/// UIDs of devices that are virtual (made by an app, not hardware). cpal's
/// device id on macOS is `coreaudio:<UID>`.
#[cfg(target_os = "macos")]
pub fn virtual_uids() -> Vec<String> {
    use objc2_core_audio::{
        kAudioDevicePropertyDeviceUID, kAudioDevicePropertyTransportType, kAudioDeviceTransportTypeVirtual,
        kAudioHardwarePropertyDevices, kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeGlobal,
        kAudioObjectSystemObject, AudioObjectGetPropertyData, AudioObjectGetPropertyDataSize, AudioObjectID,
        AudioObjectPropertyAddress, AudioObjectPropertySelector,
    };
    use objc2_core_foundation::{CFRetained, CFString};
    use std::ptr::{null, NonNull};

    let address = |selector: AudioObjectPropertySelector| AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let system = kAudioObjectSystemObject as AudioObjectID;
    let list = address(kAudioHardwarePropertyDevices);
    let mut size = 0u32;
    // SAFETY: documented CoreAudio calls; sizes come from CoreAudio and every status is checked.
    if unsafe { AudioObjectGetPropertyDataSize(system, NonNull::from(&list), 0, null(), NonNull::from(&mut size)) } != 0 {
        return Vec::new();
    }
    let mut ids = vec![0 as AudioObjectID; size as usize / std::mem::size_of::<AudioObjectID>()];
    if ids.is_empty() {
        return Vec::new();
    }
    let status = unsafe {
        AudioObjectGetPropertyData(
            system,
            NonNull::from(&list),
            0,
            null(),
            NonNull::from(&mut size),
            NonNull::new(ids.as_mut_ptr()).expect("non-empty").cast(),
        )
    };
    if status != 0 {
        return Vec::new();
    }
    ids.truncate(size as usize / std::mem::size_of::<AudioObjectID>());

    let mut out = Vec::new();
    for id in ids {
        let transport_address = address(kAudioDevicePropertyTransportType);
        let mut transport = 0u32;
        let mut tsize = std::mem::size_of::<u32>() as u32;
        let status = unsafe {
            AudioObjectGetPropertyData(id, NonNull::from(&transport_address), 0, null(), NonNull::from(&mut tsize), NonNull::from(&mut transport).cast())
        };
        if status != 0 || transport != kAudioDeviceTransportTypeVirtual {
            continue;
        }
        let uid_address = address(kAudioDevicePropertyDeviceUID);
        let mut uid: *mut CFString = std::ptr::null_mut();
        let mut usize_ = std::mem::size_of::<*mut CFString>() as u32;
        let status = unsafe {
            AudioObjectGetPropertyData(id, NonNull::from(&uid_address), 0, null(), NonNull::from(&mut usize_), NonNull::from(&mut uid).cast())
        };
        if status == 0 {
            if let Some(uid) = NonNull::new(uid) {
                // SAFETY: returned under the create rule; we take ownership of the +1 reference.
                out.push(unsafe { CFRetained::from_raw(uid) }.to_string());
            }
        }
    }
    out
}

#[cfg(not(target_os = "macos"))]
pub fn virtual_uids() -> Vec<String> {
    Vec::new()
}

/// Whether a cpal device id (`<host>:<uid>`) names one of `virtual_uids`.
pub fn is_virtual(device_id: &str, virtual_uids: &[String]) -> bool {
    device_id.split_once(':').is_some_and(|(_, uid)| virtual_uids.iter().any(|v| v == uid))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn share_devices_are_not_microphones() {
        assert!(is_share_device("Microsoft Teams Audio"));
        assert!(is_share_device("ZoomAudioDevice"));
        assert!(!is_share_device("MacBook Pro Microphone"));
        assert!(!is_share_device("Krisp Microphone"));
    }

    #[test]
    fn matches_ids_by_uid() {
        let v = vec!["MSTeamsAudioDevice_UID".to_string()];
        assert!(is_virtual("coreaudio:MSTeamsAudioDevice_UID", &v));
        assert!(!is_virtual("coreaudio:BuiltInMicrophoneDevice", &v));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn reads_virtual_devices_without_crashing() {
        let _ = virtual_uids();
    }
}
