//! RCON-client (Source RCON-protocol) voor AssettoServer: kick, ban en chat vanuit de wrapper.
//!
//! AssettoServer 0.0.54 luistert op `RconPort` (extra_cfg.yml, 0 = uit) en accepteert het
//! ADMIN_PASSWORD uit server_cfg.ini. De commando's zijn dezelfde als de admin-chatcommando's:
//! `kick_id <slot> [reden]`, `ban_id <slot> [reden]`, `say <tekst>`, `pit`, `whois`...
//! Er is geen `unban`; daarvoor haalt de wrapper het Steam-ID uit `blacklist.txt`.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const AUTH: i32 = 3;
const AUTH_RESPONSE: i32 = 2;
const EXEC: i32 = 2;
const RESPONSE: i32 = 0;

fn packet(id: i32, kind: i32, body: &str) -> Vec<u8> {
    let mut v = Vec::with_capacity(14 + body.len());
    v.extend_from_slice(&((body.len() + 10) as i32).to_le_bytes());
    v.extend_from_slice(&id.to_le_bytes());
    v.extend_from_slice(&kind.to_le_bytes());
    v.extend_from_slice(body.as_bytes());
    v.extend_from_slice(&[0, 0]);
    v
}

/// Leest één pakket: (id, type, tekst).
fn read_packet(r: &mut impl Read) -> std::io::Result<(i32, i32, String)> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len)?;
    let len = i32::from_le_bytes(len);
    if !(10..=1 << 20).contains(&len) {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, format!("bad packet size {len}")));
    }
    let mut buf = vec![0u8; len as usize];
    r.read_exact(&mut buf)?;
    let id = i32::from_le_bytes(buf[0..4].try_into().unwrap());
    let kind = i32::from_le_bytes(buf[4..8].try_into().unwrap());
    let body = String::from_utf8_lossy(&buf[8..buf.len() - 2]).trim_end_matches('\0').to_string();
    Ok((id, kind, body))
}

/// Voert één commando uit en geeft het antwoord van de server terug.
pub fn exec(port: u16, password: &str, command: &str) -> Result<String, String> {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).map_err(|e| t!("rcon.err_connect", port = port, err = e).to_string())?;
    s.set_read_timeout(Some(Duration::from_secs(5))).ok();
    s.set_write_timeout(Some(Duration::from_secs(5))).ok();
    s.write_all(&packet(1, AUTH, password)).map_err(|e| e.to_string())?;
    // Sommige servers sturen eerst een leeg RESPONSE-pakket; wacht op AUTH_RESPONSE.
    loop {
        let (id, kind, _) = read_packet(&mut s).map_err(|e| t!("rcon.err_read", err = e).to_string())?;
        if kind == AUTH_RESPONSE {
            if id == -1 {
                return Err(t!("rcon.err_auth").to_string());
            }
            break;
        }
    }
    s.write_all(&packet(2, EXEC, command)).map_err(|e| e.to_string())?;
    let (_, kind, body) = read_packet(&mut s).map_err(|e| t!("rcon.err_read", err = e).to_string())?;
    if kind != RESPONSE {
        return Err(format!("unexpected packet type {kind}"));
    }
    Ok(body)
}

/// Commando's die de UI stuurt.
pub fn kick(slot: u8, reason: &str) -> String {
    format!("kick_id {slot} {}", one_line(reason)).trim_end().to_string()
}

pub fn ban(slot: u8, reason: &str) -> String {
    format!("ban_id {slot} {}", one_line(reason)).trim_end().to_string()
}

