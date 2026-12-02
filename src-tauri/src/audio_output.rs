//! The computer's audio outputs, for the notch's output picker: lists the
//! active render endpoints, makes one the default for every role, and tells
//! the notch when Windows changes them (`audio-outputs-changed`).

use serde::Serialize;

use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use windows::core::{implement, GUID, HSTRING, PCWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::{
    eCommunications, eConsole, eMultimedia, eRender, EDataFlow, ERole, IMMDevice,
    IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator,
    PKEY_AudioEndpoint_FormFactor, DEVICE_STATE, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantToUInt32;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED, STGM_READ,
};

/// Changes come in bursts (a Bluetooth headset adds two endpoints and flips
/// the default), so they're gathered before the notch is told.
const GATHER: Duration = Duration::from_millis(300);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioOutput {
    pub id: String,
    pub name: String,
    pub form: &'static str,
    pub is_default: bool,
}

/// The drawing an output gets, from its `EndpointFormFactor`.
pub fn form_from_factor(factor: u32) -> &'static str {
    match factor {
        1 => "speakers",
        3 => "headphones",
        5 => "headset",
        9 => "display",
        _ => "other",
    }
}

/// The default first, the rest by name.
pub(crate) fn sort_outputs(outputs: &mut [AudioOutput]) {
    outputs.sort_by(|a, b| {
        b.is_default
            .cmp(&a.is_default)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

// CPolicyConfigClient / IPolicyConfig (Windows 7 and later). Undocumented but
// stable: it's what the Sound control panel uses to set the default device,
// and what tools like EarTrumpet rely on. Only SetDefaultEndpoint is called;
// the methods before it are declared to keep the vtable in order.
const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

#[allow(non_snake_case)]
mod policy {
    use std::ffi::c_void;
    use windows::core::{interface, IUnknown, IUnknown_Vtbl, HRESULT, PCWSTR};
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::Media::Audio::ERole;

    #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    pub unsafe trait IPolicyConfig: IUnknown {
        fn GetMixFormat(&self, id: PCWSTR, fmt: *mut *mut c_void) -> HRESULT;
        fn GetDeviceFormat(&self, id: PCWSTR, default: i32, fmt: *mut *mut c_void) -> HRESULT;
        fn ResetDeviceFormat(&self, id: PCWSTR) -> HRESULT;
        fn SetDeviceFormat(&self, id: PCWSTR, a: *mut c_void, b: *mut c_void) -> HRESULT;
        fn GetProcessingPeriod(
            &self,
            id: PCWSTR,
            default: i32,
            a: *mut i64,
            b: *mut i64,
        ) -> HRESULT;
        fn SetProcessingPeriod(&self, id: PCWSTR, a: *mut i64) -> HRESULT;
        fn GetShareMode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
        fn SetShareMode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
        fn GetPropertyValue(
            &self,
            id: PCWSTR,
            store: i32,
            key: *const PROPERTYKEY,
            value: *mut c_void,
        ) -> HRESULT;
        fn SetPropertyValue(
            &self,
            id: PCWSTR,
            store: i32,
            key: *const PROPERTYKEY,
            value: *mut c_void,
        ) -> HRESULT;
        pub fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
        fn SetEndpointVisibility(&self, id: PCWSTR, visible: i32) -> HRESULT;
    }
}
use policy::IPolicyConfig;

/// COM for the calling thread, undone when dropped.
struct ComScope(bool);

impl ComScope {
    fn new() -> Self {
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() })
    }
}

impl Drop for ComScope {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn device_id(device: &IMMDevice) -> Option<String> {
    unsafe {
        let raw = device.GetId().ok()?;
        let id = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0 as *const _));
        id
    }
}

fn read_outputs() -> Vec<AudioOutput> {
    unsafe {
        let Ok(enumerator) =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return Vec::new();
        };
        let default_id = enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .ok()
            .and_then(|d| device_id(&d));
        let Ok(devices) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
            return Vec::new();
        };
        let mut outputs = Vec::new();
        for i in 0..devices.GetCount().unwrap_or(0) {
            let Ok(device) = devices.Item(i) else {
                continue;
            };
            let Some(id) = device_id(&device) else {
                continue;
            };
            let factor = device
                .OpenPropertyStore(STGM_READ)
                .and_then(|s| s.GetValue(&PKEY_AudioEndpoint_FormFactor))
                .and_then(|v| PropVariantToUInt32(&v))
                .unwrap_or(10);
            outputs.push(AudioOutput {
                is_default: default_id.as_deref() == Some(id.as_str()),
                name: crate::jack::string_prop(&device, &PKEY_Device_FriendlyName)
                    .unwrap_or_default(),
                form: form_from_factor(factor),
                id,
            });
        }
        sort_outputs(&mut outputs);
        outputs
    }
}

