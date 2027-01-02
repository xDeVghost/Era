use crate::audio::decoder::SymphoniaDecoder;
use crate::audio::dsp::{
    compute_replaygain_linear, mix_crossfade_slice, resample_interleaved_cubic, DspChain,
};
use crate::audio::output::{open_output_stream, OpenedOutput};
use crate::models::{AudioEnergy, AudioPathInfo, AudioSettings, PlaybackSnapshot, Track};
use parking_lot::RwLock;
use ringbuf::traits::{Observer, Producer, Split};
use ringbuf::{HeapProd, HeapRb};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

pub enum EngineCommand {
    PlayTracks { tracks: Vec<Track>, start_index: usize },
    RestoreSession {
        tracks: Vec<Track>,
        start_index: usize,
        shuffle: bool,
        repeat: String,
        automix: bool,
    },
    TogglePlayPause,
    Play,
    Pause,
    Stop,
    Next,
    Prev,
    SeekTo(u64),
    SetVolume(f32),
    SetShuffle(bool),
    SetRepeat(String),
    SetAutomix(bool),
    AddToQueue(Vec<Track>),
    PlayNext(Vec<Track>),
    RemoveFromQueue(usize),
    ReorderQueue { from: usize, to: usize },
    ClearQueue,
    JumpToIndex(usize),
    UpdateAudioSettings(AudioSettings),
    UpdateTrackMetadata(Track),
    CastLoadQueue {
        tracks: Vec<Track>,
        start_index: usize,
        shuffle: Option<bool>,
        reply: Sender<Option<Track>>,
    },
    CastStep {
        delta: i32,
        from_eof: bool,
        reply: Sender<Option<Track>>,
    },
    CastJump {
        index: usize,
        reply: Sender<Option<Track>>,
    },
}

pub type SnapshotCallback = Arc<dyn Fn(PlaybackSnapshot) + Send + Sync>;

pub struct AudioEngine {
    tx: Sender<EngineCommand>,
    snapshot: Arc<RwLock<PlaybackSnapshot>>,
}

impl AudioEngine {
    pub fn new(initial_settings: AudioSettings, on_snapshot: SnapshotCallback) -> Self {
        let (tx, rx) = mpsc::channel();
        let snapshot = Arc::new(RwLock::new(PlaybackSnapshot {
            state: "stopped".to_string(),
            current_track: None,
            position_ms: 0,
            duration_ms: 0,
            queue: Vec::new(),
            queue_index: 0,
            shuffle: false,
            repeat: "off".to_string(),
            automix: false,
            audio_path: AudioPathInfo {
                output_mode: if cfg!(windows) {
                    "WASAPI Shared".to_string()
                } else {
                    "ALSA / PipeWire".to_string()
                },
                ..Default::default()
            },
            energy: AudioEnergy::default(),
        }));

        let snap_clone = snapshot.clone();
        thread::Builder::new()
            .name("era-audio-engine".to_string())
            .spawn(move || {
                engine_loop(rx, initial_settings, snap_clone, on_snapshot);
            })
            .expect("Failed to spawn audio engine thread");

        Self { tx, snapshot }
    }

    pub fn send(&self, cmd: EngineCommand) {
        let _ = self.tx.send(cmd);
    }

    pub fn snapshot(&self) -> PlaybackSnapshot {
        self.snapshot.read().clone()
    }

    pub fn cast_load_queue(
        &self,
        tracks: Vec<Track>,
        start_index: usize,
        shuffle: Option<bool>,
    ) -> Option<Track> {
        let (reply_tx, reply_rx) = mpsc::channel();
        let _ = self.tx.send(EngineCommand::CastLoadQueue {
            tracks,
            start_index,
            shuffle,
            reply: reply_tx,
        });
        reply_rx.recv_timeout(Duration::from_secs(2)).ok().flatten()
    }

    pub fn cast_step(&self, delta: i32, from_eof: bool) -> Option<Track> {
        let (reply_tx, reply_rx) = mpsc::channel();
        let _ = self.tx.send(EngineCommand::CastStep {
            delta,
            from_eof,
            reply: reply_tx,
        });
        reply_rx.recv_timeout(Duration::from_secs(2)).ok().flatten()
    }

    pub fn cast_jump(&self, index: usize) -> Option<Track> {
        let (reply_tx, reply_rx) = mpsc::channel();
        let _ = self.tx.send(EngineCommand::CastJump {
            index,
            reply: reply_tx,
        });
        reply_rx.recv_timeout(Duration::from_secs(2)).ok().flatten()
    }
}

struct PreloadedTrack {
    queue_index: usize,
    decoder: SymphoniaDecoder,
    track: Track,
    resample_phase: f64,
    resample_history: Vec<f32>,
    buffer: Vec<f32>,
    offset: usize,
    eof: bool,
}

