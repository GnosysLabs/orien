//! Pictures people upload: each is decoded, cut to size and saved again as
//! a plain JPEG, so whatever was hidden in the file, such as the place a
//! photo was taken, never reaches anyone else.

use anyhow::{Context, Result, bail};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageError, ImageReader, Limits};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};

/// The largest upload taken, in bytes.
pub const MAX_UPLOAD: usize = 8 << 20;
/// A profile picture's width and height, in pixels.
pub const PICTURE: u32 = 400;

/// Pictures worked on at once, in the whole server: each can take a few
/// hundred MB for a moment. The next ones wait their turn, up to
/// `MOST_WAITING` of them.
const MOST_AT_ONCE: usize = 2;
const MOST_WAITING: usize = 30;

static WORK: Mutex<Work> = Mutex::new(Work { going: 0, waiting: 0 });
static DONE: Condvar = Condvar::new();

struct Work {
    going: usize,
    waiting: usize,
}

/// A place among the pictures being worked on, given back when dropped.
pub(crate) struct Slot(());

/// Waits for a place: held while a picture is read and cut to size. It
/// blocks, so never on the async threads, and never twice by one caller.
pub(crate) fn slot() -> Result<Slot> {
    let mut work = WORK.lock().unwrap_or_else(|p| p.into_inner());
    if work.going >= MOST_AT_ONCE {
        if work.waiting >= MOST_WAITING {
            bail!("too many pictures are being uploaded right now; try again in a minute");
        }
        work.waiting += 1;
        while work.going >= MOST_AT_ONCE {
            work = DONE.wait(work).unwrap_or_else(|p| p.into_inner());
        }
        work.waiting -= 1;
    }
    work.going += 1;
    Ok(Slot(()))
}

impl Drop for Slot {
    fn drop(&mut self) {
        WORK.lock().unwrap_or_else(|p| p.into_inner()).going -= 1;
        DONE.notify_one();
    }
}

/// The most memory a picture's pixels may take. A phone's 48 or 50 megapixel
/// photo, a JPEG at three bytes a pixel, takes 150 MB, so those have more
/// room. A progressive JPEG doesn't: reading one takes up to twice as much
/// again, which the limit doesn't see, and cameras don't make them.
const MAX_PIXELS: u64 = 100 << 20;
const MAX_PHOTO: u64 = 160 << 20;

/// Whether these bytes are a JPEG as cameras make them: its first frame
/// header is a baseline one.
fn plain_jpeg(bytes: &[u8]) -> bool {
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return false;
    }
    let mut at = 2;
    while let Some(&[0xFF, marker, high, low]) = bytes.get(at..at + 4) {
        match marker {
            0xC0 | 0xC1 => return true,
            0xC2..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF | 0xD9 | 0xDA => return false,
            // Filling before a marker.
            0xFF => at += 1,
            _ => at += 2 + usize::from(u16::from_be_bytes([high, low])),
        }
    }
    false
}

fn limits(bytes: &[u8]) -> Limits {
    let mut limits = Limits::default();
    // Refuses pictures that claim huge sizes to use up the server's memory.
    limits.max_image_width = Some(12_000);
    limits.max_image_height = Some(12_000);
    limits.max_alloc = Some(if plain_jpeg(bytes) { MAX_PHOTO } else { MAX_PIXELS });
    limits
}

/// Reads a picture. The caller holds a `slot`.
pub(crate) fn decode(bytes: &[u8]) -> Result<DynamicImage> {
    if bytes.len() > MAX_UPLOAD {
        bail!("that picture is too big; pick one under 8 MB");
    }
    read(bytes)
}

fn read(bytes: &[u8]) -> Result<DynamicImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().context("cannot read that picture")?;
    reader.limits(limits(bytes));
    reader.decode().map_err(|error| match error {
        ImageError::Limits(_) => anyhow::anyhow!("that picture has too many pixels; make it smaller and try again"),
        _ => anyhow::anyhow!("that is not a picture this site can read; use a JPEG, PNG, WebP or GIF"),
    })
}

/// A picture's width and height, once all of it has been read. The caller
/// holds a `slot`.
pub(crate) fn size(bytes: &[u8]) -> Result<(u32, u32)> {
    let image = read(bytes)?;
    Ok((image.width(), image.height()))
}

