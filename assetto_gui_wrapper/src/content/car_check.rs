//! Controle van auto's voor de RubberbandPlugin: ui_car.json (vermogen, gewicht, topsnelheid)
//! en de bestanden die de server nodig heeft (data.acd, collider.kn5).

use crate::content::ac_content::AcContent;
use crate::ai::rubberband::car_from_ac;

#[derive(Clone, Debug)]
#[cfg_attr(not(test), allow(dead_code))] // waarden alleen in het testset-rapport
pub struct CarReport {
    pub model: String,
    pub power_hp: f32,
    pub weight_kg: f32,
    pub top_kph: f32,
    pub grip: f32,
    pub problems: Vec<String>,
}

pub fn check(ac: &AcContent, model: &str) -> CarReport {
    let dir = ac.car_dir(model);
    let mut problems = Vec::new();
    let perf = car_from_ac(ac, model);
    if perf.is_none() {
        problems.push("geen ui/ui_car.json".into());
    }
    let found = perf.is_some();
    let (power, weight, top, grip) = perf.map(|p| (p.power_hp, p.weight_kg, p.top_speed_kph, p.grip)).unwrap_or((0.0, 0.0, 0.0, 1.0));
    if power > 0.0 && !(20.0..=2000.0).contains(&power) {
        problems.push(format!("vermogen {power:.0} pk lijkt niet te kloppen"));
    }
    if power <= 0.0 && found {
        problems.push("vermogen ontbreekt (rekent met gemiddelde auto)".into());
    }
    if weight <= 0.0 && found {
        problems.push("gewicht ontbreekt (rekent met gemiddelde auto)".into());
    } else if weight > 0.0 && !(300.0..=4000.0).contains(&weight) {
        problems.push(format!("gewicht {weight:.0} kg lijkt niet te kloppen"));
    }
    if power > 0.0 && weight > 0.0 {
        let pw = power / weight;
        if !(0.03..=1.5).contains(&pw) {
            problems.push(format!("pk/kg {pw:.3} buiten 0,03..1,5 (wordt begrensd)"));
        }
    }
    if top <= 0.0 && found {
        problems.push("topsnelheid ontbreekt (wordt geschat)".into());
    } else if top > 0.0 && !(60.0..=500.0).contains(&top) {
        problems.push(format!("topsnelheid {top:.0} km/h lijkt niet te kloppen"));
    }
    let has_acd = std::fs::read_dir(&dir)
        .map(|rd| rd.flatten().any(|e| {
            let n = e.file_name().to_string_lossy().to_ascii_lowercase();
            n.starts_with("data") && n.ends_with(".acd")
        }))
        .unwrap_or(false);
    if !has_acd && !dir.join("data").is_dir() {
        problems.push("geen data.acd en geen data-map".into());
    } else if !has_acd {
        problems.push("geen data.acd (alleen een data-map): checksum niet mogelijk".into());
    }
    if !dir.join("collider.kn5").is_file() {
        problems.push("geen collider.kn5".into());
    }
    CarReport { model: model.to_string(), power_hp: power, weight_kg: weight, top_kph: top, grip, problems }
}

