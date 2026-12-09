// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Uploaded pictures (hero pictures and proof photos): size, type and metadata.

use std::time::Duration;

use axum::http::{HeaderMap, StatusCode, header};

use crate::{
    AppState,
    ai::image_type,
    error::{AppError, AppResult},
};

/// Checks an uploaded JPEG or PNG of at most `max` bytes and returns its type and its bytes without
/// metadata (EXIF with the location, XMP, comments, text chunks).
pub fn picture(
    state: &AppState,
    user_id: &str,
    headers: &HeaderMap,
    body: &[u8],
    max: usize,
) -> AppResult<(&'static str, Vec<u8>)> {
    state
        .limiter
        .check(&format!("upload:{user_id}"), 30, Duration::from_secs(3600))?;
    if body.len() > max {
        return Err(AppError::new(StatusCode::PAYLOAD_TOO_LARGE, "too_large"));
    }
    let declared = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let invalid = || AppError::invalid("image", "not_jpeg_or_png");
    let kind = image_type(body)
        .filter(|k| *k != "image/webp" && declared.starts_with(k))
        .ok_or_else(invalid)?;
    let clean = match kind {
        "image/jpeg" => strip_jpeg(body),
        _ => strip_png(body),
    };
    Ok((kind, clean.ok_or_else(invalid)?))
}

/// Drops APP1 (EXIF, XMP), APP13 (IPTC) and comment segments; the image data after the scan start
/// is copied as it is. Note: the EXIF orientation goes too (the app sends pictures upright).
fn strip_jpeg(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = bytes.get(..2)?.to_vec();
    let mut at = 2;
    loop {
        if *bytes.get(at)? != 0xFF {
            return None;
        }
        let marker = *bytes.get(at + 1)?;
        match marker {
            // Fill byte before a marker.
            0xFF => at += 1,
            // Markers without a length.
            0x01 | 0xD0..=0xD7 => {
                out.extend_from_slice(&bytes[at..at + 2]);
                at += 2;
            }
            // Start of scan: the rest is image data.
            0xDA => {
                out.extend_from_slice(&bytes[at..]);
                return Some(out);
            }
            _ => {
                let len = usize::from(u16::from_be_bytes([
                    *bytes.get(at + 2)?,
                    *bytes.get(at + 3)?,
                ]));
                let end = at + 2 + len;
                let segment = bytes.get(at..end)?;
                if !matches!(marker, 0xE1 | 0xED | 0xFE) {
                    out.extend_from_slice(segment);
                }
                at = end;
            }
        }
    }
}

/// Drops text, time and EXIF chunks of a PNG.
fn strip_png(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = bytes.get(..8)?.to_vec();
    let mut at = 8;
    while at < bytes.len() {
        let len =
            usize::try_from(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?)).ok()?;
        let end = at.checked_add(12)?.checked_add(len)?;
        let chunk = bytes.get(at..end)?;
        if !matches!(
            &chunk[4..8],
            b"tEXt" | b"zTXt" | b"iTXt" | b"eXIf" | b"tIME"
        ) {
            out.extend_from_slice(chunk);
        }
        at = end;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segment(marker: u8, payload: &[u8]) -> Vec<u8> {
        let len = u16::try_from(payload.len() + 2).unwrap().to_be_bytes();
        [&[0xFF, marker], &len[..], payload].concat()
    }

    fn chunk(kind: &[u8], data: &[u8]) -> Vec<u8> {
        let len = u32::try_from(data.len()).unwrap().to_be_bytes();
        [&len[..], kind, data, &[0, 0, 0, 0]].concat()
    }

    #[test]
    fn jpeg_loses_exif_and_comments_but_keeps_the_image() {
        let jfif = segment(0xE0, b"JFIF\0");
        let exif = segment(0xE1, b"Exif\0\0GPS 52.5N 13.4E");
        let comment = segment(0xFE, b"taken at home");
        let table = segment(0xDB, &[0; 65]);
        let scan = [&[0xFF, 0xDA, 0, 2][..], b"pixels", &[0xFF, 0xD9]].concat();
        let input = [&[0xFF, 0xD8][..], &jfif, &exif, &comment, &table, &scan].concat();
        let out = strip_jpeg(&input).unwrap();
        assert_eq!(out, [&[0xFF, 0xD8][..], &jfif, &table, &scan].concat());
        assert!(
            strip_jpeg(&input[..20]).is_none(),
            "cut off before the scan"
        );
    }

    #[test]
    fn png_loses_text_and_exif_chunks() {
        let ihdr = chunk(b"IHDR", &[0; 13]);
        let text = chunk(b"tEXt", b"Location\0Berlin");
        let exif = chunk(b"eXIf", b"MM\0*");
        let idat = chunk(b"IDAT", b"pixels");
        let iend = chunk(b"IEND", b"");
        let signature = b"\x89PNG\r\n\x1a\n";
        let input = [&signature[..], &ihdr, &text, &exif, &idat, &iend].concat();
        let out = strip_png(&input).unwrap();
        assert_eq!(out, [&signature[..], &ihdr, &idat, &iend].concat());
        assert!(strip_png(&input[..input.len() - 3]).is_none());
    }
}
