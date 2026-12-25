//! The microphone through Windows' own voice capture DSP (the echo canceller of calls): it hears
//! what this PC plays on its speakers and takes it out of the microphone, so the assistant's own
//! voice and the music or video playing on the PC do not reach the recognizer. Noise
//! suppression is the same DSP's, behind "Reduzir ruído". Audio stays in memory; nothing is
//! logged.
//!
//! A communications stream would make Windows lower the other apps' sound ("reduce other sounds
//! by 80%"); the app's audio sessions opt out of that before the DSP starts.

#[cfg(target_os = "windows")]
mod win {
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::{implement, Interface, GUID, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{PROPERTYKEY, VARIANT_BOOL};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eConsole, eRender, EDataFlow, ERole, IAudioClient, IAudioRenderClient, IAudioSessionControl2,
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, IAudioSessionManager2, IMMDevice,
    IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE, WAVEFORMATEX, WAVE_FORMAT_PCM,
};
use windows::Win32::Media::DxMediaObjects::{
    IMediaBuffer, IMediaBuffer_Impl, IMediaObject, MoFreeMediaType, MoInitMediaType, DMO_MEDIA_TYPE, DMO_OUTPUT_DATA_BUFFER,
    DMO_OUTPUT_DATA_BUFFERF_INCOMPLETE,
};
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PROPVARIANT};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, STGM_READ};
use windows::Win32::System::Variant::{VT_BOOL, VT_I4, VT_LPWSTR};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;

/// CLSID_CWMAudioAEC and the MFPKEY_WMAAECMA_* keys of wmcodecdsp.h.
const CLSID_AEC: GUID = GUID::from_u128(0x745057c7_f353_4f2d_a7ee_58434477730e);
const AEC_KEYS: GUID = GUID::from_u128(0x6f52c567_0360_4bd2_9617_ccbf1421c939);
const SYSTEM_MODE: PROPERTYKEY = PROPERTYKEY { fmtid: AEC_KEYS, pid: 2 };
const DMO_SOURCE_MODE: PROPERTYKEY = PROPERTYKEY { fmtid: AEC_KEYS, pid: 3 };
const DEVICE_INDEXES: PROPERTYKEY = PROPERTYKEY { fmtid: AEC_KEYS, pid: 4 };
const FEATURE_MODE: PROPERTYKEY = PROPERTYKEY { fmtid: AEC_KEYS, pid: 5 };
const FEATR_NS: PROPERTYKEY = PROPERTYKEY { fmtid: AEC_KEYS, pid: 8 };
const FEATR_AGC: PROPERTYKEY = PROPERTYKEY { fmtid: AEC_KEYS, pid: 9 };
/// SINGLE_CHANNEL_AEC: one microphone, echo cancelled.
const SINGLE_CHANNEL_AEC: i32 = 0;

const MEDIATYPE_AUDIO: GUID = GUID::from_u128(0x73647561_0000_0010_8000_00aa00389b71);
const MEDIASUBTYPE_PCM: GUID = GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);
const FORMAT_WAVEFORMATEX: GUID = GUID::from_u128(0x05589f81_c356_11ce_bf01_00aa0055595a);

fn prop_i32(value: i32) -> PROPVARIANT {
    let mut p = PROPVARIANT::default();
    unsafe {
        let inner = &mut *p.Anonymous.Anonymous;
        inner.vt = VT_I4;
        inner.Anonymous.lVal = value;
    }
    p
}

fn prop_bool(value: bool) -> PROPVARIANT {
    let mut p = PROPVARIANT::default();
    unsafe {
        let inner = &mut *p.Anonymous.Anonymous;
        inner.vt = VT_BOOL;
        inner.Anonymous.boolVal = VARIANT_BOOL(if value { -1 } else { 0 });
    }
    p
}

/// The DSP writes its output into a buffer the caller owns.
#[implement(IMediaBuffer)]
struct Buffer {
    data: std::cell::UnsafeCell<Vec<u8>>,
    len: std::cell::Cell<u32>,
}

impl IMediaBuffer_Impl for Buffer_Impl {
    fn SetLength(&self, length: u32) -> windows::core::Result<()> {
        let max = unsafe { (*self.data.get()).len() as u32 };
        if length > max {
            return Err(windows::Win32::Foundation::E_INVALIDARG.into());
        }
        self.len.set(length);
        Ok(())
    }

    fn GetMaxLength(&self) -> windows::core::Result<u32> {
        Ok(unsafe { (*self.data.get()).len() as u32 })
    }

    fn GetBufferAndLength(&self, buffer: *mut *mut u8, length: *mut u32) -> windows::core::Result<()> {
        unsafe {
            if !buffer.is_null() {
                *buffer = (*self.data.get()).as_mut_ptr();
            }
            if !length.is_null() {
                *length = self.len.get();
            }
        }
        Ok(())
    }
}

