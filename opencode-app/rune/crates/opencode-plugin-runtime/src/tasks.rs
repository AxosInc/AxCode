
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::{Receiver, Sender, channel};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Mutex, OnceLock};

#[cfg(not(target_arch = "wasm32"))]
const WORKERS: usize = 4;

#[cfg(not(target_arch = "wasm32"))]
type Job = Box<dyn FnOnce() + Send>;

#[cfg(not(target_arch = "wasm32"))]
fn queue() -> &'static Mutex<Sender<Job>> {
    static QUEUE: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();
    QUEUE.get_or_init(|| {
        let (tx, rx) = channel::<Job>();
        let rx = Arc::new(Mutex::new(rx));
        for i in 0..WORKERS {
            let rx = rx.clone();
            let spawned = std::thread::Builder::new().name(format!("plugin-worker-{i}")).spawn(move || work(&rx));
            if let Err(e) = spawned {
                eprintln!("plugin worker {i} didn't start: {e}");
            }
        }
        Mutex::new(tx)
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn work(rx: &Mutex<Receiver<Job>>) {
    loop {
        let job = match rx.lock() {
            Ok(rx) => rx.recv(),
            Err(_) => return,
        };
        match job {
            Err(_) => return,
            Ok(job) => job(),
        }
    }
}

pub fn log(line: String) {
    run(move || eprintln!("{line}"));
}

pub fn run(job: impl FnOnce() + Send + 'static) {
    #[cfg(target_arch = "wasm32")]
    let sent = rune::task::spawn("plugin-job", job).is_ok();
    #[cfg(not(target_arch = "wasm32"))]
    let sent = matches!(queue().lock().map(|tx| tx.send(Box::new(job))), Ok(Ok(())));
    if !sent {
        eprintln!("plugin job dropped: no worker");
    }
}