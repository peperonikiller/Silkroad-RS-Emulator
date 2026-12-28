//! Export dungeon minimaps from the operator's Media.pk2 for the web panel.
//! cargo run -p silkroad-agent --example dungeon_tiles -- <Media.pk2> <private-output-folder> [Data.pk2]
use std::io::Read;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(args.next().ok_or("missing Media.pk2")?, "169841")?;
    let output = PathBuf::from(args.next().ok_or("missing output folder")?);
    std::fs::create_dir_all(&output)?;
    let mut bytes = Vec::new();
    media
        .open_file("/server_dep/silkroad/textdata/dungeonmap.txt")?
        .read_to_end(&mut bytes)?;
    let words: Vec<_> = bytes
        .chunks_exact(2)
        .map(|p| u16::from_le_bytes([p[0], p[1]]))
        .collect();
    for line in String::from_utf16(&words)?.trim_start_matches('\u{feff}').lines() {
        let cols: Vec<_> = line.split('\t').collect();
        if cols.len() < 18 {
            continue;
        }
        let map: u16 = cols[0].parse()?;
        let region: u16 = cols[5].parse()?;
        let dir = match region {
            32769 => "donwhang",
            32770..=32775 => "jinsi",
            32778..=32784 => "egypt",
            32785 => "fort_dungeon",
            32786 => "flame_dungeon",
            32787..=32790 => "jupiter",
            32793 => "arabia",
            32795 | 32796 => "secret",
            _ => continue,
        };
        let prefix = match region {
            32795 => "ln_secret_tomb_top",
            32796 => "ln_secret_tomb_bottom",
            _ => cols[17],
        };
        let mut count = 0;
        for x in cols[10].parse::<u16>()?..=cols[12].parse()? {
            for y in cols[13].parse::<u16>()?..=cols[11].parse()? {
                let path = format!("/minimap_d/{dir}/{prefix}_{x}x{y}.ddj");
                // The client leaves a number of border cells untextured.
                let Ok(file) = media.open_file(&path) else { continue };
                let mut bytes = Vec::new();
                file.take(1 << 20).read_to_end(&mut bytes)?;
                if !bytes.starts_with(b"JMXVDDJ 1000") || bytes.len() < 148 {
                    return Err(format!("Bad DDJ header in {path}").into());
                }
                let mut dds = dds::Decoder::new(&bytes[20..])?;
                let size = dds.main_size();
                if !(1..=512).contains(&size.width) || size.height != size.width || !dds.layout().is_texture() {
                    return Err(format!("Unexpected texture in {path}").into());
                }
                let mut rgba = vec![0; (size.width * size.height * 4) as usize];
                let view =
                    dds::ImageViewMut::new(&mut rgba, size, dds::ColorFormat::RGBA_U8).ok_or("bad texture size")?;
                dds.read_surface(view)?;
                let mut png = Vec::new();
                let mut enc = png::Encoder::new(&mut png, size.width, size.height);
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                enc.write_header()?.write_image_data(&rgba)?;
                std::fs::write(output.join(format!("{map}-{x}-{y}.png")), png)?;
                count += 1;
            }
        }
        println!("{map}: {count} tiles");
    }
    if let Some(path) = args.next() {
        let data = pk2_sync::sync::readonly::Pk2::open_readonly(path, "169841")?;
        shadows_floor(&data, &output)?;
    }
    Ok(())
}

// Vicious Shadows has no minimap artwork in 1.696. Rasterize the same
// walkable triangles used for navigation, without any instance or actor state.
fn shadows_floor(data: &dyn silkroad_navmesh::FileLoader, output: &std::path::Path) -> std::io::Result<()> {
    use silkroad_navmesh::dungeon::DungeonMesh;
    let (_, path) = DungeonMesh::list(data)?
        .into_iter()
        .find(|(region, _)| region.id() == 0x801a)
        .ok_or_else(|| std::io::Error::other("Missing Vicious Shadows"))?;
    let mesh = DungeonMesh::load(data, &path)?;
    for x in 115i32..=140 {
        for y in 115i32..=140 {
            let mut rgba = Vec::with_capacity(192 * 192 * 4);
            let mut any = false;
            for row in 0..192 {
                for col in 0..192 {
                    let a = ((x - 128) * 192 + col) as f32 * 10. + 5.;
                    let b = ((y - 128) * 192 + 191 - row) as f32 * 10. + 5.;
                    let color = if mesh.heights(a, b).next().is_none() {
                        [0, 0, 0, 0]
                    } else {
                        any = true;
                        if [(10., 0.), (-10., 0.), (0., 10.), (0., -10.)]
                            .iter()
                            .any(|(dx, dz)| mesh.heights(a + dx, b + dz).next().is_none())
                        {
                            [211, 170, 98, 255]
                        } else {
                            [96, 85, 70, 255]
                        }
                    };
                    rgba.extend_from_slice(&color);
                }
            }
            if any {
                let file = std::fs::File::create(output.join(format!("2025-{x}-{y}.png")))?;
                let mut enc = png::Encoder::new(file, 192, 192);
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                enc.write_header()?.write_image_data(&rgba)?;
            }
        }
    }
    Ok(())
}
