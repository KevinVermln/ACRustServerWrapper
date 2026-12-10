//! Poortcheck: staan de poorten van een server open, lokaal en van buitenaf?
//!
//! Lokaal: lukt binden, dan luistert er nog niets; anders is de poort bezet (de server zelf of iets anders).
//! Van buitenaf: ifconfig.co probeert een TCP-verbinding naar ons publieke IP. Luistert er nog niets,
//! dan houdt de check de poort zolang zelf open, zodat ook zonder draaiende server getest kan worden.
//! UDP kan niet van buitenaf getest worden.

use std::net::{TcpListener, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Proto {
    Tcp,
    Udp,
}

impl Proto {
    pub fn as_str(self) -> &'static str {
        match self {
            Proto::Tcp => "TCP",
            Proto::Udp => "UDP",
        }
    }
}

/// Wat er getest moet worden.
#[derive(Debug, Clone)]
pub struct PortSpec {
    pub port: u16,
    pub proto: Proto,
    pub role: Role,
    /// Waarvoor de poort is (schermtekst).
    pub purpose: String,
    /// Niet nodig voor deze server (bijvoorbeeld downloads zonder gedeelde content).
    pub optional: bool,
}

/// Waarvoor een poort dient; bepaalt welke instelling een voorstel aanpast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// AssettoServer TCP (verbinden).
    Tcp,
    /// AssettoServer UDP (rijden).
    Udp,
    /// AssettoServer HTTP (serverinfo).
    Http,
    /// Downloadpoort van content delen (wrapper).
    Share,
}

/// Voorstel: gebruik `to` in plaats van de dichte poort `from`.
#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    pub role: Role,
    pub from: u16,
    pub to: u16,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Local {
    /// Nog niets luisterde; de check hield de poort zelf open.
    Free,
    /// Al in gebruik (draaiende server of een ander programma).
    InUse,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outside {
    Open,
    Closed,
    /// UDP: van buitenaf niet te testen.
    NotTestable,
    /// De externe test zelf mislukte (geen internet, dienst onbereikbaar).
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct PortResult {
    pub spec: PortSpec,
    pub local: Local,
    pub outside: Outside,
}

#[derive(Debug, Clone, Default)]
pub struct Report {
    pub results: Vec<PortResult>,
    pub public_ip: Option<String>,
    /// Na "zoek een open poort": voorstellen per dichte poort.
    pub suggestions: Vec<Suggestion>,
    /// Er is gezocht (ook als er niets gevonden is).
    pub searched: bool,
    /// Aantal geteste kandidaten bij het zoeken.
    pub tried: usize,
    /// Een voorstel is overgenomen (melding tonen).
    pub applied: bool,
}

/// Antwoord van een externe test: (bereikbaar, publiek IP).
pub type Probe = dyn Fn(u16) -> Result<(bool, String), String> + Send + Sync;

/// Test alle poorten. `probe` doet de externe TCP-test (in tests vervangen).
pub fn check(specs: &[PortSpec], probe: &Probe) -> Report {
    let mut report = Report::default();
    for spec in specs {
        let (local, outside) = match spec.proto {
            Proto::Udp => {
                let local = match UdpSocket::bind(("0.0.0.0", spec.port)) {
                    Ok(_) => Local::Free,
                    Err(_) => Local::InUse,
                };
                (local, Outside::NotTestable)
            }
            Proto::Tcp => {
                // Zolang `_hold` leeft, neemt Windows verbindingen aan (backlog), ook zonder accept().
                let _hold = TcpListener::bind(("0.0.0.0", spec.port)).ok();
                let local = if _hold.is_some() { Local::Free } else { Local::InUse };
                let outside = match probe(spec.port) {
                    Ok((reachable, ip)) => {
                        if report.public_ip.is_none() && !ip.is_empty() {
                            report.public_ip = Some(ip);
                        }
                        if reachable {
                            Outside::Open
                        } else {
                            Outside::Closed
                        }
                    }
                    Err(e) => Outside::Failed(e),
                };
                (local, outside)
            }
        };
        report.results.push(PortResult { spec: spec.clone(), local, outside });
    }
    report
}

/// Externe test via ifconfig.co: probeert vanaf internet een TCP-verbinding naar ons IP op `port`.
pub fn ifconfig_probe(port: u16) -> Result<(bool, String), String> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(20))
        .user_agent("ac-server-wrapper")
        .build();
    let v: serde_json::Value = agent
        .get(&format!("https://ifconfig.co/port/{port}"))
        .set("Accept", "application/json")
        .call()
        .map_err(|e| e.to_string())?
        .into_json()
        .map_err(|e| e.to_string())?;
    parse_probe(&v)
}

