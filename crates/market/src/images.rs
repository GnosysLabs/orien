//! Pictures people upload: each is decoded, cut to size and saved again as
//! a plain JPEG, so whatever was hidden in the file, such as the place a
//! photo was taken, never reaches anyone else.

use anyhow::{Context, Result, bail};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageReader, Limits};
use std::io::Cursor;
use std::path::{Path, PathBuf};

/// The largest upload taken, in bytes.
pub const MAX_UPLOAD: usize = 8 << 20;
/// A profile picture's width and height, in pixels.
pub const PICTURE: u32 = 400;

pub(crate) fn decode(bytes: &[u8]) -> Result<DynamicImage> {
    if bytes.len() > MAX_UPLOAD {
        bail!("that picture is too big; pick one under 8 MB");
    }
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().context("cannot read that picture")?;
    let mut limits = Limits::default();
    // Refuses pictures that claim huge sizes to use up the server's memory.
    limits.max_image_width = Some(12_000);
    limits.max_image_height = Some(12_000);
    limits.max_alloc = Some(256 << 20);
    reader.limits(limits);
    reader.decode().map_err(|_| anyhow::anyhow!("that is not a picture this site can read; use a JPEG, PNG, WebP or GIF"))
}

pub(crate) fn jpeg(image: &DynamicImage) -> Vec<u8> {
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 85).encode_image(&image.to_rgb8()).expect("encoding to memory");
    out
}

/// A square profile picture, cut from the middle.
pub fn profile_picture(bytes: &[u8]) -> Result<Vec<u8>> {
    let image = decode(bytes)?;
    Ok(jpeg(&image.resize_to_fill(PICTURE, PICTURE, image::imageops::FilterType::Lanczos3)))
}

/// A listing's picture, 16:9, cut to fill. (Pictures saved before
/// 2026-11-15 are 4:3; pages show both in a 16:9 frame.)
pub fn listing_picture(bytes: &[u8]) -> Result<Vec<u8>> {
    let image = decode(bytes)?;
    Ok(jpeg(&image.resize_to_fill(LISTING_WIDTH, LISTING_HEIGHT, image::imageops::FilterType::Lanczos3)))
}

/// A profile's wide banner, 3:1, cut to fill.
pub fn banner(bytes: &[u8]) -> Result<Vec<u8>> {
    let image = decode(bytes)?;
    Ok(jpeg(&image.resize_to_fill(BANNER_WIDTH, BANNER_HEIGHT, image::imageops::FilterType::Lanczos3)))
}

/// A community post's photo: kept whole, made no bigger than 2000 pixels
/// across or down. An animated GIF keeps its first frame. Gives the JPEG
/// and its width and height.
pub fn post_picture(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32)> {
    let image = decode(bytes)?;
    let image = if image.width() > POST_PICTURE || image.height() > POST_PICTURE {
        image.resize(POST_PICTURE, POST_PICTURE, image::imageops::FilterType::Lanczos3)
    } else {
        image
    };
    Ok((jpeg(&image), image.width(), image.height()))
}

/// A community photo's longest side, at most, in pixels.
pub const POST_PICTURE: u32 = 2000;

/// An animated GIF: at most this many frames, this long, and this wide or
/// tall as uploaded. It is saved again no bigger than `GIF_SIDE` pixels
/// across or down (chats and posts never show one larger than 520x440).
pub const GIF_FRAMES: usize = 300;
pub const GIF_SECONDS: u64 = 30;
pub const GIF_SOURCE_SIDE: u32 = 3000;
pub const GIF_SIDE: u32 = 800;
/// How many frames the screening model looks at.
pub const GIF_LOOKS: usize = 6;

/// A picture ready to keep: its file (a JPEG, or a GIF that still moves),
/// its size, and the JPEGs the screening model must look at.
pub struct Media {
    pub bytes: Vec<u8>,
    pub extension: &'static str,
    pub width: u32,
    pub height: u32,
    pub looks: Vec<Vec<u8>>,
}

fn is_gif(bytes: &[u8]) -> bool {
    bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")
}

/// A photo for a post or chat. Anything but an animated GIF is made as
/// `post_picture` makes it. An animated GIF stays animated: each frame is
/// cut to size and the file written again from the pixels alone (so nothing
/// hidden in it survives), with frames spread through it kept for screening.
pub fn post_media(bytes: &[u8]) -> Result<Media> {
    if is_gif(bytes) && bytes.len() <= MAX_UPLOAD
        && let Some(media) = animated_gif(bytes)?
    {
        return Ok(media);
    }
    let (jpeg_bytes, width, height) = post_picture(bytes)?;
    Ok(Media { looks: vec![jpeg_bytes.clone()], bytes: jpeg_bytes, extension: "jpg", width, height })
}

