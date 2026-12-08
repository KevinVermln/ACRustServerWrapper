//! Starten en stoppen van AssettoServer.exe met live console-output.

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

const MAX_LOG_LINES: usize = 5000;

pub type SharedLog = Arc<Mutex<Vec<String>>>;

pub struct RunningServer {
    child: Child,
    pub started: Instant,
}

impl RunningServer {
    /// Start de exe met de servermap als werkmap: AssettoServer zoekt
    /// `cfg/`, `content/` en `plugins/` relatief vanaf daar.
    pub fn spawn(folder: &Path, exe: &Path, log: SharedLog) -> std::io::Result<Self> {
        let mut cmd = Command::new(exe);
        cmd.current_dir(folder)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd.spawn()?;
        push(&log, t!("act.log.spawned", exe = exe.display(), dir = folder.display()));
        if let Some(out) = child.stdout.take() {
            pipe_to_log(out, log.clone(), "");
        }
        if let Some(err) = child.stderr.take() {
            pipe_to_log(err, log.clone(), "[stderr] ");
        }
        Ok(Self {
            child,
            started: Instant::now(),
        })
    }

    /// `Some(status)` als het proces gestopt is.
    pub fn poll(&mut self) -> Option<ExitStatus> {
        self.child.try_wait().ok().flatten()
    }

    pub fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for RunningServer {
    fn drop(&mut self) {
        if self.poll().is_none() {
            self.stop();
        }
    }
}

pub fn push(log: &SharedLog, line: String) {
    if let Ok(mut l) = log.lock() {
        l.push(line);
        let len = l.len();
        if len > MAX_LOG_LINES {
            l.drain(0..len - MAX_LOG_LINES);
        }
    }
}

fn pipe_to_log<R: Read + Send + 'static>(reader: R, log: SharedLog, prefix: &'static str) {
    std::thread::spawn(move || {
        let reader = BufReader::new(reader);
        for line in reader.split(b'\n').map_while(Result::ok) {
            let text = String::from_utf8_lossy(&line);
            // Kaderlijnen komen in de OEM-codepagina binnen; vervang de ongeldige tekens.
            let text = strip_ansi(text.trim_end_matches('\r')).replace('\u{FFFD}', "─");
            push(&log, format!("{prefix}{text}"));
        }
    });
}

/// Zoekt in de log naar `Server invite link: ...?ip=X&httpPort=Y` en bouwt
/// daar een Content Manager-deellink van.
pub fn find_invite_link(log: &SharedLog, from: usize) -> Option<String> {
    let lines = log.lock().ok()?;
    let line = lines
        .iter()
        .skip(from.min(lines.len()))
        .rev()
        .find(|l| l.contains("invite link:"))?;
    let query = line.split_once('?')?.1;
    let mut ip = None;
    let mut port = None;
    for pair in query.split('&') {
        // Parameters zonder '=' overslaan in plaats van het hele lezen te laten mislukken.
        let Some((k, v)) = pair.split_once('=') else { continue };
        let v = v.split_whitespace().next().unwrap_or(v);
        match k {
            "ip" => ip = Some(v.to_string()),
            "httpPort" => port = Some(v.to_string()),
            _ => {}
        }
    }
    Some(format!(
        "https://acstuff.club/s/q:race/online/join?ip={}&httpPort={}",
        ip?, port?
    ))
}

/// Haalt ANSI-kleurcodes uit de console-output.
fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for c2 in chars.by_ref() {
                    if c2.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn builds_invite_link() {
        let log = std::sync::Arc::new(std::sync::Mutex::new(vec![
            "[20:36:14 INF] Loaded 6 cars".to_string(),
            "[20:36:14 INF] Server invite link: https://acstuff.ru/s/q:race/online/join?ip=1.2.3.4&httpPort=8150".to_string(),
        ]));
        assert_eq!(
            super::find_invite_link(&log, 0).as_deref(),
            Some("https://acstuff.club/s/q:race/online/join?ip=1.2.3.4&httpPort=8150")
        );
        // Regels van een eerdere run worden genegeerd.
        assert_eq!(super::find_invite_link(&log, 2), None);
    }

    #[test]
    fn strips_ansi() {
        assert_eq!(super::strip_ansi("\u{1b}[32mINF\u{1b}[0m ok"), "INF ok");
        assert_eq!(super::strip_ansi("\u{1b}[1;31mERR"), "ERR");
        // Losse ESC zonder '[' verdwijnt, de rest blijft.
        assert_eq!(super::strip_ansi("a\u{1b}b"), "ab");
        assert_eq!(super::strip_ansi("geen codes"), "geen codes");
    }

    fn log(lines: &[&str]) -> super::SharedLog {
        std::sync::Arc::new(std::sync::Mutex::new(lines.iter().map(|s| s.to_string()).collect()))
    }

    #[test]
    fn invite_link_variants() {
        // Laatste regel wint; volgorde van parameters maakt niet uit; tekst na de poort valt weg.
        let l = log(&[
            "Server invite link: https://acstuff.ru/s/q:race/online/join?ip=1.1.1.1&httpPort=1",
            "[INF] Server invite link: https://acstuff.ru/s/q:race/online/join?httpPort=8081&ip=5.6.7.8 (copy this)",
        ]);
        assert_eq!(
            super::find_invite_link(&l, 0).as_deref(),
            Some("https://acstuff.club/s/q:race/online/join?ip=5.6.7.8&httpPort=8081")
        );
        // Start voorbij het einde: geen link.
        assert_eq!(super::find_invite_link(&l, 99), None);
        // Zonder poort of zonder query: geen link.
        assert_eq!(super::find_invite_link(&log(&["invite link: x?ip=1.2.3.4"]), 0), None);
        assert_eq!(super::find_invite_link(&log(&["invite link: none"]), 0), None);
        // Een parameter zonder '=' wordt overgeslagen.
        assert_eq!(
            super::find_invite_link(&log(&["invite link: x?ip=1.2.3.4&flag&httpPort=8"]), 0).as_deref(),
            Some("https://acstuff.club/s/q:race/online/join?ip=1.2.3.4&httpPort=8")
        );
        // Hoofdlettergevoelig: "Invite Link:" telt niet.
        assert_eq!(super::find_invite_link(&log(&["Invite Link: x?ip=1&httpPort=2"]), 0), None);
    }

    #[test]
    fn push_caps_log() {
        let l = log(&[]);
        for i in 0..super::MAX_LOG_LINES + 3 {
            super::push(&l, format!("{i}"));
        }
        let v = l.lock().unwrap();
        assert_eq!(v.len(), super::MAX_LOG_LINES);
        assert_eq!(v[0], "3");
        assert_eq!(v.last().unwrap(), &format!("{}", super::MAX_LOG_LINES + 2));
    }
}
