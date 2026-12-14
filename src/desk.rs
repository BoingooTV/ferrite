//! Ferrite: what the rest of the desk is doing, and the lights on it.
//!
//! - RGB keyboards, mice and light strips through Windows 11 Dynamic
//!   Lighting, coloured from the cover and pulsed by the bass.
//! - Whether the session is locked, to pause while you are away.
//! - Whether another app has the microphone open, to duck for calls.
//!
//! Windows only; elsewhere every check says no and the lights do nothing.

use std::sync::mpsc;

/// A colour for every lamp, sent to the lighting thread; `None` lets the
/// lamps go back to whatever else drives them.
pub type Glow = Option<[u8; 3]>;

/// The Dynamic Lighting thread: finds the lamp arrays once, then sets the
/// colour it is sent, dropping colours that pile up behind the newest.
pub struct Lights {
    sender: mpsc::Sender<Glow>,
}

impl Lights {
    pub fn start() -> Self {
        let (sender, receiver) = mpsc::channel::<Glow>();
        let _ = std::thread::Builder::new().name("dynamic-lighting".into()).spawn(move || lights_thread(receiver));
        Self { sender }
    }

    pub fn set(&self, glow: Glow) {
        let _ = self.sender.send(glow);
    }
}

#[cfg(windows)]
fn lights_thread(receiver: mpsc::Receiver<Glow>) {
    use windows::Devices::Enumeration::DeviceInformation;
    use windows::Devices::Lights::LampArray;
    let found = (|| -> windows::core::Result<Vec<LampArray>> {
        let selector = LampArray::GetDeviceSelector()?;
        let devices = DeviceInformation::FindAllAsyncAqsFilter(&selector)?.join()?;
        let mut arrays = Vec::new();
        for device in devices {
            if let Ok(array) = LampArray::FromIdAsync(&device.Id()?)?.join() {
                arrays.push(array);
            }
        }
        Ok(arrays)
    })();
    let arrays = match found {
        Ok(arrays) => arrays,
        Err(error) => {
            log::info!("no Dynamic Lighting devices: {error}");
            Vec::new()
        }
    };
    log::info!("Dynamic Lighting: {} lamp arrays", arrays.len());
    while let Ok(mut glow) = receiver.recv() {
        while let Ok(newer) = receiver.try_recv() {
            glow = newer;
        }
        for array in &arrays {
            // Lamps another app or the Settings page controls are left be.
            if !array.IsAvailable().unwrap_or(false) {
                continue;
            }
            let [r, g, b] = glow.unwrap_or([0, 0, 0]);
            let _ = array.SetIsEnabled(glow.is_some());
            let _ = array.SetColor(windows::UI::Color { A: 255, R: r, G: g, B: b });
        }
    }
}

#[cfg(not(windows))]
fn lights_thread(receiver: mpsc::Receiver<Glow>) {
    while receiver.recv().is_ok() {}
}

/// Whether the screen is locked (or on the secure desktop): the input
/// desktop cannot be switched to from here then.
#[cfg(windows)]
pub fn session_locked() -> bool {
    use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, DESKTOP_SWITCHDESKTOP, OpenInputDesktop, SwitchDesktop};
    // SAFETY: plain calls with no pointers; the handle is closed here.
    unsafe {
        let desktop = OpenInputDesktop(0, 0, DESKTOP_SWITCHDESKTOP);
        if desktop.is_null() {
            return true;
        }
        let switched = SwitchDesktop(desktop) != 0;
        CloseDesktop(desktop);
        !switched
    }
}

#[cfg(not(windows))]
pub fn session_locked() -> bool {
    false
}

/// Whether some app has the microphone open now, from the privacy
/// settings' own record: an app using it has a start time and no stop time.
#[cfg(windows)]
pub fn microphone_in_use() -> bool {
    const STORE: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";
    any_in_use(STORE, 0)
}

#[cfg(windows)]
fn any_in_use(path: &str, depth: u8) -> bool {
    use windows_sys::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_READ, RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW};
    let wide = |text: &str| text.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let mut key: HKEY = std::ptr::null_mut();
    // SAFETY: the strings are NUL-terminated and outlive the calls; the key
    // is closed before returning.
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, wide(path).as_ptr(), 0, KEY_READ, &mut key) != 0 {
            return false;
        }
        let read = |name: &str| -> Option<u64> {
            let mut value = 0u64;
            let mut size = 8u32;
            let status = RegQueryValueExW(key, wide(name).as_ptr(), std::ptr::null(), std::ptr::null_mut(), (&mut value as *mut u64).cast(), &mut size);
            (status == 0).then_some(value)
        };
        let mut used = matches!((read("LastUsedTimeStart"), read("LastUsedTimeStop")), (Some(start), Some(0)) if start > 0);
        let mut index = 0;
        while !used && depth < 2 {
            let mut name = [0u16; 512];
            let mut length = name.len() as u32;
            let status = RegEnumKeyExW(key, index, name.as_mut_ptr(), &mut length, std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
            if status != 0 {
                break;
            }
            let child = String::from_utf16_lossy(&name[..length as usize]);
            used = any_in_use(&format!(r"{path}\{child}"), depth + 1);
            index += 1;
        }
        RegCloseKey(key);
        used
    }
}

#[cfg(not(windows))]
pub fn microphone_in_use() -> bool {
    false
}