fn animated_gif(bytes: &[u8]) -> Result<Option<Media>> {
    use image::codecs::gif::{GifDecoder, GifEncoder, Repeat};
    use image::{AnimationDecoder, Delay, Frame, ImageDecoder};
    let too_long = || anyhow::anyhow!("that GIF is too long; keep it under {GIF_FRAMES} frames and {GIF_SECONDS} seconds");
    let decoder = || GifDecoder::new(Cursor::new(bytes)).map_err(|_| anyhow::anyhow!("that is not a GIF this site can read"));
    let (width, height) = decoder()?.dimensions();
    if width == 0 || height == 0 || width > GIF_SOURCE_SIDE || height > GIF_SOURCE_SIDE {
        bail!("that GIF is too big; keep it under {GIF_SOURCE_SIDE} pixels across");
    }
    // First pass: how many frames, and how long. Frames come one at a time.
    let (mut count, mut millis) = (0usize, 0u64);
    for frame in decoder()?.into_frames() {
        let frame = frame.map_err(|_| anyhow::anyhow!("that is not a GIF this site can read"))?;
        count += 1;
        let (n, d) = frame.delay().numer_denom_ms();
        millis += u64::from(n / d.max(1)).max(20);
        if count > GIF_FRAMES || millis > GIF_SECONDS * 1000 {
            return Err(too_long());
        }
    }
    if count < 2 {
        return Ok(None);
    }
    let (out_w, out_h) = if width.max(height) > GIF_SIDE {
        let k = f64::from(GIF_SIDE) / f64::from(width.max(height));
        (((f64::from(width) * k).round() as u32).max(1), ((f64::from(height) * k).round() as u32).max(1))
    } else {
        (width, height)
    };
    // Frames to look at: the first, the last and others spread between.
    let looks = count.min(GIF_LOOKS);
    let wanted: Vec<usize> = (0..looks).map(|i| i * (count - 1) / (looks - 1)).collect();
    let mut out = Vec::new();
    let mut seen = Vec::new();
    {
        let mut encoder = GifEncoder::new_with_speed(&mut out, 10);
        encoder.set_repeat(Repeat::Infinite).context("cannot write that GIF")?;
        for (index, frame) in decoder()?.into_frames().enumerate() {
            let frame = frame.map_err(|_| anyhow::anyhow!("that is not a GIF this site can read"))?;
            let delay = frame.delay();
            let mut rgba = frame.into_buffer();
            if (out_w, out_h) != (width, height) {
                rgba = image::imageops::resize(&rgba, out_w, out_h, image::imageops::FilterType::Triangle);
            }
            if wanted.contains(&index) {
                // A flat white behind see-through parts, as a person sees them.
                let mut flat = image::RgbImage::from_pixel(out_w, out_h, image::Rgb([255, 255, 255]));
                for (x, y, pixel) in rgba.enumerate_pixels() {
                    let a = u32::from(pixel[3]);
                    let mix = |c: u8| ((u32::from(c) * a + 255 * (255 - a)) / 255) as u8;
                    flat.put_pixel(x, y, image::Rgb([mix(pixel[0]), mix(pixel[1]), mix(pixel[2])]));
                }
                seen.push(jpeg(&DynamicImage::ImageRgb8(flat)));
            }
            let (n, d) = delay.numer_denom_ms();
            let shown = Delay::from_numer_denom_ms((n / d.max(1)).max(20), 1);
            encoder.encode_frame(Frame::from_parts(rgba, 0, 0, shown)).context("cannot write that GIF")?;
        }
    }
    if out.len() > MAX_UPLOAD {
        bail!("that GIF is too big once saved; pick one under 8 MB, or a shorter one");
    }
    Ok(Some(Media { bytes: out, extension: "gif", width: out_w, height: out_h, looks: seen }))
}

pub const BANNER_WIDTH: u32 = 1500;
pub const BANNER_HEIGHT: u32 = 500;

pub const LISTING_WIDTH: u32 = 1280;
pub const LISTING_HEIGHT: u32 = 720;

/// Where uploaded pictures are kept, each under a random name.
pub struct Folder {
    dir: PathBuf,
}

impl Folder {
    pub fn open(dir: &Path) -> Result<Folder> {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot make {}", dir.display()))?;
        Ok(Folder { dir: dir.into() })
    }

    /// Saves a prepared picture and returns its name.
    pub fn save(&self, jpeg: &[u8]) -> Result<String> {
        self.save_as(jpeg, "jpg")
    }

    /// Like `save`, for a file that is a "jpg" or a moving "gif".
    pub fn save_as(&self, bytes: &[u8], extension: &str) -> Result<String> {
        debug_assert!(matches!(extension, "jpg" | "gif"));
        let mut random = [0u8; 16];
        getrandom::fill(&mut random).map_err(|e| anyhow::anyhow!("no randomness: {e}"))?;
        let name = format!("{}.{extension}", hex::encode(random));
        std::fs::write(self.dir.join(&name), bytes)?;
        Ok(name)
    }

