//! Camera pictures as the models want them: a square, scaled and normalised the way the models
//! were trained, channels first.

use tract_onnx::prelude::{IntoTensor, Tensor, tract_ndarray::Array4};

/// The colour mean and spread the models were trained with, as ImageNet's.
const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const SPREAD: [f32; 3] = [0.229, 0.224, 0.225];

/// One camera picture in 8-bit RGB, row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// `width * height * 3` bytes.
    pub rgb: Vec<u8>,
}

/// A part of a picture, in its pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    /// This rectangle grown by a share of its size on each side and kept inside the picture.
    pub fn grown(self, sideways: f32, upwards: f32, width: f32, height: f32) -> Self {
        let x1 = (self.x - self.w * sideways).max(0.0);
        let y1 = (self.y - self.h * upwards).max(0.0);
        let x2 = (self.x + self.w * (1.0 + sideways)).min(width);
        let y2 = (self.y + self.h * (1.0 + upwards)).min(height);
        Self {
            x: x1,
            y: y1,
            w: (x2 - x1).max(0.0),
            h: (y2 - y1).max(0.0),
        }
    }
}

/// One pixel from limited-range BT.601 YUV, as webcams send it.
fn yuv_to_rgb(y: u8, u: u8, v: u8) -> [u8; 3] {
    let c = 1.164 * (f32::from(y) - 16.0);
    let (u, v) = (f32::from(u) - 128.0, f32::from(v) - 128.0);
    [c + 1.596 * v, c - 0.392 * u - 0.813 * v, c + 2.017 * u]
        .map(|x| x.round().clamp(0.0, 255.0) as u8)
}

impl Frame {
    /// A picture from RGB bytes; `None` when the length does not fit the size.
    pub fn new(width: u32, height: u32, rgb: Vec<u8>) -> Option<Self> {
        (u64::from(width) * u64::from(height) * 3 == rgb.len() as u64 && width > 0 && height > 0)
            .then_some(Self { width, height, rgb })
    }

    /// A picture from YUYV (YUV 4:2:2), which most USB cameras send; `None` when the length
    /// does not fit the size or the width is odd.
    pub fn from_yuyv(width: u32, height: u32, yuyv: &[u8]) -> Option<Self> {
        if !width.is_multiple_of(2) || u64::from(width) * u64::from(height) * 2 != yuyv.len() as u64
        {
            return None;
        }
        let mut rgb = Vec::with_capacity(yuyv.len() / 2 * 3);
        for four in yuyv.chunks_exact(4) {
            for y in [four[0], four[2]] {
                rgb.extend(yuv_to_rgb(y, four[1], four[3]));
            }
        }
        Self::new(width, height, rgb)
    }

    /// A picture from YUV 4:2:0 with the brightness of every pixel first and then the colour
    /// of each 2 × 2 block: as NV12 (`interleaved`, U and V by turns in one plane) or as I420
    /// (YU12: all U, then all V). `None` when the length does not fit or a side is odd.
    pub fn from_yuv420(width: u32, height: u32, data: &[u8], interleaved: bool) -> Option<Self> {
        if !width.is_multiple_of(2) || !height.is_multiple_of(2) {
            return None;
        }
        let (w, h) = (width as usize, height as usize);
        let luma = w * h;
        let quarter = luma / 4;
        if data.len() != luma + 2 * quarter {
            return None;
        }
        let mut rgb = Vec::with_capacity(luma * 3);
        for row in 0..h {
            for col in 0..w {
                let block = (row / 2) * (w / 2) + col / 2;
                let (u, v) = if interleaved {
                    (data[luma + 2 * block], data[luma + 2 * block + 1])
                } else {
                    (data[luma + block], data[luma + quarter + block])
                };
                rgb.extend(yuv_to_rgb(data[row * w + col], u, v));
            }
        }
        Self::new(width, height, rgb)
    }

    /// A picture from one JPEG, as cameras send MJPEG; MJPEG leaves out the Huffman tables, and
    /// the decoder then takes the standard ones. `None` when it does not decode or is larger
    /// than `max_side` either way.
    pub fn from_jpeg(jpeg: &[u8], max_side: u32) -> Option<Self> {
        let mut reader =
            image::ImageReader::with_format(std::io::Cursor::new(jpeg), image::ImageFormat::Jpeg);
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(max_side);
        limits.max_image_height = Some(max_side);
        reader.limits(limits);
        let rgb = reader.decode().ok()?.into_rgb8();
        let (width, height) = rgb.dimensions();
        Self::new(width, height, rgb.into_raw())
    }

    /// The whole picture as a rectangle.
    pub fn whole(&self) -> Rect {
        Rect {
            x: 0.0,
            y: 0.0,
            w: self.width as f32,
            h: self.height as f32,
        }
    }

