use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;
use symphonia::core::audio::{AudioBufferRef, SampleBuffer};
use symphonia::core::codecs::{Decoder, DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

pub struct DecodedTrackInfo {
    pub sample_rate: u32,
    pub channels: usize,
    pub bit_depth: Option<u16>,
    pub duration_ms: u64,
    pub codec: String,
}

struct StreamProgress {
    written: u64,
    total: Option<u64>,
    finished: bool,
    error: Option<String>,
}

/// Progressive HTTP audio stream backed by a temporary cache file so Symphonia can
/// start decoding immediately (<300 ms) AND seek cleanly across lossless FLAC streams.
struct ProgressiveHttpSource {
    reader: File,
    pos: u64,
    progress: Arc<(Mutex<StreamProgress>, Condvar)>,
    cancel: Arc<AtomicBool>,
}

impl Drop for ProgressiveHttpSource {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

static STREAM_FILE_SEQ: AtomicU64 = AtomicU64::new(1);

impl ProgressiveHttpSource {
    fn open(url: &str) -> Result<Self, String> {
        let cache_dir = dirs::cache_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Era")
            .join("streams");
        let _ = fs::create_dir_all(&cache_dir);
        cleanup_stream_cache(&cache_dir, 12);

        let mut hasher = Sha256::new();
        hasher.update(url.as_bytes());
        let hash = hex::encode(&hasher.finalize()[..16]);
        let seq = STREAM_FILE_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = cache_dir.join(format!("{hash}-{seq}.audio"));

        // Unique per-open cache file prevents Repeat One preloading from truncating an active stream
        let writer_file = File::create(&path)
            .map_err(|e| format!("Failed to create stream cache file: {e}"))?;
        let reader = File::open(&path)
            .map_err(|e| format!("Failed to open stream cache file: {e}"))?;

        let progress = Arc::new((
            Mutex::new(StreamProgress {
                written: 0,
                total: None,
                finished: false,
                error: None,
            }),
            Condvar::new(),
        ));
        let cancel = Arc::new(AtomicBool::new(false));

        let prog_bg = progress.clone();
        let cancel_bg = cancel.clone();
        let url_owned = url.to_string();
        thread::Builder::new()
            .name("era-http-stream".to_string())
            .spawn(move || {
                let mut writer = writer_file;
                let client = match reqwest::blocking::Client::builder()
                    .connect_timeout(Duration::from_secs(15))
                    .user_agent(concat!("Era/", env!("CARGO_PKG_VERSION"), " (Hi-Fi Music Player)"))
                    .build()
                {
                    Ok(c) => c,
                    Err(e) => {
                        let (lock, cv) = &*prog_bg;
                        let mut st = lock.lock().unwrap();
                        st.error = Some(e.to_string());
                        st.finished = true;
                        cv.notify_all();
                        return;
                    }
                };

                let mut resp = match client.get(&url_owned).send() {
                    Ok(r) if r.status().is_success() => r,
                    Ok(r) => {
                        let (lock, cv) = &*prog_bg;
                        let mut st = lock.lock().unwrap();
                        st.error = Some(format!("HTTP {}", r.status()));
                        st.finished = true;
                        cv.notify_all();
                        return;
                    }
                    Err(e) => {
                        let (lock, cv) = &*prog_bg;
                        let mut st = lock.lock().unwrap();
                        st.error = Some(e.to_string());
                        st.finished = true;
                        cv.notify_all();
                        return;
                    }
                };

                {
                    let (lock, cv) = &*prog_bg;
                    let mut st = lock.lock().unwrap();
                    st.total = resp.content_length();
                    cv.notify_all();
                }

                let mut buf = [0u8; 32 * 1024];
                loop {
                    if cancel_bg.load(Ordering::Relaxed) {
                        let (lock, cv) = &*prog_bg;
                        let mut st = lock.lock().unwrap();
                        st.finished = true;
                        cv.notify_all();
                        break;
                    }
                    match resp.read(&mut buf) {
                        Ok(0) => {
                            let _ = writer.flush();
                            let (lock, cv) = &*prog_bg;
                            let mut st = lock.lock().unwrap();
                            st.finished = true;
                            if st.total.is_none() {
                                st.total = Some(st.written);
                            }
                            cv.notify_all();
                            break;
                        }
                        Ok(n) => {
                            if let Err(e) = writer.write_all(&buf[..n]) {
                                let (lock, cv) = &*prog_bg;
                                let mut st = lock.lock().unwrap();
                                st.error = Some(e.to_string());
                                st.finished = true;
                                cv.notify_all();
                                break;
                            }
                            let _ = writer.flush();
                            let (lock, cv) = &*prog_bg;
                            let mut st = lock.lock().unwrap();
                            st.written += n as u64;
                            cv.notify_all();
                        }
                        Err(e) => {
                            let (lock, cv) = &*prog_bg;
                            let mut st = lock.lock().unwrap();
                            st.error = Some(e.to_string());
                            st.finished = true;
                            cv.notify_all();
                            break;
                        }
                    }
                }
            })
            .map_err(|e| format!("Failed to spawn HTTP stream thread: {e}"))?;

        // Wait briefly for initial bytes (or immediate HTTP error) so Symphonia probe succeeds cleanly
        let (lock, cv) = &*progress;
        let mut st = lock.lock().unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(8);
        while st.written < 16 * 1024 && !st.finished {
            let now = std::time::Instant::now();
            if now >= deadline {
                break;
            }
            let (next_st, _) = cv.wait_timeout(st, deadline - now).unwrap();
            st = next_st;
        }
        if st.written == 0 {
            if let Some(err) = st.error.clone() {
                cancel.store(true, Ordering::Relaxed);
                return Err(format!("Stream error: {err}"));
            }
            if !st.finished {
                cancel.store(true, Ordering::Relaxed);
                return Err(crate::i18n::tr(
                    "Таймаут буферизации потока",
                    "Stream buffering timeout",
                )
                .to_string());
            }
        }
        drop(st);

        Ok(Self {
            reader,
            pos: 0,
            progress,
            cancel,
        })
    }
}

impl Read for ProgressiveHttpSource {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let (lock, cv) = &*self.progress;
        let mut st = lock.lock().unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(15);
        while self.pos >= st.written && !st.finished {
            let now = std::time::Instant::now();
            if now >= deadline {
                self.cancel.store(true, Ordering::Relaxed);
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Stream stalled",
                ));
            }
            let (next_st, timeout_res) = cv.wait_timeout(st, deadline - now).unwrap();
            st = next_st;
            if timeout_res.timed_out() && self.pos >= st.written && !st.finished {
                self.cancel.store(true, Ordering::Relaxed);
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Stream stalled",
                ));
            }
        }
        if self.pos >= st.written && st.finished {
            if let Some(ref e) = st.error {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, e.clone()));
            }
            return Ok(0);
        }
        let avail = (st.written - self.pos) as usize;
        drop(st);

        let max_read = buf.len().min(avail);
        self.reader.seek(SeekFrom::Start(self.pos))?;
        let n = self.reader.read(&mut buf[..max_read])?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for ProgressiveHttpSource {
    fn seek(&mut self, style: SeekFrom) -> io::Result<u64> {
        let (lock, _) = &*self.progress;
        let st = lock.lock().unwrap();
        let known_len = st.total.unwrap_or(st.written);
        drop(st);

        let target = match style {
            SeekFrom::Start(v) => v as i64,
            SeekFrom::Current(d) => self.pos as i64 + d,
            SeekFrom::End(d) => known_len as i64 + d,
        };
        if target < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Negative seek position",
            ));
        }
        self.pos = target as u64;
        Ok(self.pos)
    }
}

