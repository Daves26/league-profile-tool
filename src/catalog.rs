use crate::Result;
use reqwest::blocking::Client;
use serde_json::Value;
use std::{
    env, fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{Cursor, Read},
    path::PathBuf,
    sync::OnceLock,
    time::{Duration, SystemTime},
};

const DRAGON: &str = "https://ddragon.leagueoflegends.com";
const COMMUNITY: &str =
    "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1";
const LIMIT: u64 = 80 * 1024 * 1024;
const DAY: u64 = 86400;

#[derive(Clone, Default, Debug)]
pub struct Entry {
    pub name: String,
    pub note: String,
    pub id: i32,
    pub alias: String,
    pub url: String,
    pub search: String,
}
impl Entry {
    pub fn new(name: String, note: String, id: i32, alias: String, url: String) -> Self {
        let search = format!("{name} {alias} {id}").to_lowercase();
        Self {
            name,
            note,
            id,
            alias,
            url,
            search,
        }
    }
    pub fn portrait(alias: &str, version: &str) -> String {
        if alias.is_empty() || version.is_empty() {
            return String::new();
        }
        format!("{DRAGON}/cdn/{version}/img/champion/{alias}.png")
    }
}
fn cache_dir() -> PathBuf {
    env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir)
        .join("LeagueProfileTool")
        .join("cache-v1")
}
fn prune() {
    let dir = cache_dir();
    let Ok(items) = fs::read_dir(dir) else { return };
    let mut total = 0;
    let mut entries = vec![];
    for item in items.flatten() {
        let path = item.path();
        if path.extension().is_none_or(|s| s != "cache") {
            continue;
        }
        if let Ok(m) = item.metadata() {
            total += m.len();
            entries.push((
                m.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                path,
                m.len(),
            ));
        }
    }
    if total < LIMIT {
        return;
    }
    entries.sort_by_key(|e| e.0);
    for (_, p, size) in entries {
        if total < LIMIT * 3 / 4 {
            break;
        }
        if fs::remove_file(p).is_ok() {
            total = total.saturating_sub(size)
        }
    }
}
fn save_cache(path: &std::path::Path, bytes: &[u8]) {
    static WRITES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    if WRITES
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        .is_multiple_of(64)
    {
        prune()
    }
    let _ = fs::create_dir_all(cache_dir());
    let temp = path.with_extension(format!("{}.part", std::process::id()));
    if fs::write(&temp, bytes).is_ok() {
        let _ = fs::rename(temp, path);
    }
}
pub(crate) fn public_client() -> Result<&'static Client> {
    static PUBLIC: OnceLock<Result<Client>> = OnceLock::new();
    PUBLIC
        .get_or_init(|| {
            Client::builder()
                .https_only(true)
                .connect_timeout(Duration::from_secs(5))
                .timeout(Duration::from_secs(15))
                .pool_idle_timeout(Duration::from_secs(30))
                .user_agent("LeagueProfileTool/3.0")
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)
}
fn cached<T>(url: &str, ttl: u64, decode: impl Fn(&[u8]) -> Result<T>) -> Result<T> {
    let mut hasher = DefaultHasher::new();
    url.hash(&mut hasher);
    let path = cache_dir().join(format!("{:016x}.cache", hasher.finish()));
    let age = fs::metadata(&path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|m| m.elapsed().ok());
    let load = || fs::read(&path).ok().and_then(|bytes| decode(&bytes).ok());
    if age.is_some_and(|a| a.as_secs() < ttl)
        && let Some(value) = load()
    {
        return Ok(value);
    }
    let download = || -> Result<T> {
        let res = public_client()?
            .get(url)
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| format!("Download failed. {}", e.without_url()))?;
        let mut bytes = Vec::new();
        res.take(12 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "Download interrupted.")?;
        if bytes.len() > 12 * 1024 * 1024 {
            return Err("Resource too large.".into());
        }
        let item = decode(&bytes)?;
        save_cache(&path, &bytes);
        Ok(item)
    };
    download().or_else(|e| load().ok_or(e))
}
fn json(url: &str, ttl: u64) -> Result<Value> {
    cached(url, ttl, |b| {
        serde_json::from_slice(b).map_err(|_| "Invalid catalog.".into())
    })
}
pub fn version() -> Result<String> {
    let data = json(&format!("{DRAGON}/api/versions.json"), 6 * 3600)?;
    data[0]
        .as_str()
        .map(String::from)
        .ok_or_else(|| "Data Dragon version unavailable.".into())
}
pub fn champions() -> Result<Vec<Entry>> {
    let v = version()?;
    let data = json(
        &format!("{DRAGON}/cdn/{v}/data/en_US/champion.json"),
        30 * DAY,
    )?;
    let mut entries = Vec::new();
    for (alias, c) in data["data"]
        .as_object()
        .ok_or("Champion list unavailable.")?
    {
        let name = c["name"].as_str().unwrap_or(alias).to_owned();
        entries.push(Entry::new(
            name,
            String::new(),
            0,
            alias.clone(),
            Entry::portrait(alias, &v),
        ));
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(entries)
}
pub fn skins(alias: &str) -> Result<Vec<Entry>> {
    let v = version()?;
    let data = json(
        &format!("{DRAGON}/cdn/{v}/data/en_US/champion/{alias}.json"),
        30 * DAY,
    )?;
    skin_entries(alias, &data["data"][alias])
}

fn skin_entries(alias: &str, c: &Value) -> Result<Vec<Entry>> {
    let mut entries = vec![];
    for skin in crate::skin_rows::skins_only(c["skins"].as_array().ok_or("No skins found.")?) {
        let Some(id) = skin["id"].as_str().and_then(|s| s.parse().ok()) else {
            continue;
        };
        let Some(num) = skin["num"].as_u64() else {
            continue;
        };
        let name = if num == 0 {
            c["name"].as_str()
        } else {
            skin["name"].as_str()
        }
        .unwrap_or(alias);
        entries.push(Entry::new(
            name.into(),
            format!("#{id}"),
            id,
            alias.into(),
            format!("{DRAGON}/cdn/img/champion/loading/{alias}_{num}.jpg"),
        ));
    }
    Ok(entries)
}
pub fn icons() -> Result<Vec<Entry>> {
    // Deserialize only searchable fields; skip descriptions, regions and metadata.
    #[derive(serde::Deserialize)]
    struct Icon {
        id: i32,
        title: Option<String>,
    }
    let data: Vec<Icon> = cached(&format!("{COMMUNITY}/summoner-icons.json"), DAY, |bytes| {
        serde_json::from_slice(bytes).map_err(|_| "Icon catalog not found.".into())
    })?;
    let mut entries = Vec::with_capacity(data.len());
    for Icon { id, title } in data {
        if id >= 0 {
            let name = title
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| "Icon".into());
            entries.push(Entry::new(
                name,
                format!("#{id}"),
                id,
                String::new(),
                String::new(),
            ));
        }
    }
    entries.sort_by_key(|e| std::cmp::Reverse(e.id));
    Ok(entries)
}
pub fn icon_url(id: i32) -> String {
    format!("{COMMUNITY}/profile-icons/{id}.jpg")
}

