use crate::Result;
use chrono::{DateTime, Local as LocalTime};
use reqwest::{Method, blocking::Client, redirect::Policy};
use serde_json::{Value, json};
use std::{fs, io::Read, path::Path, time::Duration};

const CHAT: &str = "/lol-chat/v1/me";
const ME: &str = "/lol-summoner/v1/current-summoner";

pub struct Session {
    port: u16,
    password: String,
}
impl Session {
    fn parse(text: &str) -> Result<Self> {
        let invalid = "The League session file is not ready yet.";
        let parts: Vec<_> = text.trim().split(':').collect();
        if parts.len() != 5
            || parts[4] != "https"
            || parts[3].is_empty()
            || parts[1].parse::<u32>().is_err()
        {
            return Err(invalid.into());
        }
        let port = parts[2].parse().ok().filter(|p| *p > 0).ok_or(invalid)?;
        Ok(Self {
            port,
            password: parts[3].into(),
        })
    }

    pub fn load(dir: &Path) -> Result<Self> {
        let text = fs::read_to_string(dir.join("lockfile"))
            .map_err(|_| "Open League of Legends and check the client folder in Help & credits.")?;
        Self::parse(&text)
    }
}

pub struct Call {
    pub method: Method,
    pub path: String,
    pub body: Option<Value>,
}
impl Call {
    pub fn custom(method: &str, path: &str, text: &str) -> Result<Self> {
        let path = path.trim();
        if !path.starts_with('/')
            || path.starts_with("//")
            || path
                .chars()
                .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '\\' | '#'))
        {
            return Err("Enter a local path starting with / and containing no spaces.".into());
        }
        if !matches!(method, "GET" | "POST" | "PUT" | "PATCH" | "DELETE") {
            return Err("Invalid method.".into());
        }
        let body = if text.trim().is_empty() {
            None
        } else {
            Some(serde_json::from_str(text).map_err(|e| format!("Invalid JSON · {e}"))?)
        };
        Ok(Self {
            method: method.parse().unwrap(),
            path: path.into(),
            body,
        })
    }
    fn put(path: &str, data: Value) -> Self {
        Self {
            method: Method::PUT,
            path: path.into(),
            body: Some(data),
        }
    }
    pub fn status(status: &str) -> Self {
        Self::put(CHAT, json!({"statusMessage":status}))
    }
    pub fn rank(queue: &str, tier: &str, division: &str) -> Self {
        Self::put(
            CHAT,
            json!({"lol":{"rankedLeagueQueue":queue,"rankedLeagueTier":tier,"rankedLeagueDivision":division}}),
        )
    }
    pub fn chibi(id: i32) -> Self {
        Self::put(&format!("{ME}/icon"), json!({"profileIconId":id}))
    }
    pub fn icon(id: i32) -> Self {
        Self::put(CHAT, json!({"icon":id}))
    }
    pub fn background(id: i32) -> Self {
        Self {
            method: Method::POST,
            path: format!("{ME}/summoner-profile"),
            body: Some(json!({"key":"backgroundSkinId","value":id})),
        }
    }
    pub fn practice(name: &str) -> Self {
        let name = if name.trim().is_empty() {
            "Practice Tool"
        } else {
            name.trim()
        };
        Self {
            method: Method::POST,
            path: "/lol-lobby/v2/lobby".into(),
            body: Some(json!({
                "customGameLobby":{"configuration":{
                    "gameMode":"PRACTICETOOL","gameMutator":"","gameServerRegion":"",
                    "mapId":11,"mutators":{"id":1},"spectatorPolicy":"NotAllowed","teamSize":5
                },"lobbyName":name,"lobbyPassword":""},"isCustom":true
            })),
        }
    }
}