fn enumerator() -> windows::core::Result<IMMDeviceEnumerator> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
    }
}

fn device_id(device: &IMMDevice) -> Option<String> {
    unsafe {
        let id: PWSTR = device.GetId().ok()?;
        let text = id.to_string().ok();
        CoTaskMemFree(Some(id.0 as *const _));
        text
    }
}

fn friendly_name(device: &IMMDevice) -> Option<String> {
    unsafe {
        let store = device.OpenPropertyStore(STGM_READ).ok()?;
        let mut value = store.GetValue(&PKEY_Device_FriendlyName).ok()?;
        let inner = &*value.Anonymous.Anonymous;
        let name = (inner.vt == VT_LPWSTR).then(|| inner.Anonymous.pwszVal.to_string().ok()).flatten();
        let _ = PropVariantClear(&mut value);
        name
    }
}

/// The index, in the DSP's order (active endpoints), of the endpoint named like `name` (waveIn
/// cuts names at 31 characters), or of the default one.
fn index_of(e: &IMMDeviceEnumerator, flow: EDataFlow, name: Option<&str>) -> Option<i32> {
    unsafe {
        let all = e.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE).ok()?;
        let count = all.GetCount().ok()?;
        let wanted = name.map(str::to_owned);
        let default_id = e.GetDefaultAudioEndpoint(flow, eConsole).ok().and_then(|d| device_id(&d));
        for i in 0..count {
            let Ok(device) = all.Item(i) else { continue };
            let hit = match &wanted {
                Some(n) => friendly_name(&device).is_some_and(|f| f.starts_with(n.as_str()) || n.starts_with(f.as_str())),
                None => default_id.is_some() && device_id(&device) == default_id,
            };
            if hit {
                return Some(i as i32);
            }
        }
        None
    }
}

/// Keeps Windows from lowering the other apps while this process has a communications stream.
fn opt_out_of_ducking(e: &IMMDeviceEnumerator) {
    for flow in [eCapture, eRender] {
        for role in [eConsole, eCommunications] {
            unsafe {
                let Ok(device) = e.GetDefaultAudioEndpoint(flow, role as ERole) else { continue };
                let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
                let Ok(control) = manager.GetAudioSessionControl(None, 0) else { continue };
                if let Ok(control) = control.cast::<IAudioSessionControl2>() {
                    let _ = control.SetDuckingPreference(true);
                }
            }
        }
    }
}

/// Silence played on the speakers for as long as the DSP runs: with nothing playing, Windows
/// sends the DSP no loopback audio and it refuses to give out the microphone.
struct Silence {
    client: IAudioClient,
    render: IAudioRenderClient,
    frames: u32,
}

impl Silence {
    fn start(e: &IMMDeviceEnumerator) -> Option<Self> {
        unsafe {
            let device = e.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None).ok()?;
            let format = client.GetMixFormat().ok()?;
            let made = client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 2_000_000, 0, format, None);
            CoTaskMemFree(Some(format as *const _));
            made.ok()?;
            let frames = client.GetBufferSize().ok()?;
            let render: IAudioRenderClient = client.GetService().ok()?;
            let silence = Self { client, render, frames };
            silence.feed();
            silence.client.Start().ok()?;
            Some(silence)
        }
    }

    fn feed(&self) {
        unsafe {
            let Ok(padding) = self.client.GetCurrentPadding() else { return };
            let free = self.frames.saturating_sub(padding);
            if free > 0 && self.render.GetBuffer(free).is_ok() {
                let _ = self.render.ReleaseBuffer(free, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32);
            }
        }
    }
}

impl Drop for Silence {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

/// Whether anything is coming out of the default speakers now; None when Windows cannot say.
pub fn sound_playing() -> Option<bool> {
    unsafe {
        let e = enumerator().ok()?;
        let device = e.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        let meter = device.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None).ok()?;
        Some(meter.GetPeakValue().ok()? > 0.002)
    }
}