// Endpoint property stores and IPolicyConfig can take a while (Bluetooth
// endpoints especially), so the commands never run on the UI thread.
#[tauri::command]
pub async fn list_audio_outputs() -> Vec<AudioOutput> {
    tauri::async_runtime::spawn_blocking(|| {
        let _com = ComScope::new();
        read_outputs()
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
pub async fn set_default_audio_output(id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || set_default_output(&id))
        .await
        .map_err(|e| e.to_string())?
}

fn set_default_output(id: &str) -> Result<(), String> {
    let _com = ComScope::new();
    // Only an endpoint that is active right now: an id from a list that went
    // stale (the headset was just switched off) fails here, not half-way.
    if !read_outputs().iter().any(|o| o.id == id) {
        return Err("not an active output".into());
    }
    unsafe {
        let policy: IPolicyConfig =
            CoCreateInstance(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL).map_err(|e| e.to_string())?;
        let wide = HSTRING::from(id);
        for role in [eConsole, eMultimedia, eCommunications] {
            policy
                .SetDefaultEndpoint(PCWSTR(wide.as_ptr()), role)
                .ok()
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[implement(IMMNotificationClient)]
struct Client {
    tx: Mutex<Sender<()>>,
}

impl Client {
    fn changed(&self) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(());
        }
    }
}

impl IMMNotificationClient_Impl for Client_Impl {
    fn OnDeviceStateChanged(
        &self,
        _id: &PCWSTR,
        _state: DEVICE_STATE,
    ) -> windows::core::Result<()> {
        self.changed();
        Ok(())
    }
    fn OnDeviceAdded(&self, _id: &PCWSTR) -> windows::core::Result<()> {
        self.changed();
        Ok(())
    }
    fn OnDeviceRemoved(&self, _id: &PCWSTR) -> windows::core::Result<()> {
        self.changed();
        Ok(())
    }
    fn OnDefaultDeviceChanged(
        &self,
        flow: EDataFlow,
        _role: ERole,
        _id: &PCWSTR,
    ) -> windows::core::Result<()> {
        if flow == eRender {
            self.changed();
        }
        Ok(())
    }
    fn OnPropertyValueChanged(
        &self,
        _id: &PCWSTR,
        _key: &PROPERTYKEY,
    ) -> windows::core::Result<()> {
        Ok(())
    }
}

/// Emits `audio-outputs-changed` whenever outputs come, go, or the default
/// moves, including changes made outside Bloom.
pub fn setup_audio_output_notifications(app: AppHandle) {
    std::thread::spawn(move || {
        let (tx, rx) = channel::<()>();
        std::thread::spawn(move || {
            while rx.recv().is_ok() {
                std::thread::sleep(GATHER);
                while rx.try_recv().is_ok() {}
                let _ = app.emit("audio-outputs-changed", ());
            }
        });
        let _com = ComScope::new();
        unsafe {
            let Ok(enumerator) =
                CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
            else {
                return;
            };
            let client: IMMNotificationClient = Client { tx: Mutex::new(tx) }.into();
            if enumerator
                .RegisterEndpointNotificationCallback(&client)
                .is_err()
            {
                return;
            }
            // As in jack.rs: COM objects can't live in a static, so this
            // thread keeps them registered for the app's lifetime.
            let _kept = (enumerator, client);
            loop {
                std::thread::park();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn out(id: &str, name: &str, is_default: bool) -> AudioOutput {
        AudioOutput {
            id: id.into(),
            name: name.into(),
            form: "other",
            is_default,
        }
    }

    #[test]
    fn form_factor_mapping() {
        assert_eq!(form_from_factor(1), "speakers");
        assert_eq!(form_from_factor(3), "headphones");
        assert_eq!(form_from_factor(5), "headset");
        assert_eq!(form_from_factor(9), "display");
        assert_eq!(form_from_factor(10), "other");
        assert_eq!(form_from_factor(42), "other");
    }

    #[test]
    fn default_first_then_by_name() {
        let mut v = vec![
            out("b", "Zeta", false),
            out("a", "Alfa", false),
            out("c", "Monitor", true),
        ];
        sort_outputs(&mut v);
        assert_eq!(
            v.iter().map(|o| o.id.as_str()).collect::<Vec<_>>(),
            ["c", "a", "b"]
        );
    }

    #[test]
    fn set_unknown_id_is_error() {
        assert!(set_default_output("{no-such-device}").is_err());
    }
}
