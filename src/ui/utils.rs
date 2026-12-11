/// Normalize height values based on a 1080px height screen
pub fn normalize_height(i: f32, screen_height: f32) -> f32 {
    i * (screen_height / 1080.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Should normalize height values based on a 1080px height screen
    #[test]
    fn test_normalize_height() {
        assert_eq!(normalize_height(540.0, 2000.0), 1000.0);
    }
}