pub fn say(text: &str) -> String {
    format!("say {}", one_line(text))
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Steam-ID's in blacklist.txt (regels met alleen cijfers; commentaar blijft staan).
pub fn banned_ids(server: &Path) -> Vec<String> {
    std::fs::read_to_string(server.join("blacklist.txt"))
        .unwrap_or_default()
        .lines()
        .map(|l| l.split('#').next().unwrap_or("").trim().to_string())
        .filter(|l| !l.is_empty() && l.chars().all(|c| c.is_ascii_digit()))
        .collect()
}

/// Haalt een Steam-ID uit blacklist.txt. AssettoServer leest het bestand opnieuw in zodra het verandert.
pub fn unban(server: &Path, steam_id: &str) -> Result<(), String> {
    let path = server.join("blacklist.txt");
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let kept: Vec<&str> = text.lines().filter(|l| l.split('#').next().unwrap_or("").trim() != steam_id).collect();
    let mut out = kept.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    std::fs::write(&path, out).map_err(|e| e.to_string())
}

/// Laatste uitkomst van een commando dat op de achtergrond loopt.
#[derive(Default, Clone)]
pub enum Last {
    #[default]
    None,
    Busy(String),
    Ok(String, String),
    Err(String, String),
}

pub type Shared = Arc<Mutex<Last>>;

/// Voert `command` uit op een eigen thread; `label` is wat de UI erbij laat zien.
pub fn start(state: &Shared, port: u16, password: String, command: String, label: String, repaint: impl Fn() + Send + 'static) {
    *state.lock().unwrap_or_else(|e| e.into_inner()) = Last::Busy(label.clone());
    let state = state.clone();
    std::thread::spawn(move || {
        let r = match exec(port, &password, &command) {
            Ok(answer) => Last::Ok(label, answer),
            Err(e) => Last::Err(label, e),
        };
        *state.lock().unwrap_or_else(|e| e.into_inner()) = r;
        repaint();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// Kleine nep-server die het protocol volgt zoals AssettoServer.
    fn fake_server(password: &'static str) -> (u16, std::thread::JoinHandle<Vec<String>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let h = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut got = Vec::new();
            let (id, kind, body) = read_packet(&mut s).unwrap();
            assert_eq!(kind, AUTH);
            s.write_all(&packet(id, RESPONSE, "")).unwrap();
            let ok = body == password;
            s.write_all(&packet(if ok { id } else { -1 }, AUTH_RESPONSE, "")).unwrap();
            if ok {
                let (id, kind, body) = read_packet(&mut s).unwrap();
                assert_eq!(kind, EXEC);
                got.push(body.clone());
                s.write_all(&packet(id, RESPONSE, &format!("done: {body}"))).unwrap();
            }
            got
        });
        (port, h)
    }

    #[test]
    fn exec_authenticates_and_returns_answer() {
        let (port, h) = fake_server("secret");
        assert_eq!(exec(port, "secret", &kick(3, "  be  nice ")).unwrap(), "done: kick_id 3 be nice");
        assert_eq!(h.join().unwrap(), vec!["kick_id 3 be nice"]);
    }

    #[test]
    fn wrong_password_is_reported() {
        let (port, h) = fake_server("secret");
        assert!(exec(port, "wrong", "say hi").is_err());
        assert!(h.join().unwrap().is_empty());
    }

    #[test]
    fn commands_are_single_line() {
        assert_eq!(kick(1, ""), "kick_id 1");
        assert_eq!(ban(2, "cheating\nreally"), "ban_id 2 cheating really");
        assert_eq!(say("hi\r\nall"), "say hi all");
    }

    #[test]
    fn blacklist_read_and_unban_keep_comments() {
        let tmp = crate::test_util::TempDir::new("rcon_blacklist");
        std::fs::write(tmp.path().join("blacklist.txt"), "# banned\n76561190000000001\n76561190000000002 # griefing\n").unwrap();
        assert_eq!(banned_ids(tmp.path()), vec!["76561190000000001", "76561190000000002"]);
        unban(tmp.path(), "76561190000000002").unwrap();
        assert_eq!(banned_ids(tmp.path()), vec!["76561190000000001"]);
        assert!(std::fs::read_to_string(tmp.path().join("blacklist.txt")).unwrap().starts_with("# banned\n"));
    }

    /// Tegen een echte AssettoServer: `RCON_PORT=9890 RCON_PW=... cargo test --release real_rcon -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_rcon() {
        let port: u16 = std::env::var("RCON_PORT").unwrap().parse().unwrap();
        let pw = std::env::var("RCON_PW").unwrap();
        for cmd in ["say Hello from the wrapper", "kick_id 0 test", "ban_id 0", "whois 0", "nonsense"] {
            println!("{cmd:<28} => {:?}", exec(port, &pw, cmd));
        }
        println!("{:<28} => {:?}", "(wrong password)", exec(port, "wrong", "say x"));
    }
}