// This transport is exclusive to the self-signed, loopback-only League client.
// It cannot follow a redirect, use a proxy or accept a host from the editor.
pub struct Local {
    http: Client,
    session: Session,
}
impl Local {
    pub fn open(dir: &Path) -> Result<Self> {
        let session = Session::load(dir)?;
        let http = Client::builder()
            .no_proxy()
            .https_only(true)
            .danger_accept_invalid_certs(true)
            .danger_accept_invalid_hostnames(true)
            .redirect(Policy::none())
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self { http, session })
    }
    fn send(&self, c: Call) -> Result<(u16, String)> {
        let url = format!("https://127.0.0.1:{}{}", self.session.port, c.path);
        let mut req = self
            .http
            .request(c.method, url)
            .basic_auth("riot", Some(&self.session.password))
            .header("Accept", "application/json");
        if let Some(value) = c.body {
            req = req
                .header("Content-Type", "application/json")
                .body(value.to_string())
        }
        let response = req.send().map_err(|e| {
            if e.is_timeout() {
                "The client timed out."
            } else {
                "Could not connect to League. Make sure you are signed in."
            }
        })?;
        let code = response.status().as_u16();
        let mut text = String::new();
        response
            .take(32 * 1024 * 1024 + 1)
            .read_to_string(&mut text)
            .map_err(|_| "Could not read the client response.")?;
        if text.len() > 32 * 1024 * 1024 {
            return Err("The response exceeds 32 MiB.".into());
        }
        Ok((code, text))
    }
    pub fn execute(&self, c: Call) -> Result<String> {
        let (status, text) = self.send(c)?;
        if !(200..300).contains(&status) {
            return Err(format!(
                "HTTP {status} · {}",
                if text.is_empty() {
                    "The client rejected the request."
                } else {
                    &text
                }
            ));
        }
        Ok(text)
    }
    pub fn formatted(&self, c: Call) -> Result<(u16, String)> {
        let (status, text) = self.send(c)?;
        let formatted = if text.trim().is_empty() {
            format!("HTTP {status} · No content")
        } else if let Ok(value) = serde_json::from_str::<Value>(&text) {
            serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?
        } else {
            text
        };
        Ok((status, formatted))
    }
    fn get(&self, path: &str) -> Result<Value> {
        let response = self.execute(Call::custom("GET", path, "")?)?;
        serde_json::from_str(&response).map_err(|_| "League returned invalid JSON.".into())
    }
    pub fn history(&self) -> Result<Vec<Owned>> {
        let user = self.get(ME)?;
        let id = user["summonerId"]
            .as_u64()
            .ok_or("Sign in to League to view your purchases.")?;
        let data = self.get(&format!("/lol-champions/v1/inventories/{id}/champions"))?;
        inventory(&data)
    }
}

#[derive(Clone, Debug)]
pub struct Purchase {
    pub name: String,
    pub time: i64,
}
impl Purchase {
    pub fn date(&self) -> String {
        (self.time > 0)
            .then(|| DateTime::from_timestamp_millis(self.time))
            .flatten()
            .map(|d| {
                d.with_timezone(&LocalTime)
                    .format("%Y-%m-%d  %H:%M")
                    .to_string()
            })
            .unwrap_or_else(|| "Unknown date".into())
    }
}
#[derive(Clone, Debug)]
pub struct Owned {
    pub alias: String,
    pub champion: Purchase,
    pub skins: Vec<Purchase>,
}

