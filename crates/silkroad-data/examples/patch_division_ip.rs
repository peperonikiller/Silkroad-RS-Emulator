use pk2_sync::sync::Pk2;
use std::io::Write;

const MEDIA_PK2: &str = r"D:\Projects\SR_Emulator\Silkroad\Media.pk2";
const PK2_KEY: &str = "169841";

fn parse_division_info(data: &[u8]) -> Result<(u8, Vec<(String, Vec<String>)>), String> {
    let mut pos = 0usize;
    let read_u8 = |p: &mut usize| -> Result<u8, String> {
        let b = *data.get(*p).ok_or("unexpected EOF (u8)")?;
        *p += 1;
        Ok(b)
    };
    let read_u32 = |p: &mut usize| -> Result<u32, String> {
        let slice = data.get(*p..*p + 4).ok_or("unexpected EOF (u32)")?;
        *p += 4;
        Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
    };
    let read_cstr = |p: &mut usize| -> Result<String, String> {
        let len = read_u32(p)? as usize;
        let bytes = data.get(*p..*p + len).ok_or("unexpected EOF (str)")?;
        *p += len;
        let nul = read_u8(p)?;
        if nul != 0 {
            return Err(format!("expected NUL terminator after len={len}, got 0x{nul:02X}"));
        }
        Ok(String::from_utf8_lossy(bytes).into_owned())
    };

    let locale = read_u8(&mut pos)?;
    let div_count = read_u8(&mut pos)?;
    let mut divisions = Vec::with_capacity(div_count as usize);
    for _ in 0..div_count {
        let name = read_cstr(&mut pos)?;
        let _pad = read_u8(&mut pos)?; // 0x00 separator? Wait: let's check exact byte layout!
        // Undo pad if not needed — actually let's inspect raw hex first!
        let _ = _pad;
        let ip_count = read_u8(&mut pos)?;
        let mut ips = Vec::with_capacity(ip_count as usize);
        for _ in 0..ip_count {
            ips.push(read_cstr(&mut pos)?);
        }
        divisions.push((name, ips));
    }
    Ok((locale, divisions))
}

