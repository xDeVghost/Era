#![cfg(windows)]

use ringbuf::traits::Consumer;
use ringbuf::HeapCons;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use wasapi::{
    get_default_device, initialize_mta, DeviceCollection, Direction, SampleType, ShareMode,
    WaveFormat,
};

pub struct WasapiExclusiveStream {
    stop_flag: Arc<AtomicBool>,
    pub dead_flag: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
    pub actual_sample_rate: u32,
    pub actual_bit_depth: u16,
    pub device_name: String,
}

impl WasapiExclusiveStream {
    pub fn start(
        device_id: Option<&str>,
        target_sample_rate: u32,
        target_channels: usize,
        mut consumer: HeapCons<f32>,
        playing_flag: Arc<AtomicBool>,
        flush_flag: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        let device_id_owned = device_id.map(|s| s.to_string());
        let (init_tx, init_rx) = std::sync::mpsc::channel::<Result<(u32, u16, String), String>>();
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_thread = stop_flag.clone();
        let dead_flag = Arc::new(AtomicBool::new(false));
        let dead_flag_thread = dead_flag.clone();

        let handle = thread::Builder::new()
            .name("era-wasapi-exclusive".to_string())
            .spawn(move || {
                let _ = initialize_mta();
                let setup = (|| -> Result<(_, _, _, _, WaveFormat, u16, String), String> {
                    let device = if let Some(ref wanted) = device_id_owned {
                        DeviceCollection::new(&Direction::Render)
                            .ok()
                            .and_then(|col| {
                                let count = col.get_nbr_devices().ok()?;
                                (0..count).find_map(|i| {
                                    let d = col.get_device_at_index(i).ok()?;
                                    let name = d.get_friendlyname().ok()?;
                                    if name == *wanted {
                                        Some(d)
                                    } else {
                                        None
                                    }
                                })
                            })
                            .or_else(|| get_default_device(&Direction::Render).ok())
                            .ok_or_else(|| "No default render device".to_string())?
                    } else {
                        get_default_device(&Direction::Render)
                            .map_err(|e| format!("No default render device: {e}"))?
                    };

                    let dev_name = device
                        .get_friendlyname()
                        .unwrap_or_else(|_| "Default DAC".to_string());
                    let mut audio_client = device
                        .get_iaudioclient()
                        .map_err(|e| format!("get_iaudioclient failed: {e}"))?;

                    let channels = target_channels.max(2);
                    // Probe native bit-perfect formats:
                    // 24-in-32 -> 24 packed -> 32 int -> 32 float -> 16 int (USB Audio CODECs)
                    let candidates = [
                        (32usize, 24usize, SampleType::Int, 24u16),
                        (24usize, 24usize, SampleType::Int, 24u16),
                        (32usize, 32usize, SampleType::Int, 32u16),
                        (32usize, 32usize, SampleType::Float, 32u16),
                        (16usize, 16usize, SampleType::Int, 16u16),
                    ];

                    let mut chosen: Option<(WaveFormat, u16)> = None;
                    for (store_bits, valid_bits, stype, label_bits) in candidates {
                        let wf = WaveFormat::new(
                            store_bits,
                            valid_bits,
                            &stype,
                            target_sample_rate as usize,
                            channels,
                            None,
                        );
                        if let Ok(matched) = audio_client.is_supported_exclusive_with_quirks(&wf) {
                            chosen = Some((matched, label_bits));
                            break;
                        }
                    }

                    let (wf, label_bits) = chosen.ok_or_else(|| {
                        if crate::i18n::is_english() {
                            format!(
                                "Device does not support Exclusive {target_sample_rate} Hz directly"
                            )
                        } else {
                            format!(
                                "Устройство не поддерживает Exclusive {target_sample_rate} Hz напрямую"
                            )
                        }
                    })?;

                    let (def_time, min_time) = audio_client
                        .get_periods()
                        .map_err(|e| format!("get_periods failed: {e}"))?;

                    let aligned_time = audio_client
                        .calculate_aligned_period_near(def_time, Some(128), &wf)
                        .unwrap_or(def_time);

                    // IMPORTANT: `convert` MUST be `false` in Exclusive mode!
                    let mut init_res = audio_client.initialize_client(
                        &wf,
                        aligned_time,
                        &Direction::Render,
                        &ShareMode::Exclusive,
                        false,
                    );
                    if init_res.is_err() && def_time != aligned_time {
                        if let Ok(mut retry_client) = device.get_iaudioclient() {
                            init_res = retry_client
                                .initialize_client(
                                    &wf,
                                    def_time,
                                    &Direction::Render,
                                    &ShareMode::Exclusive,
                                    false,
                                )
                                .map(|_| {
                                    audio_client = retry_client;
                                });
                        }
                    }
                    if init_res.is_err() && min_time > 0 && min_time != aligned_time && min_time != def_time {
                        // Some USB DACs require a fresh IAudioClient on retry with min_time
                        if let Ok(mut retry_client) = device.get_iaudioclient() {
                            init_res = retry_client
                                .initialize_client(
                                    &wf,
                                    min_time,
                                    &Direction::Render,
                                    &ShareMode::Exclusive,
                                    false,
                                )
                                .map(|_| {
                                    audio_client = retry_client;
                                });
                        }
                    }

                    init_res.map_err(|e| {
                        if crate::i18n::is_english() {
                            format!(
                                "Exclusive mode unavailable (device may be in use by another app): {e}"
                            )
                        } else {
                            format!(
                                "Exclusive недоступен (возможно, устройство занято другим приложением): {e}"
                            )
                        }
                    })?;

                    let h_event = audio_client
                        .set_get_eventhandle()
                        .map_err(|e| format!("set_get_eventhandle failed: {e}"))?;
                    let render_client = audio_client
                        .get_audiorenderclient()
                        .map_err(|e| format!("get_audiorenderclient failed: {e}"))?;
                    let buf_frames = audio_client
                        .get_bufferframecount()
                        .map_err(|e| format!("get_bufferframecount failed: {e}"))?;

                    // Pre-fill one silence buffer before starting for glitch-free start
                    let n_ch = wf.get_nchannels() as usize;
                    let bps = (wf.get_blockalign() as usize) / n_ch.max(1);
                    let silence = vec![0u8; buf_frames as usize * n_ch * bps];
                    let _ = render_client.write_to_device(buf_frames as usize, &silence, None);

                    audio_client
                        .start_stream()
                        .map_err(|e| format!("start_stream failed: {e}"))?;

                    Ok((
                        audio_client,
                        render_client,
                        h_event,
                        buf_frames,
                        wf,
                        label_bits,
                        dev_name,
                    ))
                })();

                let (audio_client, render_client, h_event, buf_frames, wf, _label_bits, dev_name) =
                    match setup {
                        Ok(s) => {
                            let _ = init_tx.send(Ok((target_sample_rate, s.5, s.6.clone())));
                            s
                        }
                        Err(e) => {
                            let _ = init_tx.send(Err(e));
                            return;
                        }
                    };

                let n_channels = wf.get_nchannels() as usize;
                let bytes_per_sample = (wf.get_blockalign() as usize) / n_channels.max(1);
                let is_float = wf
                    .get_subformat()
                    .map(|s| s == SampleType::Float)
                    .unwrap_or(false);
                // Pre-allocated scratch buffer — ZERO heap allocations inside audio loop
                let mut byte_buf = vec![0u8; buf_frames as usize * n_channels * bytes_per_sample];
                let mut consecutive_errors: u32 = 0;
                let mut consecutive_timeouts: u32 = 0;

                while !stop_thread.load(Ordering::Relaxed) {
                    if h_event.wait_for_event(250).is_err() {
                        if playing_flag.load(Ordering::Relaxed) {
                            consecutive_timeouts += 1;
                            if consecutive_timeouts >= 12 {
                                eprintln!(
                                    "[Era WASAPI] event wait timed out {consecutive_timeouts} times while playing; marking stream dead"
                                );
                                dead_flag_thread.store(true, Ordering::Release);
                                break;
                            }
                        } else {
                            consecutive_timeouts = 0;
                        }
                        continue;
                    }
                    consecutive_timeouts = 0;
                    if stop_thread.load(Ordering::Relaxed) {
                        break;
                    }

                    crate::audio::output::flush_consumer_if_requested(&flush_flag, &mut consumer);

                    let needed_frames = buf_frames as usize;
                    let needed_samples = needed_frames * n_channels;
                    let needed_bytes = needed_samples * bytes_per_sample;
                    if byte_buf.len() < needed_bytes {
                        continue;
                    }

                    let dst = &mut byte_buf[..needed_bytes];
                    if !playing_flag.load(Ordering::Relaxed) {
                        dst.fill(0);
                    } else if is_float && bytes_per_sample == 4 {
                        for i in 0..needed_samples {
                            let s = consumer.try_pop().unwrap_or(0.0).clamp(-1.0, 1.0);
                            let b = s.to_le_bytes();
                            dst[i * 4..i * 4 + 4].copy_from_slice(&b);
                        }
                    } else if !is_float && bytes_per_sample == 4 {
                        for i in 0..needed_samples {
                            let s = consumer.try_pop().unwrap_or(0.0).clamp(-1.0, 1.0);
                            let v = (s as f64 * 2_147_483_647.0) as i32;
                            let b = v.to_le_bytes();
                            dst[i * 4..i * 4 + 4].copy_from_slice(&b);
                        }
                    } else if !is_float && bytes_per_sample == 3 {
                        for i in 0..needed_samples {
                            let s = consumer.try_pop().unwrap_or(0.0).clamp(-1.0, 1.0);
                            let v = (s as f64 * 8_388_607.0).round() as i32;
                            let b = v.to_le_bytes();
                            dst[i * 3] = b[0];
                            dst[i * 3 + 1] = b[1];
                            dst[i * 3 + 2] = b[2];
                        }
                    } else if !is_float && bytes_per_sample == 2 {
                        for i in 0..needed_samples {
                            let s = consumer.try_pop().unwrap_or(0.0).clamp(-1.0, 1.0);
                            let v = (s * 32_767.0).round() as i16;
                            let b = v.to_le_bytes();
                            dst[i * 2..i * 2 + 2].copy_from_slice(&b);
                        }
                    } else {
                        dst.fill(0);
                    }

                    match render_client.write_to_device(needed_frames, dst, None) {
                        Ok(()) => {
                            consecutive_errors = 0;
                        }
                        Err(e) => {
                            consecutive_errors += 1;
                            eprintln!(
                                "[Era WASAPI] write_to_device error ({consecutive_errors}): {e}"
                            );
                            thread::sleep(std::time::Duration::from_millis(10));
                            if consecutive_errors >= 3 {
                                dead_flag_thread.store(true, Ordering::Release);
                                break;
                            }
                        }
                    }
                }

                let _ = audio_client.stop_stream();
                let _ = dev_name;
            })
            .map_err(|e| format!("Failed to spawn WASAPI thread: {e}"))?;

        match init_rx.recv() {
            Ok(Ok((sr, bits, name))) => Ok(Self {
                stop_flag,
                dead_flag,
                handle: Some(handle),
                actual_sample_rate: sr,
                actual_bit_depth: bits,
                device_name: name,
            }),
            Ok(Err(e)) => {
                let _ = handle.join();
                Err(e)
            }
            Err(_) => {
                let _ = handle.join();
                Err("WASAPI Exclusive thread terminated unexpectedly".to_string())
            }
        }
    }
}

impl Drop for WasapiExclusiveStream {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}