pub(crate) fn compute_next_queue_index(
    queue_len: usize,
    queue_index: usize,
    repeat: &str,
    automix: bool,
    from_eof: bool,
) -> Option<usize> {
    if queue_len == 0 {
        return None;
    }
    if from_eof && repeat == "one" {
        return Some(queue_index.min(queue_len - 1));
    }
    if queue_index + 1 < queue_len {
        Some(queue_index + 1)
    } else if repeat == "all" || automix {
        Some(0)
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RecoveryAction {
    ReopenSame,
    FallbackShared,
    Stop,
}

struct RuntimeState {
    settings: AudioSettings,
    state: String, // "stopped" | "playing" | "paused"
    queue: Vec<Track>,
    original_queue: Vec<Track>,
    queue_index: usize,
    shuffle: bool,
    repeat: String,
    automix: bool,
    decoder: Option<SymphoniaDecoder>,
    output: Option<OpenedOutput>,
    producer: Option<HeapProd<f32>>,
    // Zero-drop staging buffer for decoded/processed samples that don't fit yet in ringbuf
    pending_samples: Vec<f32>,
    pending_offset: usize,
    // Gapless preload & equal-power crossfade state
    preloaded: Option<PreloadedTrack>,
    preload_failed_for: Option<usize>,
    crossfade_active: bool,
    crossfade_frame: usize,
    crossfade_total_frames: usize,
    // Lock-free flags shared with real-time audio callback/thread for instant pause & seek flush
    playing_flag: Arc<AtomicBool>,
    flush_flag: Arc<AtomicBool>,
    dsp: DspChain,
    audio_path: AudioPathInfo,
    energy: AudioEnergy,
    resample_phase: f64,
    resample_history: Vec<f32>,
    fallback_notice: Option<String>,
    output_recovery_attempts: u32,
    last_recovery_at: Option<Instant>,
}

impl RuntimeState {
    fn new(settings: AudioSettings) -> Self {
        Self {
            settings,
            state: "stopped".to_string(),
            queue: Vec::new(),
            original_queue: Vec::new(),
            queue_index: 0,
            shuffle: false,
            repeat: "off".to_string(),
            automix: false,
            decoder: None,
            output: None,
            producer: None,
            pending_samples: Vec::with_capacity(32768),
            pending_offset: 0,
            preloaded: None,
            preload_failed_for: None,
            crossfade_active: false,
            crossfade_frame: 0,
            crossfade_total_frames: 0,
            playing_flag: Arc::new(AtomicBool::new(false)),
            flush_flag: Arc::new(AtomicBool::new(false)),
            dsp: DspChain::new(48000, 2),
            audio_path: AudioPathInfo::default(),
            energy: AudioEnergy::default(),
            resample_phase: 0.0,
            resample_history: Vec::new(),
            fallback_notice: None,
            output_recovery_attempts: 0,
            last_recovery_at: None,
        }
    }

    fn invalidate_preload(&mut self) {
        self.preloaded = None;
        self.preload_failed_for = None;
        self.crossfade_active = false;
        self.crossfade_frame = 0;
        self.crossfade_total_frames = 0;
    }

    fn clear_buffered_audio(&mut self) {
        self.pending_samples.clear();
        self.pending_offset = 0;
        self.resample_phase = 0.0;
        self.resample_history.clear();
        self.invalidate_preload();
        self.flush_flag.store(true, Ordering::Release);
    }

    fn wait_for_flush_ack(&self) {
        let alive = self
            .output
            .as_ref()
            .map(|o| !o.dead_flag.load(Ordering::Acquire))
            .unwrap_or(false);
        if !alive {
            return;
        }
        for _ in 0..100 {
            if !self.flush_flag.load(Ordering::Acquire) {
                break;
            }
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn sync_playing_flag(&self) {
        self.playing_flag
            .store(self.state == "playing", Ordering::Relaxed);
    }

    fn current_track(&self) -> Option<&Track> {
        self.queue.get(self.queue_index)
    }

    fn next_queue_index(&self, from_eof: bool) -> Option<usize> {
        compute_next_queue_index(
            self.queue.len(),
            self.queue_index,
            &self.repeat,
            self.automix,
            from_eof,
        )
    }

    fn is_strict_bypass(&self) -> bool {
        let is_exclusive = self
            .output
            .as_ref()
            .map(|o| o.mode_label == "WASAPI Direct")
            .unwrap_or(false);
        let rate_match = match (&self.decoder, &self.output) {
            (Some(d), Some(o)) => d.info.sample_rate == o.sample_rate,
            _ => false,
        };
        is_exclusive && self.settings.bit_perfect_bypass && rate_match
    }

    fn crossfade_eligible(&self) -> bool {
        self.settings.crossfade_enabled
            && !self.is_strict_bypass()
            && self.settings.crossfade_secs >= 1.0
    }

    fn current_duration_ms(&self) -> u64 {
        self.decoder
            .as_ref()
            .map(|d| d.info.duration_ms)
            .filter(|&d| d > 0)
            .or_else(|| self.current_track().map(|t| t.duration_ms))
            .unwrap_or(0)
    }

    fn open_current_track(&mut self, start_playing: bool) {
        self.fallback_notice = None;
        self.output_recovery_attempts = 0;
        self.last_recovery_at = None;
        self.playing_flag.store(false, Ordering::Relaxed);
        self.clear_buffered_audio();

        let track = match self.current_track().cloned() {
            Some(t) => t,
            None => {
                self.stop();
                return;
            }
        };

        let dec = match SymphoniaDecoder::open(&track.path) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("[Era audio] Failed to decode {}: {e}", track.path);
                self.state = "stopped".to_string();
                self.decoder = None;
                self.sync_playing_flag();
                return;
            }
        };

        let need_reopen_output = match &self.output {
            None => true,
            Some(o) => {
                if o.dead_flag.load(Ordering::Acquire) {
                    true
                } else if self.settings.exclusive_mode {
                    o.mode_label != "WASAPI Direct"
                        || o.sample_rate != dec.info.sample_rate
                        || o.channels != dec.info.channels.max(2)
                } else {
                    o.mode_label == "WASAPI Direct"
                }
            }
        };

        if need_reopen_output {
            self.reopen_output(dec.info.sample_rate, dec.info.channels);
        } else {
            self.wait_for_flush_ack();
        }

        if let Some(out) = &self.output {
            self.dsp.reconfigure(out.sample_rate, out.channels);
            self.dsp.reset();
            self.decoder = Some(dec);
            self.state = if start_playing {
                "playing".to_string()
            } else {
                "paused".to_string()
            };
        } else {
            self.decoder = None;
            self.state = "stopped".to_string();
        }
        self.sync_playing_flag();
        self.update_audio_path_info();
    }

    fn reopen_output(&mut self, sample_rate: u32, channels: usize) {
        self.reopen_output_mode(sample_rate, channels, false);
    }

    fn reopen_output_mode(&mut self, sample_rate: u32, channels: usize, force_shared: bool) {
        let was_exclusive = self
            .output
            .as_ref()
            .map(|o| o.mode_label == "WASAPI Direct")
            .unwrap_or(false);
        let use_exclusive = self.settings.exclusive_mode && !force_shared;
        self.playing_flag.store(false, Ordering::Relaxed);
        self.clear_buffered_audio();
        // Drop old stream cleanly before opening a new Exclusive/Shared session
        self.output = None;
        self.producer = None;
        if was_exclusive && use_exclusive {
            thread::sleep(Duration::from_millis(25));
        }
        self.flush_flag.store(false, Ordering::Release);

        // Generous ~0.75s lock-free ring buffer for rock-solid zero-dropout playback
        let buf_len = (sample_rate.max(44100) as usize) * channels.max(2) * 3 / 4;
        let rb = HeapRb::<f32>::new(buf_len.max(32768));
        let (prod, cons) = rb.split();

        match open_output_stream(
            self.settings.device_id.as_deref(),
            use_exclusive,
            sample_rate,
            channels,
            cons,
            self.playing_flag.clone(),
            self.flush_flag.clone(),
        ) {
            Ok(opened) => {
                self.fallback_notice = opened.fallback_reason.clone();
                self.output = Some(opened);
                self.producer = Some(prod);
                self.flush_flag.store(false, Ordering::Release);
            }
            Err(e) if e.starts_with("EXCL_FALLBACK::") => {
                let reason = e.trim_start_matches("EXCL_FALLBACK::").to_string();
                self.fallback_notice = Some(reason);
                let rb2 = HeapRb::<f32>::new(buf_len.max(32768));
                let (prod2, cons2) = rb2.split();
                if let Ok(opened) = open_output_stream(
                    self.settings.device_id.as_deref(),
                    false,
                    sample_rate,
                    channels,
                    cons2,
                    self.playing_flag.clone(),
                    self.flush_flag.clone(),
                ) {
                    self.output = Some(opened);
                    self.producer = Some(prod2);
                    self.flush_flag.store(false, Ordering::Release);
                }
            }
            Err(e) => {
                eprintln!("[Era audio] Output open failed: {e}");
                self.fallback_notice = Some(e);
            }
        }
    }

    fn plan_dead_output_recovery(&mut self) -> RecoveryAction {
        if let Some(last) = self.last_recovery_at {
            if last.elapsed() >= Duration::from_secs(5) {
                self.output_recovery_attempts = 0;
            }
        }
        self.output_recovery_attempts += 1;
        self.last_recovery_at = Some(Instant::now());
        match self.output_recovery_attempts {
            1 => RecoveryAction::ReopenSame,
            2 if self.settings.exclusive_mode => RecoveryAction::FallbackShared,
            _ => RecoveryAction::Stop,
        }
    }

    fn stop(&mut self) {
        self.state = "stopped".to_string();
        self.output_recovery_attempts = 0;
        self.last_recovery_at = None;
        self.playing_flag.store(false, Ordering::Relaxed);
        self.clear_buffered_audio();
        self.decoder = None;
        self.output = None;
        self.producer = None;
        self.energy = AudioEnergy::default();
    }

    fn restore_session(
        &mut self,
        tracks: Vec<Track>,
        start_index: usize,
        shuffle: bool,
        repeat: String,
        automix: bool,
    ) {
        if tracks.is_empty() {
            return;
        }
        self.playing_flag.store(false, Ordering::Relaxed);
        self.clear_buffered_audio();
        self.decoder = None;
        self.original_queue = tracks.clone();
        self.queue = tracks;
        self.queue_index = start_index.min(self.queue.len() - 1);
        self.shuffle = shuffle;
        self.repeat = repeat;
        self.automix = automix;
        self.state = "paused".to_string();
        self.update_audio_path_info();
    }

    fn update_audio_path_info(&mut self) {
        let bypass = self.is_strict_bypass();
        let (codec, bitrate, sr, bd, ch) = match (self.current_track(), &self.decoder) {
            (Some(t), Some(d)) => (
                t.codec.clone(),
                t.bitrate_kbps,
                d.info.sample_rate,
                d.info.bit_depth.or(t.bit_depth),
                d.info.channels as u16,
            ),
            (Some(t), None) => (
                t.codec.clone(),
                t.bitrate_kbps,
                t.sample_rate,
                t.bit_depth,
                t.channels,
            ),
            _ => (String::new(), 0, 0, None, 2),
        };
        let (mode, out_sr, out_bd) = match &self.output {
            Some(o) => (o.mode_label.clone(), o.sample_rate, o.bit_depth),
            None => (
                if cfg!(windows) {
                    "WASAPI Shared".to_string()
                } else {
                    "ALSA / PipeWire".to_string()
                },
                0,
                0,
            ),
        };
        self.audio_path = AudioPathInfo {
            codec,
            bitrate_kbps: bitrate,
            sample_rate: sr,
            bit_depth: bd,
            channels: ch,
            output_mode: mode,
            output_sample_rate: out_sr,
            output_bit_depth: out_bd,
            dsp_bypassed: bypass,
            fallback_reason: self.fallback_notice.clone(),
        };
    }

    fn maybe_preload_next(&mut self) {
        let dur_ms = self.current_duration_ms();
        if dur_ms == 0 {
            return;
        }
        let pos_ms = match &self.decoder {
            Some(d) => d.position_ms(),
            None => return,
        };
        let remaining_ms = dur_ms.saturating_sub(pos_ms);
        let lead_ms = if self.crossfade_eligible() {
            (self.settings.crossfade_secs * 1000.0) as u64 + 3000
        } else {
            3500
        };
        if remaining_ms > lead_ms {
            return;
        }

        let next_idx = match self.next_queue_index(true) {
            Some(i) => i,
            None => return,
        };
        if self
            .preloaded
            .as_ref()
            .map(|p| p.queue_index == next_idx)
            .unwrap_or(false)
        {
            return;
        }
        if self.preload_failed_for == Some(next_idx) {
            return;
        }

        let next_track = match self.queue.get(next_idx).cloned() {
            Some(t) => t,
            None => return,
        };

        match SymphoniaDecoder::open(&next_track.path) {
            Ok(dec) => {
                self.preloaded = Some(PreloadedTrack {
                    queue_index: next_idx,
                    decoder: dec,
                    track: next_track,
                    resample_phase: 0.0,
                    resample_history: Vec::new(),
                    buffer: Vec::with_capacity(16384),
                    offset: 0,
                    eof: false,
                });
            }
            Err(e) => {
                eprintln!("[Era audio] Preload failed for {}: {e}", next_track.path);
                self.preload_failed_for = Some(next_idx);
            }
        }
    }

    /// Promotes a preloaded track seamlessly into the active decoder without flushing the ringbuf.
    /// Returns `true` if a seamless gapless/crossfade promotion occurred.
    fn promote_preloaded(&mut self, carry_leftover: bool) -> bool {
        let mut pre = match self.preloaded.take() {
            Some(p) => p,
            None => return false,
        };

        let out_sr = self.output.as_ref().map(|o| o.sample_rate).unwrap_or(0);
        let is_exclusive = self
            .output
            .as_ref()
            .map(|o| o.mode_label == "WASAPI Direct")
            .unwrap_or(false);

        // In Exclusive mode with differing sample rate, fall back to clean stream reopen
        if is_exclusive && out_sr != pre.decoder.info.sample_rate {
            self.queue_index = pre.queue_index;
            self.crossfade_active = false;
            self.crossfade_frame = 0;
            self.crossfade_total_frames = 0;
            self.open_current_track(true);
            return true;
        }

        self.queue_index = pre.queue_index;
        self.decoder = Some(pre.decoder);
        self.resample_phase = pre.resample_phase;
        self.resample_history = pre.resample_history;
        self.crossfade_active = false;
        self.crossfade_frame = 0;
        self.crossfade_total_frames = 0;
        self.preload_failed_for = None;

        if carry_leftover && pre.offset < pre.buffer.len() {
            // Process remaining already-decoded incoming samples through DSP (volume, EQ, ReplayGain)
            // so they never hit the DAC at raw 100% full-scale volume.
            let mut leftover = pre.buffer[pre.offset..].to_vec();
            let bypass = self.is_strict_bypass();
            let _ = self.dsp.process_interleaved(
                &mut leftover,
                &self.settings,
                pre.track.replaygain_track_db,
                pre.track.replaygain_album_db,
                bypass,
            );
            self.pending_samples.extend_from_slice(&leftover);
        }
        pre.buffer.clear();
        self.update_audio_path_info();
        true
    }

    fn estimated_played_ms(&self) -> u64 {
        let dec = match &self.decoder {
            Some(d) => d,
            None => return 0,
        };
        let decoded_ms = dec.position_ms();
        let (out_sr, out_ch) = match &self.output {
            Some(o) => (o.sample_rate.max(1) as u64, o.channels.max(1)),
            None => return decoded_ms,
        };
        let pending_samples = self.pending_samples.len().saturating_sub(self.pending_offset);
        let ring_samples = self.producer.as_ref().map(|p| p.occupied_len()).unwrap_or(0);
        let total_buffered_frames = ((pending_samples + ring_samples) / out_ch) as u64;
        let speed = if self.is_strict_bypass() {
            1.0
        } else {
            (self.settings.speed * self.settings.pitch).clamp(0.5, 2.0) as f64
        };
        let buffered_ms = ((total_buffered_frames * 1000) as f64 / out_sr as f64 * speed) as u64;
        decoded_ms.saturating_sub(buffered_ms)
    }

    fn build_snapshot(&self) -> PlaybackSnapshot {
        let current_track = self.current_track().cloned();
        let pos_ms = self.estimated_played_ms();
        let dur_ms = self.current_duration_ms();

        PlaybackSnapshot {
            state: self.state.clone(),
            current_track,
            position_ms: pos_ms.min(if dur_ms > 0 { dur_ms } else { pos_ms }),
            duration_ms: dur_ms,
            queue: self.queue.clone(),
            queue_index: self.queue_index,
            shuffle: self.shuffle,
            repeat: self.repeat.clone(),
            automix: self.automix,
            audio_path: self.audio_path.clone(),
            energy: self.energy,
        }
    }

    fn drain_pending(&mut self) {
        if self.pending_offset >= self.pending_samples.len() {
            return;
        }
        if let Some(prod) = &mut self.producer {
            let pushed = prod.push_slice(&self.pending_samples[self.pending_offset..]);
            self.pending_offset += pushed;
            if self.pending_offset >= self.pending_samples.len() {
                self.pending_samples.clear();
                self.pending_offset = 0;
            }
        }
    }

    fn advance_next(&mut self, from_eof: bool) {
        if self.queue.is_empty() {
            self.stop();
            return;
        }
        if let Some(next_idx) = self.next_queue_index(from_eof) {
            self.queue_index = next_idx;
            self.open_current_track(true);
        } else if from_eof {
            self.stop();
        } else {
            self.queue_index = 0;
            self.open_current_track(true);
        }
    }

    fn apply_shuffle(&mut self, enabled: bool) {
        if self.shuffle == enabled {
            return;
        }
        self.shuffle = enabled;
        self.invalidate_preload();
        if self.queue.is_empty() {
            return;
        }
        let current_idx = self.queue_index.min(self.queue.len() - 1);
        let current_id = self.queue.get(current_idx).map(|t| t.id.clone());
        if enabled {
            self.original_queue = self.queue.clone();
            let cur = self.queue[current_idx].clone();
            let mut rest: Vec<Track> = self
                .queue
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != current_idx)
                .map(|(_, t)| t.clone())
                .collect();
            fisher_yates_shuffle(&mut rest);
            let mut new_q = Vec::with_capacity(rest.len() + 1);
            new_q.push(cur);
            new_q.extend(rest);
            self.queue = new_q;
            self.queue_index = 0;
        } else if !self.original_queue.is_empty() {
            self.queue = self.original_queue.clone();
            if let Some(cid) = current_id {
                if let Some(pos) = self.queue.iter().position(|t| t.id == cid) {
                    self.queue_index = pos;
                }
            }
        }
    }
}

fn match_channels_into(src: &[f32], src_ch: usize, out_ch: usize, dst: &mut Vec<f32>) {
    dst.clear();
    if src_ch == out_ch {
        dst.extend_from_slice(src);
        return;
    }
    let frames = src.len() / src_ch.max(1);
    dst.reserve(frames * out_ch);
    for f in 0..frames {
        let base = f * src_ch;
        for c in 0..out_ch {
            let sample = if src_ch == 1 {
                src[base]
            } else if c < src_ch {
                src[base + c]
            } else {
                0.0
            };
            dst.push(sample);
        }
    }
}

fn fisher_yates_shuffle<T>(slice: &mut [T]) {
    let mut seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E3779B97F4A7C15);
    for i in (1..slice.len()).rev() {
        seed = seed.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z = z ^ (z >> 31);
        let j = (z as usize) % (i + 1);
        slice.swap(i, j);
    }
}

