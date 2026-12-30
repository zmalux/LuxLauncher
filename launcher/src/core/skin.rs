//! Reads, draws and changes the player's skin.

use std::fs;

use image::RgbaImage;
use image::imageops::{flip_horizontal, overlay};

use super::account::Session;
use super::catalog::{self, Kind, Source};
use super::http;
use super::installation::Installation;
use super::job::{Job, Result};

/// Reads a skin, refusing what Minecraft would refuse.
pub fn read(data: &[u8]) -> Result<RgbaImage> {
    let wrong = "Escolha uma imagem PNG de skin com até 1 MB.";
    if !data.starts_with(b"\x89PNG\r\n\x1a\n") || data.len() < 33 || data.len() > 1 << 20 {
        return Err(wrong.into());
    }
    let number = |at: usize| u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
    if number(16) != 64 || !matches!(number(20), 32 | 64) {
        return Err("A skin precisa ter 64 × 64 ou 64 × 32 pixels.".into());
    }
    Ok(image::load_from_memory_with_format(data, image::ImageFormat::Png).map_err(|_| wrong)?.to_rgba8())
}

fn part(skin: &RgbaImage, (x, y, width, height): (u32, u32, u32, u32)) -> RgbaImage {
    image::imageops::crop_imm(skin, x, y, width, height).to_image()
}

/// The character seen from the front, 16 × 32 pixels, with the outer layer on top.
pub fn front(skin: &RgbaImage, slim: bool) -> RgbaImage {
    let mut out = RgbaImage::new(16, 32);
    let arm = if slim { 3 } else { 4 };
    let left = i64::from(4 - arm);
    let mut put = |area, x, y| overlay(&mut out, &part(skin, area), x, y);
    put((8, 8, 8, 8), 4, 0);
    put((20, 20, 8, 12), 4, 8);
    put((44, 20, arm, 12), left, 8);
    put((4, 20, 4, 12), 4, 20);
    if skin.height() == 64 {
        for (area, x, y) in [
            ((36, 52, arm, 12), 12, 8),
            ((20, 52, 4, 12), 8, 20),
            ((20, 36, 8, 12), 4, 8),
            ((44, 36, arm, 12), left, 8),
            ((52, 52, arm, 12), 12, 8),
            ((4, 36, 4, 12), 4, 20),
            ((4, 52, 4, 12), 8, 20),
        ] {
            put(area, x, y);
        }
    } else {
        // Old skins have only one arm and one leg, which the other side mirrors.
        overlay(&mut out, &flip_horizontal(&part(skin, (44, 20, 4, 12))), 12, 8);
        overlay(&mut out, &flip_horizontal(&part(skin, (4, 20, 4, 12))), 8, 20);
    }
    overlay(&mut out, &part(skin, (40, 8, 8, 8)), 4, 0);
    out
}

pub fn face(skin: &RgbaImage) -> RgbaImage {
    let mut out = part(skin, (8, 8, 8, 8));
    overlay(&mut out, &part(skin, (40, 8, 8, 8)), 0, 0);
    out
}

/// The account's current skin, or nothing when it can't be read.
pub fn download(url: &str) -> Option<RgbaImage> {
    let host = url.strip_prefix("https://")?.split('/').next()?;
    if !host.ends_with(".minecraft.net") {
        return None;
    }
    read(&http::bytes(url).ok()?).ok()
}

pub fn upload(session: &Session, skin: &[u8], slim: bool) -> Result<()> {
    const EDGE: &str = "LuxLauncher-7d1f0c52b9";
    let variant = if slim { "slim" } else { "classic" };
    let mut body = format!(
        "--{EDGE}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{variant}\r\n--{EDGE}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\nContent-Type: image/png\r\n\r\n"
    )
    .into_bytes();
    body.extend(skin);
    body.extend(format!("\r\n--{EDGE}--\r\n").bytes());
    let request = http::request("POST", "https://api.minecraftservices.com/minecraft/profile/skins")
        .header("Authorization", format!("Bearer {}", session.token))
        .header("Content-Type", format!("multipart/form-data; boundary={EDGE}"));
    match http::answer(http::build(request, body)?)? {
        (200..300, _) => Ok(()),
        (code, _) => Err(format!("O Minecraft recusou a skin (HTTP {code}).").into()),
    }
}

/// Offline accounts have no skin server, so CustomSkinLoader shows the picture on this PC.
pub fn apply_offline(item: &Installation, nickname: &str, skin: &[u8], job: &Job) -> Result<()> {
    let file = catalog::file_of(Source::Modrinth, "customskinloader", Kind::Mod, Some(&item.minecraft), Some(item.loader))?;
    catalog::download(&file, &item.folder().join("mods"), job, "Baixando o CustomSkinLoader")?;
    let skins = item.folder().join("CustomSkinLoader/LocalSkin/skins");
    fs::create_dir_all(&skins)?;
    fs::write(skins.join(format!("{nickname}.png")), skin)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_each_kind_of_skin() {
        let mut skin = RgbaImage::new(64, 64);
        skin.put_pixel(8, 8, image::Rgba([1, 2, 3, 255])); // first pixel of the face
        skin.put_pixel(36, 52, image::Rgba([9, 9, 9, 255])); // first pixel of the other arm
        skin.put_pixel(44, 20, image::Rgba([5, 5, 5, 255])); // first pixel of the arm
        assert_eq!(front(&skin, false).get_pixel(4, 0).0, [1, 2, 3, 255]);
        assert_eq!(front(&skin, false).get_pixel(12, 8).0[0], 9);
        assert_eq!((front(&skin, false).get_pixel(0, 8).0[0], front(&skin, true).get_pixel(1, 8).0[0]), (5, 5));
        let old = part(&skin, (0, 0, 64, 32));
        assert_eq!(front(&old, false).get_pixel(15, 8).0[0], 5);
        assert_eq!(face(&skin).get_pixel(0, 0).0, [1, 2, 3, 255]);
        assert!(read(b"no").is_err());
    }
}