/// The picture brought down to about twice what is wanted, when it is
/// larger: the careful resizing after it takes sixteen bytes a pixel.
fn nearer(image: DynamicImage, scale: f64) -> DynamicImage {
    let scale = scale * 2.0;
    if scale >= 1.0 {
        return image;
    }
    let side = |n: u32| ((f64::from(n) * scale).round() as u32).max(1);
    image.thumbnail_exact(side(image.width()), side(image.height()))
}

/// The picture cut from the middle to `width` by `height`. It is cut to
/// shape before it is resized, so a very long, thin one never grows huge.
fn fill(image: DynamicImage, width: u32, height: u32) -> DynamicImage {
    let scale = (f64::from(width) / f64::from(image.width())).max(f64::from(height) / f64::from(image.height()));
    let image = nearer(image, scale);
    let (w, h) = (u64::from(image.width()), u64::from(image.height()));
    let (cut_w, cut_h) = if w * u64::from(height) > h * u64::from(width) {
        ((h * u64::from(width) / u64::from(height)).max(1), h)
    } else {
        (w, (w * u64::from(height) / u64::from(width)).max(1))
    };
    let cut = image.crop_imm(((w - cut_w) / 2) as u32, ((h - cut_h) / 2) as u32, cut_w as u32, cut_h as u32);
    cut.resize_exact(width, height, FilterType::Lanczos3)
}

/// The whole picture, made no bigger than `side` across or down.
pub(crate) fn fit(image: DynamicImage, side: u32) -> DynamicImage {
    let longest = image.width().max(image.height());
    if longest <= side {
        return image;
    }
    nearer(image, f64::from(side) / f64::from(longest)).resize(side, side, FilterType::Lanczos3)
}

pub(crate) fn jpeg(image: &DynamicImage) -> Vec<u8> {
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 85).encode_image(&image.to_rgb8()).expect("encoding to memory");
    out
}

/// A square profile picture, cut from the middle.
pub fn profile_picture(bytes: &[u8]) -> Result<Vec<u8>> {
    let _slot = slot()?;
    let image = decode(bytes)?;
    Ok(jpeg(&fill(image, PICTURE, PICTURE)))
}

/// A listing's picture, 16:9, cut to fill. (Pictures saved before
/// 2026-11-15 are 4:3; pages show both in a 16:9 frame.)
pub fn listing_picture(bytes: &[u8]) -> Result<Vec<u8>> {
    let _slot = slot()?;
    let image = decode(bytes)?;
    Ok(jpeg(&fill(image, LISTING_WIDTH, LISTING_HEIGHT)))
}

/// An OrienTube video's thumbnail, 16:9, cut to fill.
pub fn video_poster(bytes: &[u8]) -> Result<Vec<u8>> {
    let _slot = slot()?;
    let image = decode(bytes)?;
    Ok(jpeg(&fill(image, POSTER_WIDTH, POSTER_HEIGHT)))
}

/// A profile's wide banner, 3:1, cut to fill.
pub fn banner(bytes: &[u8]) -> Result<Vec<u8>> {
    let _slot = slot()?;
    let image = decode(bytes)?;
    Ok(jpeg(&fill(image, BANNER_WIDTH, BANNER_HEIGHT)))
}

/// A community post's photo: kept whole, made no bigger than 2000 pixels
/// across or down. An animated GIF keeps its first frame. Gives the JPEG
/// and its width and height.
pub fn post_picture(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32)> {
    let _slot = slot()?;
    let image = decode(bytes)?;
    let image = fit(image, POST_PICTURE);
    Ok((jpeg(&image), image.width(), image.height()))
}

/// A video thumbnail's width and height, in pixels.
pub const POSTER_WIDTH: u32 = 1280;
pub const POSTER_HEIGHT: u32 = 720;

/// A community photo's longest side, at most, in pixels.
pub const POST_PICTURE: u32 = 2000;

