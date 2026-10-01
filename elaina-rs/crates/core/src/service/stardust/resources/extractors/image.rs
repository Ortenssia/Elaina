use super::{invalid, limit};
use crate::domain::stardust::resources::{
    ExtractedResource, ImageMetadata, MAX_IMAGE_BYTES, ResourceKind,
};
use crate::{AppError, Result};
use ::image::{ImageDecoder, ImageFormat, ImageReader, Limits};
use std::io::Cursor;

pub(super) fn extract(bytes: &[u8]) -> Result<ExtractedResource> {
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(limit("image exceeds 8 MiB"));
    }
    let format = ::image::guess_format(bytes).map_err(invalid)?;
    let mime_type = match format {
        ImageFormat::Png => "image/png",
        ImageFormat::Jpeg => "image/jpeg",
        ImageFormat::WebP => "image/webp",
        _ => {
            return Err(AppError::Unsupported(
                "resource_format_unsupported: only PNG, JPEG and WebP images are supported".into(),
            ));
        }
    };
    reject_animation(bytes, format)?;
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let decoder = reader.into_decoder().map_err(invalid)?;
    let (width, height) = decoder.dimensions();
    let decoded_bytes = decoder.total_bytes();
    // max_alloc is a decoder best-effort limit; these checks bound our own pixel allocation.
    if width == 0
        || height == 0
        || width > 8192
        || height > 8192
        || u64::from(width) * u64::from(height) > 16 * 1024 * 1024
        || decoded_bytes > 64 * 1024 * 1024
    {
        return Err(limit("image dimensions/pixels exceed decoding limits"));
    }
    let mut pixels = vec![0; decoded_bytes as usize];
    decoder.read_image(&mut pixels).map_err(invalid)?;
    Ok(ExtractedResource {
        kind: ResourceKind::Image,
        mime_type: mime_type.into(),
        text: String::new(),
        pages: vec![],
        image: Some(ImageMetadata { width, height }),
    })
}

fn reject_animation(bytes: &[u8], format: ImageFormat) -> Result<()> {
    if format == ImageFormat::WebP
        && bytes
            .get(4..8)
            .map(|v| u32::from_le_bytes(v.try_into().unwrap()) as usize + 8)
            != Some(bytes.len())
    {
        return Err(invalid("WebP RIFF size mismatch"));
    }
    let (mut position, padding) = match format {
        ImageFormat::Png => (8, 0),
        ImageFormat::WebP => (12, 1),
        _ => return Ok(()),
    };
    while position < bytes.len() {
        let header = bytes
            .get(position..position + 8)
            .ok_or_else(|| invalid("truncated image chunk"))?;
        let (length, kind) = if format == ImageFormat::Png {
            (
                u32::from_be_bytes(header[..4].try_into().unwrap()) as usize,
                &header[4..8],
            )
        } else {
            (
                u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize,
                &header[..4],
            )
        };
        if kind == b"acTL" || kind == b"ANIM" || kind == b"ANMF" {
            return Err(AppError::Unsupported(
                "resource_image_animation_unsupported: upload a static image".into(),
            ));
        }
        let overhead = if format == ImageFormat::Png { 12 } else { 8 };
        position = position
            .checked_add(overhead)
            .and_then(|p| p.checked_add(length))
            .and_then(|p| p.checked_add(length & padding))
            .ok_or_else(|| invalid("image chunk overflow"))?;
        if position > bytes.len() {
            return Err(invalid("truncated image chunk data"));
        }
        if format == ImageFormat::Png {
            let crc_start = position - 4;
            let expected = u32::from_be_bytes(bytes[crc_start..position].try_into().unwrap());
            if crc32fast::hash(&bytes[crc_start - length - 4..crc_start]) != expected {
                return Err(invalid("PNG chunk CRC mismatch"));
            }
        }
    }
    Ok(())
}
