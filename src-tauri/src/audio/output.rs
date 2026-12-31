use crate::models::AudioDeviceInfo;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use ringbuf::traits::Consumer;
use ringbuf::HeapCons;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Drains all currently queued samples in one bounded `clear()` pass and
/// acknowledges `flush_flag` ONLY AFTER the buffer is empty.
/// Prevents producer/consumer livelock on fast PCM/WAV decoders and keeps
/// stereo frame alignment intact.
#[inline]
pub(crate) fn flush_consumer_if_requested(
    flush_flag: &AtomicBool,
    consumer: &mut HeapCons<f32>,
) -> usize {
    if flush_flag.load(Ordering::Acquire) {
        let cleared = consumer.clear();
        flush_flag.store(false, Ordering::Release);
        cleared
    } else {
        0
    }
}

pub enum ActiveOutput {
    Shared(cpal::Stream),
    #[cfg(windows)]
    WasapiExclusive(crate::audio::wasapi_exclusive::WasapiExclusiveStream),
}

// cpal::Stream is not Send on some platforms; Era only holds & drops it inside the dedicated audio engine thread.
unsafe impl Send for ActiveOutput {}

pub struct OpenedOutput {
    pub stream: ActiveOutput,
    pub mode_label: String,
    pub sample_rate: u32,
    pub bit_depth: u16,
    pub channels: usize,
    pub fallback_reason: Option<String>,
    pub dead_flag: Arc<AtomicBool>,
}

pub fn list_output_devices() -> Vec<AudioDeviceInfo> {
    let host = cpal::default_host();
    let default_name = host
        .default_output_device()
        .and_then(|d| d.name().ok())
        .unwrap_or_default();

    let mut devices = Vec::new();
    if let Ok(iter) = host.output_devices() {
        for dev in iter {
            let name = match dev.name() {
                Ok(n) => n,
                Err(_) => continue,
            };
            let is_default = name == default_name;
            devices.push(AudioDeviceInfo {
                id: name.clone(),
                name,
                is_default,
                supports_exclusive: cfg!(windows),
            });
        }
    }
    devices
}

