//! Seekable 48 kHz PCM16 RIFF/WAVE files. Ancillary chunks stay local to the input.

use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};

const RATE: u32 = 48_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Format {
    pub channels: u16,
    pub frames: u32,
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, message)
}

fn read<const N: usize>(input: &mut impl Read) -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    input.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn read_channels(input: &mut impl Read, size: u32) -> io::Result<u16> {
    if size != 16 {
        return Err(io::Error::new(
            ErrorKind::Unsupported,
            "expected a 16-byte WAV fmt chunk",
        ));
    }
    let tag = u16::from_le_bytes(read(input)?);
    let channels = u16::from_le_bytes(read(input)?);
    let rate = u32::from_le_bytes(read(input)?);
    let byte_rate = u32::from_le_bytes(read(input)?);
    let alignment = u16::from_le_bytes(read(input)?);
    let bits = u16::from_le_bytes(read(input)?);
    if tag != 1 || !matches!(channels, 1 | 2) || rate != RATE || bits != 16 {
        return Err(io::Error::new(
            ErrorKind::Unsupported,
            "expected mono or stereo 48 kHz PCM16",
        ));
    }
    if alignment != channels * 2 || byte_rate != RATE * u32::from(alignment) {
        return Err(invalid("inconsistent WAV block alignment or byte rate"));
    }
    Ok(channels)
}

/// Validate the entire container, then position the reader at the first sample.
pub(crate) fn read_header(input: &mut (impl Read + Seek)) -> io::Result<Format> {
    let end = input.seek(SeekFrom::End(0))?;
    input.rewind()?;
    if end < 12 || read::<4>(input)? != *b"RIFF" {
        return Err(invalid("missing RIFF header"));
    }
    let riff_size = u32::from_le_bytes(read(input)?);
    if end != 8 + u64::from(riff_size) || read::<4>(input)? != *b"WAVE" {
        return Err(invalid("invalid RIFF size or WAVE signature"));
    }

    // RIFF sizes are u32. Use u64 for offsets including header and odd-byte padding.
    let mut position = 12;
    let mut channels = None;
    let mut data = None;
    while position < end {
        if end - position < 8 {
            return Err(invalid("truncated WAV chunk header"));
        }
        let id = read::<4>(input)?;
        let size = u32::from_le_bytes(read(input)?);
        let payload = position + 8;
        position = payload + u64::from(size) + u64::from(size % 2);
        if position > end {
            return Err(invalid("truncated WAV chunk or missing padding"));
        }
        if &id == b"fmt " {
            if channels.is_some() {
                return Err(invalid("duplicate WAV fmt chunk"));
            }
            channels = Some(read_channels(input, size)?);
            continue;
        }
        if &id == b"data" {
            let channels = channels.ok_or_else(|| invalid("expected WAV fmt before data"))?;
            if data.is_some() {
                return Err(invalid("duplicate WAV data chunk"));
            }
            let frame_bytes = u32::from(channels) * 2;
            if size == 0 || !size.is_multiple_of(frame_bytes) {
                return Err(invalid("expected nonempty WAV data with whole frames"));
            }
            data = Some((
                payload,
                Format {
                    channels,
                    frames: size / frame_bytes,
                },
            ));
        }
        input.seek(SeekFrom::Start(position))?;
    }
    let (offset, format) = data.ok_or_else(|| invalid("missing WAV data chunk"))?;
    input.seek(SeekFrom::Start(offset))?;
    Ok(format)
}

