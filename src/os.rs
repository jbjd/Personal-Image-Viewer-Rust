mod shared;
mod windows;

pub use windows::*;

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    /// Should get all files in folder and sort them correctly
    #[test]
    fn test_get_files_in_folder() {
        let files = get_files_in_folder(Path::new("example_images/"));

        assert_eq!(files.len(), 6);
        assert_eq!(files[0], "a.png");
        assert_eq!(files[1], "b.jpe");
        assert_eq!(files[2], "c.webp");
        assert_eq!(files[3], "d.jpg");
        assert_eq!(files[4], "e.avif");
        assert_eq!(files[5], "ア.jpeg");
    }
}
