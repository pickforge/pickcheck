#![no_main]

use std::{
    any::Any,
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    sync::{Mutex, OnceLock, mpsc},
    thread,
};

use libfuzzer_sys::fuzz_target;
use pickforge_talanton_core::{Language, parse_source};

const LANGUAGES: [Language; 17] = [
    Language::JavaScript,
    Language::TypeScript,
    Language::Tsx,
    Language::Svelte,
    Language::Dart,
    Language::Rust,
    Language::Python,
    Language::Go,
    Language::Shell,
    Language::Kotlin,
    Language::Swift,
    Language::Java,
    Language::CSharp,
    Language::C,
    Language::Cpp,
    Language::Ruby,
    Language::Php,
];

/// Compile-time check so adding a `Language` variant requires updating `LANGUAGES`.
const _: fn(Language) = |language| match language {
    Language::JavaScript
    | Language::TypeScript
    | Language::Tsx
    | Language::Svelte
    | Language::Dart
    | Language::Rust
    | Language::Python
    | Language::Go
    | Language::Shell
    | Language::Kotlin
    | Language::Swift
    | Language::Java
    | Language::CSharp
    | Language::C
    | Language::Cpp
    | Language::Ruby
    | Language::Php => {}
};

/// Matches `crates/core/src/language.rs`'s measurement stack guarantee without
/// spawning a new OS thread per fuzz iteration.
const MEASUREMENT_STACK: usize = 64 << 20;

struct Worker {
    requests: mpsc::SyncSender<(Language, String)>,
    responses: mpsc::Receiver<Result<(), Box<dyn Any + Send>>>,
}

fn worker() -> &'static Mutex<Worker> {
    static WORKER: OnceLock<Mutex<Worker>> = OnceLock::new();
    WORKER.get_or_init(|| {
        let (req_tx, req_rx) = mpsc::sync_channel::<(Language, String)>(0);
        let (resp_tx, resp_rx) = mpsc::sync_channel::<Result<(), Box<dyn Any + Send>>>(0);
        thread::Builder::new()
            .name("talanton-fuzz-measure".to_owned())
            .stack_size(MEASUREMENT_STACK)
            .spawn(move || {
                while let Ok((language, source)) = req_rx.recv() {
                    let outcome = catch_unwind(AssertUnwindSafe(|| {
                        let _ = parse_source(language, &source);
                    }));
                    if resp_tx.send(outcome).is_err() {
                        break;
                    }
                }
            })
            .expect("failed to start fuzz measurement worker thread");
        Mutex::new(Worker {
            requests: req_tx,
            responses: resp_rx,
        })
    })
}

fuzz_target!(|data: &[u8]| {
    let Some((&selector, rest)) = data.split_first() else {
        return;
    };
    let language = LANGUAGES[usize::from(selector) % LANGUAGES.len()];
    let source = String::from_utf8_lossy(rest).into_owned();
    let guard = worker().lock().expect("fuzz worker mutex poisoned");
    guard
        .requests
        .send((language, source))
        .expect("fuzz worker thread exited unexpectedly");
    if let Err(payload) = guard
        .responses
        .recv()
        .expect("fuzz worker response channel closed")
    {
        resume_unwind(payload);
    }
});
