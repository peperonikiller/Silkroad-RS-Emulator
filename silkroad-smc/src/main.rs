use silkroad_smc::client::{format_launcher_news_report, format_status_report, SmcClient};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let url = std::env::var("SILKROAD_SMC_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:15900".to_string());
    let token = std::env::var("SILKROAD_SMC_TOKEN")
        .expect("Set SILKROAD_SMC_TOKEN from your local shard configuration");

    let client = SmcClient::new(url, token);
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("Failed to create SMC tokio runtime");

    if args.iter().any(|a| a == "--status") {
        match rt.block_on(client.fetch_status()) {
            Ok(st) => println!("{}", format_status_report(&st)),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            },
        }
        return;
    }

    if args.iter().any(|a| a == "--news-list") {
        match rt.block_on(client.fetch_launcher_news()) {
            Ok(items) => println!("{}", format_launcher_news_report(&items)),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            },
        }
        return;
    }

    if let Some(pos) = args.iter().position(|a| a == "--news-add") {
        if let (Some(cat), Some(title), Some(body)) = (args.get(pos + 1), args.get(pos + 2), args.get(pos + 3)) {
            let color = args
                .iter()
                .position(|a| a == "--color")
                .and_then(|c| args.get(c + 1))
                .map(|s| s.as_str())
                .unwrap_or("#FFFF00");
            match rt.block_on(client.create_launcher_news(cat, title, body, true, color)) {
                Ok(item) => println!("Published Launcher Notice #{} (color={color}): {}", item.id, item.title),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                },
            }
            return;
        }
        eprintln!("Usage: silkroad-smc --news-add <category> <title> <body> [--color #FFFF00]");
        std::process::exit(2);
    }

    if let Some(pos) = args.iter().position(|a| a == "--news-toggle") {
        if let (Some(id_s), Some(vis_s)) = (args.get(pos + 1), args.get(pos + 2)) {
            if let (Ok(id), Ok(vis)) = (id_s.parse::<i32>(), vis_s.parse::<bool>()) {
                match rt.block_on(client.toggle_launcher_news(id, vis)) {
                    Ok(item) => println!("Launcher Notice #{} visible={}", item.id, item.visible),
                    Err(e) => {
                        eprintln!("{e}");
                        std::process::exit(1);
                    },
                }
                return;
            }
        }
        eprintln!("Usage: silkroad-smc --news-toggle <id> <true|false>");
        std::process::exit(2);
    }

    if let Some(pos) = args.iter().position(|a| a == "--news-del") {
        if let Some(id_s) = args.get(pos + 1) {
            if let Ok(id) = id_s.parse::<i32>() {
                match rt.block_on(client.delete_launcher_news(id)) {
                    Ok(_) => println!("Deleted Launcher Notice #{id}"),
                    Err(e) => {
                        eprintln!("{e}");
                        std::process::exit(1);
                    },
                }
                return;
            }
        }
        eprintln!("Usage: silkroad-smc --news-del <id>");
        std::process::exit(2);
    }

    if let Some(pos) = args.iter().position(|a| a == "--notice") {
        if let Some(msg) = args.get(pos + 1) {
            match rt.block_on(client.send_notice(msg)) {
                Ok(ack) => println!("Notice sent to {} nodes.", ack.notified_nodes),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                },
            }
            return;
        }
    }

    if let Some(pos) = args.iter().position(|a| a == "--bind") {
        if let Some(spec) = args.get(pos + 1) {
            if let Some((area, id_s)) = spec.split_once('=') {
                if let Ok(gs_id) = id_s.parse::<u16>() {
                    match rt.block_on(client.set_region_bind(area, gs_id)) {
                        Ok(_) => println!("Updated {area} => AssocServer={gs_id}"),
                        Err(e) => {
                            eprintln!("{e}");
                            std::process::exit(1);
                        },
                    }
                    return;
                }
            }
        }
    }

    #[cfg(windows)]
    silkroad_smc::win32_gui::native::launch_windows_gui(client, rt);

    #[cfg(not(windows))]
    {
        match rt.block_on(client.fetch_status()) {
            Ok(st) => println!("{}", format_status_report(&st)),
            Err(e) => eprintln!("{e}"),
        }
    }
}
