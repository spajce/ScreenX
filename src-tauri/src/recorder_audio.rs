//! System-audio sidecar for the MP4 recorder.
//!
//! pinray delivers ScreenCaptureKit audio as raw PCM packets. We spool them to
//! a temporary PCM file while recording, write a WAV header once the stream
//! stops, and let FFmpeg mux the result into the already-encoded video without
//! re-encoding the picture.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use pinray::{AudioData, AudioFrame, SampleFormat};

/// Interleaved audio spooled next to the recording.
pub struct AudioSink {
    pcm_path: PathBuf,
    wav_path: PathBuf,
    pcm: BufWriter<File>,
    sample_rate: u32,
    channels: u16,
    bits_per_sample: u16,
    format_tag: u16,
    bytes: u64,
    first_frame_ns: Option<i64>,
    frames_written: u64,
}

/// What the mux step needs to know about the spooled audio.
#[derive(Debug, Clone)]
pub struct AudioTrack {
    pub wav_path: PathBuf,
}

impl AudioSink {
    pub fn create(directory: &Path, stem: &str) -> std::io::Result<Self> {
        std::fs::create_dir_all(directory)?;
        let pcm_path = directory.join(format!("{stem}.pcm"));
        let wav_path = directory.join(format!("{stem}.wav"));
        let pcm = BufWriter::new(File::create(&pcm_path)?);
        Ok(Self {
            pcm_path,
            wav_path,
            pcm,
            sample_rate: 48_000,
            channels: 2,
            bits_per_sample: 16,
            format_tag: 1,
            bytes: 0,
            first_frame_ns: None,
            frames_written: 0,
        })
    }

    /// Append one captured packet. Returns false when the packet format is not
    /// supported (the caller logs once); the recording continues silently.
    pub fn push(&mut self, frame: &AudioFrame) -> bool {
        if frame.sample_rate == 0 || frame.channels == 0 {
            return false;
        }
        let interleaved = match (&frame.sample_format, &frame.data) {
            (SampleFormat::F32, AudioData::Interleaved(bytes)) => {
                self.format_tag = 3;
                self.bits_per_sample = 32;
                bytes.clone()
            }
            (SampleFormat::I16, AudioData::Interleaved(bytes)) => {
                self.format_tag = 1;
                self.bits_per_sample = 16;
                bytes.clone()
            }
            (format, data) => {
                let Some(planar) = planar_bytes(data, *format) else {
                    return false;
                };
                self.format_tag = match format {
                    SampleFormat::F32 => 3,
                    _ => 1,
                };
                self.bits_per_sample = match format {
                    SampleFormat::F32 => 32,
                    SampleFormat::I16 => 16,
                    _ => return false,
                };
                planar
            }
        };
        if interleaved.is_empty() {
            return true;
        }
        self.sample_rate = frame.sample_rate;
        self.channels = frame.channels;
        self.first_frame_ns.get_or_insert(frame.stream_time_ns);

        let bytes_per_frame = u64::from(self.channels) * u64::from(self.bits_per_sample / 8).max(1);
        let sample_frames = interleaved.len() as u64 / bytes_per_frame;

        // A busy video loop can delay audio packets; pad the missing span with
        // silence so the track keeps wall-clock length and stays in sync.
        if let Some(start) = self.first_frame_ns {
            let elapsed_ns = (frame.stream_time_ns - start).max(0) as f64;
            let expected =
                (elapsed_ns / 1_000_000_000.0 * f64::from(self.sample_rate)).round() as u64;
            let missing = expected.saturating_sub(self.frames_written);
            if missing > 1 && missing < u64::from(self.sample_rate) * 5 {
                let silence = vec![0u8; (missing * bytes_per_frame) as usize];
                if self.pcm.write_all(&silence).is_err() {
                    return false;
                }
                self.bytes += silence.len() as u64;
                self.frames_written += missing;
            }
        }

        if self.pcm.write_all(&interleaved).is_err() {
            return false;
        }
        self.bytes += interleaved.len() as u64;
        self.frames_written += sample_frames;
        true
    }

