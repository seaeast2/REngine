//! Stream MP3 frames straight into a PCM file so a small compressed song cannot
//! allocate an unbounded intermediate sample vector.
use crate::Result;
use hound::{SampleFormat, WavSpec, WavWriter};
use nanomp3::{Options, SliceReader};
use std::io::Cursor;

const MAX_WAV_BYTES: usize = 256 * 1024 * 1024;
const PCM_HEADER: usize = 44; // Hound's classic mono/stereo PCM16 header.

pub(super) fn wav(data: &[u8]) -> Result<Vec<u8>> {
    decode(data, MAX_WAV_BYTES)
}

fn decode(data: &[u8], limit: usize) -> Result<Vec<u8>> {
    // Tag-only inputs can pass format detection. Require an actual Layer III frame.
    if nanomp3::frames(data).next().is_none_or(|f| f.layer != 3) {
        return Err("no MPEG Layer III audio frame".into());
    }
    let mut opts = Options::default();
    opts.skip_scan = true;
    let mut reader = SliceReader::<i16>::with_options(data, opts);
    let channels = reader.channels().ok_or("empty MP3 stream")?.num();
    let spec = WavSpec {
        channels: u16::from(channels),
        sample_rate: reader.sample_rate(),
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut output = Vec::with_capacity((64 * 1024).min(limit));
    let mut writer = WavWriter::new(Cursor::new(&mut output), spec)?;
    // A VBR tag can be missing or inaccurate. Bound the actual decoded samples.
    let mut size = PCM_HEADER;
    while let Some(samples) = reader.read_frame()? {
        size += std::mem::size_of_val(samples);
        if size > limit {
            return Err(format!("decoded MP3 exceeds WAV limit of {limit} bytes").into());
        }
        let mut chunk = writer.get_i16_writer(samples.len() as u32);
        for &sample in samples {
            chunk.write_sample(sample);
        }
        chunk.flush()?;
    }
    if size == PCM_HEADER {
        return Err("MP3 yielded no PCM samples".into());
    }
    writer.finalize()?;
    if output.len() != size {
        return Err("unexpected PCM16 WAV length".into());
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    // MPEG-1 Layer III, 128 kb/s, 44.1 kHz, silence encoded with zero spectral data.
    fn silence(mode: u8) -> Vec<u8> {
        let mut frame = [0; 417];
        frame[..4].copy_from_slice(&[0xff, 0xfb, 0x90, mode]);
        frame.repeat(3)
    }

    #[test]
    fn decodes_silent_mono_and_stereo_and_counts_pcm_header() -> Result<()> {
        for (mode, channels) in [(0xc0, 1), (0, 2)] {
            let mp3 = silence(mode);
            let bytes = wav(&mp3)?;
            let mut reader = hound::WavReader::new(Cursor::new(&bytes))?;
            assert_eq!(reader.spec().channels, channels);
            assert_eq!(reader.spec().sample_rate, 44_100);
            assert_eq!(reader.spec().bits_per_sample, 16);
            assert_eq!(reader.spec().sample_format, SampleFormat::Int);
            assert!(reader.duration() > 0);
            assert!(reader.samples::<i16>().all(|s| s.is_ok_and(|v| v == 0)));
            assert_eq!(decode(&mp3, bytes.len())?, bytes);
            assert!(decode(&mp3, bytes.len() - 1).is_err());
        }
        Ok(())
    }

    #[test]
    fn rejects_empty_invalid_and_tag_only_audio() {
        assert!(wav(&[]).is_err());
        assert!(wav(b"not audio").is_err());
        assert!(wav(b"ID3\x04\0\0\0\0\0\0").is_err());
        assert!(wav(&silence(0)[..20]).is_err());
    }
}