    fn pixel(&self, x: u32, y: u32, channel: usize) -> f32 {
        let at = (y as usize * self.width as usize + x as usize) * 3 + channel;
        f32::from(self.rgb[at])
    }

    /// The colour at a place, sampled bilinearly and normalised as the models want it; places
    /// outside take the nearest edge.
    pub fn sample(&self, x: f32, y: f32) -> [f32; 3] {
        let x = x.clamp(0.0, (self.width - 1) as f32);
        let y = y.clamp(0.0, (self.height - 1) as f32);
        let (x0, y0) = (x as u32, y as u32);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let mut out = [0.0; 3];
        for (c, o) in out.iter_mut().enumerate() {
            let top = self.pixel(x0, y0, c) * (1.0 - fx) + self.pixel(x1, y0, c) * fx;
            let bottom = self.pixel(x0, y1, c) * (1.0 - fx) + self.pixel(x1, y1, c) * fx;
            *o = ((top * (1.0 - fy) + bottom * fy) / 255.0 - MEAN[c]) / SPREAD[c];
        }
        out
    }

    /// `part` of the picture scaled to `side` × `side` with bilinear sampling and normalised,
    /// as a tensor of shape 1 × 3 × side × side.
    pub fn square(&self, part: Rect, side: usize) -> Tensor {
        let mut t = Array4::<f32>::zeros((1, 3, side, side));
        let (w, h) = (self.width as f32, self.height as f32);
        let (last_x, last_y) = (self.width - 1, self.height - 1);
        let step = (part.w / side as f32, part.h / side as f32);
        for row in 0..side {
            let sy = (part.y + (row as f32 + 0.5) * step.1 - 0.5).clamp(0.0, h - 1.0);
            let y0 = sy as u32;
            let (y1, fy) = ((y0 + 1).min(last_y), sy - y0 as f32);
            for col in 0..side {
                let sx = (part.x + (col as f32 + 0.5) * step.0 - 0.5).clamp(0.0, w - 1.0);
                let x0 = sx as u32;
                let (x1, fx) = ((x0 + 1).min(last_x), sx - x0 as f32);
                for c in 0..3 {
                    let top = self.pixel(x0, y0, c) * (1.0 - fx) + self.pixel(x1, y0, c) * fx;
                    let bottom = self.pixel(x0, y1, c) * (1.0 - fx) + self.pixel(x1, y1, c) * fx;
                    let v = top * (1.0 - fy) + bottom * fy;
                    t[[0, c, row, col]] = (v / 255.0 - MEAN[c]) / SPREAD[c];
                }
            }
        }
        t.into_tensor()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_must_fit() {
        assert!(Frame::new(2, 2, vec![0; 12]).is_some());
        assert!(Frame::new(2, 2, vec![0; 11]).is_none());
        assert!(Frame::new(0, 0, vec![]).is_none());
        assert!(Frame::from_yuyv(3, 1, &[0; 6]).is_none(), "odd width");
        assert!(Frame::from_yuyv(2, 1, &[0; 3]).is_none());
    }

    #[test]
    fn yuyv_greys_and_colours_turn_out_right() {
        // Black, white and mid grey at limited range, with no colour.
        let f = Frame::from_yuyv(2, 2, &[16, 128, 235, 128, 126, 128, 126, 128]);
        let rgb = f.map(|f| f.rgb).unwrap_or_default();
        assert_eq!(&rgb[0..3], [0, 0, 0]);
        assert_eq!(&rgb[3..6], [255, 255, 255]);
        assert!(rgb[6..].iter().all(|v| (127..=129).contains(v)), "{rgb:?}");
        // Pure red in BT.601 is about Y 81, U 90, V 240.
        let red = Frame::from_yuyv(2, 1, &[81, 90, 81, 240]).map(|f| f.rgb);
        let red = red.unwrap_or_default();
        assert!(red[0] > 240 && red[1] < 15 && red[2] < 15, "{red:?}");
    }

    #[test]
    fn yuv_420_in_both_layouts_gives_the_same_picture() {
        // 2 × 2 pixels: black, white, mid grey and black again, all of one red colour block.
        let luma = [16, 235, 126, 16];
        let nv12 = Frame::from_yuv420(2, 2, &[luma.as_slice(), &[90, 240]].concat(), true);
        let i420 = Frame::from_yuv420(2, 2, &[luma.as_slice(), &[90], &[240]].concat(), false);
        assert_eq!(nv12, i420);
        let Some(f) = nv12 else { panic!("size") };
        // The white pixel with a red tint is pinkish: red stays full, blue drops.
        assert_eq!(f.rgb[3], 255);
        assert!(f.rgb[5] < f.rgb[3]);
        assert!(
            Frame::from_yuv420(3, 2, &[0; 9], true).is_none(),
            "odd width"
        );
        assert!(Frame::from_yuv420(2, 2, &[0; 5], true).is_none());
    }

    /// A JPEG of a picture red on the left and blue on the right, as the encoder writes it.
    fn jpeg(width: u32, height: u32) -> Vec<u8> {
        let picture = image::RgbImage::from_fn(width, height, |x, _| {
            if x < width / 2 {
                image::Rgb([220, 20, 20])
            } else {
                image::Rgb([20, 20, 220])
            }
        });
        let mut out = Vec::new();
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90);
        let Ok(()) = picture.write_with_encoder(encoder) else {
            panic!("encode")
        };
        out
    }

