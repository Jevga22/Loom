#[cfg(target_os = "windows")]
use clipboard_win::raw;
use safer_ffi::prelude::*;

const DEVICE_BITMAP: u32 = 2;
const BITMAP: u32 = 8;
const BITMAP_V5: u32 = 17;
const LINK: &str = "UniformResourceLocatorW";
const PICTURES: [&str; 5] = ["PNG", "JFIF", "image/jpeg", "image/tiff", "Portable Document Format"];
const LIMIT: usize = 4 << 20;
const LINK_LIMIT: usize = 128 << 10;
const PICTURE_LIMIT: usize = 64 << 20;
const BITMAP_LIMIT: usize = 128 << 20;
const HEADER: usize = 124;
const FIELDS: usize = 12;

fn limit(format: u32, name: Option<&str>) -> usize {
    match name {
        Some(LINK) => LINK_LIMIT,
        Some(name) if PICTURES.contains(&name) => PICTURE_LIMIT,
        Some(_) => LIMIT,
        None if format == BITMAP || format == BITMAP_V5 => BITMAP_LIMIT,
        None => LIMIT,
    }
}

fn synthesized(formats: &[u32]) -> bool {
    let before = formats
        .iter()
        .position(|format| *format == BITMAP_V5)
        .map_or(&[][..], |index| &formats[..index]);
    before.contains(&BITMAP) && before.contains(&DEVICE_BITMAP)
}

fn field(header: &[u8], offset: usize) -> Option<i64> {
    let bytes = header.get(offset..offset + 4)?;
    Some(i64::from(i32::from_le_bytes(bytes.try_into().ok()?)))
}

fn fits(size: usize, header: &[u8]) -> bool {
    if size < HEADER || header.len() != FIELDS {
        return false;
    }
    let (Some(length), Some(width), Some(height)) = (field(header, 0), field(header, 4), field(header, 8)) else {
        return false;
    };
    let height = height.abs();
    length == HEADER as i64 && width > 0 && height > 0 && width <= BITMAP_LIMIT as i64 / 4 / height
}

fn wire(text: &[u8]) -> Option<Vec<u8>> {
    if text.len() > LIMIT * 2 || text.contains(&0) {
        return None;
    }
    let text = std::str::from_utf8(text).ok()?;
    let mut units = Vec::with_capacity(text.len() + 1);
    let mut returned = false;
    for unit in text.encode_utf16() {
        let feed = unit == u16::from(b'\n');
        if !(feed && returned) {
            if feed || unit == u16::from(b'\r') {
                units.extend([u16::from(b'\r'), u16::from(b'\n')]);
            } else {
                units.push(unit);
            }
        }
        returned = unit == u16::from(b'\r');
    }
    if units.len() >= LIMIT / 2 {
        return None;
    }
    units.push(0);
    Some(units.into_iter().flat_map(u16::to_le_bytes).collect())
}

#[ffi_export]
pub fn loom_clipboard_limit(format: u32, name: Option<char_p::Ref<'_>>) -> usize {
    limit(format, name.as_ref().map(|name| name.to_str()))
}

#[ffi_export]
pub fn loom_clipboard_synthesized(formats: c_slice::Ref<'_, u32>) -> bool {
    synthesized(&formats)
}

#[ffi_export]
pub fn loom_clipboard_fits(size: usize, header: c_slice::Ref<'_, u8>) -> bool {
    fits(size, &header)
}

#[ffi_export]
pub fn loom_clipboard_text_size(text: c_slice::Ref<'_, u8>) -> usize {
    wire(&text).map_or(0, |bytes| bytes.len())
}

#[ffi_export]
pub fn loom_clipboard_text(text: c_slice::Ref<'_, u8>, mut bytes: c_slice::Mut<'_, u8>) -> bool {
    let Some(encoded) = wire(&text).filter(|encoded| encoded.len() == bytes.len()) else {
        return false;
    };
    bytes.copy_from_slice(&encoded);
    true
}

#[cfg(target_os = "windows")]
#[ffi_export]
pub fn loom_clipboard_size(format: u32) -> usize {
    Some(format)
        .filter(|id| raw::is_format_avail(*id))
        .and_then(raw::size)
        .map_or(0, |n| n.get())
}

#[cfg(target_os = "windows")]
#[ffi_export]
pub fn loom_clipboard_read(format: u32, size: usize, mut bytes: c_slice::Mut<'_, u8>) -> bool {
    !bytes.is_empty()
        && bytes.len() <= size
        && loom_clipboard_size(format) == size
        && raw::get(format, &mut bytes).ok() == Some(bytes.len())
}

#[cfg(target_os = "windows")]
#[ffi_export]
pub fn loom_clipboard_write(format: u32, bytes: c_slice::Ref<'_, u8>) -> bool {
    !bytes.is_empty() && raw::set_without_clear(format, &bytes).is_ok()
}

#[cfg(test)]
mod tests {
    use super::{fits, limit, synthesized, wire, BITMAP, BITMAP_LIMIT, BITMAP_V5, DEVICE_BITMAP, LIMIT};

