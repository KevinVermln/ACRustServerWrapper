//! Kleine downloadserver in de wrapper voor content-zips.
//!
//! AssettoServer 0.0.54 kan zelf nog geen zips aanbieden; daarom zet de wrapper
//! een link `http://<publiek adres>:<poort>/<server>/<zip>` in content.json en
//! serveert die bestanden hier. Alleen geregistreerde bestanden zijn op te vragen.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone)]
struct Published {
    path: PathBuf,
    /// Bytes per seconde; 0 = onbeperkt.
    limit: u64,
}

#[derive(Default)]
pub struct FileHost {
    port: u16,
    files: Arc<Mutex<HashMap<String, Published>>>,
    running: bool,
}

impl FileHost {
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Start de listener (eenmalig). Bij een andere poort is een herstart van de wrapper nodig.
    pub fn ensure_started(&mut self, port: u16) -> Result<(), String> {
        if self.running {
            if self.port != port {
                return Err(format!(
                    "De downloadserver draait al op poort {}; herstart de wrapper om poort {port} te gebruiken.",
                    self.port
                ));
            }
            return Ok(());
        }
        let listener = TcpListener::bind(("0.0.0.0", port))
            .map_err(|e| format!("Downloadserver kan poort {port} niet openen: {e}"))?;
        self.port = port;
        self.running = true;
        let files = self.files.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let files = files.clone();
                std::thread::spawn(move || {
                    let _ = handle(stream, &files);
                });
            }
        });
        Ok(())
    }

    /// Maakt een bestand beschikbaar op `url_path` (bijv. `/mettet/car_x.zip`).
    pub fn publish(&self, url_path: &str, path: PathBuf, limit: u64) {
        self.files
            .lock()
            .unwrap()
            .insert(url_path.to_string(), Published { path, limit });
    }
}

fn respond(stream: &mut TcpStream, status: &str) -> std::io::Result<()> {
    write!(stream, "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
}

fn handle(mut stream: TcpStream, files: &Arc<Mutex<HashMap<String, Published>>>) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(15)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;
    let mut range_start: Option<u64> = None;
    let mut header_bytes = 0;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        header_bytes += n;
        if n == 0 || line == "\r\n" || line == "\n" || header_bytes > 16 * 1024 {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("range") {
                // Alleen "bytes=N-" (hervatten van een download).
                range_start = v
                    .trim()
                    .strip_prefix("bytes=")
                    .and_then(|r| r.split('-').next())
                    .and_then(|s| s.trim().parse().ok());
            }
        }
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    let path = target.split('?').next().unwrap_or("/");
    if method != "GET" && method != "HEAD" {
        return respond(&mut stream, "405 Method Not Allowed");
    }
    let Some(item) = files.lock().unwrap().get(path).cloned() else {
        return respond(&mut stream, "404 Not Found");
    };
    let Ok(mut file) = std::fs::File::open(&item.path) else {
        return respond(&mut stream, "404 Not Found");
    };
    let len = file.metadata()?.len();
    let start = range_start.filter(|&s| s < len).unwrap_or(0);
    let name = item.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let status = if start > 0 { "206 Partial Content" } else { "200 OK" };
    let mut head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/zip\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nContent-Disposition: attachment; filename=\"{name}\"\r\nConnection: close\r\n",
        len - start
    );
    if start > 0 {
        head += &format!("Content-Range: bytes {start}-{}/{len}\r\n", len - 1);
    }
    head += "\r\n";
    stream.write_all(head.as_bytes())?;
    if method == "HEAD" {
        return Ok(());
    }
    file.seek(SeekFrom::Start(start))?;
    let mut buf = vec![0u8; 64 * 1024];
    let began = Instant::now();
    let mut sent = 0u64;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        stream.write_all(&buf[..n])?;
        sent += n as u64;
        if item.limit > 0 {
            let should = Duration::from_secs_f64(sent as f64 / item.limit as f64);
            let elapsed = began.elapsed();
            if should > elapsed {
                std::thread::sleep(should - elapsed);
            }
        }
    }
    stream.flush()
}

/// Publiek IPv4-adres opvragen (zelfde soort check als AssettoServer bij het starten doet).
pub fn detect_public_ip() -> Result<String, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(5))
        .user_agent("ac-server-wrapper")
        .build();
    let ip = agent
        .get("https://api.ipify.org")
        .call()
        .map_err(|e| format!("Publiek IP-adres niet gevonden: {e}"))?
        .into_string()
        .map_err(|e| e.to_string())?;
    let ip = ip.trim().to_string();
    if ip.parse::<std::net::Ipv4Addr>().is_ok() {
        Ok(ip)
    } else {
        Err(format!("Onverwacht antwoord bij IP-check: {ip}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serves_only_published_files_with_range() {
        let dir = std::env::temp_dir().join("acw_filehost_test");
        let _ = std::fs::create_dir_all(&dir);
        let f = dir.join("x.zip");
        std::fs::write(&f, b"0123456789").unwrap();
        let mut host = FileHost::default();
        // Vrije poort zoeken
        let port = TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();
        host.ensure_started(port).unwrap();
        host.publish("/srv/x.zip", f, 0);
        let get = |path: &str, extra: &str| -> String {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            write!(s, "GET {path} HTTP/1.1\r\nHost: x\r\n{extra}\r\n").unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).unwrap();
            out
        };
        let ok = get("/srv/x.zip", "");
        assert!(ok.starts_with("HTTP/1.1 200"));
        assert!(ok.ends_with("0123456789"));
        let part = get("/srv/x.zip", "Range: bytes=4-\r\n");
        assert!(part.starts_with("HTTP/1.1 206"));
        assert!(part.ends_with("456789"));
        assert!(get("/srv/../secret", "").starts_with("HTTP/1.1 404"));
        assert!(get("/srv/x.zip?password=1", "").starts_with("HTTP/1.1 200"));
    }
}
