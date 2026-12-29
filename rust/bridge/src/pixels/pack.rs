use loom_pixels::{Image, Page};

pub(super) const BGRA: f64 = 5.;
pub(super) const RGBA: f64 = 6.;
pub(super) const ALPHA: f64 = 7.;

pub(super) fn write(page: &Page, program: &[f64], source: &[u8], output: &mut [u8]) -> Option<()> {
    let (&format, mut args) = program.split_first()?;
    let [stride] = super::sizes(&mut args)?;
    let Page {
        width,
        height,
        bytes_per_row,
        ..
    } = *page;
    Image::new(source, width, height, stride)?;
    let row = width * 4;
    if !args.is_empty()
        || bytes_per_row != if format == ALPHA { width } else { row }
        || output.len() != bytes_per_row.checked_mul(height)?
    {
        return None;
    }
    for (src, dst) in source.chunks_exact(stride).zip(output.chunks_exact_mut(bytes_per_row)) {
        let src = &src[..row];
        match format {
            BGRA => dst.copy_from_slice(src),
            RGBA => {
                for (&[b, g, r, a], pixel) in src.as_chunks::<4>().0.iter().zip(dst.as_chunks_mut::<4>().0) {
                    *pixel = [r, g, b, a];
                }
            }
            ALPHA => {
                for (pixel, alpha) in src.as_chunks::<4>().0.iter().zip(dst) {
                    *alpha = pixel[3];
                }
            }
            _ => return None,
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pixels::draw;

    #[test]
    fn packed_rows_ignore_padding_without_changing_premultiplied_colors() {
        let source = [
            1, 2, 3, 10, 4, 5, 6, 20, 0xaa, 0xbb, 7, 8, 9, 30, 10, 11, 12, 40, 0xcc, 0xdd, 0xff,
        ];
        for (format, row, expected) in [
            (BGRA, 8., vec![1, 2, 3, 10, 4, 5, 6, 20, 7, 8, 9, 30, 10, 11, 12, 40]),
            (RGBA, 8., vec![3, 2, 1, 10, 6, 5, 4, 20, 9, 8, 7, 30, 12, 11, 10, 40]),
            (ALPHA, 2., vec![10, 20, 30, 40]),
        ] {
            let mut program = [2., 2., row, 0., 0., 2., 0., 2., 0., 0., format, 10.];
            let mut bytes = vec![0; expected.len()];
            assert!(draw(&program, &source, &[], &mut bytes));
            assert_eq!(bytes, expected);
            assert!(!draw(&program, &source[..19], &[], &mut bytes));
            assert!(!draw(&program, &source, &[], &mut bytes[1..]));
            assert!(!draw(&program, &source, &[1.], &mut bytes));
            for stride in [0., 7., 8.5, f64::NAN, f64::INFINITY] {
                program[11] = stride;
                assert!(!draw(&program, &source, &[], &mut bytes));
            }
            assert_eq!(bytes, expected);
        }
    }
}