fn parse_probe(v: &serde_json::Value) -> Result<(bool, String), String> {
    let reachable = v.get("reachable").and_then(|r| r.as_bool()).ok_or("no 'reachable' in answer")?;
    let ip = v.get("ip").and_then(|i| i.as_str()).unwrap_or("").to_string();
    Ok((reachable, ip))
}

/// Poorten voor een server: UDP en TCP van AssettoServer, HTTP, en de downloadpoort van de wrapper.
pub fn specs_for(udp: u16, tcp: u16, http: u16, share_port: u16, sharing_used: bool) -> Vec<PortSpec> {
    let mut v = vec![
        PortSpec { port: tcp, proto: Proto::Tcp, role: Role::Tcp, purpose: t!("pc.purpose_tcp").into(), optional: false },
        PortSpec { port: udp, proto: Proto::Udp, role: Role::Udp, purpose: t!("pc.purpose_udp").into(), optional: false },
        PortSpec { port: http, proto: Proto::Tcp, role: Role::Http, purpose: t!("pc.purpose_http").into(), optional: false },
        PortSpec { port: share_port, proto: Proto::Tcp, role: Role::Share, purpose: t!("pc.purpose_share").into(), optional: !sharing_used },
    ];
    // Dezelfde poort en hetzelfde protocol maar één keer.
    let mut seen = Vec::new();
    v.retain(|s| {
        let k = (s.port, s.proto);
        if seen.contains(&k) {
            false
        } else {
            seen.push(k);
            true
        }
    });
    v
}

/// Stand van een check die op de achtergrond loopt.
#[derive(Default)]
pub enum Job {
    #[default]
    Idle,
    Running,
    Done(Report),
}

pub type Shared = Arc<Mutex<Job>>;

/// Start de check op een eigen thread; `repaint` wordt aangeroepen als hij klaar is.
pub fn start(job: &Shared, specs: Vec<PortSpec>, repaint: impl Fn() + Send + 'static) {
    *job.lock().unwrap_or_else(|e| e.into_inner()) = Job::Running;
    let job = job.clone();
    std::thread::spawn(move || {
        let report = check(&specs, &ifconfig_probe);
        *job.lock().unwrap_or_else(|e| e.into_inner()) = Job::Done(report);
        repaint();
    });
}


/// Hoeveel kandidaten het zoeken hooguit test (elke test is een aanvraag bij ifconfig.co).
pub const MAX_CANDIDATES: usize = 16;

/// Kandidaat-poorten om te testen: eerst de buren van poorten die al open bleken
/// (routers sturen vaak een reeks door), daarna gangbare poorten voor AC-servers.
/// Laat poorten weg die de server al gebruikt.
pub fn candidates(report: &Report) -> Vec<u16> {
    let used: Vec<u16> = report.results.iter().map(|r| r.spec.port).collect();
    let mut out: Vec<u16> = Vec::new();
    let mut push = |p: u32| {
        if (1024..=65535).contains(&p) {
            let p = p as u16;
            if !used.contains(&p) && !out.contains(&p) {
                out.push(p);
            }
        }
    };
    for r in report.results.iter().filter(|r| r.outside == Outside::Open) {
        for d in 1..=4u32 {
            push(r.spec.port as u32 + d);
            push((r.spec.port as u32).saturating_sub(d));
        }
    }
    for p in [9601, 9602, 9603, 8082, 8083, 8090, 8091, 8080, 8088, 9700, 8772, 27015] {
        push(p);
    }
    out.truncate(MAX_CANDIDATES);
    out
}

/// Zoekt voor elke dichte, nodige TCP-poort een vervangende poort die van buitenaf open is
/// en op deze pc vrij. Elke kandidaat wordt hooguit één keer getest en hooguit één keer voorgesteld.
pub fn search(mut report: Report, probe: &Probe) -> Report {
    let closed: Vec<(Role, u16)> = report
        .results
        .iter()
        .filter(|r| r.spec.proto == Proto::Tcp && !r.spec.optional && r.outside == Outside::Closed)
        .map(|r| (r.spec.role, r.spec.port))
        .collect();
    report.suggestions.clear();
    report.searched = true;
    report.tried = 0;
    let mut pending = closed.into_iter();
    let Some(mut current) = pending.next() else { return report };
    for port in candidates(&report) {
        // Alleen poorten die hier vrij zijn; tijdens de test houden we hem open.
        let Ok(_hold) = TcpListener::bind(("0.0.0.0", port)) else { continue };
        report.tried += 1;
        if let Ok((true, _)) = probe(port) {
            report.suggestions.push(Suggestion { role: current.0, from: current.1, to: port });
            match pending.next() {
                Some(next) => current = next,
                None => break,
            }
        }
    }
    report
}

