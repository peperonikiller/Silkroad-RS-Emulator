use std::io;
use std::thread;

/// Managed processes reserve stdin for their supervisor. A closed pipe also
/// requests shutdown so that a supervisor exit does not orphan the server.
pub fn on_managed_shutdown(shutdown: impl FnOnce() + Send + 'static) {
    if std::env::var("SKRILLAX_SMC_CHILD").as_deref() != Ok("1") {
        return;
    }
    thread::spawn(move || {
        let mut line = String::new();
        loop {
            line.clear();
            match io::stdin().read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) if line.trim() == "stop" => break,
                Ok(_) => {},
            }
        }
        shutdown();
    });
}

pub fn report_managed_ready() {
    if std::env::var("SKRILLAX_SMC_CHILD").as_deref() == Ok("1") {
        println!("SKRILLAX_SMC_READY");
    }
}
