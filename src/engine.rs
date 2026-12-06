use crate::audio::{LiveAudioParams, start_mic_capture};
use crate::settings::AppSettings;
use crate::typer::{ActiveWindowInfo, DictationInjector, format_words};
use anyhow::{Context, Result, anyhow};
use flate2::read::GzDecoder;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionMode {
    /// Actively dictating and writing recognized text into any focused external program.
    WriteExternal,
    /// Testing microphone and ASR inside the GUI preview only (does not type into external apps).
    TestPreviewOnly,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EngineStatus {
    NoModelInstalled,
    Idle,
    LoadingModel(String),
    Listening(SessionMode),
    Error(String),
}

impl EngineStatus {
    pub fn is_listening(&self) -> bool {
        matches!(self, Self::Listening(_))
    }

    pub fn is_writing_external(&self) -> bool {
        matches!(self, Self::Listening(SessionMode::WriteExternal))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TranscriptSegment {
    pub text: String,
    pub lang: String,
    pub timestamp_label: String,
}

#[derive(Debug, Clone)]
pub struct EngineSnapshot {
    pub status: EngineStatus,
    pub loaded_model_file: Option<String>,
    pub model_load_ms: u64,
    pub model_langs: Vec<String>,
    pub active_lang: String,
    pub active_mic_name: String,
    pub active_mic_rate: u32,
    pub partial_open: String,
    pub partial_tail: String,
    pub segments: Vec<TranscriptSegment>,
    pub last_eou_prob: Option<f32>,
    pub active_window: ActiveWindowInfo,
    pub words_written_count: usize,
}

impl Default for EngineSnapshot {
    fn default() -> Self {
        Self {
            status: EngineStatus::NoModelInstalled,
            loaded_model_file: None,
            model_load_ms: 0,
            model_langs: Vec::new(),
            active_lang: String::new(),
            active_mic_name: String::new(),
            active_mic_rate: 0,
            partial_open: String::new(),
            partial_tail: String::new(),
            segments: Vec::new(),
            last_eou_prob: None,
            active_window: ActiveWindowInfo::default(),
            words_written_count: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub enum EngineCommand {
    PreloadModel,
    Start(SessionMode),
    Stop,
    ToggleWriteExternal,
    UpdateSettings(AppSettings),
    ClearTranscript,
    Shutdown,
}

#[derive(Clone)]
pub struct EngineHandle {
    cmd_tx: Arc<Mutex<Sender<EngineCommand>>>,
    pub snapshot: Arc<RwLock<EngineSnapshot>>,
    pub audio_params: Arc<LiveAudioParams>,
}

impl EngineHandle {
    pub fn spawn(initial_settings: AppSettings) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let snapshot = Arc::new(RwLock::new(EngineSnapshot::default()));
        let audio_params =
            LiveAudioParams::new(initial_settings.mic_gain, initial_settings.noise_gate_db);

        let snap_clone = Arc::clone(&snapshot);
        let audio_clone = Arc::clone(&audio_params);

        let has_model = initial_settings.has_selected_model_on_disk();
        thread::Builder::new()
            .name("tinyasr-engine".into())
            .spawn(move || {
                engine_worker_loop(cmd_rx, initial_settings, snap_clone, audio_clone);
            })
            .expect("failed to spawn tinyasr-engine thread");

        let handle = Self {
            cmd_tx: Arc::new(Mutex::new(cmd_tx)),
            snapshot,
            audio_params,
        };
        if has_model {
            let _ = handle.send(EngineCommand::PreloadModel);
        }
        handle
    }

    pub fn send(&self, cmd: EngineCommand) -> bool {
        self.cmd_tx
            .lock()
            .map(|tx| tx.send(cmd).is_ok())
            .unwrap_or(false)
    }

    pub fn read_snapshot(&self) -> EngineSnapshot {
        self.snapshot
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn current_rms_db(&self) -> (f32, f32) {
        let rms = self.audio_params.current_rms();
        let db = if rms <= 1e-5 {
            -80.0
        } else {
            (20.0 * rms.log10()).clamp(-80.0, 0.0)
        };
        // Normalized 0..=1 meter value mapping -60 dBFS..0 dBFS
        let pct = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
        (db, pct)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LoadedModelKey {
    models_dir: PathBuf,
    model_file: String,
    threads: usize,
}

fn read_maybe_gzip(path_base: &Path) -> Result<Vec<u8>> {
    let gz_path = PathBuf::from(format!("{}.gz", path_base.display()));
    let chosen = if path_base.exists() {
        path_base.to_path_buf()
    } else if gz_path.exists() {
        gz_path
    } else {
        return Err(anyhow!(
            "Model file not found: checked '{}' and '{}'",
            path_base.display(),
            gz_path.display()
        ));
    };

    let raw =
        fs::read(&chosen).with_context(|| format!("Failed reading '{}'", chosen.display()))?;
    if raw.len() >= 2 && raw[0] == 0x1f && raw[1] == 0x8b {
        let mut decoder = GzDecoder::new(&raw[..]);
        let mut unpacked = Vec::with_capacity(raw.len() * 2);
        decoder
            .read_to_end(&mut unpacked)
            .with_context(|| format!("Failed gunzipping '{}'", chosen.display()))?;
        Ok(unpacked)
    } else {
        Ok(raw)
    }
}

fn ensure_models_loaded(
    cached: &mut Option<(LoadedModelKey, tinyasr::Models)>,
    settings: &AppSettings,
    snapshot: &Arc<RwLock<EngineSnapshot>>,
) -> Result<()> {
    let models_dir = settings.resolve_models_dir();
    let want = LoadedModelKey {
        models_dir: models_dir.clone(),
        model_file: settings.model_file.clone(),
        threads: settings.threads.max(1),
    };

    if let Some((have, _)) = cached
        && *have == want
    {
        return Ok(());
    }

    if let Ok(mut s) = snapshot.write() {
        s.status = EngineStatus::LoadingModel(settings.model_file.clone());
    }

    let t0 = Instant::now();
    let vad_bytes = read_maybe_gzip(&models_dir.join("silero_vad.onnx"))?;
    let asr_bytes = read_maybe_gzip(&models_dir.join(&settings.model_file))?;

    let mut models = tinyasr::Models::load(tinyasr::Files {
        asr: &asr_bytes,
        vad: &vad_bytes,
    })
    .map_err(|e| anyhow!("tinyasr::Models::load failed: {e}"))?;
    models.set_threads(want.threads);

    let load_ms = t0.elapsed().as_millis() as u64;
    let langs: Vec<String> = models.langs().into_iter().map(str::to_string).collect();

    if let Ok(mut s) = snapshot.write() {
        s.loaded_model_file = Some(settings.model_file.clone());
        s.model_load_ms = load_ms;
        s.model_langs = langs;
        if matches!(s.status, EngineStatus::LoadingModel(_)) {
            s.status = EngineStatus::Idle;
        }
    }

    *cached = Some((want, models));
    Ok(())
}

enum LoopExit {
    Stopped,
    Restart(SessionMode),
    Shutdown,
}

fn engine_worker_loop(
    cmd_rx: Receiver<EngineCommand>,
    mut settings: AppSettings,
    snapshot: Arc<RwLock<EngineSnapshot>>,
    audio_params: Arc<LiveAudioParams>,
) {
    let mut cached_models: Option<(LoadedModelKey, tinyasr::Models)> = None;
    let mut injector = DictationInjector::new();

    loop {
        // Periodically refresh active window info even while idle so UI shows live target window
        let cmd = match cmd_rx.recv_timeout(Duration::from_millis(350)) {
            Ok(c) => c,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let win = injector.active_window();
                if let Ok(mut s) = snapshot.write() {
                    s.active_window = win;
                }
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };

        let mut next_start: Option<SessionMode> = None;

        match cmd {
            EngineCommand::PreloadModel => {
                if !settings.has_selected_model_on_disk() {
                    cached_models = None;
                    if let Ok(mut s) = snapshot.write() {
                        s.loaded_model_file = None;
                        s.model_langs.clear();
                        s.status = EngineStatus::NoModelInstalled;
                    }
                } else if let Err(err) =
                    ensure_models_loaded(&mut cached_models, &settings, &snapshot)
                    && let Ok(mut s) = snapshot.write()
                {
                    s.status = EngineStatus::Error(err.to_string());
                }
            }
            EngineCommand::Start(mode) => {
                if !settings.has_selected_model_on_disk() {
                    if let Ok(mut s) = snapshot.write() {
                        s.status = EngineStatus::NoModelInstalled;
                    }
                } else {
                    next_start = Some(mode);
                }
            }
            EngineCommand::ToggleWriteExternal => {
                if !settings.has_selected_model_on_disk() {
                    if let Ok(mut s) = snapshot.write() {
                        s.status = EngineStatus::NoModelInstalled;
                    }
                } else {
                    next_start = Some(SessionMode::WriteExternal);
                }
            }
            EngineCommand::Stop => {
                if let Ok(mut s) = snapshot.write() {
                    s.status = if settings.has_selected_model_on_disk() {
                        EngineStatus::Idle
                    } else {
                        EngineStatus::NoModelInstalled
                    };
                    s.partial_open.clear();
                    s.partial_tail.clear();
                }
            }
            EngineCommand::UpdateSettings(new_settings) => {
                let model_changed = new_settings.model_file != settings.model_file
                    || new_settings.threads != settings.threads
                    || new_settings.custom_models_dir != settings.custom_models_dir;
                audio_params.set_gain_and_gate(new_settings.mic_gain, new_settings.noise_gate_db);
                settings = new_settings;
                if !settings.has_selected_model_on_disk() {
                    cached_models = None;
                    if let Ok(mut s) = snapshot.write() {
                        s.loaded_model_file = None;
                        s.model_langs.clear();
                        s.status = EngineStatus::NoModelInstalled;
                    }
                } else if (model_changed || cached_models.is_none())
                    && let Err(err) = ensure_models_loaded(&mut cached_models, &settings, &snapshot)
                    && let Ok(mut s) = snapshot.write()
                {
                    s.status = EngineStatus::Error(err.to_string());
                }
            }
            EngineCommand::ClearTranscript => {
                if let Ok(mut s) = snapshot.write() {
                    s.segments.clear();
                    s.partial_open.clear();
                    s.partial_tail.clear();
                    s.words_written_count = 0;
                }
            }
            EngineCommand::Shutdown => break,
        }

        while let Some(mode) = next_start.take() {
            if let Err(err) = ensure_models_loaded(&mut cached_models, &settings, &snapshot) {
                if let Ok(mut s) = snapshot.write() {
                    s.status = EngineStatus::Error(err.to_string());
                }
                break;
            }

            let models = &cached_models.as_ref().unwrap().1;
            match run_active_session(
                models,
                mode,
                &cmd_rx,
                &mut settings,
                &snapshot,
                &audio_params,
                &mut injector,
            ) {
                Ok(LoopExit::Stopped) => {
                    if let Ok(mut s) = snapshot.write() {
                        s.status = EngineStatus::Idle;
                        s.partial_open.clear();
                        s.partial_tail.clear();
                    }
                }
                Ok(LoopExit::Restart(new_mode)) => {
                    next_start = Some(new_mode);
                }
                Ok(LoopExit::Shutdown) => return,
                Err(err) => {
                    if let Ok(mut s) = snapshot.write() {
                        s.status = EngineStatus::Error(err.to_string());
                        s.partial_open.clear();
                        s.partial_tail.clear();
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_active_session(
    models: &tinyasr::Models,
    mode: SessionMode,
    cmd_rx: &Receiver<EngineCommand>,
    settings: &mut AppSettings,
    snapshot: &Arc<RwLock<EngineSnapshot>>,
    audio_params: &Arc<LiveAudioParams>,
    injector: &mut DictationInjector,
) -> Result<LoopExit> {
    let (pcm_tx, pcm_rx) = mpsc::channel::<Vec<f32>>();
    audio_params.set_gain_and_gate(settings.mic_gain, settings.noise_gate_db);

    let capture = start_mic_capture(
        settings.selected_mic.as_deref(),
        Arc::clone(audio_params),
        Some(pcm_tx),
    )?;

    // Build language slice for `tinyasr::Session::new`
    let lang_owned: Vec<String> =
        if settings.language.eq_ignore_ascii_case("auto") || settings.language.trim().is_empty() {
            Vec::new()
        } else {
            settings
                .language
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        };
    let lang_refs: Vec<&str> = lang_owned.iter().map(String::as_str).collect();

    let opts = tinyasr::Options {
        start_lang: lang_owned.first().cloned().unwrap_or_default(),
        clock: None,
        decode_rtf: 0.1,
        beam: settings.beam_size.max(1),
        low_cpu: settings.low_cpu,
    };

    let mut session = tinyasr::Session::new(models, &lang_refs, opts);
    injector.reset_session();

    if let Ok(mut s) = snapshot.write() {
        s.status = EngineStatus::Listening(mode);
        s.active_lang = session.lang().to_string();
        s.active_mic_name = capture.device_name.clone();
        s.active_mic_rate = capture.sample_rate;
        s.partial_open.clear();
        s.partial_tail.clear();
        s.active_window = injector.active_window();
    }

    // Small settle delay when starting external writing from tray menu so X11 menu grab releases focus cleanly
    if mode == SessionMode::WriteExternal {
        thread::sleep(Duration::from_millis(90));
    }

    let started_at = Instant::now();
    let mut last_win_poll = Instant::now();
    let mut exit_reason = LoopExit::Stopped;

    loop {
        // Check control commands first without blocking
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                EngineCommand::PreloadModel => {}
                EngineCommand::Stop => {
                    exit_reason = LoopExit::Stopped;
                    return finish_session(
                        capture,
                        pcm_rx,
                        &mut session,
                        mode,
                        settings,
                        snapshot,
                        audio_params,
                        injector,
                        started_at,
                        exit_reason,
                    );
                }
                EngineCommand::ToggleWriteExternal => {
                    if mode == SessionMode::WriteExternal {
                        exit_reason = LoopExit::Stopped;
                    } else {
                        exit_reason = LoopExit::Restart(SessionMode::WriteExternal);
                    }
                    return finish_session(
                        capture,
                        pcm_rx,
                        &mut session,
                        mode,
                        settings,
                        snapshot,
                        audio_params,
                        injector,
                        started_at,
                        exit_reason,
                    );
                }
                EngineCommand::Start(new_mode) => {
                    if new_mode != mode {
                        exit_reason = LoopExit::Restart(new_mode);
                        return finish_session(
                            capture,
                            pcm_rx,
                            &mut session,
                            mode,
                            settings,
                            snapshot,
                            audio_params,
                            injector,
                            started_at,
                            exit_reason,
                        );
                    }
                }
                EngineCommand::UpdateSettings(new_settings) => {
                    let requires_restart = new_settings.selected_mic != settings.selected_mic
                        || new_settings.model_file != settings.model_file
                        || new_settings.language != settings.language
                        || new_settings.beam_size != settings.beam_size
                        || new_settings.threads != settings.threads
                        || new_settings.low_cpu != settings.low_cpu
                        || new_settings.custom_models_dir != settings.custom_models_dir;

                    audio_params
                        .set_gain_and_gate(new_settings.mic_gain, new_settings.noise_gate_db);
                    *settings = new_settings;

                    if requires_restart {
                        exit_reason = LoopExit::Restart(mode);
                        return finish_session(
                            capture,
                            pcm_rx,
                            &mut session,
                            mode,
                            settings,
                            snapshot,
                            audio_params,
                            injector,
                            started_at,
                            exit_reason,
                        );
                    }
                }
                EngineCommand::ClearTranscript => {
                    if let Ok(mut s) = snapshot.write() {
                        s.segments.clear();
                        s.partial_open.clear();
                        s.partial_tail.clear();
                        s.words_written_count = 0;
                    }
                }
                EngineCommand::Shutdown => {
                    exit_reason = LoopExit::Shutdown;
                    return finish_session(
                        capture,
                        pcm_rx,
                        &mut session,
                        mode,
                        settings,
                        snapshot,
                        audio_params,
                        injector,
                        started_at,
                        exit_reason,
                    );
                }
            }
        }

        // Receive audio chunk (up to 35 ms wait) and batch any queued chunks for minimal decode overhead
        match pcm_rx.recv_timeout(Duration::from_millis(35)) {
            Ok(mut batch) => {
                while let Ok(more) = pcm_rx.try_recv() {
                    batch.extend_from_slice(&more);
                    if batch.len() >= 640 * 8 {
                        break;
                    }
                }
                let events = session.push(&batch);
                handle_asr_events(
                    &events,
                    session.lang(),
                    mode,
                    settings,
                    snapshot,
                    injector,
                    started_at,
                );
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }

        if last_win_poll.elapsed() >= Duration::from_millis(250) {
            last_win_poll = Instant::now();
            let win = injector.active_window();
            if let Ok(mut s) = snapshot.write() {
                s.active_window = win;
            }
        }
    }

    finish_session(
        capture,
        pcm_rx,
        &mut session,
        mode,
        settings,
        snapshot,
        audio_params,
        injector,
        started_at,
        exit_reason,
    )
}

#[allow(clippy::too_many_arguments)]
fn finish_session(
    capture: crate::audio::ActiveMicCapture,
    pcm_rx: Receiver<Vec<f32>>,
    session: &mut tinyasr::Session<'_>,
    mode: SessionMode,
    settings: &AppSettings,
    snapshot: &Arc<RwLock<EngineSnapshot>>,
    audio_params: &Arc<LiveAudioParams>,
    injector: &mut DictationInjector,
    started_at: Instant,
    exit_reason: LoopExit,
) -> Result<LoopExit> {
    drop(capture);
    let mut tail_pcm = Vec::new();
    while let Ok(chunk) = pcm_rx.try_recv() {
        tail_pcm.extend_from_slice(&chunk);
    }
    let mut final_events = Vec::new();
    if !tail_pcm.is_empty() {
        final_events.extend(session.push(&tail_pcm));
    }
    final_events.extend(session.finish());
    handle_asr_events(
        &final_events,
        session.lang(),
        mode,
        settings,
        snapshot,
        injector,
        started_at,
    );
    audio_params.set_gain_and_gate(settings.mic_gain, settings.noise_gate_db);
    Ok(exit_reason)
}

fn handle_asr_events(
    events: &[tinyasr::Event],
    current_lang: &str,
    mode: SessionMode,
    settings: &AppSettings,
    snapshot: &Arc<RwLock<EngineSnapshot>>,
    injector: &mut DictationInjector,
    started_at: Instant,
) {
    if events.is_empty() {
        return;
    }

    for ev in events {
        match ev {
            tinyasr::Event::Partial { open, tail } => {
                let open_str = format_words(open, false);
                let tail_str = format_words(tail, false);
                if mode == SessionMode::WriteExternal
                    && let Err(e) = injector.on_partial(open, tail, settings)
                {
                    eprintln!("[tinyasr-gui] Partial typing warning: {e}");
                }
                if let Ok(mut s) = snapshot.write() {
                    s.partial_open = open_str;
                    s.partial_tail = tail_str;
                    s.active_lang = current_lang.to_string();
                }
            }
            tinyasr::Event::Commit(words) => {
                let text = format_words(words, settings.strip_trailing_period);
                if text.is_empty() {
                    continue;
                }
                if mode == SessionMode::WriteExternal
                    && let Err(e) = injector.on_commit(words, settings)
                {
                    eprintln!("[tinyasr-gui] Commit typing warning: {e}");
                }
                let secs = started_at.elapsed().as_secs();
                let stamp = format!("{:02}:{:02}", secs / 60, secs % 60);
                if let Ok(mut s) = snapshot.write() {
                    s.partial_open.clear();
                    s.partial_tail.clear();
                    s.active_lang = current_lang.to_string();
                    if mode == SessionMode::WriteExternal {
                        s.words_written_count += words.len();
                    }
                    s.segments.push(TranscriptSegment {
                        text,
                        lang: current_lang.to_string(),
                        timestamp_label: stamp,
                    });
                    if s.segments.len() > 200 {
                        let drop_n = s.segments.len() - 200;
                        s.segments.drain(..drop_n);
                    }
                }
            }
            tinyasr::Event::Language(lang) => {
                if let Ok(mut s) = snapshot.write() {
                    s.active_lang = lang.clone();
                }
            }
            tinyasr::Event::Eou { p, .. } => {
                if let Ok(mut s) = snapshot.write() {
                    s.last_eou_prob = Some(*p);
                }
            }
        }
    }
}
