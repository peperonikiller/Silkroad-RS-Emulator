use pk2_sync::sync::Pk2;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const CLIENT_DIR: &str = r"D:\Projects\SR_Emulator\Silkroad";
const PK2_KEY: &str = "169841";

fn check_archive(name: &str, list_recent: bool) {
    let path = format!("{CLIENT_DIR}\\{name}");
    print!("Checking {name}... ");
    match Pk2::open_readonly(&path, PK2_KEY) {
        Ok(pk2) => {
            let mut total_files = 0usize;
            let mut recent: Vec<(String, u32, u64)> = Vec::new();
            // 2026-01-01T00:00:00Z = 1767225600
            let cutoff = UNIX_EPOCH + Duration::from_secs(1767225600);
            let res = pk2.for_each_file("/", |p, f| {
                total_files += 1;
                if list_recent {
                    if let Some(mt) = f.modify_time() {
                        if mt >= cutoff {
                            let secs = mt.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
                            recent.push((p.display().to_string(), f.size(), secs));
                        }
                    }
                }
                Ok(())
            });
            match res {
                Ok(()) => println!("OK ({total_files} files)"),
                Err(e) => println!("WALK ERROR after {total_files} files: {e}"),
            }
            if !recent.is_empty() {
                recent.sort_by_key(|x| std::cmp::Reverse(x.2));
                println!("  Recent (2026+) files in {name} ({} total, showing top 25):", recent.len());
                for (p, sz, ts) in recent.iter().take(25) {
                    println!("    {p} ({sz} bytes, unix={ts})");
                }
            }
            if name == "Media.pk2" {
                if let Ok(sv) = pk2.read("/SV.T") {
                    println!("  SV.T ({} bytes): {:02X?}", sv.len(), sv);
                }
                if let Ok(div) = pk2.read("/DIVISIONINFO.TXT") {
                    println!("  DIVISIONINFO.TXT ({} bytes): {:?}", div.len(), String::from_utf8_lossy(&div));
                }
                if let Ok(gp) = pk2.read("/GATEPORT.TXT") {
                    println!("  GATEPORT.TXT: {:?}", String::from_utf8_lossy(&gp));
                }
            }
        },
        Err(e) => println!("OPEN FAILED: {e}"),
    }
    let _ = SystemTime::now();
}

fn main() {
    check_archive("Media.pk2", true);
    check_archive("Data.pk2", true);
    check_archive("Map.pk2", false);
    check_archive("Particles.pk2", false);
    check_archive("Music.pk2", false);
}
