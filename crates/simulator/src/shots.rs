//! A picture of each screen, without a window.

use std::fs::{File, create_dir_all};
use std::io::{self, BufWriter};
use std::path::Path;

use open_cardputer_face::{Canvas, HEIGHT, WIDTH, demo};

/// The screen as the bytes of a PNG, each pixel as large as `scale` pixels.
pub fn encode(canvas: &Canvas, scale: usize) -> io::Result<Vec<u8>> {
    let scale = scale.max(1);
    let (width, height) = (WIDTH * scale, HEIGHT * scale);
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut data = Vec::with_capacity(width * height * 3);
    for y in 0..height {
        for x in 0..width {
            data.extend(canvas.rgb(x / scale, y / scale));
        }
    }
    let mut writer = encoder.write_header().map_err(io::Error::other)?;
    writer.write_image_data(&data).map_err(io::Error::other)?;
    writer.finish().map_err(io::Error::other)?;
    Ok(bytes)
}

/// Writes `<name>.png` for every screen into the folder, and tells how many.
pub fn write_all(dir: &Path, scale: usize) -> io::Result<usize> {
    create_dir_all(dir)?;
    let screens = demo::screens();
    for (name, mut face) in screens {
        let mut canvas = Canvas::new();
        face.draw(&mut canvas);
        let bytes = encode(&canvas, scale)?;
        io::copy(
            &mut bytes.as_slice(),
            &mut BufWriter::new(File::create(dir.join(format!("{name}.png")))?),
        )?;
    }
    Ok(demo::screens().len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_picture_of_each_screen() {
        let dir = std::env::temp_dir().join(format!("cardputer-shots-{}", std::process::id()));
        let count = write_all(&dir, 2).expect("written");
        assert!(count >= 20);
        let bytes = std::fs::read(dir.join("room.png")).expect("room");
        let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        let reader = decoder.read_info().expect("png");
        assert_eq!((reader.info().width, reader.info().height), (480, 270));
        std::fs::remove_dir_all(dir).expect("clean");
    }
}