pub fn thumbnail(buf: &[u8]) -> Result<image::RgbaImage> {
    let mut decoder = image::ImageReader::new(Cursor::new(buf))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(3200);
    limits.max_image_height = Some(3200);
    limits.max_alloc = Some(48 * 1024 * 1024);
    decoder.limits(limits);
    let img = decoder.decode().map_err(|_| "Image unavailable.")?;
    let img = if img.width() > 192 || img.height() > 360 {
        img.thumbnail(192, 360)
    } else {
        img
    };
    Ok(img.into_rgba8())
}
pub fn picture(url: &str) -> Result<image::RgbaImage> {
    cached(url, 7 * DAY, thumbnail)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn background_skins_exclude_chromas_without_guessing_from_names() {
        let champion = serde_json::json!({"name": "Ahri", "skins": [
            {"id":"103000","num":0,"name":"default","chromas":false},
            {"id":"103004","num":4,"name":"Popstar Ahri","chromas":true},
            {"id":"103008","num":8,"name":"Popstar Ahri (Amethyst)","parentSkin":4},
            {"id":"103065","num":65,"name":"Prestige K/DA Ahri (2022)","chromas":false},
            {"id":"103201","num":201,"name":"No color in this name","parentSkin":0}
        ]});
        let entries = skin_entries("Ahri", &champion).unwrap();
        assert_eq!(
            entries
                .iter()
                .map(|e| (e.id, e.name.as_str()))
                .collect::<Vec<_>>(),
            [
                (103000, "Ahri"),
                (103004, "Popstar Ahri"),
                (103065, "Prestige K/DA Ahri (2022)")
            ]
        );
        assert!(entries[1].url.ends_with("/Ahri_4.jpg"));
    }

    #[test]
    #[ignore = "Downloads public catalog resources only"]
    fn public_catalogs() {
        let champs = champions().unwrap();
        let ahri = champs.iter().find(|c| c.alias == "Ahri").unwrap();
        assert!(picture(&ahri.url).unwrap().width() > 0);
        let backgrounds = skins(&ahri.alias).unwrap();
        picture(&backgrounds[0].url).unwrap();
        let entries = icons().unwrap();
        println!(
            "{} champions, {} skins, {} icons",
            champs.len(),
            backgrounds.len(),
            entries.len()
        );
        for i in entries.iter().take(3) {
            println!("{} {}", i.id, i.name);
        }
        let icon = entries.iter().find(|i| i.id == 0).unwrap();
        picture(&icon_url(icon.id)).unwrap();
    }
}
