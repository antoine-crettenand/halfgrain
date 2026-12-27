use super::Result;
use image::ImageDecoder;
use image::codecs::pnm::{ArbitraryTuplType, PnmDecoder, PnmHeader, SampleEncoding};
use std::io::{BufRead, Cursor, Read, Seek, SeekFrom};

const MAX_HEADER_BYTES: u64 = 1 << 20;

// Normalise only the header. Projects retain the original bytes and the
// decoder streams the raster directly from the file or embedded source.
pub(super) fn decoder(mut input: impl BufRead + Seek) -> Result<impl ImageDecoder> {
    let prefix: &[u8] = if input.fill_buf()?.starts_with(b"P7\r\n") {
        input.consume(4);
        b"P7\n"
    } else {
        b""
    };
    let parsed = PnmDecoder::new(prefix.chain((&mut input).take(MAX_HEADER_BYTES)))?;
    let unpacked = parsed.total_bytes();
    let (_, mut header) = parsed.into_inner();
    if let Some(pam) = header.as_arbitrary() {
        // image 0.25 assumes eight-bit samples when TUPLTYPE is omitted.
        if pam.tupltype.is_none() && pam.maxval > 255 {
            let mut pam = pam.clone();
            pam.tupltype = Some(match pam.depth {
                1 => ArbitraryTuplType::Grayscale,
                2 => ArbitraryTuplType::GrayscaleAlpha,
                3 => ArbitraryTuplType::RGB,
                4 => ArbitraryTuplType::RGBAlpha,
                _ => return Err("Unsupported PAM depth".into()),
            });
            header = PnmHeader::from(pam);
        }
    } else if header.subtype().sample_encoding() == SampleEncoding::Binary
        && input.fill_buf()?.first() == Some(&b'\n')
    {
        // P4–P6 consume one separator. Treat CRLF as a single line ending
        // only when the extra byte cannot be the first sample.
        let size = header.as_bitmap().map_or(unpacked, |pbm| {
            u64::from(pbm.width.div_ceil(8)) * u64::from(pbm.height)
        });
        let start = input.stream_position()?;
        let end = input.seek(SeekFrom::End(0))?;
        input.seek(SeekFrom::Start(start - 1))?;
        let mut separator = [0];
        input.read_exact(&mut separator)?;
        if separator[0] == b'\r' && end.checked_sub(start) == Some(size.saturating_add(1)) {
            input.seek_relative(1)?;
        }
    }
    let mut bytes = Vec::new();
    header.write(&mut bytes)?;
    Ok(PnmDecoder::new(Cursor::new(bytes).chain(input))?)
}