/// Write a canonical header for exactly `frames * channels` little-endian i16 samples.
pub(crate) fn write_header(output: &mut impl Write, format: Format) -> io::Result<()> {
    if !matches!(format.channels, 1 | 2) || format.frames == 0 {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "invalid WAV output format",
        ));
    }
    let alignment = format.channels * 2;
    let byte_rate = RATE * u32::from(alignment);
    let riff_size = format
        .frames
        .checked_mul(u32::from(alignment))
        .and_then(|size| size.checked_add(36))
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "output exceeds RIFF size limit"))?;

    output.write_all(b"RIFF")?;
    output.write_all(&riff_size.to_le_bytes())?;
    output.write_all(b"WAVEfmt ")?;
    output.write_all(&16_u32.to_le_bytes())?;
    output.write_all(&1_u16.to_le_bytes())?;
    output.write_all(&format.channels.to_le_bytes())?;
    output.write_all(&RATE.to_le_bytes())?;
    output.write_all(&byte_rate.to_le_bytes())?;
    output.write_all(&alignment.to_le_bytes())?;
    output.write_all(&16_u16.to_le_bytes())?;
    output.write_all(b"data")?;
    output.write_all(&(riff_size - 36).to_le_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    // Independent stereo fixture, one frame with both signed endpoints.
    const FMT: &[u8] = b"fmt \x10\0\0\0\x01\0\x02\0\x80\xbb\0\0\0\xee\x02\0\x04\0\x10\0";
    const DATA: &[u8] = b"data\x04\0\0\0\0\x80\xff\x7f";
    const ODD: &[u8] = b"JUNK\x03\0\0\0abc\0";

    fn riff(chunks: &[&[u8]]) -> Vec<u8> {
        let mut bytes = b"RIFF\0\0\0\0WAVE".to_vec();
        for chunk in chunks {
            bytes.extend_from_slice(chunk);
        }
        let size = (bytes.len() - 8) as u32;
        bytes[4..8].copy_from_slice(&size.to_le_bytes());
        bytes
    }

    fn reject(bytes: &[u8], kind: ErrorKind) {
        assert_eq!(
            read_header(&mut Cursor::new(bytes)).unwrap_err().kind(),
            kind
        );
    }

    #[test]
    fn reader_rewinds_skips_metadata_and_returns_to_pcm() {
        let mut input = Cursor::new(riff(&[ODD, FMT, b"JUNK\0\0\0\0", DATA, ODD]));
        input.set_position(9);
        let format = read_header(&mut input).unwrap();
        assert_eq!(
            format,
            Format {
                channels: 2,
                frames: 1
            }
        );
        assert_eq!(read::<4>(&mut input).unwrap(), DATA[8..]);

        let mut header = Vec::new();
        write_header(&mut header, format).unwrap();
        assert_eq!(header, &riff(&[FMT, DATA])[..44]);
    }

    #[test]
    fn every_truncation_and_inconsistent_container_size_fails() {
        let bytes = riff(&[FMT, DATA]);
        for end in 0..bytes.len() {
            reject(&bytes[..end], ErrorKind::InvalidData);
        }
        for offset in [0, 4, 8, 16, 40] {
            let mut broken = bytes.clone();
            broken[offset..offset + 4].fill(0xff);
            reject(&broken, ErrorKind::InvalidData);
        }
        let mut extra = bytes;
        extra.push(0);
        reject(&extra, ErrorKind::InvalidData);
    }

    #[test]
    fn rejects_bad_chunk_layout_even_after_valid_pcm() {
        for bytes in [
            riff(&[]),
            riff(&[FMT]),
            riff(&[DATA, FMT]),
            riff(&[FMT, FMT, DATA]),
            riff(&[FMT, DATA, FMT]),
            riff(&[FMT, DATA, DATA]),
            riff(&[FMT, b"data\0\0\0\0"]),
            riff(&[FMT, b"data\x02\0\0\0\0\0"]),
            riff(&[FMT, b"data\x03\0\0\0abc\0"]),
            riff(&[FMT, DATA, b"JUNK"]),
            riff(&[FMT, DATA, &ODD[..11]]),
            riff(&[FMT, DATA, b"JUNK\xff\xff\xff\xff"]),
        ] {
            reject(&bytes, ErrorKind::InvalidData);
        }
    }

    #[test]
    fn rejects_other_encodings_and_inconsistent_pcm_fields() {
        for (offset, value) in [(20, 3), (20, 0xfe), (22, 0), (22, 3), (24, 0), (34, 24)] {
            let mut bytes = riff(&[FMT, DATA]);
            bytes[offset] = value;
            reject(&bytes, ErrorKind::Unsupported);
        }
        reject(&riff(&[b"fmt \0\0\0\0", DATA]), ErrorKind::Unsupported);
        for offset in [29, 32] {
            let mut bytes = riff(&[FMT, DATA]);
            bytes[offset] = 0;
            reject(&bytes, ErrorKind::InvalidData);
        }
    }

    #[test]
    fn invalid_or_oversized_output_writes_nothing() {
        for (channels, frames) in [(0, 1), (3, 1), (1, 0), (1, u32::MAX / 2), (2, u32::MAX)] {
            let mut output = Vec::new();
            let error = write_header(&mut output, Format { channels, frames }).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::InvalidInput);
            assert!(output.is_empty());
        }
        let mut short = [0; 43];
        let error = write_header(
            &mut &mut short[..],
            Format {
                channels: 1,
                frames: 1,
            },
        )
        .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::WriteZero);
    }
}
