use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Source};

pub const MAX_CONCURRENT_VOICES: usize = 8;

struct DecodedClip {
    channels: u16,
    sample_rate: u32,
    samples: Arc<[f32]>,
}

/// Zero-copy playback source backed by a shared pre-decoded PCM buffer.
struct ClipSource {
    channels: rodio::ChannelCount,
    sample_rate: rodio::SampleRate,
    samples: Arc<[f32]>,
    cursor: usize,
    voices: Arc<AtomicUsize>,
}

impl Iterator for ClipSource {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        let s = self.samples.get(self.cursor).copied()?;
        self.cursor += 1;
        Some(s)
    }
}

impl Source for ClipSource {
    fn current_span_len(&self) -> Option<usize> {
        Some(self.samples.len().saturating_sub(self.cursor))
    }

    fn channels(&self) -> rodio::ChannelCount {
        self.channels
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<std::time::Duration> {
        let ch = u16::from(self.channels) as u64;
        let sr = u32::from(self.sample_rate) as u64;
        if ch == 0 || sr == 0 {
            return None;
        }
        let frames = (self.samples.len() as u64) / ch;
        Some(std::time::Duration::from_secs_f64((frames as f64) / (sr as f64)))
    }
}

impl Drop for ClipSource {
    fn drop(&mut self) {
        self.voices.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Pre-decoded in-memory sound bank backed by rodio's default OS audio mixer.
/// All clips are decoded once on load so playback has zero disk I/O or codec latency.
pub struct SoundBank {
    sink: Option<MixerDeviceSink>,
    clips: HashMap<String, DecodedClip>,
    active_voices: Arc<AtomicUsize>,
}

impl SoundBank {
    pub fn open_default() -> Self {
        let sink = match DeviceSinkBuilder::open_default_sink() {
            Ok(mut s) => {
                // Keep output stream alive without printing drop logs on exit.
                s.log_on_drop(false);
                Some(s)
            }
            Err(err) => {
                eprintln!("[audio] Failed to open default audio device: {err}");
                None
            }
        };
        Self {
            sink,
            clips: HashMap::new(),
            active_voices: Arc::new(AtomicUsize::new(0)),
        }
    }

    pub fn is_ready(&self) -> bool {
        self.sink.is_some()
    }

    pub fn loaded_count(&self) -> usize {
        self.clips.len()
    }

    /// Loads and pre-decodes all `.wav`, `.ogg`, and `.mp3` files from `dir` under `prefix + file_stem`.
    pub fn load_dir(&mut self, dir: &Path, prefix: &str) -> usize {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return 0;
        };
        let mut count = 0usize;
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !matches!(
                ext.to_ascii_lowercase().as_str(),
                "wav" | "ogg" | "mp3" | "flac"
            ) {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let key = format!("{prefix}{stem}");
            if self.load_file(&key, &path).is_ok() {
                count += 1;
            }
        }
        count
    }

    pub fn load_file(&mut self, key: &str, path: &Path) -> Result<(), String> {
        let clip = match decode_with_rodio(path) {
            Ok(c) => c,
            Err(rodio_err) => {
                // Fallback to pure-Rust Ogg Opus decoder (for League bundled `assets/emotes/*.ogg`)
                if path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("ogg") || e.eq_ignore_ascii_case("opus"))
                    .unwrap_or(false)
                {
                    let res = std::panic::catch_unwind(|| decode_ogg_opus(path));
                    match res {
                        Ok(Ok(c)) => c,
                        Ok(Err(op_err)) => {
                            return Err(format!("rodio: {rodio_err} | opus: {op_err}"));
                        }
                        Err(_) => {
                            return Err(format!("rodio: {rodio_err} | opus: decoder panic"));
                        }
                    }
                } else {
                    return Err(rodio_err);
                }
            }
        };
        self.clips.insert(key.to_string(), clip);
        Ok(())
    }

