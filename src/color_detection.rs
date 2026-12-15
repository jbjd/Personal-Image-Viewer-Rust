// TODO: Clean this up

fn count_colors_max_150(img: &DynamicImage) -> Option<usize> {
    match img {
        DynamicImage::ImageLuma8(buf) => count_packed(buf.pixels().map(|p| p.0[0] as u64)),
        DynamicImage::ImageLumaA8(buf) => {
            count_packed(buf.pixels().map(|p| u16::from_ne_bytes(p.0) as u64))
        }
        DynamicImage::ImageRgb8(buf) => count_packed(buf.pixels().map(|p| {
            let [r, g, b] = p.0;
            ((r as u64) << 16) | ((g as u64) << 8) | (b as u64)
        })),
        DynamicImage::ImageRgba8(buf) => {
            count_packed(buf.pixels().map(|p| u32::from_ne_bytes(p.0) as u64))
        }

        _ => unreachable!(),
    }
}

#[inline]
fn count_packed(pixels: impl Iterator<Item = u64>) -> Option<usize> {
    const MAX_COLORS: usize = 150;
    let mut seen = [0u64; MAX_COLORS]; // 1.2 KB stack array
    let mut count = 0;

    for packed in pixels {
        if !seen[..count].contains(&packed) {
            if count == MAX_COLORS {
                return None;
            }
            seen[count] = packed;
            count += 1;
        }
    }

    Some(count)
}

#[inline]
fn count_packed_128(pixels: impl Iterator<Item = [u32; 4]>) -> Option<usize> {
    const MAX_COLORS: usize = 150;
    let mut seen = [[0u32; 4]; MAX_COLORS];
    let mut count = 0;

    for packed in pixels {
        if !seen[..count].contains(&packed) {
            if count == MAX_COLORS {
                return None;
            }
            seen[count] = packed;
            count += 1;
        }
    }

    Some(count)
}