impl MediaSource for ProgressiveHttpSource {
    fn is_seekable(&self) -> bool {
        let (lock, _) = &*self.progress;
        let st = lock.lock().unwrap();
        st.total.is_some() || st.finished
    }

    fn byte_len(&self) -> Option<u64> {
        let (lock, _) = &*self.progress;
        let st = lock.lock().unwrap();
        st.total
    }
}

fn cleanup_stream_cache(dir: &Path, keep_max: usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(PathBuf, std::time::SystemTime)> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            if !m.is_file() {
                return None;
            }
            Some((e.path(), m.modified().ok().unwrap_or(std::time::SystemTime::UNIX_EPOCH)))
        })
        .collect();
    if files.len() <= keep_max {
        return;
    }
    files.sort_by_key(|(_, t)| *t);
    let remove_count = files.len().saturating_sub(keep_max);
    for (p, _) in files.into_iter().take(remove_count) {
        let _ = fs::remove_file(p);
    }
}

pub struct SymphoniaDecoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    sample_buf: Option<SampleBuffer<f32>>,
    pub info: DecodedTrackInfo,
    pub frames_decoded: u64,
}

impl SymphoniaDecoder {
    pub fn open(source: &str) -> Result<Self, String> {
        let mut hint = Hint::new();
        let mss = if source.starts_with("http://") || source.starts_with("https://") {
            let http_src = ProgressiveHttpSource::open(source)?;
            MediaSourceStream::new(Box::new(http_src), Default::default())
        } else {
            let path = Path::new(source);
            let file = File::open(path).map_err(|e| format!("Cannot open audio file: {e}"))?;
            if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
                hint.with_extension(ext);
            }
            MediaSourceStream::new(Box::new(file), Default::default())
        };

        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                mss,
                &FormatOptions {
                    enable_gapless: true,
                    ..Default::default()
                },
                &MetadataOptions::default(),
            )
            .map_err(|e| format!("Unsupported or invalid audio format: {e}"))?;

        let format = probed.format;
        let track = format
            .tracks()
            .iter()
            .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
            .ok_or_else(|| "No playable audio track found".to_string())?;

        let track_id = track.id;
        let params = track.codec_params.clone();
        let sample_rate = params.sample_rate.unwrap_or(44100);
        let channels = params.channels.map(|c| c.count()).unwrap_or(2).max(1);
        let bit_depth = params.bits_per_sample.map(|b| b as u16);
        let duration_ms = match (params.n_frames, params.time_base) {
            (Some(frames), Some(tb)) => {
                let t = tb.calc_time(frames);
                t.seconds * 1000 + (t.frac * 1000.0).round() as u64
            }
            (Some(frames), None) if sample_rate > 0 => (frames * 1000) / sample_rate as u64,
            _ => 0,
        };
        let codec = format!("{:?}", params.codec);

        let decoder = symphonia::default::get_codecs()
            .make(&params, &DecoderOptions::default())
            .map_err(|e| format!("Decoder init failed: {e}"))?;

        Ok(Self {
            format,
            decoder,
            track_id,
            sample_buf: None,
            info: DecodedTrackInfo {
                sample_rate,
                channels,
                bit_depth,
                duration_ms,
                codec,
            },
            frames_decoded: 0,
        })
    }

    /// Decodes the next packet into `out` as interleaved `f32` samples.
    /// Returns `Ok(true)` if samples were produced, `Ok(false)` on EOF.
    pub fn next_packet(&mut self, out: &mut Vec<f32>) -> Result<bool, String> {
        out.clear();
        loop {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(SymphoniaError::IoError(e))
                    if e.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    return Ok(false);
                }
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(e) => {
                    let msg = e.to_string();
                    if msg.to_lowercase().contains("end of stream") {
                        return Ok(false);
                    }
                    return Err(format!("Read packet error: {e}"));
                }
            };

            if packet.track_id() != self.track_id {
                continue;
            }

            let decoded = match self.decoder.decode(&packet) {
                Ok(d) => d,
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(SymphoniaError::IoError(_)) => return Ok(false),
                Err(e) => return Err(format!("Decode error: {e}")),
            };

            copy_audio_buf(&mut self.sample_buf, decoded, out);
            if !out.is_empty() {
                self.frames_decoded += (out.len() / self.info.channels) as u64;
                return Ok(true);
            }
        }
    }

    pub fn seek_ms(&mut self, position_ms: u64) -> Result<u64, String> {
        let secs = position_ms / 1000;
        let frac = (position_ms % 1000) as f64 / 1000.0;
        let seek_to = SeekTo::Time {
            time: Time::new(secs, frac),
            track_id: Some(self.track_id),
        };
        match self.format.seek(SeekMode::Accurate, seek_to) {
            Ok(seeked) => {
                self.decoder.reset();
                self.frames_decoded = seeked.actual_ts;
                let ms = (seeked.actual_ts * 1000) / self.info.sample_rate.max(1) as u64;
                Ok(ms)
            }
            Err(_) => {
                let seek_coarse = SeekTo::Time {
                    time: Time::new(secs, frac),
                    track_id: Some(self.track_id),
                };
                self.format
                    .seek(SeekMode::Coarse, seek_coarse)
                    .map_err(|e| format!("Seek failed: {e}"))?;
                self.decoder.reset();
                self.frames_decoded = (position_ms * self.info.sample_rate as u64) / 1000;
                Ok(position_ms)
            }
        }
    }

    pub fn position_ms(&self) -> u64 {
        (self.frames_decoded * 1000) / self.info.sample_rate.max(1) as u64
    }
}

