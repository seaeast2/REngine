//! Small procedurally drawn pixel-art coastline for the launcher banner.
use bevy::{
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

const W: i32 = 480;
const H: i32 = 120;

struct Canvas(Vec<u8>);
impl Canvas {
    fn rect(&mut self, x: i32, y: i32, width: i32, height: i32, color: u32) {
        let [_, r, g, b] = color.to_be_bytes();
        for dy in y.max(0)..(y + height).min(H) {
            for dx in x.max(0)..(x + width).min(W) {
                let p = ((dy * W + dx) * 4) as usize;
                self.0[p..p + 4].copy_from_slice(&[r, g, b, 255]);
            }
        }
    }
    fn pine(&mut self, x: i32, y: i32, h: i32) {
        self.rect(x - 1, y - h, 2, h, 0x0d1e32);
        for j in 0..3 {
            let depth = h * (3 + j) / 10;
            for i in 0..depth {
                let span = i / 2;
                let row = y - h + j * h / 5 + i;
                self.rect(x - span, row, 2 * span + 1, 1, 0x0d2338);
                self.rect(x - span, row, (span + 1) / 2, 1, 0x22605e);
            }
        }
    }
}

pub(super) fn banner() -> Image {
    let mut art = Canvas(vec![0; (W * H * 4) as usize]);
    let mut seed = 42u32;
    let mut random = |n: i32| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        ((seed >> 8) % n as u32) as i32
    };
    for y in 0..H {
        let rgb = if y < 82 {
            [21 + y / 4, 41 + y, 69 + y]
        } else {
            [22, 79 - (y - 82), 106 - (y - 82)]
        };
        art.rect(0, y, W, 1, ((rgb[0] << 16) | (rgb[1] << 8) | rgb[2]) as u32);
    }
    for i in 0..76 {
        let (x, y) = (245 + random(239), random(60));
        art.rect(x, y, 1, 1, 0xa8e6da);
        if i % 11 == 0 {
            art.rect(x - 1, y, 3, 1, 0xD7FBF2);
            art.rect(x, y - 1, 1, 3, 0xD7FBF2);
        }
    }
    for y in -19i32..=19 {
        let w = ((19 * 19 - y * y) as f32).sqrt() as i32;
        art.rect(352 - w, 38 + y, 2 * w + 1, 1, 0xffe7a6);
    }
    for (x, y, width) in [(262, 34, 45), (318, 46, 39), (411, 25, 44), (429, 52, 68)] {
        art.rect(x, y, width, 2, 0x70B5B8);
        art.rect(x + 5, y - 2, width / 2, 2, 0x70B5B8);
    }
    for (x, y, w, c) in [
        (288, 40, 68, 0x2D617F),
        (446, 34, 63, 0x2D617F),
        (378, 58, 45, 0x337590),
        (302, 57, 50, 0x1C4565),
        (477, 47, 74, 0x1C4565),
    ] {
        for i in 0..82 - y {
            let d = (w * i) / (82 - y) + random(3);
            art.rect(x - d, y + i, 2 * d, 1, c);
            art.rect(x - d, y + i, d / 3, 1, 0x48899B);
        }
    }
    for _ in 0..130 {
        let y = 83 + random(36);
        art.rect(220 + random(260), y, 2 + random(21), 1, 0x398092);
        if y < 111 {
            art.rect(330 + random(31), y, 2 + random(21), 1, 0xf1c780);
        }
    }
    for x in 0..W {
        let h = match x {
            0..=319 => 87 + (x - 269) / 2,
            320..=365 => 111 - (x - 320) / 2,
            366..=441 => 78 + ((405 - x).abs() / 4),
            _ => 84 - (x - 441) / 3,
        };
        art.rect(x, h, 1, 130, 0x10273B);
        art.rect(x, h, 1, 3, 0x39A491);
        if random(4) == 0 {
            art.rect(x, h + 3, 1, random(13), 0x1F4654);
        }
    }
    for (x, y, h) in [
        (281, 98, 59),
        (298, 104, 41),
        (311, 111, 30),
        (374, 87, 17),
        (382, 86, 23),
        (419, 83, 16),
        (449, 83, 31),
        (465, 78, 48),
        (478, 72, 63),
    ] {
        art.pine(x, y, h);
    }
    // Beacon, copper roof, banner, windows and keeper's house.
    for y in 0..35 {
        let w = 6 + y / 10;
        art.rect(
            401 - w,
            44 + y,
            2 * w,
            1,
            if (y / 9) % 2 == 0 { 0xffe3b6 } else { 0xe57157 },
        );
        art.rect(
            401 + w / 3,
            44 + y,
            w - w / 3,
            1,
            if (y / 9) % 2 == 0 { 0xb79b9b } else { 0x9c434c },
        );
    }
    art.rect(390, 42, 22, 3, 0x202b40);
    art.rect(394, 33, 14, 9, 0x203449);
    art.rect(395, 34, 11, 7, 0xffc864);
    art.rect(396, 35, 6, 5, 0xfff3ad);
    art.rect(401, 19, 1, 11, 0x142640);
    art.rect(402, 19, 9, 5, 0xff7652);
    for i in 0..7 {
        art.rect(400 - i * 3 / 2, 26 + i, 2 + i * 3, 1, 0xcb5948);
    }
    art.rect(391, 32, 20, 2, 0x192a41);
    for y in [48, 57, 66] {
        art.rect(398, y, 3, 4, 0x333553);
    }
    art.rect(405, 69, 14, 11, 0xffe0a4);
    art.rect(408, 72, 4, 8, 0x153b49);
    for y in 0..7 {
        art.rect(411 - y * 3 / 2, 63 + y, 2 + y * 3, 1, 0xc35a4b);
    }
    for y in 0..H {
        for x in 0..320 {
            let t = ((x as f32 - 200.) / 120.).clamp(0., 1.);
            let p = ((y * W + x) * 4) as usize;
            for (i, c) in [20., 35., 50.].into_iter().enumerate() {
                art.0[p + i] = (c * (1. - t) + art.0[p + i] as f32 * t) as u8;
            }
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: W as u32,
            height: H as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        art.0,
        TextureFormat::Rgba8UnormSrgb,
        default(),
    );
    image.sampler = ImageSampler::nearest();
    image
}
