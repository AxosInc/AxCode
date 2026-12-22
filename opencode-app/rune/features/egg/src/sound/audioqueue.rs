#![allow(unsafe_code)]

use std::ffi::c_void;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};

use super::synth::Engine;
use super::{RATE, Sound};

const FRAMES: u32 = 512;
const BUFFERS: usize = 3;

#[repr(C)]
struct StreamFormat {
    sample_rate: f64,
    format_id: u32,
    format_flags: u32,
    bytes_per_packet: u32,
    frames_per_packet: u32,
    bytes_per_frame: u32,
    channels_per_frame: u32,
    bits_per_channel: u32,
    reserved: u32,
}

#[repr(C)]
struct QueueBuffer {
    capacity: u32,
    data: *mut c_void,
    size: u32,
    user: *mut c_void,
    descriptions_capacity: u32,
    descriptions: *mut c_void,
    descriptions_count: u32,
}

type Queue = *mut c_void;
type Callback = extern "C" fn(*mut c_void, Queue, *mut QueueBuffer);

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioQueueNewOutput(format: *const StreamFormat, callback: Callback, user: *mut c_void, run_loop: *const c_void, mode: *const c_void, flags: u32, out: *mut Queue) -> i32;
    fn AudioQueueAllocateBuffer(queue: Queue, bytes: u32, out: *mut *mut QueueBuffer) -> i32;
    fn AudioQueueEnqueueBuffer(queue: Queue, buffer: *mut QueueBuffer, descriptions: u32, packets: *const c_void) -> i32;
    fn AudioQueueStart(queue: Queue, at: *const c_void) -> i32;
    fn AudioQueueStop(queue: Queue, immediate: u8) -> i32;
    fn AudioQueueDispose(queue: Queue, immediate: u8) -> i32;
}

static STREAM: Mutex<Option<Sender<Sound>>> = Mutex::new(None);

struct Render {
    engine: Engine,
    rx: Receiver<Sound>,
    quantum: ([f32; 128], [f32; 128]),
    used: usize,
    done: bool,
}

type Shared = (Mutex<Render>, Condvar);

pub fn play(sound: Sound) {
    let mut stream = STREAM.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(tx) = stream.as_ref()
        && tx.send(sound).is_ok()
    {
        return;
    }
    let (tx, rx) = channel();
    let mut engine = Engine::new(RATE, &mut { sound.tables });
    engine.play(sound.cue, &mut { sound.random });
    let render = Render { engine, rx, quantum: ([0.0; 128], [0.0; 128]), used: 128, done: false };
    let started = std::thread::Builder::new().name("egg-sound".into()).spawn(move || run(render));
    *stream = started.ok().map(|_| tx);
}

fn run(render: Render) {
    let shared: Arc<Shared> = Arc::new((Mutex::new(render), Condvar::new()));
    let format = StreamFormat {
        sample_rate: RATE,
        format_id: u32::from_be_bytes(*b"lpcm"),
        format_flags: 1 | 8,
        bytes_per_packet: 8,
        frames_per_packet: 1,
        bytes_per_frame: 8,
        channels_per_frame: 2,
        bits_per_channel: 32,
        reserved: 0,
    };
    let user = Arc::into_raw(shared.clone()).cast_mut().cast::<c_void>();
    let mut queue: Queue = std::ptr::null_mut();
    let made = unsafe { AudioQueueNewOutput(&format, callback, user, std::ptr::null(), std::ptr::null(), 0, &mut queue) } == 0;
    if made {
        let mut primed = 0;
        for _ in 0..BUFFERS {
            let mut buffer = std::ptr::null_mut();
            if unsafe { AudioQueueAllocateBuffer(queue, FRAMES * 8, &mut buffer) } == 0 {
                callback(user, queue, buffer);
                primed += 1;
            }
        }
        if primed > 0 && unsafe { AudioQueueStart(queue, std::ptr::null()) } == 0 {
            let (lock, wake) = &*shared;
            let mut r = lock.lock().unwrap_or_else(|e| e.into_inner());
            while !r.done {
                r = wake.wait(r).unwrap_or_else(|e| e.into_inner());
            }
        }
        unsafe {
            AudioQueueStop(queue, 1);
            AudioQueueDispose(queue, 1);
        }
    }
    unsafe { drop(Arc::from_raw(user.cast::<Shared>())) };
    *STREAM.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

extern "C" fn callback(user: *mut c_void, queue: Queue, buffer: *mut QueueBuffer) {
    let (lock, wake) = unsafe { &*user.cast::<Shared>() };
    let mut r = lock.lock().unwrap_or_else(|e| e.into_inner());
    if r.done {
        return;
    }
    while let Ok(sound) = r.rx.try_recv() {
        r.engine.play(sound.cue, &mut { sound.random });
    }
    if r.engine.silent() {
        r.done = true;
        wake.notify_one();
        return;
    }
    let out = unsafe {
        std::slice::from_raw_parts_mut(
            (*buffer).data.cast::<std::mem::MaybeUninit<f32>>(),
            FRAMES as usize * 2,
        )
    };
    for frame in out.chunks_exact_mut(2) {
        if r.used == 128 {
            let r = &mut *r;
            r.engine.quantum(&mut r.quantum.0, &mut r.quantum.1);
            r.used = 0;
        }
        frame[0].write(r.quantum.0[r.used]);
        frame[1].write(r.quantum.1[r.used]);
        r.used += 1;
    }
    unsafe {
        (*buffer).size = FRAMES * 8;
        AudioQueueEnqueueBuffer(queue, buffer, 0, std::ptr::null());
    }
}