    /// The same JPEG with its Huffman tables (DHT) cut out, as MJPEG cameras send it.
    fn without_tables(jpeg: &[u8]) -> Vec<u8> {
        let mut out = jpeg[..2].to_vec();
        let mut at = 2;
        while at + 4 <= jpeg.len() && jpeg[at] == 0xFF {
            let marker = jpeg[at + 1];
            if marker == 0xDA {
                break;
            }
            let length = usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
            if marker != 0xC4 {
                out.extend_from_slice(&jpeg[at..at + 2 + length]);
            }
            at += 2 + length;
        }
        out.extend_from_slice(&jpeg[at..]);
        out
    }

    #[test]
    fn mjpeg_without_its_tables_decodes_like_the_whole_jpeg() {
        let whole = jpeg(64, 32);
        let cut = without_tables(&whole);
        assert!(cut.len() < whole.len(), "the tables were there to cut");
        let (Some(a), Some(b)) = (Frame::from_jpeg(&whole, 4096), Frame::from_jpeg(&cut, 4096))
        else {
            panic!("decode")
        };
        assert_eq!((a.width, a.height), (64, 32));
        assert_eq!(a, b);
        // Red on the left, blue on the right.
        let left = &a.rgb[(16 * 64 + 8) * 3..][..3];
        let right = &a.rgb[(16 * 64 + 56) * 3..][..3];
        assert!(
            left[0] > 180 && left[2] < 60 && right[2] > 180 && right[0] < 60,
            "{left:?} {right:?}"
        );
        assert!(Frame::from_jpeg(&whole, 32).is_none(), "wider than allowed");
        assert!(Frame::from_jpeg(&whole[..whole.len() / 3], 4096).is_none_or(|f| f.width == 64));
        assert!(Frame::from_jpeg(b"not a jpeg", 4096).is_none());
    }

    #[test]
    fn a_flat_picture_normalises_to_one_value_per_channel() {
        let f = Frame::new(4, 3, [255u8, 0, 128].repeat(12));
        let Some(f) = f else { panic!("size") };
        let t = f.square(f.whole(), 8);
        let Ok(view) = t.to_plain_array_view::<f32>() else {
            panic!("f32")
        };
        assert_eq!(view.shape(), [1, 3, 8, 8]);
        for (c, value) in [(0, 1.0), (1, 0.0), (2, 128.0 / 255.0)] {
            let want = (value - MEAN[c]) / SPREAD[c];
            let mut channel = view.iter().skip(c * 64).take(64);
            assert!(channel.all(|v| (v - want).abs() < 1e-5));
        }
    }

    #[test]
    fn sampling_follows_the_part_asked_for() {
        // Left half black, right half white.
        let mut rgb = Vec::new();
        for _ in 0..4 {
            rgb.extend([0u8; 6]);
            rgb.extend([255u8; 6]);
        }
        let Some(f) = Frame::new(4, 4, rgb) else {
            panic!("size")
        };
        let right = Rect {
            x: 2.0,
            y: 0.0,
            w: 2.0,
            h: 4.0,
        };
        let t = f.square(right, 2);
        let Ok(view) = t.to_plain_array_view::<f32>() else {
            panic!("f32")
        };
        let white = (1.0 - MEAN[0]) / SPREAD[0];
        let mut red = view.iter().take(4);
        assert!(red.all(|v| (v - white).abs() < 1e-5));
    }

    #[test]
    fn grown_rectangles_stay_inside() {
        let r = Rect {
            x: 10.0,
            y: 10.0,
            w: 100.0,
            h: 100.0,
        }
        .grown(0.1, 0.125, 105.0, 200.0);
        assert_eq!((r.x, r.y), (0.0, 0.0 + 0.0f32.max(10.0 - 12.5)));
        assert_eq!(r.x + r.w, 105.0);
        assert_eq!(r.y + r.h, 122.5);
    }
}
