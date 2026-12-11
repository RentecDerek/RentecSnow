use std::path::PathBuf;

#[derive(Debug, PartialEq)]
pub enum Handle {
    Rgba {
        width: u32,
        height: u32,
        pixels: Vec<u8>,
    },
    Path(PathBuf),
}

impl Handle {
    pub fn from_rgba(width: u32, height: u32, pixels: Vec<u8>) -> Self {
        Self::Rgba {
            width,
            height,
            pixels,
        }
    }

    pub fn from_path(path: impl Into<PathBuf>) -> Self {
        Self::Path(path.into())
    }
}
