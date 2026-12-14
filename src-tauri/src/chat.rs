//! Thin read-only Google Chat REST API client.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

const BASE: &str = "https://chat.googleapis.com/v1";

pub struct Chat<'a> {
    pub http: &'a reqwest::Client,
    pub token: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SpaceList {
    spaces: Option<Vec<RawSpace>>,
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSpace {
    name: String,
    display_name: Option<String>,
    space_type: Option<String>,
    last_active_time: Option<String>,
}

#[derive(Serialize, Clone)]
pub struct Space {
    /// Resource name, e.g. "spaces/AAAA".
    pub name: String,
    pub title: String,
    /// "space" (room) or "dm" (direct message / group chat).
    pub kind: String,
    pub last_active: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MessageList {
    messages: Option<Vec<RawMessage>>,
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawMessage {
    name: String,
    create_time: Option<String>,
    text: Option<String>,
    formatted_text: Option<String>,
    annotations: Option<Vec<Annotation>>,
    sender: Option<User>,
    thread: Option<Thread>,
    attachment: Option<Vec<serde_json::Value>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Annotation {
    user_mention: Option<UserMention>,
}

#[derive(Deserialize)]
struct UserMention {
    user: Option<User>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Thread {
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct User {
    name: Option<String>,
    display_name: Option<String>,
}

#[derive(Deserialize)]
struct MemberList {
    memberships: Option<Vec<Membership>>,
}

#[derive(Deserialize)]
struct Membership {
    member: Option<User>,
}

#[derive(Serialize)]
pub struct ChatMessage {
    pub name: String,
    pub time: i64,
    pub sender: String,
    pub sender_id: String,
    pub text: String,
    /// Chat's markup (*bold*, _italic_, ~strike~, `code`, <url|label>, <users/ID>).
    pub formatted_text: String,
    /// Mentioned users: resource name → display name.
    pub mentions: HashMap<String, String>,
    pub thread: String,
    pub attachments: usize,
}

pub struct MessagePage {
    pub messages: Vec<ChatMessage>,
    pub next_page_token: Option<String>,
}

/// RFC 3339 → milliseconds since the epoch (0 when missing or malformed).
fn parse_time(s: Option<&str>) -> i64 {
    s.and_then(|s| chrono_free_parse(s)).unwrap_or(0)
}

/// Minimal RFC 3339 parser ("2026-11-26T06:06:48.123456Z"); Chat always answers in UTC.
fn chrono_free_parse(s: &str) -> Option<i64> {
    let (date, rest) = s.split_once('T')?;
    let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let time = rest.trim_end_matches('Z');
    let (hms, frac) = time.split_once('.').unwrap_or((time, "0"));
    let mut t = hms.split(':').map(|p| p.parse::<i64>().ok());
    let (h, mi, sec) = (t.next()??, t.next()??, t.next()??);
    let millis: i64 = format!("{:0<3}", &frac[..frac.len().min(3)]).parse().ok()?;
    // Days from civil (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(((days * 24 + h) * 60 + mi) * 60_000 + sec * 1000 + millis)
}

impl Chat<'_> {
    async fn get<T: serde::de::DeserializeOwned>(&self, path: &str, query: &[(&str, &str)]) -> Result<T> {
        let resp = self
            .http
            .get(format!("{BASE}/{path}"))
            .bearer_auth(&self.token)
            .query(query)
            .send()
            .await?;
        let status = resp.status();
        if status.is_success() {
            return Ok(resp.json().await?);
        }
        let text = resp.text().await.unwrap_or_default();
        let hint = match status.as_u16() {
            403 | 404 => "\nGoogle Chat API を有効にし、Chat アプリの設定（Google Cloud の「Google Chat API」→「構成」）を済ませているか確認してください。Google Chat は Google Workspace のアカウントで使えます。",
            _ => "",
        };
        Err(Error::http(status.as_u16(), format!("Google Chat API エラー: {status} {text}{hint}")))
    }

    /// All spaces the user is in, most recently active first. DM titles are filled in from
    /// the other members' names.
    pub async fn spaces(&self) -> Result<Vec<Space>> {
        let mut raw = Vec::new();
        let mut token = String::new();
        loop {
            let mut q = vec![("pageSize", "1000")];
            if !token.is_empty() {
                q.push(("pageToken", token.as_str()));
            }
            let page: SpaceList = self.get("spaces", &q).await?;
            raw.extend(page.spaces.unwrap_or_default());
            match page.next_page_token.filter(|t| !t.is_empty()) {
                Some(t) => token = t,
                None => break,
            }
        }
        let mut out = Vec::with_capacity(raw.len());
        for s in raw {
            let is_room = s.space_type.as_deref() == Some("SPACE");
            let title = match (&s.display_name, is_room) {
                (Some(n), _) if !n.is_empty() => n.clone(),
                _ => self.member_names(&s.name).await.unwrap_or_default(),
            };
            out.push(Space {
                title: if title.is_empty() { "（名前のないチャット）".into() } else { title },
                kind: if is_room { "space" } else { "dm" }.into(),
                last_active: parse_time(s.last_active_time.as_deref()),
                name: s.name,
            });
        }
        out.sort_by_key(|s| std::cmp::Reverse(s.last_active));
        Ok(out)
    }

    async fn member_names(&self, space: &str) -> Result<String> {
        let list: MemberList = self.get(&format!("{space}/members"), &[("pageSize", "10")]).await?;
        let names: Vec<String> = list
            .memberships
            .unwrap_or_default()
            .into_iter()
            .filter_map(|m| m.member)
            .filter_map(|u| u.display_name)
            .collect();
        Ok(names.join("、"))
    }

    /// One page of messages, newest first.
    pub async fn messages(&self, space: &str, page_token: Option<&str>) -> Result<MessagePage> {
        let mut q = vec![("pageSize", "50"), ("orderBy", "createTime desc")];
        if let Some(t) = page_token {
            q.push(("pageToken", t));
        }
        let page: MessageList = self.get(&format!("{space}/messages"), &q).await?;
        let mut names: HashMap<String, String> = HashMap::new();
        let messages = page
            .messages
            .unwrap_or_default()
            .into_iter()
            .map(|m| {
                let sender = m.sender.unwrap_or(User { name: None, display_name: None });
                let id = sender.name.unwrap_or_default();
                let shown = sender.display_name.filter(|n| !n.is_empty());
                let sender_name = names
                    .entry(id.clone())
                    .or_insert_with(|| shown.unwrap_or_else(|| "不明なユーザー".into()))
                    .clone();
                let mentions = m
                    .annotations
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|a| a.user_mention?.user)
                    .filter_map(|u| Some((u.name?, u.display_name?)))
                    .collect();
                let text = m.text.unwrap_or_default();
                ChatMessage {
                    formatted_text: m.formatted_text.unwrap_or_else(|| text.clone()),
                    mentions,
                    time: parse_time(m.create_time.as_deref()),
                    sender: sender_name,
                    sender_id: id,
                    text,
                    thread: m.thread.and_then(|t| t.name).unwrap_or_default(),
                    attachments: m.attachment.map_or(0, |a| a.len()),
                    name: m.name,
                }
            })
            .collect();
        Ok(MessagePage { messages, next_page_token: page.next_page_token.filter(|t| !t.is_empty()) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rfc3339() {
        assert_eq!(chrono_free_parse("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(chrono_free_parse("2026-11-26T06:06:48.123456Z"), Some(1_795_673_208_123));
    }
}
