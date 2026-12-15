use crate::state::{AudioOutput, BluetoothDevice};
use std::sync::mpsc;
use std::time::Duration;
use windows::core::{implement, w, Interface, GUID, HSTRING, PCWSTR};
use windows::Devices::{Bluetooth::*, Enumeration::*, Radios::*};
use windows::Foundation::{Collections::IIterable, IPropertyValue, TypedEventHandler};
use windows::Media::Devices::{AudioDeviceRole, MediaDevice};
use windows::Networking::Connectivity::NetworkInformation;
use windows::Win32::{
    Foundation::*,
    Media::Audio::{Endpoints::*, *},
    System::{Com::*, Registry::*},
    UI::WindowsAndMessaging::*,
};

fn radios(kind: RadioKind) -> Vec<Radio> {
    Radio::GetRadiosAsync()
        .and_then(|op| op.get())
        .map(|list| list.into_iter().filter(|r| r.Kind() == Ok(kind)).collect())
        .unwrap_or_default()
}

fn set_radio(kind: RadioKind, on: bool) -> bool {
    if Radio::RequestAccessAsync().and_then(|op| op.get()) != Ok(RadioAccessStatus::Allowed) {
        return false;
    }
    let state = if on { RadioState::On } else { RadioState::Off };
    let mut changed = false;
    for r in radios(kind) {
        changed |= r.SetStateAsync(state).and_then(|op| op.get()) == Ok(RadioAccessStatus::Allowed);
    }
    changed
}

pub fn set_wifi(on: bool) -> bool {
    set_radio(RadioKind::WiFi, on)
}
pub fn set_bluetooth(on: bool) -> bool {
    set_radio(RadioKind::Bluetooth, on)
}

pub fn read_wifi() -> (bool, Option<String>) {
    let ssid = NetworkInformation::GetConnectionProfiles()
        .ok()
        .and_then(|profiles| {
            profiles.into_iter().find_map(|p| {
                let name = p
                    .WlanConnectionProfileDetails()
                    .ok()?
                    .GetConnectedSsid()
                    .ok()?
                    .to_string();
                (!name.is_empty()).then_some(name)
            })
        });
    (
        ssid.is_some()
            || radios(RadioKind::WiFi)
                .iter()
                .any(|r| r.State() == Ok(RadioState::On)),
        ssid,
    )
}

fn batteries() -> windows::core::Result<Vec<(String, u8)>> {
    // Bluetooth drivers expose the level on the PnP node, sometimes on a child service.
    let key = HSTRING::from("{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2");
    let props = IIterable::<HSTRING>::try_from(vec![key.clone()])?;
    let nodes = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
        &HSTRING::from(r#"System.Devices.DeviceInstanceId:~<"BTH""#),
        &props,
        DeviceInformationKind::Device,
    )?
    .get()?;
    Ok(nodes
        .into_iter()
        .filter_map(|node| {
            let value = node
                .Properties()
                .ok()?
                .Lookup(&key)
                .ok()?
                .cast::<IPropertyValue>()
                .ok()?
                .GetUInt8()
                .ok()?;
            (value <= 100).then_some((node.Id().ok()?.to_string().to_ascii_lowercase(), value))
        })
        .collect())
}

pub fn read_bluetooth() -> (bool, Vec<BluetoothDevice>) {
    let on = radios(RadioKind::Bluetooth)
        .iter()
        .any(|r| r.State() == Ok(RadioState::On));
    let mut devices = Vec::new();
    let status = BluetoothConnectionStatus::Connected;
    for selector in [
        BluetoothDeviceClassic::GetDeviceSelectorFromConnectionStatus(status),
        BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(status),
    ]
    .into_iter()
    .flatten()
    {
        if let Ok(list) =
            DeviceInformation::FindAllAsyncAqsFilter(&selector).and_then(|op| op.get())
        {
            for d in list {
                let Ok(name) = d.Name() else { continue };
                let addr = d.Id().ok().and_then(|id| {
                    BluetoothDeviceClassic::FromIdAsync(&id)
                        .and_then(|op| op.get())
                        .and_then(|dev| dev.BluetoothAddress())
                        .or_else(|_| {
                            BluetoothLEDevice::FromIdAsync(&id)?
                                .get()?
                                .BluetoothAddress()
                        })
                        .ok()
                });
                devices.push((name.to_string(), addr));
            }
        }
    }
    let mut result = Vec::new();
    if !devices.is_empty() {
        let levels = batteries().unwrap_or_default();
        devices.sort();
        devices.dedup();
        for (name, addr) in devices {
            let battery_pct = addr.and_then(|a| {
                levels
                    .iter()
                    .find(|(id, _)| id.contains(&format!("{a:012x}")))
                    .map(|(_, v)| *v)
            });
            result.push(BluetoothDevice {
                name,
                icon: None,
                battery_pct,
            });
        }
    }
    (on || !result.is_empty(), result)
}
use windows::Devices::Bluetooth::BluetoothDevice as BluetoothDeviceClassic;

pub fn turn_screen_off() -> bool {
    unsafe {
        PostMessageW(
            HWND_BROADCAST,
            WM_SYSCOMMAND,
            WPARAM(SC_MONITORPOWER as usize),
            LPARAM(2),
        )
        .is_ok()
    }
}