    /// Saves a picture under a name of our own making (a "jpg"), whole or
    /// not at all: one that is being fetched is never half written.
    pub fn put(&self, name: &str, bytes: &[u8]) -> Result<()> {
        anyhow::ensure!(Self::ours(name), "not a picture's name: {name}");
        let part = self.dir.join(format!("{name}.part"));
        std::fs::write(&part, bytes)?;
        std::fs::rename(&part, self.dir.join(name))?;
        Ok(())
    }

    /// Whether a picture of ours called `name` is kept.
    pub fn has(&self, name: &str) -> bool {
        Self::ours(name) && self.dir.join(name).is_file()
    }

    fn ours(name: &str) -> bool {
        name.len() == 36 && (name.ends_with(".jpg") || name.ends_with(".gif")) && name[..32].bytes().all(|b| b.is_ascii_hexdigit())
    }

    /// A saved picture, if `name` is one of ours.
    pub fn read(&self, name: &str) -> Option<Vec<u8>> {
        Self::ours(name).then(|| std::fs::read(self.dir.join(name)).ok()).flatten()
    }

    /// A folder of its own beside this one, for pictures that are never
    /// served to the public (a problem report's screenshots).
    pub fn beside(&self, name: &str) -> Result<Folder> {
        Folder::open(&self.dir.parent().unwrap_or(Path::new(".")).join(name))
    }

    /// The folder this one sits in: the marketplace's data folder.
    pub fn parent_dir(&self) -> PathBuf {
        self.dir.parent().unwrap_or(Path::new(".")).to_path_buf()
    }

    pub fn remove(&self, name: &str) {
        if self.read(name).is_some() {
            let _ = std::fs::remove_file(self.dir.join(name));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_comes_out_a_plain_square_jpeg() {
        let photo = DynamicImage::new_rgb8(1200, 800);
        let mut png = Vec::new();
        photo.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let out = profile_picture(&png).unwrap();
        let back = image::load_from_memory(&out).unwrap();
        assert_eq!((back.width(), back.height()), (PICTURE, PICTURE));
        assert_eq!(&out[..2], &[0xFF, 0xD8], "a JPEG");
        assert!(profile_picture(b"not a picture").is_err());
    }

    #[test]
    fn a_banner_comes_out_3_by_1() {
        let photo = DynamicImage::new_rgb8(900, 900);
        let mut png = Vec::new();
        photo.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let back = image::load_from_memory(&banner(&png).unwrap()).unwrap();
        assert_eq!((back.width(), back.height()), (BANNER_WIDTH, BANNER_HEIGHT));
    }

    #[test]
    fn a_listing_picture_comes_out_16_by_9() {
        let photo = DynamicImage::new_rgb8(1000, 1000);
        let mut png = Vec::new();
        photo.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let back = image::load_from_memory(&listing_picture(&png).unwrap()).unwrap();
        assert_eq!((back.width(), back.height()), (1280, 720));
    }

    fn moving_gif(frames: usize, side: u32) -> Vec<u8> {
        use image::codecs::gif::GifEncoder;
        let mut out = Vec::new();
        {
            let mut encoder = GifEncoder::new(&mut out);
            for i in 0..frames {
                let pixels = image::RgbaImage::from_pixel(side, side / 2, image::Rgba([(i * 20 % 256) as u8, 40, 200, 255]));
                encoder.encode_frame(image::Frame::from_parts(pixels, 0, 0, image::Delay::from_numer_denom_ms(100, 1))).unwrap();
            }
        }
        out
    }

    #[test]
    fn a_moving_gif_stays_moving_and_is_cut_to_size() {
        let media = post_media(&moving_gif(8, 1600)).unwrap();
        assert_eq!(media.extension, "gif");
        assert_eq!((media.width, media.height), (800, 400));
        assert_eq!(media.looks.len(), 6, "six frames to look at");
        assert!(media.looks.iter().all(|look| look.starts_with(&[0xFF, 0xD8])));
        let frames = image::codecs::gif::GifDecoder::new(Cursor::new(&media.bytes)).unwrap();
        use image::AnimationDecoder;
        assert_eq!(frames.into_frames().count(), 8);
    }

    #[test]
    fn a_one_frame_gif_is_a_jpeg_and_too_long_a_gif_is_refused() {
        let still = post_media(&moving_gif(1, 100)).unwrap();
        assert_eq!((still.extension, still.looks.len()), ("jpg", 1));
        assert!(post_media(&moving_gif(GIF_FRAMES + 1, 8)).is_err());
        assert!(post_media(&moving_gif(2, 100)[..40]).is_err());
    }

    #[test]
    fn only_names_it_gave_out_can_be_read() {
        let dir = std::env::temp_dir().join(format!("orien-market-images-{}", std::process::id()));
        let folder = Folder::open(&dir).unwrap();
        let name = folder.save(b"jpeg bytes").unwrap();
        assert_eq!(folder.read(&name).as_deref(), Some(&b"jpeg bytes"[..]));
        assert_eq!(folder.read("../market.db"), None);
        assert_eq!(folder.read("x".repeat(32).as_str()), None);
        folder.remove(&name);
        assert_eq!(folder.read(&name), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
