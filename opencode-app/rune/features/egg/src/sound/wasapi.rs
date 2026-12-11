#![allow(unsafe_code)]

use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

use super::synth::Engine;
use super::{RATE, Sound};

const BUFFER: Duration = Duration::from_millis(20);

static STREAM: Mutex<Option<Sender<Sound>>> = Mutex::new(None);

pub fn play(sound: Sound) {
    let mut stream = STREAM.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(tx) = stream.as_ref()
        && tx.send(sound).is_ok()
    {
        return;
    }
    let (tx, rx) = channel();
    tx.send(sound).ok();
    let started = std::thread::Builder::new().name("egg-sound".into()).spawn(move || run(rx));
    *stream = started.ok().map(|_| tx);
}

fn run(rx: Receiver<Sound>) {
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    stream(&rx).ok();
    *STREAM.lock().unwrap_or_else(|e| e.into_inner()) = None;
    if com {
        unsafe { CoUninitialize() };
    }
}

fn stream(rx: &Receiver<Sound>) -> windows::core::Result<()> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let rate = RATE as u32;
        let format = WAVEFORMATEX { wFormatTag: 3, nChannels: 2, nSamplesPerSec: rate, nAvgBytesPerSec: rate * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
        let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, BUFFER.as_nanos() as i64 / 100, 0, &format, None)?;
        let event = CreateEventW(None, false, false, None)?;
        client.SetEventHandle(event)?;
        let render: IAudioRenderClient = client.GetService()?;
        let frames = client.GetBufferSize()?;
        let Ok(first) = rx.try_recv() else { return Ok(()) };
        let mut engine = Engine::new(RATE, &mut { first.tables });
        let mut quantum = ([0.0f32; 128], [0.0f32; 128]);
        let mut used = 128;
        let mut started = false;
        engine.play(first.cue, &mut { first.random });
        loop {
            loop {
                match rx.try_recv() {
                    Ok(sound) => engine.play(sound.cue, &mut { sound.random }),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => break,
                }
            }
            if engine.silent() {
                break;
            }
            let padding = client.GetCurrentPadding().unwrap_or(frames);
            let free = frames.saturating_sub(padding);
            if free > 0
                && let Ok(data) = render.GetBuffer(free)
            {
                let out = std::slice::from_raw_parts_mut(data.cast::<f32>(), free as usize * 2);
                for frame in out.as_chunks_mut::<2>().0 {
                    if used == 128 {
                        engine.quantum(&mut quantum.0, &mut quantum.1);
                        used = 0;
                    }
                    frame[0] = quantum.0[used];
                    frame[1] = quantum.1[used];
                    used += 1;
                }
                render.ReleaseBuffer(free, 0).ok();
                if !started {
                    started = client.Start().is_ok();
                }
            }
            if WaitForSingleObject(event, 50) != WAIT_OBJECT_0 && !started {
                break;
            }
        }
        client.Stop().ok();
        CloseHandle(event).ok();
    }
    Ok(())
}