pub fn open_output_stream(
    device_id: Option<&str>,
    exclusive_requested: bool,
    target_sample_rate: u32,
    target_channels: usize,
    consumer: HeapCons<f32>,
    playing_flag: Arc<AtomicBool>,
    flush_flag: Arc<AtomicBool>,
) -> Result<OpenedOutput, String> {
    #[allow(unused_mut)]
    let mut fallback_reason: Option<String> = None;

    #[cfg(windows)]
    if exclusive_requested {
        match crate::audio::wasapi_exclusive::WasapiExclusiveStream::start(
            device_id,
            target_sample_rate,
            target_channels,
            consumer,
            playing_flag.clone(),
            flush_flag.clone(),
        ) {
            Ok(excl) => {
                let dead_flag = excl.dead_flag.clone();
                return Ok(OpenedOutput {
                    mode_label: "WASAPI Direct".to_string(),
                    sample_rate: excl.actual_sample_rate,
                    bit_depth: excl.actual_bit_depth,
                    channels: target_channels.max(2),
                    fallback_reason: None,
                    dead_flag,
                    stream: ActiveOutput::WasapiExclusive(excl),
                });
            }
            Err(reason) => {
                return Err(format!("EXCL_FALLBACK::{reason}"));
            }
        }
    }

    #[cfg(not(windows))]
    if exclusive_requested {
        let _ = (target_sample_rate, target_channels);
        fallback_reason = Some(
            crate::i18n::tr(
                "Exclusive mode на Linux пока использует PipeWire/ALSA",
                "Exclusive mode on Linux currently uses PipeWire/ALSA",
            )
            .to_string(),
        );
    }
    #[cfg(not(windows))]
    let _ = (target_sample_rate, target_channels);

    let host = cpal::default_host();
    let device = if let Some(wanted) = device_id {
        host.output_devices()
            .ok()
            .and_then(|mut it| it.find(|d| d.name().ok().as_deref() == Some(wanted)))
            .or_else(|| host.default_output_device())
    } else {
        host.default_output_device()
    }
    .ok_or_else(|| {
        crate::i18n::tr("Аудиоустройство вывода не найдено", "No audio output device found")
            .to_string()
    })?;

    let default_cfg = device
        .default_output_config()
        .map_err(|e| format!("Failed to query output config: {e}"))?;
    let sample_rate = default_cfg.sample_rate().0;
    let channels = default_cfg.channels() as usize;
    let sample_format = default_cfg.sample_format();
    let stream_cfg: cpal::StreamConfig = default_cfg.into();

    let mut cons = consumer;
    let play = playing_flag;
    let flush = flush_flag;
    let dead_flag = Arc::new(AtomicBool::new(false));
    let dead_err = dead_flag.clone();

    let stream = match sample_format {
        cpal::SampleFormat::F32 => device.build_output_stream(
            &stream_cfg,
            move |data: &mut [f32], _| {
                flush_consumer_if_requested(&flush, &mut cons);
                if !play.load(Ordering::Relaxed) {
                    data.fill(0.0);
                    return;
                }
                for s in data.iter_mut() {
                    *s = cons.try_pop().unwrap_or(0.0);
                }
            },
            move |e| {
                eprintln!("[Era cpal] Output stream error: {e}");
                dead_err.store(true, Ordering::Release);
            },
            None,
        ),
        cpal::SampleFormat::I16 => device.build_output_stream(
            &stream_cfg,
            move |data: &mut [i16], _| {
                flush_consumer_if_requested(&flush, &mut cons);
                if !play.load(Ordering::Relaxed) {
                    data.fill(0);
                    return;
                }
                for s in data.iter_mut() {
                    let v = cons.try_pop().unwrap_or(0.0).clamp(-1.0, 1.0);
                    *s = (v * i16::MAX as f32) as i16;
                }
            },
            move |e| {
                eprintln!("[Era cpal] Output stream error: {e}");
                dead_err.store(true, Ordering::Release);
            },
            None,
        ),
        cpal::SampleFormat::U16 => device.build_output_stream(
            &stream_cfg,
            move |data: &mut [u16], _| {
                flush_consumer_if_requested(&flush, &mut cons);
                if !play.load(Ordering::Relaxed) {
                    data.fill(u16::MAX / 2);
                    return;
                }
                for s in data.iter_mut() {
                    let v = cons.try_pop().unwrap_or(0.0).clamp(-1.0, 1.0);
                    *s = ((v * 0.5 + 0.5) * u16::MAX as f32) as u16;
                }
            },
            move |e| {
                eprintln!("[Era cpal] Output stream error: {e}");
                dead_err.store(true, Ordering::Release);
            },
            None,
        ),
        other => return Err(format!("Unsupported output sample format: {other:?}")),
    }
    .map_err(|e| format!("Failed to build output stream: {e}"))?;

    stream
        .play()
        .map_err(|e| format!("Failed to start output stream: {e}"))?;

    let mode_label = if cfg!(windows) {
        "WASAPI Shared".to_string()
    } else {
        "ALSA / PipeWire".to_string()
    };

    let bit_depth = match sample_format {
        cpal::SampleFormat::F32 => 32,
        cpal::SampleFormat::I16 | cpal::SampleFormat::U16 => 16,
        _ => 32,
    };

    Ok(OpenedOutput {
        stream: ActiveOutput::Shared(stream),
        mode_label,
        sample_rate,
        bit_depth,
        channels,
        fallback_reason,
        dead_flag,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ringbuf::traits::{Observer, Producer, Split};
    use ringbuf::HeapRb;
    use std::time::{Duration, Instant};

    #[test]
    fn flush_consumer_is_bounded_and_never_livelocks_under_fast_producer() {
        let rb = HeapRb::<f32>::new(4096);
        let (mut prod, mut cons) = rb.split();
        let prefill = vec![0.25_f32; 4096];
        assert_eq!(prod.push_slice(&prefill), 4096);

        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();
        let handle = std::thread::spawn(move || {
            let chunk = vec![0.5_f32; 2048];
            while !stop_bg.load(Ordering::Relaxed) {
                let _ = prod.push_slice(&chunk);
            }
        });

        let flush_flag = AtomicBool::new(true);
        let start = Instant::now();
        let cleared = flush_consumer_if_requested(&flush_flag, &mut cons);
        let elapsed = start.elapsed();

        stop.store(true, Ordering::Relaxed);
        handle.join().unwrap();

        assert!(cleared <= 4096, "Flush cleared more than capacity: {cleared}");
        assert!(!flush_flag.load(Ordering::Acquire));
        assert!(elapsed < Duration::from_secs(1), "Flush took too long: {elapsed:?}");
    }

    #[test]
    fn flush_protocol_clears_buffer_before_acknowledging() {
        let rb = HeapRb::<f32>::new(1024);
        let (mut prod, mut cons) = rb.split();
        let old_data = vec![0.1_f32; 256];
        assert_eq!(prod.push_slice(&old_data), 256);

        let flush_flag = AtomicBool::new(true);
        let cleared = flush_consumer_if_requested(&flush_flag, &mut cons);
        assert_eq!(cleared, 256);
        assert_eq!(cons.occupied_len(), 0);
        assert!(!flush_flag.load(Ordering::Acquire));

        let stereo: Vec<f32> = (0..8).flat_map(|_| [1.0_f32, -1.0_f32]).collect();
        assert_eq!(prod.push_slice(&stereo), 16);
        assert_eq!(cons.occupied_len(), 16);
        assert_eq!(cons.try_pop(), Some(1.0));
        assert_eq!(cons.try_pop(), Some(-1.0));
    }
}