fn purchased(item: &Value) -> Purchase {
    let time = [
        &item["purchased"],
        &item["ownership"]["rental"]["purchaseDate"],
        &item["ownership"]["purchaseDate"],
    ]
    .iter()
    .filter_map(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()))
    .find(|t| *t > 0)
    .unwrap_or(0);
    Purchase {
        name: item["name"]
            .as_str()
            .or_else(|| item["alias"].as_str())
            .unwrap_or("Unnamed")
            .into(),
        time,
    }
}
fn inventory(data: &Value) -> Result<Vec<Owned>> {
    let mut out = Vec::new();
    for c in data.as_array().ok_or("Inventory not found.")? {
        if c["ownership"]["owned"] != true {
            continue;
        }
        let alias = c["alias"].as_str().unwrap_or_default().to_owned();
        let mut skins = Vec::new();
        let rows = c["skins"].as_array().map(Vec::as_slice).unwrap_or(&[]);
        for s in crate::skin_rows::skins_only(rows) {
            if s["ownership"]["owned"] != true
                || s["isBase"] == true
                || s["num"] == 0
                || s["id"].as_u64().is_some_and(|id| id % 1000 == 0)
                || s["name"] == c["name"]
            {
                continue;
            }
            skins.push(purchased(s));
        }
        out.push(Owned {
            alias,
            champion: purchased(c),
            skins,
        });
    }
    out.sort_by_key(|c| c.champion.time);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lock_format() {
        assert_eq!(
            Session::parse("LeagueClient:123:54321:test:https\n")
                .unwrap()
                .port,
            54321
        );
        for bad in [
            "",
            "x:42:123:test:http",
            "x:2:0:x:https",
            "x:2:123::https",
            "x:2:99999:x:https",
        ] {
            assert!(Session::parse(bad).is_err())
        }
    }
    #[test]
    fn local_routes_and_json() {
        for bad in [
            "//remote",
            "https://example.com",
            "/\\remote",
            "word",
            "/a b",
            "/a\nb",
        ] {
            assert!(Call::custom("GET", bad, "").is_err())
        }
        for verb in ["GET", "POST", "PUT", "PATCH", "DELETE"] {
            assert!(Call::custom(verb, "/test?q=1", "[1]").is_ok())
        }
        assert!(Call::custom("PUT", "/test", "{").is_err());
        assert!(Call::custom("GET", "/test", "").unwrap().body.is_none());
    }
    #[test]
    fn profile_operations() {
        assert_eq!(Call::chibi(50).body.unwrap(), json!({"profileIconId":50}));
        assert_eq!(Call::icon(50).body.unwrap(), json!({"icon":50}));
        assert_eq!(
            Call::status("Hello\nWelcome!").body.unwrap(),
            json!({"statusMessage":"Hello\nWelcome!"})
        );
        assert_eq!(
            Call::rank("RANKED_TFT", "GOLD", "II").body.unwrap()["lol"]["rankedLeagueDivision"],
            "II"
        );
        let bg = Call::background(123);
        assert_eq!(bg.method, Method::POST);
        assert_eq!(
            bg.body.unwrap(),
            json!({"key":"backgroundSkinId","value":123})
        );
        let lobby = Call::practice("").body.unwrap();
        assert_eq!(lobby["customGameLobby"]["lobbyName"], "Practice Tool");
        assert_eq!(lobby["customGameLobby"]["configuration"]["teamSize"], 5);
    }
    #[test]
    fn purchase_history_excludes_even_separately_listed_chromas() {
        let records = inventory(&json!([{"name":"Test", "ownership":{"owned":true}, "skins":[
            {"id":1012,"name":"Localized child","ownership":{"owned":true}},
            {"id":"1013","name":"Another child","ownership":{"owned":true}},
            {"id":1001,"name":"Parent (Limited)","ownership":{"owned":true},"purchased":250,
             "chromas":[{"id":"1012","ownership":{"owned":true}}]},
            {"id":1002,"name":"Unowned parent","ownership":{"owned":false},"chromas":[{"id":1013}]},
            {"id":1014,"name":"Typed child","skinType":"CHROMA","ownership":{"owned":true}},
            {"id":1015,"name":"Flagged child","isChroma":true,"ownership":{"owned":true}}
        ]}])).unwrap();
        let skins = &records[0].skins;
        assert_eq!(skins.len(), 1);
        assert_eq!(skins[0].name, "Parent (Limited)");
        assert_eq!(skins[0].time, 250);
    }

    #[test]
    fn owned_only() {
        let records=inventory(&json!([
            {"name":"Z","alias":"Z","ownership":{"owned":true},"purchased":2000,"skins":[
                {"name":"Z","ownership":{"owned":true}},{"name":"B","ownership":{"owned":false}},
                {"name":"A","ownership":{"owned":true,"rental":{"purchaseDate":3000}}}]},
            {"name":"X","ownership":{"owned":false}},{"name":"Y","ownership":{"owned":true},"purchased":1000}
        ])).unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].champion.name, "Y");
        assert_eq!(records[1].skins.len(), 1);
        assert_eq!(records[1].skins[0].time, 3000);
    }
}