fn encode_division_info(locale: u8, divisions: &[(String, Vec<String>)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(locale);
    out.push(divisions.len() as u8);
    for (name, ips) in divisions {
        let nb = name.as_bytes();
        out.extend_from_slice(&(nb.len() as u32).to_le_bytes());
        out.extend_from_slice(nb);
        out.push(0); // NUL
        out.push(ips.len() as u8);
        for ip in ips {
            let ib = ip.as_bytes();
            out.extend_from_slice(&(ib.len() as u32).to_le_bytes());
            out.extend_from_slice(ib);
            out.push(0); // NUL
        }
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let apply_ip = args.get(1).map(|s| s.as_str());
    let apply_port = args.get(2).map(|s| s.as_str());

    if let Some(new_ip) = apply_ip {
        let mut pk2 = Pk2::open(MEDIA_PK2, PK2_KEY).expect("open Media.pk2 read-write");
        let div_bytes = pk2.read("/DIVISIONINFO.TXT").expect("read DIVISIONINFO.TXT");
        let gate_bytes = pk2.read("/GATEPORT.TXT").expect("read GATEPORT.TXT");
        println!("BEFORE DIVISIONINFO ({} bytes): {:02X?}", div_bytes.len(), div_bytes);
        println!("BEFORE GATEPORT: {:?}", String::from_utf8_lossy(&gate_bytes));

        // Parse exact standard Silkroad DIVISIONINFO.TXT layout:
        // [locale: u8][div_count: u8] then per division:
        //   [name_len: u32][name: bytes][0x00][ip_count: u8]
        //   per ip: [ip_len: u32][ip: bytes][0x00]
        let mut pos = 0usize;
        let locale = div_bytes[pos];
        pos += 1;
        let div_count = div_bytes[pos];
        pos += 1;
        let mut divisions: Vec<(String, Vec<String>)> = Vec::new();
        for _ in 0..div_count {
            let name_len = u32::from_le_bytes(div_bytes[pos..pos + 4].try_into().unwrap()) as usize;
            pos += 4;
            let name = String::from_utf8_lossy(&div_bytes[pos..pos + name_len]).into_owned();
            pos += name_len;
            assert_eq!(div_bytes[pos], 0, "expected NUL after division name");
            pos += 1;
            let ip_count = div_bytes[pos];
            pos += 1;
            let mut ips = Vec::new();
            for _ in 0..ip_count {
                let ip_len = u32::from_le_bytes(div_bytes[pos..pos + 4].try_into().unwrap()) as usize;
                pos += 4;
                let ip = String::from_utf8_lossy(&div_bytes[pos..pos + ip_len]).into_owned();
                pos += ip_len;
                assert_eq!(div_bytes[pos], 0, "expected NUL after ip");
                pos += 1;
                ips.push(ip);
            }
            divisions.push((name, ips));
        }
        assert_eq!(pos, div_bytes.len(), "trailing bytes in DIVISIONINFO.TXT");
        println!("PARSED BEFORE: locale={locale}, divisions={divisions:?}");

        // Replace all gateway IPs with new_ip (deduplicated to 1 entry per division for clean local connect)
        let updated: Vec<(String, Vec<String>)> = divisions
            .into_iter()
            .map(|(name, _ips)| (name, vec![new_ip.to_string()]))
            .collect();
        let new_div_bytes = encode_division_info(locale, &updated);
        println!("WRITING DIVISIONINFO ({} bytes): {:02X?}", new_div_bytes.len(), new_div_bytes);
        {
            let mut f = pk2.create_file_truncate("/DIVISIONINFO.TXT").expect("open DIVISIONINFO.TXT mut");
            f.write_all(&new_div_bytes).expect("write DIVISIONINFO.TXT");
            f.flush().expect("flush DIVISIONINFO.TXT");
        }
        if let Some(port) = apply_port {
            let cur_port = String::from_utf8_lossy(&gate_bytes).trim().to_string();
            if cur_port != port {
                let mut f = pk2.create_file_truncate("/GATEPORT.TXT").expect("open GATEPORT.TXT mut");
                f.write_all(port.as_bytes()).expect("write GATEPORT.TXT");
                f.flush().expect("flush GATEPORT.TXT");
                println!("UPDATED GATEPORT: {cur_port} -> {port}");
            } else {
                println!("GATEPORT already {port}");
            }
        }
        drop(pk2);

        // Re-open read-only to verify persisted bytes
        let verify = Pk2::open_readonly(MEDIA_PK2, PK2_KEY).expect("reopen Media.pk2 readonly");
        let after_div = verify.read("/DIVISIONINFO.TXT").expect("verify DIVISIONINFO.TXT");
        let after_gate = verify.read("/GATEPORT.TXT").expect("verify GATEPORT.TXT");
        assert_eq!(after_div, new_div_bytes, "DIVISIONINFO verification mismatch");
        println!("VERIFIED AFTER DIVISIONINFO ({} bytes): {:?}", after_div.len(), String::from_utf8_lossy(&after_div));
        println!("VERIFIED AFTER GATEPORT: {:?}", String::from_utf8_lossy(&after_gate));
    } else {
        let pk2 = Pk2::open_readonly(MEDIA_PK2, PK2_KEY).expect("open Media.pk2 readonly");
        let div_bytes = pk2.read("/DIVISIONINFO.TXT").expect("read DIVISIONINFO.TXT");
        let gate_bytes = pk2.read("/GATEPORT.TXT").expect("read GATEPORT.TXT");
        println!("DIVISIONINFO ({} bytes): {:02X?}", div_bytes.len(), div_bytes);
        println!("DIVISIONINFO ASCII: {:?}", String::from_utf8_lossy(&div_bytes));
        println!("GATEPORT ({} bytes): {:?}", gate_bytes.len(), String::from_utf8_lossy(&gate_bytes));
        let _ = parse_division_info(&div_bytes);
    }
}
