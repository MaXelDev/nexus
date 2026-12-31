// "Use my position" in the settings: one reading from GeoClue, the location service behind
// GNOME Settings → Privacy → Location. Asked only on a click, rounded to about 1 km.
use gio::glib::{self, Variant};
use gio::prelude::*;
use std::time::{Duration, Instant};

const BUS: &str = "org.freedesktop.GeoClue2";
const CLIENT: &str = "org.freedesktop.GeoClue2.Client";
const PROPS: &str = "org.freedesktop.DBus.Properties";
const CITY: u32 = 4; // GCLUE_ACCURACY_LEVEL_CITY: enough for the weather
const WAIT: Duration = Duration::from_secs(20);

#[derive(serde::Serialize)]
pub struct Position {
    latitude: f64,
    longitude: f64,
    /// Radius in km; an address-based guess can be tens of km off.
    accuracy: u32,
}

fn read() -> Result<Position, String> {
    let err = |e: glib::Error| {
        if e.message().contains("disabled") || e.message().contains("AccessDenied") {
            "La localisation est désactivée : Paramètres → Confidentialité → Localisation.".to_string()
        } else {
            format!("Localisation : {}", e.message())
        }
    };
    let bus = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE).map_err(err)?;
    let call = |path: &str, iface: &str, method: &str, args: Option<&Variant>| {
        bus.call_sync(Some(BUS), path, iface, method, args, None, gio::DBusCallFlags::NONE, 10_000, gio::Cancellable::NONE).map_err(err)
    };
    let get = |path: &str, iface: &str, key: &str| -> Result<Variant, String> {
        call(path, PROPS, "Get", Some(&(iface, key).to_variant()))?.child_value(0).as_variant().ok_or_else(|| "Localisation : réponse inattendue".into())
    };
    let client = call("/org/freedesktop/GeoClue2/Manager", "org.freedesktop.GeoClue2.Manager", "GetClient", None)?;
    let client = client.child_value(0).str().ok_or("Localisation : réponse inattendue")?.to_string();
    for (key, value) in [("DesktopId", "nexus-dashboard".to_variant()), ("RequestedAccuracyLevel", CITY.to_variant())] {
        call(&client, PROPS, "Set", Some(&(CLIENT, key, value).to_variant()))?;
    }
    call(&client, CLIENT, "Start", None)?;
    // The location object is "/" until the first fix.
    let start = Instant::now();
    let found = loop {
        let path = get(&client, CLIENT, "Location")?.str().unwrap_or("/").to_string();
        if path != "/" {
            let num = |key| get(&path, "org.freedesktop.GeoClue2.Location", key).and_then(|v| v.get::<f64>().ok_or_else(|| "Localisation : réponse inattendue".into()));
            let round = |x: f64| (x * 100.0).round() / 100.0;
            break Ok(Position { latitude: round(num("Latitude")?), longitude: round(num("Longitude")?), accuracy: (num("Accuracy")? / 1000.0).ceil() as u32 });
        }
        if start.elapsed() > WAIT {
            break Err("Position introuvable : cherche plutôt ta ville.".into());
        }
        std::thread::sleep(Duration::from_millis(300));
    };
    let _ = call(&client, CLIENT, "Stop", None);
    found
}

#[tauri::command]
pub async fn locate() -> Result<Position, String> {
    tauri::async_runtime::spawn_blocking(read).await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    /// Needs a session with location enabled: `cargo test -- --ignored live_locate`.
    #[test]
    #[ignore]
    fn live_locate() {
        let p = super::read().unwrap();
        assert!(p.latitude.abs() <= 90.0 && p.longitude.abs() <= 180.0);
        println!("accuracy: {} km", p.accuracy);
    }
}