    /// Finish the spool and return a playable WAV. `video_start_ns` lets us pad
    /// or trim the head so the first audible sample lines up with the first
    /// video frame.
    pub fn finish(
        mut self,
        video_start_ns: Option<i64>,
        total: Option<std::time::Duration>,
    ) -> std::io::Result<Option<AudioTrack>> {
        if self.bytes == 0 {
            let _ = std::fs::remove_file(&self.pcm_path);
            return Ok(None);
        }
        self.pcm.flush()?;
        drop(self.pcm);
        tracing::info!(
            bytes = self.bytes,
            sample_rate = self.sample_rate,
            channels = self.channels,
            frames = self.frames_written,
            "system audio spooled"
        );

        let mut data = std::fs::read(&self.pcm_path)?;
        let bytes_per_frame = u64::from(self.channels) * u64::from(self.bits_per_sample / 8).max(1);
        if let (Some(audio_start), Some(video_start)) = (self.first_frame_ns, video_start_ns) {
            let delta_ns = audio_start - video_start;
            let bytes_per_second = bytes_per_frame * u64::from(self.sample_rate);
            if delta_ns > 50_000_000 {
                let silence = (delta_ns as u64 / 1_000_000_000 * bytes_per_second) as usize;
                let frame_aligned = silence - silence % bytes_per_frame as usize;
                data.splice(
                    0..0,
                    std::iter::repeat_n(0u8, frame_aligned.min(48_000 * 16)),
                );
            } else if delta_ns < -50_000_000 {
                let drop = ((-delta_ns) as u64 / 1_000_000_000 * bytes_per_second) as usize;
                let frame_aligned = drop - drop % bytes_per_frame as usize;
                if frame_aligned < data.len() {
                    data.drain(0..frame_aligned);
                }
            }
        }

        // ScreenCaptureKit can stop delivering audio before the recording
        // stops; pad the tail so the WAV still spans the whole clip.
        if let Some(total) = total {
            let bytes_per_frame =
                self.channels as usize * (self.bits_per_sample / 8).max(1) as usize;
            let target =
                (total.as_nanos() as f64 / 1_000_000_000.0 * f64::from(self.sample_rate)) as usize;
            let current = data.len() / bytes_per_frame.max(1);
            if target > current + 1 {
                data.resize(target * bytes_per_frame, 0);
            }
        }

        let data_len = data.len() as u32;
        let block_align = bytes_per_frame as u16;
        let byte_rate = self.sample_rate * u32::from(block_align);
        let mut wav = BufWriter::new(File::create(&self.wav_path)?);
        wav.write_all(b"RIFF")?;
        wav.write_all(&(36 + data_len).to_le_bytes())?;
        wav.write_all(b"WAVEfmt ")?;
        wav.write_all(&16u32.to_le_bytes())?;
        wav.write_all(&self.format_tag.to_le_bytes())?;
        wav.write_all(&self.channels.to_le_bytes())?;
        wav.write_all(&self.sample_rate.to_le_bytes())?;
        wav.write_all(&byte_rate.to_le_bytes())?;
        wav.write_all(&block_align.to_le_bytes())?;
        wav.write_all(&self.bits_per_sample.to_le_bytes())?;
        wav.write_all(b"data")?;
        wav.write_all(&data_len.to_le_bytes())?;
        wav.write_all(&data)?;
        wav.flush()?;
        drop(wav);

        let _ = std::fs::remove_file(&self.pcm_path);
        Ok(Some(AudioTrack {
            wav_path: self.wav_path,
        }))
    }
}

fn planar_bytes(data: &AudioData, format: SampleFormat) -> Option<Vec<u8>> {
    let AudioData::Planar(planes) = data else {
        return None;
    };
    if planes.len() < 2 {
        return planes.first().cloned();
    }
    let sample_bytes = match format {
        SampleFormat::F32 => 4,
        SampleFormat::I16 => 2,
        _ => return None,
    };
    let left = &planes[0];
    let right = &planes[1];
    let frames = left.len() / sample_bytes;
    let mut out = Vec::with_capacity(frames * sample_bytes * 2);
    for index in 0..frames {
        let offset = index * sample_bytes;
        out.extend_from_slice(&left[offset..offset + sample_bytes]);
        out.extend_from_slice(&right[offset..offset + sample_bytes]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planar_audio_is_interleaved() {
        let data = AudioData::Planar(vec![vec![1, 0, 3, 0], vec![2, 0, 4, 0]]);
        let out = planar_bytes(&data, SampleFormat::I16).expect("planar");
        assert_eq!(out, vec![1, 0, 2, 0, 3, 0, 4, 0]);
    }

    #[test]
    fn empty_sink_writes_no_wav() {
        let dir = std::env::temp_dir().join("screenx-audio-test");
        let _ = std::fs::remove_dir_all(&dir);
        let sink = AudioSink::create(&dir, "clip").expect("create sink");
        let track = sink.finish(None, None).expect("finish");
        assert!(track.is_none());
    }
}
