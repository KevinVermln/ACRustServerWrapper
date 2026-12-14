//! UPnP-IGD: poorten in de router openzetten en het WAN-IP van de router opvragen.
//!
//! Alleen wat nodig is, zonder extra crate: SSDP-zoeken op het lokale netwerk, de beschrijving van de
//! router lezen en twee SOAP-acties (AddPortMapping, GetExternalIPAddress).
//! Met het WAN-IP is te zien of de router zelf op internet zit, of achter CGNAT of een tweede router.

use crate::server::port_check::{PortSpec, Proto};
use std::net::{Ipv4Addr, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SSDP_ADDR: &str = "239.255.255.250:1900";
const SEARCH: &str = "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\n\
                      ST: urn:schemas-upnp-org:device:InternetGatewayDevice:1\r\n\r\n";
const DESCRIPTION: &str = "ACServerWrapper";

#[derive(Debug, Clone, PartialEq)]
pub struct Gateway {
    pub control_url: String,
    pub service: String,
    /// Ons adres op het netwerk van de router (doel van de doorverwijzing).
    pub local_ip: Ipv4Addr,
}

/// Hoe de router op internet zit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Nat {
    /// Router heeft zelf het publieke IP: doorsturen werkt.
    Direct,
    /// Provider deelt één publiek IP over klanten (100.64.0.0/10, of WAN-IP ≠ publiek IP): doorsturen kan niet.
    Cgnat,
    /// Router zit achter een andere router (WAN-IP is privé): ook daar doorsturen.
    Double,
    Unknown,
}

pub fn classify(wan: Option<Ipv4Addr>, public: Option<Ipv4Addr>) -> Nat {
    let Some(wan) = wan.filter(|w| !w.is_unspecified()) else { return Nat::Unknown };
    let o = wan.octets();
    if o[0] == 100 && (64..128).contains(&o[1]) {
        return Nat::Cgnat;
    }
    if wan.is_private() || wan.is_link_local() {
        return Nat::Double;
    }
    match public {
        // Ook een actieve VPN geeft dit; de tekst in de app noemt dat.
        Some(p) if p != wan => Nat::Cgnat,
        _ => Nat::Direct,
    }
}

/// Resultaat van "poorten openzetten".
#[derive(Debug, Clone, Default)]
pub struct Outcome {
    /// Geen router gevonden of beschrijving onleesbaar.
    pub error: Option<String>,
    pub wan_ip: Option<Ipv4Addr>,
    pub public_ip: Option<Ipv4Addr>,
    pub mapped: Vec<(u16, Proto, Result<(), String>)>,
}

impl Outcome {
    pub fn nat(&self) -> Nat {
        classify(self.wan_ip, self.public_ip)
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(3)).timeout_read(Duration::from_secs(5)).build()
}

/// Waarde van een HTTP-header (hoofdletterongevoelig).
fn header(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim().eq_ignore_ascii_case(name).then(|| v.trim().to_string())
    })
}

/// Inhoud van de eerste `<tag>…</tag>` (zonder namespace-prefix in de tag zelf).
fn tag<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let start = xml.find(&format!("<{name}>"))? + name.len() + 2;
    let end = xml[start..].find(&format!("</{name}>"))? + start;
    Some(xml[start..end].trim())
}

/// "http://host:port" uit een URL.
fn origin(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("http://")?;
    Some(&url[..7 + rest.find('/').unwrap_or(rest.len())])
}

/// Zoekt in de routerbeschrijving de WAN-verbindingsdienst en maakt de controlURL absoluut.
fn find_control(xml: &str, location: &str) -> Option<(String, String)> {
    let base = tag(xml, "URLBase").filter(|b| b.starts_with("http://")).or_else(|| origin(location))?;
    for block in xml.split("<service>").skip(1) {
        let st = tag(block, "serviceType")?;
        if st.contains(":WANIPConnection:") || st.contains(":WANPPPConnection:") {
            let control = tag(block, "controlURL")?;
            let url = if control.starts_with("http://") {
                control.to_string()
            } else {
                format!("{}/{}", origin(base).unwrap_or(base).trim_end_matches('/'), control.trim_start_matches('/'))
            };
            return Some((st.to_string(), url));
        }
    }
    None
}