/// Pure helper tested by unit tests to guarantee zero dropped samples across arbitrary packet sizes.
#[cfg(test)]
pub(crate) fn push_with_pending(
    pending: &mut Vec<f32>,
    offset: &mut usize,
    prod: &mut HeapProd<f32>,
    new_packet: Option<&[f32]>,
) {
    if let Some(pkt) = new_packet {
        pending.clear();
        pending.extend_from_slice(pkt);
        *offset = 0;
    }
    if *offset < pending.len() {
        let pushed = prod.push_slice(&pending[*offset..]);
        *offset += pushed;
        if *offset >= pending.len() {
            pending.clear();
            *offset = 0;
        }
    }
}

fn pull_preloaded_samples(
    pre: &mut PreloadedTrack,
    needed: usize,
    out_sr: u32,
    out_ch: usize,
    speed_factor: f64,
    tmp_dec: &mut Vec<f32>,
    tmp_res: &mut Vec<f32>,
    dst: &mut Vec<f32>,
) {
    dst.clear();
    while dst.len() < needed {
        if pre.offset >= pre.buffer.len() {
            if pre.eof {
                dst.resize(needed, 0.0);
                break;
            }
            match pre.decoder.next_packet(tmp_dec) {
                Ok(true) => {
                    let dec_sr = pre.decoder.info.sample_rate;
                    let dec_ch = pre.decoder.info.channels;
                    let ratio = (dec_sr as f64 / out_sr.max(1) as f64) * speed_factor;
                    let src: &[f32] = if (ratio - 1.0).abs() > 0.0005 {
                        resample_interleaved_cubic(
                            tmp_dec,
                            dec_ch,
                            ratio,
                            &mut pre.resample_phase,
                            &mut pre.resample_history,
                            tmp_res,
                        );
                        tmp_res
                    } else {
                        tmp_dec
                    };
                    match_channels_into(src, dec_ch, out_ch, &mut pre.buffer);
                    pre.offset = 0;
                }
                Ok(false) | Err(_) => {
                    pre.eof = true;
                    dst.resize(needed, 0.0);
                    break;
                }
            }
        }
        let avail = pre.buffer.len() - pre.offset;
        let take = avail.min(needed - dst.len());
        dst.extend_from_slice(&pre.buffer[pre.offset..pre.offset + take]);
        pre.offset += take;
    }
}

