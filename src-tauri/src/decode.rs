//! The one bounded image decoder, shared by import (to confirm a file really opens) and previews.
//! Only JPEG and PNG are decoded, recognised by their content rather than their file name.

use image::{DynamicImage, ImageFormat, ImageReader, Limits};
use std::io::Cursor;

/// Refuse images wider or taller than this before decoding (a 30,000 px edge is far beyond any
/// camera), and cap the decoder's working memory.
const MAX_EDGE: u32 = 30_000;
const MAX_DECODE_BYTES: u64 = 768 * 1024 * 1024;

#[derive(Debug, PartialEq)]
pub enum DecodeError {
    /// Not JPEG or PNG content, whatever the file is called.
    Unsupported,
    TooLarge,
    /// JPEG or PNG content that is truncated or damaged.
    Corrupt,
}

/// True when a JPEG's marker structure reaches its end-of-image marker. The decoder fills in
/// missing pixels of a cut-off file instead of failing, so completeness is checked separately,
/// by walking the segments and the scan data (no pixel decoding). Other formats pass.
pub fn jpeg_is_complete(bytes: &[u8]) -> bool {
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return true;
    }
    let n = bytes.len();
    let mut pos = 2;
    loop {
        // Next marker: 0xFF (optionally repeated as fill) then a code byte.
        if pos + 1 >= n || bytes[pos] != 0xFF {
            return false;
        }
        while pos + 1 < n && bytes[pos + 1] == 0xFF {
            pos += 1;
        }
        if pos + 1 >= n {
            return false;
        }
        let code = bytes[pos + 1];
        pos += 2;
        match code {
            0xD9 => return true,
            0x01 | 0xD0..=0xD8 => continue,
            _ => {}
        }
        if pos + 2 > n {
            return false;
        }
        let len = usize::from(u16::from_be_bytes([bytes[pos], bytes[pos + 1]]));
        if len < 2 || pos + len > n {
            return false;
        }
        pos += len;
        if code == 0xDA {
            // Entropy-coded data runs to the next real marker (not a stuffed 0xFF00 or restart).
            loop {
                match bytes[pos..].iter().position(|&b| b == 0xFF) {
                    None => return false,
                    Some(i) => {
                        pos += i;
                        match bytes.get(pos + 1) {
                            None => return false,
                            Some(0x00 | 0xD0..=0xD7) => pos += 2,
                            Some(_) => break,
                        }
                    }
                }
            }
        }
    }
}

pub fn decode(bytes: &[u8]) -> Result<DynamicImage, DecodeError> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| DecodeError::Unsupported)?;
    if !matches!(reader.format(), Some(ImageFormat::Jpeg | ImageFormat::Png)) {
        return Err(DecodeError::Unsupported);
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    reader.limits(limits);
    if !jpeg_is_complete(bytes) {
        return Err(DecodeError::Corrupt);
    }
    reader.decode().map_err(|e| match e {
        image::ImageError::Limits(_) => DecodeError::TooLarge,
        _ => DecodeError::Corrupt,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbImage;

    fn encoded(format: ImageFormat) -> Vec<u8> {
        let mut out = Vec::new();
        DynamicImage::ImageRgb8(RgbImage::new(40, 30))
            .write_to(&mut Cursor::new(&mut out), format)
            .unwrap();
        out
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &byte in data {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
            }
        }
        !crc
    }

    #[test]
    fn decodes_jpeg_and_png_by_content() {
        for format in [ImageFormat::Jpeg, ImageFormat::Png] {
            let img = decode(&encoded(format)).unwrap();
            assert_eq!((img.width(), img.height()), (40, 30), "{format:?}");
        }
    }

    #[test]
    fn refuses_other_formats_damage_and_huge_headers() {
        assert_eq!(
            decode(b"not an image").unwrap_err(),
            DecodeError::Unsupported
        );
        // A GIF header: dimensions are readable, but it is not a supported format.
        assert_eq!(
            decode(b"GIF89a\x28\x00\x1e\x00\x00\x00\x00;").unwrap_err(),
            DecodeError::Unsupported
        );
        let jpeg = encoded(ImageFormat::Jpeg);
        assert_eq!(
            decode(&jpeg[..jpeg.len() / 2]).unwrap_err(),
            DecodeError::Corrupt
        );
        let png = encoded(ImageFormat::Png);
        assert_eq!(
            decode(&png[..png.len() - 20]).unwrap_err(),
            DecodeError::Corrupt
        );
        // A PNG header, with a correct checksum, claiming 40,000 x 40,000 pixels.
        let mut huge = png.clone();
        huge[16..20].copy_from_slice(&40_000u32.to_be_bytes());
        huge[20..24].copy_from_slice(&40_000u32.to_be_bytes());
        let crc = crc32(&huge[12..29]);
        huge[29..33].copy_from_slice(&crc.to_be_bytes());
        assert_eq!(decode(&huge).unwrap_err(), DecodeError::TooLarge);
    }

    #[test]
    fn a_jpeg_cut_anywhere_is_corrupt_but_trailing_bytes_after_the_end_are_fine() {
        let jpg = encoded(ImageFormat::Jpeg);
        assert!(jpeg_is_complete(&jpg));
        assert!(decode(&jpg).is_ok());
        for cut in [
            4,
            jpg.len() / 2,
            jpg.len() - 3,
            jpg.len() - 2,
            jpg.len() - 1,
        ] {
            assert!(!jpeg_is_complete(&jpg[..cut]), "cut {cut}");
            assert_eq!(decode(&jpg[..cut]), Err(DecodeError::Corrupt), "cut {cut}");
        }
        let mut padded = jpg.clone();
        padded.extend_from_slice(&[0; 64]);
        assert!(decode(&padded).is_ok());
    }
}