pub fn discover() -> Result<Gateway, String> {
    let sock = UdpSocket::bind(("0.0.0.0", 0)).map_err(|e| e.to_string())?;
    sock.set_read_timeout(Some(Duration::from_millis(400))).map_err(|e| e.to_string())?;
    sock.send_to(SEARCH.as_bytes(), SSDP_ADDR).map_err(|e| e.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut buf = [0u8; 2048];
    let mut last_err = "no UPnP router answered".to_string();
    while Instant::now() < deadline {
        let Ok((n, _)) = sock.recv_from(&mut buf) else { continue };
        let Some(location) = header(&String::from_utf8_lossy(&buf[..n]), "location") else { continue };
        match gateway_from(&location) {
            Ok(gw) => return Ok(gw),
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

fn gateway_from(location: &str) -> Result<Gateway, String> {
    let xml = agent().get(location).call().map_err(|e| e.to_string())?.into_string().map_err(|e| e.to_string())?;
    let (service, control_url) = find_control(&xml, location).ok_or("router has no WAN connection service")?;
    // Het adres waarmee wij de router bereiken is het adres waar hij naartoe moet doorsturen.
    let host = origin(location).and_then(|o| o.strip_prefix("http://")).ok_or("bad location")?;
    let probe = UdpSocket::bind(("0.0.0.0", 0)).map_err(|e| e.to_string())?;
    probe.connect(host).map_err(|e| e.to_string())?;
    let local_ip = match probe.local_addr().map_err(|e| e.to_string())?.ip() {
        std::net::IpAddr::V4(v4) => v4,
        _ => return Err("no IPv4 address towards the router".into()),
    };
    Ok(Gateway { control_url, service, local_ip })
}

fn soap(gw: &Gateway, action: &str, args: &str) -> Result<String, String> {
    let body = format!(
        "<?xml version=\"1.0\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" \
         s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:{action} xmlns:u=\"{svc}\">{args}</u:{action}></s:Body></s:Envelope>",
        svc = gw.service
    );
    match agent()
        .post(&gw.control_url)
        .set("Content-Type", "text/xml; charset=\"utf-8\"")
        .set("SOAPAction", &format!("\"{}#{action}\"", gw.service))
        .send_string(&body)
    {
        Ok(r) => r.into_string().map_err(|e| e.to_string()),
        // SOAP-fout: de router zegt waarom (bijvoorbeeld 718 = poort al doorgestuurd naar een ander apparaat).
        Err(ureq::Error::Status(code, r)) => {
            let text = r.into_string().unwrap_or_default();
            Err(match (tag(&text, "errorCode"), tag(&text, "errorDescription")) {
                (Some(c), Some(d)) => format!("{c} {d}"),
                _ => format!("HTTP {code}"),
            })
        }
        Err(e) => Err(e.to_string()),
    }
}

pub fn external_ip(gw: &Gateway) -> Result<Ipv4Addr, String> {
    let r = soap(gw, "GetExternalIPAddress", "")?;
    tag(&r, "NewExternalIPAddress").and_then(|s| s.parse().ok()).ok_or_else(|| "no external IP in answer".into())
}

/// Vaste doorverwijzing (lease 0): blijft staan na afsluiten, zodat vrienden de server ook later bereiken.
pub fn add_mapping(gw: &Gateway, port: u16, proto: Proto) -> Result<(), String> {
    let args = format!(
        "<NewRemoteHost></NewRemoteHost><NewExternalPort>{port}</NewExternalPort><NewProtocol>{p}</NewProtocol>\
         <NewInternalPort>{port}</NewInternalPort><NewInternalClient>{ip}</NewInternalClient><NewEnabled>1</NewEnabled>\
         <NewPortMappingDescription>{DESCRIPTION}</NewPortMappingDescription><NewLeaseDuration>0</NewLeaseDuration>",
        p = proto.as_str(),
        ip = gw.local_ip
    );
    soap(gw, "AddPortMapping", &args).map(|_| ())
}

/// Publiek IP zoals internet ons ziet (alleen nodig als de router zelf een publiek WAN-IP noemt).
fn public_ip() -> Option<Ipv4Addr> {
    agent().get("https://ifconfig.co/ip").set("User-Agent", "ac-server-wrapper").call().ok()?.into_string().ok()?.trim().parse().ok()
}

/// Router zoeken, de nodige poorten openzetten en het soort NAT bepalen.
pub fn open_ports(specs: &[PortSpec], known_public: Option<Ipv4Addr>) -> Outcome {
    let gw = match discover() {
        Ok(g) => g,
        Err(e) => return Outcome { error: Some(e), ..Default::default() },
    };
    let wan_ip = external_ip(&gw).ok();
    let needs_public = wan_ip.is_some_and(|w| classify(Some(w), None) == Nat::Direct);
    let public_ip = known_public.or_else(|| if needs_public { public_ip() } else { None });
    let mapped = specs.iter().filter(|s| !s.optional).map(|s| (s.port, s.proto, add_mapping(&gw, s.port, s.proto))).collect();
    Outcome { error: None, wan_ip, public_ip, mapped }
}

#[derive(Default)]
pub enum Job {
    #[default]
    Idle,
    Running,
    Done(Outcome),
}

pub type Shared = Arc<Mutex<Job>>;

pub fn start(job: &Shared, specs: Vec<PortSpec>, known_public: Option<Ipv4Addr>, repaint: impl Fn() + Send + 'static) {
    *job.lock().unwrap_or_else(|e| e.into_inner()) = Job::Running;
    let job = job.clone();
    std::thread::spawn(move || {
        let out = open_ports(&specs, known_public);
        *job.lock().unwrap_or_else(|e| e.into_inner()) = Job::Done(out);
        repaint();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> Option<Ipv4Addr> {
        Some(s.parse().unwrap())
    }

    #[test]
    fn classify_nat() {
        assert_eq!(classify(ip("100.64.0.1"), None), Nat::Cgnat);
        assert_eq!(classify(ip("100.127.255.254"), None), Nat::Cgnat);
        assert_eq!(classify(ip("100.128.0.1"), None), Nat::Direct); // net buiten 100.64.0.0/10
        assert_eq!(classify(ip("192.168.1.20"), None), Nat::Double);
        assert_eq!(classify(ip("10.0.0.2"), ip("203.0.113.5")), Nat::Double);
        assert_eq!(classify(ip("203.0.113.5"), ip("203.0.113.5")), Nat::Direct);
        assert_eq!(classify(ip("203.0.113.5"), ip("198.51.100.7")), Nat::Cgnat);
        assert_eq!(classify(ip("0.0.0.0"), None), Nat::Unknown);
        assert_eq!(classify(None, ip("203.0.113.5")), Nat::Unknown);
    }

    #[test]
    fn finds_wan_service_and_builds_control_url() {
        let xml = "<root><device><serviceList>\
            <service><serviceType>urn:schemas-upnp-org:service:Layer3Forwarding:1</serviceType><controlURL>/l3f</controlURL></service>\
            </serviceList><deviceList><device><serviceList>\
            <service><serviceType>urn:schemas-upnp-org:service:WANIPConnection:1</serviceType><controlURL>/upnp/control/WANIPConn1</controlURL></service>\
            </serviceList></device></deviceList></device></root>";
        let (st, url) = find_control(xml, "http://192.168.1.1:5000/rootDesc.xml").unwrap();
        assert_eq!(st, "urn:schemas-upnp-org:service:WANIPConnection:1");
        assert_eq!(url, "http://192.168.1.1:5000/upnp/control/WANIPConn1");
        // URLBase heeft voorrang; controlURL zonder slash.
        let xml2 = "<root><URLBase>http://10.0.0.138:49152/</URLBase>\
            <service><serviceType>urn:schemas-upnp-org:service:WANPPPConnection:1</serviceType><controlURL>ppp</controlURL></service></root>";
        assert_eq!(find_control(xml2, "http://10.0.0.138:1900/x.xml").unwrap().1, "http://10.0.0.138:49152/ppp");
        assert!(find_control("<root><service><serviceType>x</serviceType></service></root>", "http://h/").is_none());
    }

    #[test]
    fn parses_ssdp_answer_and_soap_fault() {
        let answer = "HTTP/1.1 200 OK\r\nCACHE-CONTROL: max-age=120\r\nLocation: http://192.168.1.1:5000/rootDesc.xml\r\nST: x\r\n\r\n";
        assert_eq!(header(answer, "LOCATION").as_deref(), Some("http://192.168.1.1:5000/rootDesc.xml"));
        let fault = "<s:Envelope><s:Body><s:Fault><detail><UPnPError><errorCode>718</errorCode>\
                     <errorDescription>ConflictInMappingEntry</errorDescription></UPnPError></detail></s:Fault></s:Body></s:Envelope>";
        assert_eq!(tag(fault, "errorCode"), Some("718"));
        assert_eq!(tag(fault, "errorDescription"), Some("ConflictInMappingEntry"));
        assert_eq!(origin("http://192.168.1.1:5000/rootDesc.xml"), Some("http://192.168.1.1:5000"));
        assert_eq!(origin("http://192.168.1.1:5000"), Some("http://192.168.1.1:5000"));
    }
}

#[cfg(test)]
mod live {
    /// Alleen-lezen tegen de echte router: `cargo test upnp_live -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn upnp_live() {
        match super::discover() {
            Ok(gw) => {
                println!("service {} control {} local {}", gw.service, gw.control_url, gw.local_ip);
                let wan = super::external_ip(&gw);
                println!("wan {wan:?} nat {:?}", super::classify(wan.clone().ok(), super::public_ip()));
            }
            Err(e) => println!("discover failed: {e}"),
        }
    }
}