    /// Plays a pre-decoded clip immediately on the OS mixer at `volume` (`0.0..=1.0`).
    pub fn play(&self, key: &str, volume: f32) -> bool {
        let Some(sink) = &self.sink else {
            return false;
        };
        if volume <= 0.001 {
            return false;
        }
        let Some(clip) = self.clips.get(key) else {
            return false;
        };
        // Enforce MAX_CONCURRENT_VOICES cap atomically.
        let prev = self.active_voices.fetch_add(1, Ordering::AcqRel);
        if prev >= MAX_CONCURRENT_VOICES {
            self.active_voices.fetch_sub(1, Ordering::AcqRel);
            return false;
        }

        let src = ClipSource {
            channels: clip.channels.try_into().unwrap(),
            sample_rate: clip.sample_rate.try_into().unwrap(),
            samples: Arc::clone(&clip.samples),
            cursor: 0,
            voices: Arc::clone(&self.active_voices),
        }
        .amplify(volume.clamp(0.0, 1.5));
        sink.mixer().add(src);
        true
    }
}

fn decode_with_rodio(path: &Path) -> Result<DecodedClip, String> {
    let file = File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let decoder =
        Decoder::new(BufReader::new(file)).map_err(|e| format!("decode {}: {e}", path.display()))?;
    let channels: u16 = decoder.channels().into();
    let sample_rate: u32 = decoder.sample_rate().into();
    let samples: Vec<f32> = decoder.collect();
    if samples.is_empty() || channels == 0 || sample_rate == 0 {
        return Err(format!("empty audio clip {}", path.display()));
    }
    Ok(DecodedClip {
        channels,
        sample_rate,
        samples: Arc::from(samples.into_boxed_slice()),
    })
}

/// Pure-Rust RFC 3533 Ogg page demuxer + RFC 8251 `opus-decoder` for `.ogg` Opus emote audio.
fn decode_ogg_opus(path: &Path) -> Result<DecodedClip, String> {
    let data = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let packets = extract_ogg_packets(&data)?;
    if packets.len() < 3 {
        return Err("not enough Ogg Opus packets".into());
    }
    let head = &packets[0];
    if head.len() < 19 || &head[0..8] != b"OpusHead" {
        return Err("missing OpusHead header".into());
    }
    let channels = (head[9] as usize).clamp(1, 2);
    let pre_skip = u16::from_le_bytes([head[10], head[11]]) as usize;

    let mut decoder = opus_decoder::OpusDecoder::new(48_000, channels)
        .map_err(|e| format!("OpusDecoder::new failed: {e:?}"))?;
    let mut pcm_i16 = vec![0i16; 5760 * channels];
    let mut out_f32: Vec<f32> = Vec::new();

    // Packet 0 = OpusHead, Packet 1 = OpusTags, Packet 2.. = audio frames
    for pkt in &packets[2..] {
        if pkt.is_empty() {
            continue;
        }
        if let Ok(n_per_ch) = decoder.decode(pkt, &mut pcm_i16, false) {
            let total = n_per_ch * channels;
            out_f32.reserve(total);
            for &s in &pcm_i16[..total] {
                out_f32.push(s as f32 / 32768.0);
            }
        }
    }

    let skip_samples = (pre_skip * channels).min(out_f32.len());
    if skip_samples > 0 {
        out_f32.drain(..skip_samples);
    }
    if out_f32.is_empty() {
        return Err("decoded zero Opus samples".into());
    }

    Ok(DecodedClip {
        channels: channels as u16,
        sample_rate: 48_000,
        samples: Arc::from(out_f32.into_boxed_slice()),
    })
}

fn extract_ogg_packets(data: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    let mut packets: Vec<Vec<u8>> = Vec::new();
    let mut cur: Vec<u8> = Vec::new();
    let mut pos = 0usize;

    while pos + 27 <= data.len() {
        if &data[pos..pos + 4] != b"OggS" {
            if let Some(rel) = data[pos + 1..].windows(4).position(|w| w == b"OggS") {
                pos += 1 + rel;
                continue;
            } else {
                break;
            }
        }
        let seg_count = data[pos + 26] as usize;
        let seg_table_start = pos + 27;
        let seg_table_end = seg_table_start + seg_count;
        if seg_table_end > data.len() {
            break;
        }
        let seg_table = &data[seg_table_start..seg_table_end];
        let mut body_pos = seg_table_end;

        for &seg_len in seg_table {
            let len = seg_len as usize;
            if body_pos + len > data.len() {
                return Ok(packets);
            }
            cur.extend_from_slice(&data[body_pos..body_pos + len]);
            body_pos += len;
            if seg_len < 255 {
                packets.push(std::mem::take(&mut cur));
            }
        }
        pos = body_pos;
    }

    if !cur.is_empty() {
        packets.push(cur);
    }
    Ok(packets)
}
