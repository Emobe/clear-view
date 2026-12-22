//! Dev check for the SAPI backend (roadmap 8.7b, ADR 0012). Not shipped.
//!
//! `cargo run -p cv-tts --example sapi_probe -- [--voice N] [--rate 0-100] [--volume 0-100] [--say "text"]`
//!
//! Lists the SAPI voices, speaks a short sentence (or `--say`) and waits for its finished report,
//! then speaks a long sentence and stops it after 500 ms. Every step prints a `[tts]` line with a
//! time in milliseconds, so the stop can be compared with what you hear.
//!
//! Last, [`ROUNDS`] times: speaks the long sentence, stops it and speaks a short one at once, the
//! way one announcement cuts off another. The short one must be reported finished when it has been
//! heard, not at once (B-010). An early report is flagged and makes the exit code 1.

use std::time::{Duration, Instant};

use cv_tts::{SapiBackend, SpeechBackend};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

const LONG: &str = "This is a long sentence that goes on and on, so that there is plenty of speech \
left to stop. It keeps going for several seconds, and the only thing that should end it early is \
the stop call that this probe makes half a second after it starts speaking.";

const SHORT: &str = "This second sentence should be heard to its end.";
const ROUNDS: u32 = 10;
/// [`SHORT`] takes well over a second at any rate this probe is useful at.
const EARLY: Duration = Duration::from_millis(500);

struct Args {
    voice: Option<usize>,
    rate: u32,
    volume: u32,
    say: String,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args { voice: None, rate: 50, volume: 100, say: "Hello, this is the clear view voice test.".into() };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or(format!("{flag} needs a value"));
        let number = |v: String| v.parse::<u32>().map_err(|_| format!("{flag}: not a number: {v}"));
        match flag.as_str() {
            "--voice" => args.voice = Some(number(value()?)? as usize),
            "--rate" => args.rate = number(value()?)?,
            "--volume" => args.volume = number(value()?)?,
            "--say" => args.say = value()?,
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(args)
}

fn wait_finished(backend: &mut SapiBackend, id: u32, start: Instant, limit: Duration) -> bool {
    let began = Instant::now();
    while began.elapsed() < limit {
        for done in backend.take_finished() {
            println!("[tts] {:>6} ms finished id {done}", start.elapsed().as_millis());
            if done == id {
                return true;
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

fn run(args: Args) -> Result<(), String> {
    let mut backend = SapiBackend::new()?;
    let voices = backend.voices();
    if voices.is_empty() {
        return Err("no SAPI voices installed".into());
    }
    for (i, v) in voices.iter().enumerate() {
        println!("[tts] voice {i}: {} ({}) {}", v.name, v.language, v.id.id);
    }
    if let Some(n) = args.voice {
        let voice = voices.get(n).ok_or(format!("--voice {n}: there are only {} voices", voices.len()))?;
        if !backend.set_voice(&voice.id) {
            return Err(format!("could not set voice {n}"));
        }
        println!("[tts] using voice {n}: {}", voice.name);
    }
    backend.set_rate(args.rate);
    backend.set_volume(args.volume);
    println!("[tts] rate {} volume {}", args.rate, args.volume);

    let start = Instant::now();
    let id = 1;
    if !backend.speak(id, &args.say, false) {
        return Err("speak was refused".into());
    }
    println!("[tts] {:>6} ms speak id {id}: {}", start.elapsed().as_millis(), args.say);
    if !wait_finished(&mut backend, id, start, Duration::from_secs(15)) {
        return Err("no finished report within 15 s".into());
    }

    let start = Instant::now();
    let id = 2;
    if !backend.speak(id, LONG, false) {
        return Err("speak was refused".into());
    }
    println!("[tts] {:>6} ms speak id {id}: long sentence", start.elapsed().as_millis());
    std::thread::sleep(Duration::from_millis(500));
    backend.stop();
    println!("[tts] {:>6} ms stop called", start.elapsed().as_millis());
    // A stopped utterance is never reported, so nothing should print here.
    wait_finished(&mut backend, id, start, Duration::from_secs(2));
    println!("[tts] {:>6} ms done", start.elapsed().as_millis());
    cut_off_rounds(&mut backend)
}

fn cut_off_rounds(backend: &mut SapiBackend) -> Result<(), String> {
    let mut early = 0;
    for round in 1..=ROUNDS {
        let (long, short) = (100 + round * 2, 101 + round * 2);
        if !backend.speak(long, LONG, false) {
            return Err("speak was refused".into());
        }
        // Different lengths, so the stop lands at different points of the audio.
        std::thread::sleep(Duration::from_millis(u64::from(round) * 100));
        backend.stop();
        let start = Instant::now();
        if !backend.speak(short, SHORT, false) {
            return Err("speak was refused".into());
        }
        println!("[tts] round {round}: cut off id {long}, speak id {short}");
        if !wait_finished(backend, short, start, Duration::from_secs(15)) {
            return Err(format!("round {round}: no finished report within 15 s"));
        }
        if start.elapsed() < EARLY {
            early += 1;
            println!("[tts] round {round}: EARLY, it was only just given to the engine");
        }
    }
    println!("[tts] {early} of {ROUNDS} finished early");
    if early > 0 { Err("a report from the stopped utterance was taken for the new one".into()) } else { Ok(()) }
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("[tts] {e}");
            std::process::exit(2);
        }
    };
    if let Err(e) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok() {
        eprintln!("[tts] CoInitializeEx failed: {e}");
        std::process::exit(1);
    }
    let result = run(args);
    unsafe { CoUninitialize() };
    if let Err(e) = result {
        eprintln!("[tts] {e}");
        std::process::exit(1);
    }
}