const PERSONALIZE: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
pub fn read_dark_mode() -> Option<bool> {
    let mut value = 0u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PERSONALIZE,
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut 4),
        )
        .ok()
        .ok()?;
    }
    Some(value == 0)
}
pub fn set_dark_mode(dark: bool) -> bool {
    let value = u32::from(!dark);
    unsafe {
        for key in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
            if RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PERSONALIZE,
                key,
                REG_DWORD.0,
                Some((&value as *const u32).cast()),
                4,
            )
            .is_err()
            {
                return false;
            }
        }
        let _ = SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(w!("ImmersiveColorSet").as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            300,
            None,
        );
    }
    true
}

pub fn list_audio_outputs() -> Vec<AudioOutput> {
    let default = MediaDevice::GetDefaultAudioRenderId(AudioDeviceRole::Default).ok();
    let Ok(list) = MediaDevice::GetAudioRenderSelector()
        .and_then(|s| DeviceInformation::FindAllAsyncAqsFilter(&s)?.get())
    else {
        return vec![];
    };
    list.into_iter()
        .filter_map(|d| {
            if !d.IsEnabled().ok()? {
                return None;
            }
            let path = d.Id().ok()?;
            let id = path.to_string().split('#').nth(2)?.to_owned();
            Some(AudioOutput {
                id,
                description: d.Name().ok()?.to_string(),
                is_default: default.as_ref() == Some(&path),
            })
        })
        .collect()
}

// Windows has no public desktop API to set the default endpoint. Bind only
// the Windows 10/11 IPolicyConfig IID and its SetDefaultEndpoint slot.
windows_core::imp::define_interface!(Policy, PolicyVtbl, 0xf8679f50_850a_41cf_9c72_430f290290c8);
#[repr(C)]
pub struct PolicyVtbl {
    base: windows_core::IUnknown_Vtbl,
    unused: [usize; 10],
    set_default:
        unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR, ERole) -> windows_core::HRESULT,
}
pub fn set_default_audio_output(id: &str) -> bool {
    if !list_audio_outputs().iter().any(|d| d.id == id) {
        return false;
    }
    let name = HSTRING::from(id);
    unsafe {
        let initialized = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let ok = CoCreateInstance::<_, Policy>(
            &GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9),
            None,
            CLSCTX_ALL,
        )
        .is_ok_and(|policy| {
            [eConsole, eMultimedia, eCommunications]
                .into_iter()
                .all(|role| {
                    (policy.vtable().set_default)(policy.as_raw(), PCWSTR(name.as_ptr()), role)
                        .is_ok()
                })
        });
        if initialized {
            CoUninitialize();
        }
        ok
    }
}

#[implement(IAudioEndpointVolumeCallback)]
struct VolumeListener(mpsc::SyncSender<bool>);
impl IAudioEndpointVolumeCallback_Impl for VolumeListener_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows_core::Result<()> {
        let _ = self.0.try_send(false);
        Ok(())
    }
}

pub fn watch_volume_events(mut on_event: impl FnMut()) {
    loop {
        let registered = super::windows::with_endpoint(eRender, |vol| unsafe {
            let (tx, rx) = mpsc::sync_channel(8);
            let listener: IAudioEndpointVolumeCallback = VolumeListener(tx.clone()).into();
            vol.RegisterControlChangeNotify(&listener).ok()?;
            let token = MediaDevice::DefaultAudioRenderDeviceChanged(&TypedEventHandler::new(
                move |_, _| {
                    let _ = tx.try_send(true);
                    Ok(())
                },
            ))
            .ok();
            on_event();
            while let Ok(false) =
                rx.recv_timeout(Duration::from_secs(if token.is_some() { 60 } else { 2 }))
            {
                on_event();
            }
            if let Some(t) = token {
                let _ = MediaDevice::RemoveDefaultAudioRenderDeviceChanged(t);
            }
            let _ = vol.UnregisterControlChangeNotify(&listener);
            Some(())
        });
        if registered.is_none() {
            std::thread::sleep(Duration::from_secs(1));
            on_event();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a Windows desktop with an active speaker"]
    fn windows_live_controls() {
        let outputs = list_audio_outputs();
        let wifi = read_wifi();
        let bt = read_bluetooth();
        let _ = super::super::telemetry_windows::gpu();
        std::thread::sleep(Duration::from_millis(600));
        let gpu = super::super::telemetry_windows::gpu().unwrap();
        println!("outputs {}, default {}, Wi-Fi {}, SSID available {}, Bluetooth {}, devices {}, battery levels {}, GPU {:?}",
            outputs.len(),outputs.iter().filter(|d|d.is_default).count(),wifi.0,wifi.1.is_some(),bt.0,bt.1.len(),bt.1.iter().filter(|d|d.battery_pct.is_some()).count(),gpu);
        assert!(read_dark_mode().is_some());
        assert!(outputs
            .iter()
            .any(|d| d.is_default && d.id.starts_with("{0.")));
        assert!(gpu.usage_pct.is_some());
        super::super::windows::with_endpoint(eRender, |vol| unsafe {
            let (tx, _) = mpsc::sync_channel(1);
            let listener: IAudioEndpointVolumeCallback = VolumeListener(tx).into();
            vol.RegisterControlChangeNotify(&listener).ok()?;
            vol.UnregisterControlChangeNotify(&listener).ok()
        })
        .unwrap();
    }
}
