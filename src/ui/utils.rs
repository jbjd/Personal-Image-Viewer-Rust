/// Normalize height values based on a 1080px height screen
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
pub fn normalize_height(i: i32, screen_height: i32) -> i32 {
    (i as f32 * (screen_height as f32 / 1080.0)).ceil() as i32
}

#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
pub fn scale_value(i: i32, scale: f32) -> i32 {
    (i as f32 * scale).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Should normalize height values based on a 1080px height screen
    #[test]
    fn test_normalize_height() {
        assert_eq!(normalize_height(540, 2000), 1000);
    }

    /// Should scale value and round to nearest i32
    #[test]
    fn test_scale_value() {
        assert_eq!(scale_value(5, 3.3), 17);
    }
}