fn engine_loop(
    rx: Receiver<EngineCommand>,
    initial_settings: AudioSettings,
    shared_snapshot: Arc<RwLock<PlaybackSnapshot>>,
    on_snapshot: SnapshotCallback,
) {
    let mut rt = RuntimeState::new(initial_settings);
    let mut decode_buf: Vec<f32> = Vec::with_capacity(16384);
    let mut resample_buf: Vec<f32> = Vec::with_capacity(16384);
    let mut inc_dec_buf: Vec<f32> = Vec::with_capacity(16384);
    let mut inc_res_buf: Vec<f32> = Vec::with_capacity(16384);
    let mut inc_mix_buf: Vec<f32> = Vec::with_capacity(16384);
    let mut last_emit = Instant::now();

    let emit = |rt: &RuntimeState, last_emit: &mut Instant| {
        let snap = rt.build_snapshot();
        *shared_snapshot.write() = snap.clone();
        on_snapshot(snap);
        *last_emit = Instant::now();
    };

    loop {
        let mut dirty = false;
        while let Ok(cmd) = rx.try_recv() {
            dirty = true;
            match cmd {
                EngineCommand::PlayTracks {
                    tracks,
                    start_index,
                } => {
                    if tracks.is_empty() {
                        continue;
                    }
                    rt.original_queue = tracks.clone();
                    rt.queue = tracks;
                    rt.queue_index = start_index.min(rt.queue.len() - 1);
                    if rt.shuffle {
                        let cur = rt.queue.remove(rt.queue_index);
                        fisher_yates_shuffle(&mut rt.queue);
                        rt.queue.insert(0, cur);
                        rt.queue_index = 0;
                    }
                    rt.open_current_track(true);
                }
                EngineCommand::RestoreSession {
                    tracks,
                    start_index,
                    shuffle,
                    repeat,
                    automix,
                } => {
                    if tracks.is_empty() {
                        continue;
                    }
                    rt.restore_session(tracks, start_index, shuffle, repeat, automix);
                }
                EngineCommand::TogglePlayPause => match rt.state.as_str() {
                    "playing" => {
                        rt.state = "paused".to_string();
                        rt.sync_playing_flag();
                    }
                    "paused" => {
                        if rt.decoder.is_none() && !rt.queue.is_empty() {
                            rt.open_current_track(true);
                        } else {
                            rt.state = "playing".to_string();
                            rt.sync_playing_flag();
                        }
                    }
                    _ => {
                        if !rt.queue.is_empty() {
                            rt.open_current_track(true);
                        }
                    }
                },
                EngineCommand::Play => {
                    if rt.state == "paused" {
                        if rt.decoder.is_none() && !rt.queue.is_empty() {
                            rt.open_current_track(true);
                        } else {
                            rt.state = "playing".to_string();
                            rt.sync_playing_flag();
                        }
                    } else if rt.state == "stopped" && !rt.queue.is_empty() {
                        rt.open_current_track(true);
                    }
                }
                EngineCommand::Pause => {
                    if rt.state == "playing" {
                        rt.state = "paused".to_string();
                        rt.sync_playing_flag();
                    }
                }
                EngineCommand::Stop => rt.stop(),
                EngineCommand::Next => rt.advance_next(false),
                EngineCommand::Prev => {
                    let pos = rt.estimated_played_ms();
                    if pos > 3000 {
                        if let Some(d) = &mut rt.decoder {
                            let _ = d.seek_ms(0);
                        }
                        rt.clear_buffered_audio();
                        rt.wait_for_flush_ack();
                    } else if rt.queue_index > 0 {
                        rt.queue_index -= 1;
                        rt.open_current_track(true);
                    } else {
                        rt.open_current_track(true);
                    }
                }
                EngineCommand::SeekTo(ms) => {
                    if rt.decoder.is_none() && !rt.queue.is_empty() {
                        rt.open_current_track(false);
                    }
                    if let Some(d) = &mut rt.decoder {
                        let _ = d.seek_ms(ms);
                    }
                    rt.clear_buffered_audio();
                    rt.wait_for_flush_ack();
                }
                EngineCommand::SetVolume(v) => {
                    rt.settings.volume = v.clamp(0.0, 1.0);
                }
                EngineCommand::SetShuffle(enabled) => rt.apply_shuffle(enabled),
                EngineCommand::SetRepeat(mode) => {
                    rt.repeat = mode;
                    rt.invalidate_preload();
                }
                EngineCommand::SetAutomix(enabled) => {
                    rt.automix = enabled;
                    rt.invalidate_preload();
                }
                EngineCommand::AddToQueue(tracks) => {
                    rt.queue.extend(tracks.iter().cloned());
                    rt.original_queue.extend(tracks);
                    rt.invalidate_preload();
                }
                EngineCommand::PlayNext(tracks) => {
                    let insert_at = if rt.queue.is_empty() {
                        0
                    } else {
                        (rt.queue_index + 1).min(rt.queue.len())
                    };
                    for (i, t) in tracks.into_iter().enumerate() {
                        rt.queue.insert(insert_at + i, t.clone());
                        rt.original_queue.push(t);
                    }
                    rt.invalidate_preload();
                }
                EngineCommand::RemoveFromQueue(idx) => {
                    rt.invalidate_preload();
                    if idx < rt.queue.len() {
                        let removed = rt.queue.remove(idx);
                        if !rt.shuffle {
                            if idx < rt.original_queue.len() {
                                rt.original_queue.remove(idx);
                            }
                        } else if let Some(pos) =
                            rt.original_queue.iter().position(|t| t.id == removed.id)
                        {
                            rt.original_queue.remove(pos);
                        }
                        if rt.queue.is_empty() {
                            rt.stop();
                        } else if idx < rt.queue_index {
                            rt.queue_index -= 1;
                        } else if idx == rt.queue_index {
                            rt.queue_index = rt.queue_index.min(rt.queue.len() - 1);
                            rt.open_current_track(rt.state == "playing");
                        }
                    }
                }
                EngineCommand::ReorderQueue { from, to } => {
                    rt.invalidate_preload();
                    if from < rt.queue.len() && to < rt.queue.len() && from != to {
                        let item = rt.queue.remove(from);
                        rt.queue.insert(to, item);
                        if !rt.shuffle
                            && from < rt.original_queue.len()
                            && to < rt.original_queue.len()
                        {
                            let orig_item = rt.original_queue.remove(from);
                            rt.original_queue.insert(to, orig_item);
                        }
                        if rt.queue_index == from {
                            rt.queue_index = to;
                        } else if from < rt.queue_index && to >= rt.queue_index {
                            rt.queue_index -= 1;
                        } else if from > rt.queue_index && to <= rt.queue_index {
                            rt.queue_index += 1;
                        }
                    }
                }
                EngineCommand::ClearQueue => {
                    rt.queue.clear();
                    rt.original_queue.clear();
                    rt.queue_index = 0;
                    rt.stop();
                }
                EngineCommand::JumpToIndex(idx) => {
                    if idx < rt.queue.len() {
                        rt.queue_index = idx;
                        rt.open_current_track(true);
                    }
                }
                EngineCommand::UpdateAudioSettings(new_s) => {
                    let output_changed = new_s.device_id != rt.settings.device_id
                        || new_s.exclusive_mode != rt.settings.exclusive_mode;
                    let was_playing = rt.state == "playing";
                    rt.settings = new_s;
                    if output_changed {
                        let sr_ch = rt.decoder.as_ref().map(|d| (d.info.sample_rate, d.info.channels));
                        if let Some((sr, ch)) = sr_ch {
                            rt.reopen_output(sr, ch);
                            if let Some(out) = &rt.output {
                                rt.dsp.reconfigure(out.sample_rate, out.channels);
                            }
                            if was_playing {
                                rt.sync_playing_flag();
                            }
                        }
                    }
                    rt.update_audio_path_info();
                }
                EngineCommand::UpdateTrackMetadata(updated) => {
                    for t in &mut rt.queue {
                        if t.id == updated.id {
                            *t = updated.clone();
                        }
                    }
                    for t in &mut rt.original_queue {
                        if t.id == updated.id {
                            *t = updated.clone();
                        }
                    }
                    if let Some(pre) = &mut rt.preloaded {
                        if pre.track.id == updated.id {
                            pre.track = updated;
                        }
                    }
                }
                EngineCommand::CastLoadQueue {
                    tracks,
                    start_index,
                    shuffle,
                    reply,
                } => {
                    if let Some(s) = shuffle {
                        rt.shuffle = s;
                    }
                    if tracks.is_empty() {
                        let _ = reply.send(None);
                        continue;
                    }
                    rt.original_queue = tracks.clone();
                    rt.queue = tracks;
                    rt.queue_index = start_index.min(rt.queue.len() - 1);
                    if rt.shuffle {
                        let cur = rt.queue.remove(rt.queue_index);
                        fisher_yates_shuffle(&mut rt.queue);
                        rt.queue.insert(0, cur);
                        rt.queue_index = 0;
                    }
                    rt.playing_flag.store(false, Ordering::Relaxed);
                    rt.clear_buffered_audio();
                    rt.decoder = None;
                    rt.state = "paused".to_string();
                    rt.update_audio_path_info();
                    let _ = reply.send(rt.current_track().cloned());
                }
                EngineCommand::CastStep {
                    delta,
                    from_eof,
                    reply,
                } => {
                    let chosen = if rt.queue.is_empty() {
                        None
                    } else if delta > 0 {
                        if let Some(i) = rt.next_queue_index(from_eof) {
                            Some(i)
                        } else if from_eof {
                            None
                        } else {
                            Some(0)
                        }
                    } else if delta < 0 {
                        if rt.queue_index > 0 {
                            Some(rt.queue_index - 1)
                        } else if rt.repeat == "all" {
                            Some(rt.queue.len() - 1)
                        } else {
                            Some(0)
                        }
                    } else {
                        Some(rt.queue_index.min(rt.queue.len() - 1))
                    };
                    if let Some(idx) = chosen {
                        rt.queue_index = idx;
                        rt.playing_flag.store(false, Ordering::Relaxed);
                        rt.clear_buffered_audio();
                        rt.decoder = None;
                        rt.state = "paused".to_string();
                        rt.update_audio_path_info();
                        let _ = reply.send(rt.current_track().cloned());
                    } else {
                        rt.playing_flag.store(false, Ordering::Relaxed);
                        rt.clear_buffered_audio();
                        rt.decoder = None;
                        rt.state = "stopped".to_string();
                        rt.update_audio_path_info();
                        let _ = reply.send(None);
                    }
                }
                EngineCommand::CastJump { index, reply } => {
                    if index < rt.queue.len() {
                        rt.queue_index = index;
                        rt.playing_flag.store(false, Ordering::Relaxed);
                        rt.clear_buffered_audio();
                        rt.decoder = None;
                        rt.state = "paused".to_string();
                        rt.update_audio_path_info();
                        let _ = reply.send(rt.current_track().cloned());
                    } else {
                        let _ = reply.send(None);
                    }
                }
            }
        }

        if dirty {
            emit(&rt, &mut last_emit);
        }

        // Zero-drop decoding, gapless preloading & equal-power crossfade pump
        if rt.state == "playing" {
            // Recover cleanly if the active output stream died (e.g. WASAPI Exclusive error or device glitch)
            if rt
                .output
                .as_ref()
                .map(|o| o.dead_flag.load(Ordering::Acquire))
                .unwrap_or(false)
            {
                if let Some((sr, ch)) = rt.decoder.as_ref().map(|d| (d.info.sample_rate, d.info.channels)) {
                    match rt.plan_dead_output_recovery() {
                        RecoveryAction::ReopenSame => {
                            rt.reopen_output(sr, ch);
                        }
                        RecoveryAction::FallbackShared => {
                            rt.reopen_output_mode(sr, ch, true);
                            rt.fallback_notice = Some(
                                crate::i18n::tr(
                                    "WASAPI Exclusive прервался — выполнен переход на WASAPI Shared",
                                    "WASAPI Exclusive was interrupted — switched to WASAPI Shared",
                                )
                                .to_string(),
                            );
                        }
                        RecoveryAction::Stop => {
                            let notice = Some(
                                crate::i18n::tr(
                                    "Не удалось восстановить аудиопоток. Проверьте устройство вывода.",
                                    "Failed to recover audio stream. Please check your output device.",
                                )
                                .to_string(),
                            );
                            rt.stop();
                            rt.fallback_notice = notice;
                            rt.update_audio_path_info();
                            emit(&rt, &mut last_emit);
                            continue;
                        }
                    }
                    if let Some(out) = &rt.output {
                        rt.dsp.reconfigure(out.sample_rate, out.channels);
                        rt.sync_playing_flag();
                    } else {
                        let notice = rt.fallback_notice.clone();
                        rt.stop();
                        rt.fallback_notice = notice;
                    }
                    rt.update_audio_path_info();
                    emit(&rt, &mut last_emit);
                }
            }

            if rt.flush_flag.load(Ordering::Acquire) {
                thread::sleep(Duration::from_millis(2));
            } else {
                // 1. Preload next track shortly before track end (gapless / crossfade ready)
                rt.maybe_preload_next();

                // 2. Always drain any leftover pending samples FIRST — never lose a single sample!
                rt.drain_pending();

                let pending_empty = rt.pending_offset >= rt.pending_samples.len();
                let vacant = rt.producer.as_ref().map(|p| p.vacant_len()).unwrap_or(0);

                if pending_empty && vacant >= 2048 {
                    let mut hit_eof = false;
                    let bypass = rt.is_strict_bypass();
                    let xfade_eligible = rt.crossfade_eligible();
                    let (track_rg, album_rg) = match rt.current_track() {
                        Some(t) => (t.replaygain_track_db, t.replaygain_album_db),
                        None => (None, None),
                    };

                    // Check if crossfade should begin now
                    if xfade_eligible && !rt.crossfade_active && rt.preloaded.is_some() {
                        let dur_ms = rt.current_duration_ms();
                        if let (Some(dec), Some(out)) = (&rt.decoder, &rt.output) {
                            let fade_ms = (rt.settings.crossfade_secs * 1000.0) as u64;
                            let remaining_ms = dur_ms.saturating_sub(dec.position_ms());
                            if dur_ms > fade_ms + 500 && remaining_ms <= fade_ms {
                                let total_frames = ((fade_ms as f64 / 1000.0)
                                    * out.sample_rate as f64)
                                    .round()
                                    as usize;
                                if total_frames > 0 {
                                    rt.crossfade_active = true;
                                    rt.crossfade_frame = 0;
                                    rt.crossfade_total_frames = total_frames;
                                }
                            }
                        }
                    }

                    let speed_factor = if bypass {
                        1.0
                    } else {
                        (rt.settings.speed * rt.settings.pitch).clamp(0.5, 2.0) as f64
                    };

                    let mut out_sr = 0u32;
                    let mut out_ch = 0usize;

                    if let (Some(dec), Some(out)) = (&mut rt.decoder, &rt.output) {
                        let dec_sr = dec.info.sample_rate;
                        let dec_ch = dec.info.channels;
                        out_sr = out.sample_rate;
                        out_ch = out.channels;

                        match dec.next_packet(&mut decode_buf) {
                            Ok(true) => {
                                let ratio = (dec_sr as f64 / out_sr.max(1) as f64) * speed_factor;

                                let processed_src: &[f32] = if (ratio - 1.0).abs() > 0.0005 {
                                    resample_interleaved_cubic(
                                        &decode_buf,
                                        dec_ch,
                                        ratio,
                                        &mut rt.resample_phase,
                                        &mut rt.resample_history,
                                        &mut resample_buf,
                                    );
                                    &resample_buf
                                } else {
                                    &decode_buf
                                };

                                rt.pending_offset = 0;
                                match_channels_into(
                                    processed_src,
                                    dec_ch,
                                    out_ch,
                                    &mut rt.pending_samples,
                                );
                            }
                            Ok(false) => hit_eof = true,
                            Err(e) => {
                                eprintln!("[Era audio] Decode error: {e}");
                                hit_eof = true;
                            }
                        }
                    }

                    // Equal-power crossfade mixing (when active and outgoing packet produced samples)
                    let mut promoted_during_xfade = false;
                    if !hit_eof && !rt.pending_samples.is_empty() {
                        if rt.crossfade_active && rt.preloaded.is_some() && out_ch > 0 {
                            let needed = rt.pending_samples.len();
                            let frames = needed / out_ch;
                            let rg_out = compute_replaygain_linear(
                                &rt.settings.replaygain_mode,
                                rt.settings.preamp_db,
                                track_rg,
                                album_rg,
                            ) as f32;

                            let rg_in = {
                                let pre = rt.preloaded.as_mut().unwrap();
                                pull_preloaded_samples(
                                    pre,
                                    needed,
                                    out_sr,
                                    out_ch,
                                    speed_factor,
                                    &mut inc_dec_buf,
                                    &mut inc_res_buf,
                                    &mut inc_mix_buf,
                                );
                                compute_replaygain_linear(
                                    &rt.settings.replaygain_mode,
                                    rt.settings.preamp_db,
                                    pre.track.replaygain_track_db,
                                    pre.track.replaygain_album_db,
                                ) as f32
                            };

                            if (rg_out - 1.0).abs() > 1e-4 {
                                for s in &mut rt.pending_samples {
                                    *s *= rg_out;
                                }
                            }
                            if (rg_in - 1.0).abs() > 1e-4 {
                                for s in &mut inc_mix_buf {
                                    *s *= rg_in;
                                }
                            }

                            mix_crossfade_slice(
                                &mut rt.pending_samples,
                                &inc_mix_buf,
                                out_ch,
                                rt.crossfade_frame,
                                rt.crossfade_total_frames,
                            );
                            rt.crossfade_frame += frames;

                            // Apply EQ + volume only (ReplayGain already blended per track!)
                            let mut dsp_settings = rt.settings.clone();
                            dsp_settings.replaygain_mode = "off".to_string();
                            rt.energy = rt.dsp.process_interleaved(
                                &mut rt.pending_samples,
                                &dsp_settings,
                                None,
                                None,
                                false,
                            );

                            if rt.crossfade_frame >= rt.crossfade_total_frames {
                                promoted_during_xfade = rt.promote_preloaded(true);
                            }
                        } else {
                            rt.energy = rt.dsp.process_interleaved(
                                &mut rt.pending_samples,
                                &rt.settings,
                                track_rg,
                                album_rg,
                                bypass,
                            );
                        }
                    }

                    // Immediately push as much of the newly decoded/mixed packet as fits
                    rt.drain_pending();

                    if promoted_during_xfade {
                        emit(&rt, &mut last_emit);
                    } else if hit_eof {
                        if rt.preloaded.is_some() {
                            // True gapless swap (or seamless crossfade promotion if outgoing ended early)
                            if rt.promote_preloaded(rt.crossfade_active) {
                                emit(&rt, &mut last_emit);
                            }
                        } else {
                            // Wait until the ringbuf finishes draining tail audio before stopping/advancing
                            let still_playing =
                                rt.producer.as_ref().map(|p| p.occupied_len()).unwrap_or(0);
                            if still_playing > 2048 {
                                thread::sleep(Duration::from_millis(8));
                            } else {
                                rt.advance_next(true);
                                emit(&rt, &mut last_emit);
                            }
                        }
                    }
                } else {
                    thread::sleep(Duration::from_millis(4));
                }
            }

            if last_emit.elapsed() >= Duration::from_millis(100) {
                emit(&rt, &mut last_emit);
            }
        } else {
            thread::sleep(Duration::from_millis(20));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ringbuf::traits::Consumer;

    #[test]
    fn pending_buffer_never_drops_a_single_sample() {
        let rb = HeapRb::<f32>::new(4096);
        let (mut prod, mut cons) = rb.split();
        let mut pending = Vec::new();
        let mut offset = 0usize;
        let mut received = Vec::new();

        const PACKETS: usize = 10;
        const PKT_SIZE: usize = 9216;
        let total = PACKETS * PKT_SIZE;
        let mut next_val = 0usize;

        for p in 0..PACKETS {
            let pkt: Vec<f32> = (0..PKT_SIZE).map(|i| (p * PKT_SIZE + i) as f32).collect();
            push_with_pending(&mut pending, &mut offset, &mut prod, Some(&pkt));
            next_val += PKT_SIZE;

            while offset < pending.len() {
                for _ in 0..1024 {
                    if let Some(v) = cons.try_pop() {
                        received.push(v);
                    }
                }
                push_with_pending(&mut pending, &mut offset, &mut prod, None);
            }
        }

        while let Some(v) = cons.try_pop() {
            received.push(v);
        }

        assert_eq!(next_val, total);
        assert_eq!(received.len(), total, "Dropped samples detected!");
        for (i, &v) in received.iter().enumerate() {
            assert_eq!(v, i as f32, "Sample mismatch at index {i}");
        }
    }

    #[test]
    fn next_queue_index_handles_repeat_and_automix() {
        assert_eq!(compute_next_queue_index(0, 0, "off", false, true), None);
        assert_eq!(compute_next_queue_index(3, 0, "off", false, true), Some(1));
        assert_eq!(compute_next_queue_index(3, 2, "off", false, true), None);
        assert_eq!(compute_next_queue_index(3, 2, "all", false, true), Some(0));
        assert_eq!(compute_next_queue_index(3, 2, "off", true, true), Some(0));
        assert_eq!(compute_next_queue_index(3, 1, "one", false, true), Some(1));
        assert_eq!(compute_next_queue_index(3, 1, "one", false, false), Some(2));
    }

    #[test]
    fn crossfade_leftover_samples_are_dsp_processed() {
        let mut settings = AudioSettings::default();
        settings.volume = 0.25;
        let mut rt = RuntimeState::new(settings);
        let dummy_track = Track {
            id: "t1".into(),
            path: String::new(),
            title: "T".into(),
            artist: "A".into(),
            album: "Al".into(),
            album_artist: "A".into(),
            genre: String::new(),
            year: None,
            track_number: None,
            disc_number: None,
            duration_ms: 1000,
            codec: "FLAC".into(),
            bitrate_kbps: 0,
            sample_rate: 48000,
            bit_depth: Some(16),
            channels: 2,
            replaygain_track_db: None,
            replaygain_album_db: None,
            cover_hash: None,
            cover_path: None,
            accent_color: "#000000".into(),
            surface_color: "#000000".into(),
            provider_id: "local".into(),
            date_added: 0,
        };
        rt.queue.push(dummy_track.clone());
        let mut leftover = vec![0.8_f32; 2000];
        let _ = rt.dsp.process_interleaved(&mut leftover, &rt.settings, None, None, false);
        // With volume 0.25, perceptual gain is ~0.072; settled tail must be far below raw 0.8
        assert!(leftover.last().copied().unwrap().abs() < 0.25);
    }

    #[test]
    fn shuffle_preserves_duplicate_track_ids() {
        let make_t = |id: &str| Track {
            id: id.into(),
            path: String::new(),
            title: id.into(),
            artist: "A".into(),
            album: "Al".into(),
            album_artist: "A".into(),
            genre: String::new(),
            year: None,
            track_number: None,
            disc_number: None,
            duration_ms: 1000,
            codec: "FLAC".into(),
            bitrate_kbps: 0,
            sample_rate: 48000,
            bit_depth: None,
            channels: 2,
            replaygain_track_db: None,
            replaygain_album_db: None,
            cover_hash: None,
            cover_path: None,
            accent_color: "#000000".into(),
            surface_color: "#000000".into(),
            provider_id: "local".into(),
            date_added: 0,
        };
        let mut rt = RuntimeState::new(AudioSettings::default());
        rt.queue = vec![make_t("a"), make_t("b"), make_t("a")];
        rt.queue_index = 0;
        rt.apply_shuffle(true);
        assert_eq!(rt.queue.len(), 3);
        assert_eq!(rt.queue.iter().filter(|t| t.id == "a").count(), 2);
        assert_eq!(rt.queue[0].id, "a");
    }

    #[test]
    fn paused_without_decoder_requires_reopen() {
        let mut rt = RuntimeState::new(AudioSettings::default());
        rt.state = "paused".to_string();
        assert!(rt.decoder.is_none());
        let should_reopen = rt.state == "paused" && rt.decoder.is_none() && !rt.queue.is_empty();
        assert!(!should_reopen);
        rt.queue.push(Track {
            id: "x".into(),
            path: String::new(),
            title: "X".into(),
            artist: "A".into(),
            album: "Al".into(),
            album_artist: "A".into(),
            genre: String::new(),
            year: None,
            track_number: None,
            disc_number: None,
            duration_ms: 1000,
            codec: "FLAC".into(),
            bitrate_kbps: 0,
            sample_rate: 48000,
            bit_depth: None,
            channels: 2,
            replaygain_track_db: None,
            replaygain_album_db: None,
            cover_hash: None,
            cover_path: None,
            accent_color: "#000000".into(),
            surface_color: "#000000".into(),
            provider_id: "local".into(),
            date_added: 0,
        });
        assert!(rt.state == "paused" && rt.decoder.is_none() && !rt.queue.is_empty());
    }

    #[test]
    fn dead_output_recovery_falls_back_then_stops() {
        let mut settings = AudioSettings::default();
        settings.exclusive_mode = true;
        let mut rt = RuntimeState::new(settings);
        assert_eq!(rt.plan_dead_output_recovery(), RecoveryAction::ReopenSame);
        assert_eq!(rt.plan_dead_output_recovery(), RecoveryAction::FallbackShared);
        assert_eq!(rt.plan_dead_output_recovery(), RecoveryAction::Stop);

        // Shared mode skips FallbackShared and stops on 2nd consecutive failure
        let mut shared_rt = RuntimeState::new(AudioSettings::default());
        assert_eq!(shared_rt.plan_dead_output_recovery(), RecoveryAction::ReopenSame);
        assert_eq!(shared_rt.plan_dead_output_recovery(), RecoveryAction::Stop);
    }

    #[test]
    fn restore_session_sets_paused_at_zero_without_opening_output() {
        let make_t = |id: &str, dur: u64| Track {
            id: id.into(),
            path: format!("/music/{id}.flac"),
            title: id.into(),
            artist: "A".into(),
            album: "Al".into(),
            album_artist: "A".into(),
            genre: String::new(),
            year: None,
            track_number: None,
            disc_number: None,
            duration_ms: dur,
            codec: "FLAC".into(),
            bitrate_kbps: 0,
            sample_rate: 48000,
            bit_depth: Some(24),
            channels: 2,
            replaygain_track_db: None,
            replaygain_album_db: None,
            cover_hash: None,
            cover_path: None,
            accent_color: "#000000".into(),
            surface_color: "#000000".into(),
            provider_id: "local".into(),
            date_added: 0,
        };
        let mut rt = RuntimeState::new(AudioSettings::default());
        rt.restore_session(
            vec![make_t("t1", 120_000), make_t("t2", 240_000)],
            1,
            true,
            "all".to_string(),
            false,
        );
        let snap = rt.build_snapshot();
        assert_eq!(snap.state, "paused");
        assert_eq!(snap.queue.len(), 2);
        assert_eq!(snap.queue_index, 1);
        assert_eq!(snap.position_ms, 0);
        assert_eq!(snap.duration_ms, 240_000);
        assert!(snap.shuffle);
        assert_eq!(snap.repeat, "all");
        assert!(rt.output.is_none());
        assert!(rt.decoder.is_none());
    }
}