    const TEXT: u32 = 13;
    const FILES: u32 = 15;

    fn encoded(text: &str) -> Vec<u8> {
        text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
    }

    fn header(length: i32, width: i32, height: i32) -> Vec<u8> {
        [length, width, height].into_iter().flat_map(i32::to_le_bytes).collect()
    }

    #[test]
    fn unicode_text_is_encoded_and_nul_is_refused() {
        let value = "Grüße 👩🏾‍💻\nمرحبا 你好";
        assert_eq!(wire(value.as_bytes()), Some(encoded(&value.replace('\n', "\r\n"))));
        assert_eq!(wire("truncate\0here".as_bytes()), None);
        assert_eq!(wire(b""), Some(vec![0, 0]));
        assert_eq!(wire(&[0xff, 0xfe]), None);
    }

    #[test]
    fn unicode_text_normalizes_cr_and_lf() {
        let expected = "A\r\nB\r\nC\r\nD\r\n\r\n🌍\r\n";
        assert_eq!(wire("A\rB\r\nC\nD\r\r\n🌍\r".as_bytes()), Some(encoded(expected)));
        assert_eq!(wire(b"\n\r"), Some(encoded("\r\n\r\n")));
        assert_eq!(wire(b"\r\n\n"), Some(encoded("\r\n\r\n")));
    }

    #[test]
    fn text_is_bounded_before_and_after_it_is_encoded() {
        let most = LIMIT / 2 - 1;
        assert_eq!(wire(&vec![b'a'; most]).map(|bytes| bytes.len()), Some(LIMIT));
        assert_eq!(wire(&vec![b'a'; most + 1]), None);
        assert_eq!(wire(&vec![b'\n'; most / 2]).map(|bytes| bytes.len()), Some(most / 2 * 4 + 2));
        assert_eq!(wire(&vec![b'\n'; most / 2 + 1]), None);
        let wide = "€".repeat(LIMIT * 2 / 3);
        assert_eq!(wide.len(), LIMIT * 2 - 2);
        assert_eq!(wire(wide.as_bytes()), None);
        assert_eq!(wire(&vec![b'a'; LIMIT * 2 + 1]), None);
    }

    #[test]
    fn every_format_has_its_limit() {
        assert_eq!(limit(TEXT, None), 4 << 20);
        assert_eq!(limit(FILES, None), 4 << 20);
        assert_eq!(limit(DEVICE_BITMAP, None), 4 << 20);
        assert_eq!(limit(BITMAP, None), 128 << 20);
        assert_eq!(limit(BITMAP_V5, None), 128 << 20);
        assert_eq!(limit(0, Some("UniformResourceLocatorW")), 128 << 10);
        for name in ["PNG", "JFIF", "image/jpeg", "image/tiff", "Portable Document Format"] {
            assert_eq!(limit(0, Some(name)), 64 << 20, "{name}");
        }
        assert_eq!(limit(0, Some("png")), 4 << 20);
        assert_eq!(limit(BITMAP, Some("HTML Format")), 4 << 20);
        assert_eq!(limit(u32::MAX, None), 4 << 20);
    }

    #[test]
    fn a_bitmap_that_windows_made_is_not_offered() {
        assert!(synthesized(&[DEVICE_BITMAP, BITMAP, BITMAP_V5]));
        assert!(synthesized(&[BITMAP, 0, DEVICE_BITMAP, BITMAP_V5, TEXT]));
        assert!(!synthesized(&[BITMAP_V5, BITMAP, DEVICE_BITMAP]));
        assert!(!synthesized(&[BITMAP, BITMAP_V5, DEVICE_BITMAP]));
        assert!(!synthesized(&[DEVICE_BITMAP, BITMAP]));
        assert!(!synthesized(&[]));
    }

    #[test]
    fn a_bitmap_header_must_describe_what_fits() {
        let pixels = (BITMAP_LIMIT / 4) as i32;
        assert!(fits(124, &header(124, 1, 1)));
        assert!(fits(124, &header(124, pixels, -1)));
        assert!(fits(124, &header(124, pixels / 2, 2)));
        assert!(!fits(124, &header(124, pixels + 1, 1)));
        assert!(!fits(124, &header(124, pixels / 2 + 1, -2)));
        assert!(!fits(123, &header(124, 1, 1)));
        assert!(!fits(124, &header(40, 1, 1)));
        assert!(!fits(124, &header(124, 0, 1)));
        assert!(!fits(124, &header(124, -1, 1)));
        assert!(!fits(124, &header(124, 1, 0)));
        assert!(!fits(124, &header(124, 1, i32::MIN)));
        assert!(fits(usize::MAX, &header(124, 1, pixels)));
        assert!(!fits(124, &header(124, 2, i32::MAX)));
        assert!(!fits(124, &header(124, 1, 1)[..11]));
        assert!(!fits(124, &[header(124, 1, 1), vec![0]].concat()));
    }
}