fn copy_audio_buf(
    sample_buf: &mut Option<SampleBuffer<f32>>,
    decoded: AudioBufferRef<'_>,
    out: &mut Vec<f32>,
) {
    let spec = *decoded.spec();
    let duration = decoded.capacity() as u64;

    let recreate = match sample_buf {
        Some(buf) => buf.capacity() < decoded.frames() * spec.channels.count(),
        None => true,
    };
    if recreate {
        *sample_buf = Some(SampleBuffer::<f32>::new(duration, spec));
    }
    if let Some(buf) = sample_buf {
        buf.copy_interleaved_ref(decoded);
        out.extend_from_slice(buf.samples());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_mp3_decodes_clean_pcm_frames() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join("Amber Twilight.mp3");
        let mut dec = SymphoniaDecoder::open(path.to_str().unwrap())
            .expect("Embedded sample MP3 should open");
        assert_eq!(dec.info.sample_rate, 48000);
        assert_eq!(dec.info.channels, 2);
        assert!(dec.info.duration_ms > 100_000);

        let mut buf = Vec::new();
        let mut energy = 0.0f64;
        let mut total_samples = 0usize;
        let mut prev_pos = 0u64;
        for _ in 0..80 {
            if !dec.next_packet(&mut buf).expect("decode packet") {
                break;
            }
            for &s in &buf {
                assert!(s.is_finite());
                energy += (s as f64) * (s as f64);
            }
            total_samples += buf.len();
            let pos = dec.position_ms();
            assert!(pos >= prev_pos);
            prev_pos = pos;
        }
        assert!(total_samples > 0);
        let rms = (energy / total_samples as f64).sqrt();
        assert!(rms > 1e-4, "Decoded MP3 audio should be non-silent (rms={rms})");
    }

    #[test]
    fn optional_sample_wav_decodes_clean_pcm_frames() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("sample_song")
            .join("Amber Twilight.wav");
        if !path.is_file() {
            return;
        }
        let mut dec = SymphoniaDecoder::open(path.to_str().unwrap())
            .expect("Sample WAV should open");
        assert_eq!(dec.info.sample_rate, 48000);
        assert_eq!(dec.info.channels, 2);
        assert!(dec.info.duration_ms > 100_000);

        let mut buf = Vec::new();
        let mut energy = 0.0f64;
        let mut total_samples = 0usize;
        let mut prev_pos = 0u64;
        for _ in 0..80 {
            if !dec.next_packet(&mut buf).expect("decode WAV packet") {
                break;
            }
            for &s in &buf {
                assert!(s.is_finite());
                energy += (s as f64) * (s as f64);
            }
            total_samples += buf.len();
            let pos = dec.position_ms();
            assert!(pos >= prev_pos);
            prev_pos = pos;
        }
        assert!(total_samples > 0);
        let rms = (energy / total_samples as f64).sqrt();
        assert!(rms > 1e-4, "Decoded WAV audio should be non-silent (rms={rms})");
    }
}
