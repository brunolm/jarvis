use anyhow::{Result, ensure};
use windows::Win32::Media::Audio::{
    AudioSessionStateExpired, DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionEnumerator,
    IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
    eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::core::{Interface, PWSTR};

/// The volume of one app on one output device, as in the Windows volume mixer.
pub struct AppVolume {
    pub level: Level,
    pub process: u32,
    control: ISimpleAudioVolume,
}

#[derive(Clone, Debug)]
pub struct Level {
    /// Differs each time the app runs.
    pub instance: String,
    /// Stays the same. Windows remembers the volume by it, and starts the app at that volume next time.
    pub app: String,
    /// From 0 to 1.
    pub volume: f32,
}

impl AppVolume {
    pub fn set(&self, volume: f32) -> Result<()> {
        ensure!((0.0..=1.0).contains(&volume), "{volume} is not a volume");
        Ok(unsafe { self.control.SetMasterVolume(volume, std::ptr::null()) }?)
    }
}

/// Lists the volume of every running app that has used a speaker or headphones. Needs COM on this thread.
pub fn list() -> Result<Vec<AppVolume>> {
    let mut volumes = Vec::new();
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let devices = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for index in 0..devices.GetCount()? {
            let sessions = sessions(&devices.Item(index)?)?;
            for index in 0..sessions.GetCount()? {
                // An app can close at any moment, so one that cannot be read is left out.
                if let Ok(Some(volume)) = read(&sessions, index) {
                    volumes.push(volume);
                }
            }
        }
    }
    Ok(volumes)
}

unsafe fn sessions(device: &IMMDevice) -> Result<IAudioSessionEnumerator> {
    let manager: IAudioSessionManager2 = unsafe { device.Activate(CLSCTX_ALL, None) }?;
    Ok(unsafe { manager.GetSessionEnumerator() }?)
}

unsafe fn read(sessions: &IAudioSessionEnumerator, index: i32) -> Result<Option<AppVolume>> {
    unsafe {
        let session: IAudioSessionControl2 = sessions.GetSession(index)?.cast()?;
        if session.GetState()? == AudioSessionStateExpired {
            return Ok(None);
        }
        let control: ISimpleAudioVolume = session.cast()?;
        Ok(Some(AppVolume {
            level: Level {
                instance: take_string(session.GetSessionInstanceIdentifier()?)?,
                app: take_string(session.GetSessionIdentifier()?)?,
                volume: control.GetMasterVolume()?,
            },
            process: session.GetProcessId()?,
            control,
        }))
    }
}

unsafe fn take_string(text: PWSTR) -> Result<String> {
    unsafe {
        let copy = text.to_string();
        CoTaskMemFree(Some(text.0.cast()));
        Ok(copy?)
    }
}
