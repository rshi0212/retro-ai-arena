//! A stable display palette for the 64 PPU colour indices, not a CRT simulation.

const COLORS: [u32; 64] = [
    0x626262, 0x132554, 0x223385, 0x442d91, 0x651976, 0x751146, 0x761507, 0x602c00, 0x474000,
    0x235300, 0x045d17, 0x005644, 0x10475c, 0x050c1b, 0x050c1b, 0x050c1b, 0xa4a4a4, 0x1854b0,
    0x3553ac, 0x784aaa, 0xad309b, 0xc52a5e, 0xf35d39, 0xab5114, 0x876b0b, 0x52871a, 0x288e37,
    0x068968, 0x007a9a, 0x080e20, 0x080e20, 0x080e20, 0xf7fbfb, 0x61d6ec, 0x709cff, 0xab7ffc,
    0xf176df, 0xf76b9f, 0xfe846d, 0xfdab54, 0xffcc48, 0xb7dd50, 0x83d77b, 0x58deb2, 0x51cdda,
    0x535353, 0x080e20, 0x080e20, 0xfff9e7, 0xb2e6ff, 0xc7d6ff, 0xd9c7ff, 0xf4befe, 0xffbfd5,
    0xffcebb, 0xffdfae, 0xffefb7, 0xe0f6b6, 0xc3f8cd, 0xaef9eb, 0xafeef6, 0xb4b4b4, 0x080e20,
    0x080e20,
];

pub fn encode(indices: &[u8]) -> Result<Vec<u8>, String> {
    if indices.len() != 256 * 240 || indices.iter().any(|v| *v > 63) {
        return Err("invalid NES frame".into());
    }
    let mut bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut bytes, 256, 240);
        enc.set_color(png::ColorType::Indexed);
        enc.set_depth(png::BitDepth::Eight);
        let mut palette = Vec::with_capacity(192);
        for color in COLORS {
            palette.extend_from_slice(&color.to_be_bytes()[1..]);
        }
        enc.set_palette(palette);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer
            .write_image_data(indices)
            .map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())?;
    }
    Ok(bytes)
}

#[test]
fn png_dimensions_and_bounds() {
    let mut pixels = vec![1; 256 * 240];
    let png = encode(&pixels).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&png[16..24], &[0, 0, 1, 0, 0, 0, 0, 240]);
    pixels[4] = 64;
    assert!(encode(&pixels).is_err());
    assert!(encode(&pixels[..32]).is_err());
}