/// Captures until `running` is false, handing 16 kHz mono samples to `on_audio`. `microphone`
/// is the waveIn name of the chosen device (None for the default). Err only when the DSP could
/// not start, before any audio: the caller falls back to the plain microphone.
pub fn run(microphone: Option<&str>, reduce_noise: bool, running: &AtomicBool, on_audio: &mut dyn FnMut(&[i16])) -> Result<(), String> {
    let e = enumerator().map_err(|_| "no audio devices")?;
    opt_out_of_ducking(&e);
    let capture = index_of(&e, eCapture, microphone).or_else(|| index_of(&e, eCapture, None)).ok_or("microphone not found")?;
    let render = index_of(&e, eRender, None).ok_or("no speakers")?;
    unsafe {
        let dmo: IMediaObject = CoCreateInstance(&CLSID_AEC, None, CLSCTX_INPROC_SERVER).map_err(|_| "no voice capture DSP")?;
        let props: IPropertyStore = dmo.cast().map_err(|_| "no DSP properties")?;
        let set = |key: &PROPERTYKEY, value: PROPVARIANT| props.SetValue(key, &value).map_err(|_| "DSP property refused");
        set(&SYSTEM_MODE, prop_i32(SINGLE_CHANNEL_AEC))?;
        set(&DMO_SOURCE_MODE, prop_bool(true))?;
        set(&DEVICE_INDEXES, prop_i32((render << 16) | (capture & 0xFFFF)))?;
        set(&FEATURE_MODE, prop_bool(true))?;
        set(&FEATR_NS, prop_i32(i32::from(reduce_noise)))?;
        set(&FEATR_AGC, prop_bool(false))?;

        let mut media = DMO_MEDIA_TYPE::default();
        MoInitMediaType(&mut media, std::mem::size_of::<WAVEFORMATEX>() as u32).map_err(|_| "no media type")?;
        media.majortype = MEDIATYPE_AUDIO;
        media.subtype = MEDIASUBTYPE_PCM;
        media.lSampleSize = 0;
        media.bFixedSizeSamples = true.into();
        media.bTemporalCompression = false.into();
        media.formattype = FORMAT_WAVEFORMATEX;
        *(media.pbFormat as *mut WAVEFORMATEX) = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: 16_000,
            nAvgBytesPerSec: 32_000,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let typed = dmo.SetOutputType(0, Some(&media), 0);
        let _ = MoFreeMediaType(&mut media);
        typed.map_err(|_| "DSP format refused")?;
        dmo.AllocateStreamingResources().map_err(|_| "DSP did not start")?;

        let buffer: IMediaBuffer = Buffer { data: std::cell::UnsafeCell::new(vec![0u8; 32_000]), len: std::cell::Cell::new(0) }.into();
        let mut samples: Vec<i16> = Vec::with_capacity(16_000);
        let mut failures = 0;
        let silence = Silence::start(&e);
        while running.load(Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(10));
            if let Some(s) = &silence {
                s.feed();
            }
            loop {
                let mut out = [DMO_OUTPUT_DATA_BUFFER { pBuffer: ManuallyDrop::new(Some(buffer.clone())), dwStatus: 0, rtTimestamp: 0, rtTimelength: 0 }];
                let mut status = 0u32;
                let result = dmo.ProcessOutput(0, &mut out, &mut status);
                let flags = out[0].dwStatus;
                ManuallyDrop::drop(&mut out[0].pBuffer);
                if result.is_err() {
                    failures += 1;
                    // The DSP lost a device (unplugged, changed): let the caller start over.
                    if failures > 300 {
                        let _ = dmo.FreeStreamingResources();
                        return Ok(());
                    }
                    break;
                }
                failures = 0;
                let mut data: *mut u8 = std::ptr::null_mut();
                let mut len = 0u32;
                if buffer.GetBufferAndLength(Some(&mut data), Some(&mut len)).is_ok() && len >= 2 && !data.is_null() {
                    let bytes = std::slice::from_raw_parts(data, len as usize & !1);
                    samples.clear();
                    samples.extend(bytes.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])));
                    on_audio(&samples);
                }
                let _ = buffer.SetLength(0);
                if flags & (DMO_OUTPUT_DATA_BUFFERF_INCOMPLETE.0 as u32) == 0 {
                    break;
                }
            }
        }
        let _ = dmo.FreeStreamingResources();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore]
    fn hears_through_the_dsp() {
        let running = std::sync::atomic::AtomicBool::new(true);
        let started = std::time::Instant::now();
        let mut count = 0usize;
        let mut peak = 0i32;
        let result = super::run(None, false, &running, &mut |s: &[i16]| {
            count += s.len();
            peak = peak.max(s.iter().map(|v| (*v as i32).abs()).max().unwrap_or(0));
            if started.elapsed().as_millis() > 1500 {
                running.store(false, std::sync::atomic::Ordering::Relaxed);
            }
        });
        println!("result={result:?} samples={count} peak={peak} playing={:?}", super::sound_playing());
        assert!(result.is_ok());
        assert!(count > 12_000);
    }
}
}

#[cfg(target_os = "windows")]
pub use win::{run, sound_playing};

#[cfg(not(target_os = "windows"))]
pub fn sound_playing() -> Option<bool> {
    None
}

#[cfg(not(target_os = "windows"))]
pub fn run(
    _microphone: Option<&str>,
    _reduce_noise: bool,
    _running: &std::sync::atomic::AtomicBool,
    _on_audio: &mut dyn FnMut(&[i16]),
) -> Result<(), String> {
    Err("AEC DSP is Windows-only".into())
}