/// An animated GIF: at most this many frames, this long, and this wide or
/// tall as uploaded. It is saved again no bigger than `GIF_SIDE` pixels
/// across or down (chats and posts never show one larger than 520x440).
pub const GIF_FRAMES: usize = 300;
pub const GIF_SECONDS: u64 = 30;
pub const GIF_SOURCE_SIDE: u32 = 3000;
pub const GIF_SIDE: u32 = 800;
/// All its frames together, in pixels: 300 frames of 1000x1000, say. A small
/// file can claim far more, and each one is worked through.
pub const GIF_PIXELS: u64 = 300_000_000;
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
    if is_gif(bytes) && bytes.len() <= MAX_UPLOAD {
        let _slot = slot()?;
        if let Some(media) = animated_gif(bytes)? {
            return Ok(media);
        }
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
    // Room for the picture, the frame drawn on it and the result; a frame
    // may stick out of the picture, but not claim a huge size of its own.
    let canvas = u64::from(width) * u64::from(height);
    let frames = || -> Result<image::Frames> {
        let mut decoder = decoder()?;
        let mut limits = Limits::no_limits();
        limits.max_alloc = Some(canvas * 4 * 4);
        decoder.set_limits(limits).context("cannot read that GIF")?;
        Ok(decoder.into_frames())
    };
    // First pass: how many frames, and how long. Frames come one at a time.
    let (mut count, mut millis) = (0usize, 0u64);
    for frame in frames()? {
        let frame = frame.map_err(|_| anyhow::anyhow!("that is not a GIF this site can read"))?;
        count += 1;
        let (n, d) = frame.delay().numer_denom_ms();
        millis += u64::from(n / d.max(1)).max(20);
        if count > GIF_FRAMES || millis > GIF_SECONDS * 1000 {
            return Err(too_long());
        }
        if count as u64 * canvas > GIF_PIXELS {
            bail!("that GIF is too big; make it smaller or shorter");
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
        for (index, frame) in frames()?.enumerate() {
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

    /// A saved picture, if `name` is one of ours.
    pub fn read(&self, name: &str) -> Option<Vec<u8>> {
        let ours = name.len() == 36 && (name.ends_with(".jpg") || name.ends_with(".gif")) && name[..32].bytes().all(|b| b.is_ascii_hexdigit());
        ours.then(|| std::fs::read(self.dir.join(name)).ok()).flatten()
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

    #[test]
    fn a_50_megapixel_phone_photo_is_taken_and_a_larger_picture_refused() {
        let photo = DynamicImage::new_rgb8(8160, 6120);
        let bytes = jpeg(&photo);
        assert!(plain_jpeg(&bytes));
        let (_, width, height) = post_picture(&bytes).unwrap();
        assert_eq!((width, height), (2000, 1500));
        profile_picture(&bytes).unwrap();
        // The same photo marked progressive has less room.
        let mut other = bytes.clone();
        let frame = other.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
        other[frame + 1] = 0xC2;
        assert!(!plain_jpeg(&other));
        assert!(post_picture(&other).unwrap_err().to_string().contains("too many pixels"));
        let bytes = jpeg(&DynamicImage::new_rgb8(9000, 9000));
        assert!(post_picture(&bytes).unwrap_err().to_string().contains("too many pixels"));
    }

    #[test]
    fn a_long_thin_picture_is_cut_before_it_is_resized() {
        let mut png = Vec::new();
        DynamicImage::new_rgb8(1, 12_000).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let back = image::load_from_memory(&banner(&png).unwrap()).unwrap();
        assert_eq!((back.width(), back.height()), (BANNER_WIDTH, BANNER_HEIGHT));
        assert_eq!(post_picture(&png).unwrap().2, POST_PICTURE);
    }

    #[test]
    fn two_pictures_are_worked_on_at_once_and_the_next_waits() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static GOING: AtomicUsize = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    let _slot = slot().unwrap();
                    assert!(GOING.fetch_add(1, Ordering::SeqCst) < MOST_AT_ONCE);
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    GOING.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
    }

    #[test]
    fn a_gif_whose_frames_add_up_to_too_much_is_refused() {
        // 40 frames of 3000x3000, a few KB each once packed.
        let mut out = Vec::new();
        {
            let mut encoder = image::codecs::gif::GifEncoder::new_with_speed(&mut out, 30);
            let pixels = image::RgbaImage::from_pixel(3000, 3000, image::Rgba([1, 2, 3, 255]));
            for _ in 0..40 {
                encoder.encode_frame(image::Frame::from_parts(pixels.clone(), 0, 0, image::Delay::from_numer_denom_ms(50, 1))).unwrap();
            }
        }
        assert!(out.len() < MAX_UPLOAD);
        assert!(post_media(&out).err().unwrap().to_string().contains("smaller or shorter"));
        // A frame that claims a huge size on a small picture: 0x2C starts
        // it, then its place and its size.
        let mut out = moving_gif(3, 100);
        let frame = out.windows(5).position(|w| w == [0x2C, 0, 0, 0, 0]).unwrap();
        out[frame + 5..frame + 9].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF]);
        assert!(post_media(&out).is_err());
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