/// Zoekt op een eigen thread verder op basis van een klaar rapport.
pub fn start_search(job: &Shared, report: Report, repaint: impl Fn() + Send + 'static) {
    *job.lock().unwrap_or_else(|e| e.into_inner()) = Job::Running;
    let job = job.clone();
    std::thread::spawn(move || {
        let report = search(report, &ifconfig_probe);
        *job.lock().unwrap_or_else(|e| e.into_inner()) = Job::Done(report);
        repaint();
    });
}
#[cfg(test)]
mod tests {
    use super::*;

    fn free_port() -> u16 {
        TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port()
    }

    fn spec(port: u16, proto: Proto) -> PortSpec {
        PortSpec { port, proto, role: Role::Tcp, purpose: "x".into(), optional: false }
    }

    #[test]
    fn free_tcp_port_is_held_open_during_the_probe() {
        let port = free_port();
        let probe = move |p: u16| {
            // Tijdens de test moet er op de poort geluisterd worden.
            let ok = std::net::TcpStream::connect_timeout(&(std::net::Ipv4Addr::LOCALHOST, p).into(), Duration::from_secs(2)).is_ok();
            Ok((ok, "203.0.113.5".to_string()))
        };
        let r = check(&[spec(port, Proto::Tcp)], &probe);
        assert_eq!(r.results[0].local, Local::Free);
        assert_eq!(r.results[0].outside, Outside::Open);
        assert_eq!(r.public_ip.as_deref(), Some("203.0.113.5"));
        // Na de check is de poort weer vrij.
        assert!(TcpListener::bind(("0.0.0.0", port)).is_ok());
    }

    #[test]
    fn busy_port_closed_outside_and_udp_not_testable() {
        let busy = TcpListener::bind(("0.0.0.0", 0)).unwrap();
        let port = busy.local_addr().unwrap().port();
        let probe = |_: u16| Ok((false, String::new()));
        let r = check(&[spec(port, Proto::Tcp), spec(free_port(), Proto::Udp)], &probe);
        assert_eq!(r.results[0].local, Local::InUse);
        assert_eq!(r.results[0].outside, Outside::Closed);
        assert_eq!(r.results[1].outside, Outside::NotTestable);
        assert_eq!(r.public_ip, None);
    }

    #[test]
    fn probe_failure_is_reported() {
        let probe = |_: u16| Err("offline".to_string());
        let r = check(&[spec(free_port(), Proto::Tcp)], &probe);
        assert_eq!(r.results[0].outside, Outside::Failed("offline".into()));
    }

    #[test]
    fn parses_ifconfig_answer() {
        let v: serde_json::Value = serde_json::from_str(r#"{"ip":"203.0.113.5","port":8090,"reachable":true}"#).unwrap();
        assert_eq!(parse_probe(&v), Ok((true, "203.0.113.5".to_string())));
        assert!(parse_probe(&serde_json::json!({"ip": "x"})).is_err());
    }

    #[test]
    fn specs_dedupe_same_port_and_protocol() {
        let v = specs_for(9600, 9600, 8081, 8081, false);
        let keys: Vec<_> = v.iter().map(|s| (s.port, s.proto)).collect();
        assert_eq!(keys, vec![(9600, Proto::Tcp), (9600, Proto::Udp), (8081, Proto::Tcp)]);
    }

    #[test]
    fn search_suggests_open_free_port_for_each_closed_role() {
        let a = free_port();
        let b = free_port();
        let mut r = Report::default();
        for (port, role, outside) in [(a, Role::Tcp, Outside::Open), (b, Role::Share, Outside::Closed)] {
            r.results.push(PortResult {
                spec: PortSpec { port, proto: Proto::Tcp, role, purpose: String::new(), optional: false },
                local: Local::Free,
                outside,
            });
        }
        let cands = candidates(&r);
        assert!(!cands.contains(&a) && !cands.contains(&b));
        let open = cands[1];
        let probe = move |p: u16| Ok((p == open, String::new()));
        let r = search(r, &probe);
        assert!(r.searched);
        assert_eq!(r.suggestions, vec![Suggestion { role: Role::Share, from: b, to: open }]);
    }

    #[test]
    fn search_without_closed_ports_tests_nothing() {
        let r = search(Report::default(), &|_| panic!("no probe expected"));
        assert!(r.searched);
        assert_eq!(r.tried, 0);
        assert!(r.suggestions.is_empty());
    }

    #[test]
    fn candidates_start_next_to_open_ports() {
        let mut r = Report::default();
        r.results.push(PortResult {
            spec: PortSpec { port: 9600, proto: Proto::Tcp, role: Role::Tcp, purpose: String::new(), optional: false },
            local: Local::InUse,
            outside: Outside::Open,
        });
        let c = candidates(&r);
        assert_eq!(&c[..4], &[9601, 9599, 9602, 9598]);
        assert!(c.len() <= MAX_CANDIDATES && !c.contains(&9600));
    }
}
