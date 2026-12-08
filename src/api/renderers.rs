use crate::data::*;
use serde_json::Value as V;
use std::collections::HashSet;

pub fn s(v: &V) -> String {
    v.as_str().unwrap_or_default().into()
}
pub fn text(v: &V) -> String {
    if let Some(s) = v
        .as_str()
        .or(v["simpleText"].as_str())
        .or(v["content"].as_str())
    {
        return s.into();
    }
    v["runs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|x| {
            x["text"]
                .as_str()
                .or_else(|| x.pointer("/emoji/shortcuts/0").and_then(V::as_str))
                .unwrap_or_default()
        })
        .collect()
}
pub fn nodes<'a>(v: &'a V, key: &str) -> Vec<&'a V> {
    fn visit<'a>(v: &'a V, k: &str, out: &mut Vec<&'a V>) {
        match v {
            V::Object(m) => {
                if let Some(v) = m.get(k) {
                    out.push(v);
                }
                for x in m.values() {
                    visit(x, k, out);
                }
            }
            V::Array(a) => a.iter().for_each(|x| visit(x, k, out)),
            _ => {}
        }
    }
    let mut out = vec![];
    visit(v, key, &mut out);
    out
}
pub fn first<'a>(v: &'a V, key: &str) -> &'a V {
    nodes(v, key).first().copied().unwrap_or(&V::Null)
}
pub fn thumb(v: &V) -> String {
    let a = first(v, "thumbnails")
        .as_array()
        .or_else(|| first(v, "sources").as_array());
    a.and_then(|a| {
        a.iter()
            .find(|v| v["width"].as_u64().unwrap_or(0) >= 320)
            .or(a.last())
    })
    .and_then(|v| v["url"].as_str())
    .map(|u| {
        if u.starts_with("//") {
            format!("https:{u}")
        } else {
            u.into()
        }
    })
    .unwrap_or_default()
}
pub fn token(v: &V) -> String {
    s(&first(v, "continuationCommand")["token"])
}
pub fn page(v: &V) -> Page {
    let mut p = Page::default();
    let mut seen = HashSet::new();
    fn visit(v: &V, p: &mut Page, seen: &mut HashSet<(Kind, String)>) {
        match v {
            V::Array(a) => a.iter().for_each(|x| visit(x, p, seen)),
            V::Object(m) => {
                for (k, x) in m {
                    if let Some(c) = card(k, x) {
                        if valid_id(&c.id) && seen.insert((c.kind, c.id.clone())) {
                            p.items.push(c);
                        }
                    } else if k == "continuationItemRenderer" {
                        let t = token(x);
                        if !t.is_empty() {
                            p.next = t;
                        }
                    } else if k == "chipCloudChipRenderer" {
                        let name = text(&x["text"]);
                        let t = s(&first(&x["navigationEndpoint"], "continuationCommand")["token"]);
                        if !name.is_empty() && !t.is_empty() {
                            p.chips.push((name, t));
                        }
                    } else if !matches!(
                        k.as_str(),
                        "menu"
                            | "frameworkUpdates"
                            | "navigationEndpoint"
                            | "responseContext"
                            | "onTap"
                            | "engagementPanels"
                    ) {
                        visit(x, p, seen);
                    }
                }
            }
            _ => {}
        }
    }
    visit(v, &mut p, &mut seen);
    p
}
fn card(k: &str, v: &V) -> Option<Card> {
    let mut c = Card::default();
    match k {
        "videoRenderer"
        | "compactVideoRenderer"
        | "gridVideoRenderer"
        | "playlistVideoRenderer"
        | "reelItemRenderer"
        | "playlistRenderer"
        | "gridPlaylistRenderer"
        | "channelRenderer"
        | "gridChannelRenderer" => {
            c.kind = if k.contains("hannel") {
                Kind::Channel
            } else if k.contains("laylist") && k != "playlistVideoRenderer" {
                Kind::Playlist
            } else if k == "reelItemRenderer"
                || v.pointer("/navigationEndpoint/reelWatchEndpoint").is_some()
            {
                Kind::Short
            } else {
                Kind::Video
            };
            c.id = s(&v[match c.kind {
                Kind::Channel => "channelId",
                Kind::Playlist => "playlistId",
                _ => "videoId",
            }]);
            c.title = text(&v["title"]);
            if c.title.is_empty() {
                c.title = text(&v["headline"]);
            }
            let by = v
                .get("ownerText")
                .or(v.get("shortBylineText"))
                .unwrap_or(&V::Null);
            c.channel = text(by);
            c.channel_id = s(&first(by, "browseEndpoint")["browseId"]);
            c.avatar = thumb(&v["channelThumbnailSupportedRenderers"]);
            c.thumb = thumb(v.get("thumbnail").unwrap_or(&v["thumbnails"]));
            c.duration = text(&v["lengthText"]);
            c.views = text(&v["shortViewCountText"]);
            if c.views.is_empty() {
                c.views = text(&v["viewCountText"]);
            }
            c.date = text(&v["publishedTimeText"]);
            c.live = nodes(&v["badges"], "style")
                .iter()
                .any(|v| v.as_str() == Some("BADGE_STYLE_TYPE_LIVE_NOW"));
        }
        "shortsLockupViewModel" => {
            c.kind = Kind::Short;
            c.id = s(&first(v, "reelWatchEndpoint")["videoId"]);
            c.title = text(&v["overlayMetadata"]["primaryText"]);
            c.views = text(&v["overlayMetadata"]["secondaryText"]);
            c.thumb = thumb(&v["thumbnailViewModel"]);
        }
        "lockupViewModel" => {
            c.kind = match v["contentType"].as_str()? {
                "LOCKUP_CONTENT_TYPE_VIDEO" => Kind::Video,
                "LOCKUP_CONTENT_TYPE_PLAYLIST"
                | "LOCKUP_CONTENT_TYPE_COURSE"
                | "LOCKUP_CONTENT_TYPE_PODCAST" => Kind::Playlist,
                "LOCKUP_CONTENT_TYPE_CHANNEL" => Kind::Channel,
                _ => return None,
            };
            c.id = s(&v["contentId"]);
            let m = &v["metadata"]["lockupMetadataViewModel"];
            c.title = text(&m["title"]);
            let rows = &m["metadata"]["contentMetadataViewModel"]["metadataRows"];
            c.channel = text(&rows[0]["metadataParts"][0]["text"]);
            c.channel_id = s(&first(&rows[0], "browseEndpoint")["browseId"]);
            c.views = text(&rows[1]["metadataParts"][0]["text"]);
            c.date = text(&rows[1]["metadataParts"][1]["text"]);
            c.thumb = thumb(&v["contentImage"]);
            c.avatar = thumb(&m["image"]);
            let badge = first(&v["contentImage"], "thumbnailBadgeViewModel");
            c.duration = text(&badge["text"]);
            c.live = badge["badgeStyle"].as_str().unwrap_or("").contains("LIVE");
        }
        _ => return None,
    }
    Some(c)
}
pub fn owner(v: &V) -> Channel {
    let o = first(v, "videoOwnerRenderer");
    let sub = first(v, "subscribeButtonRenderer");
    Channel {
        id: s(&sub["channelId"]),
        name: text(&o["title"]),
        avatar: thumb(&o["thumbnail"]),
        subscribers: text(&o["subscriberCountText"]),
        subscribed: sub["subscribed"].as_bool().unwrap_or(false),
        ..Default::default()
    }
}
pub fn channel(v: &V, id: &str) -> Channel {
    let m = first(v, "channelMetadataRenderer");
    let h = first(v, "pageHeaderViewModel");
    let old = first(v, "c4TabbedHeaderRenderer");
    let parts = nodes(&h["metadata"], "content")
        .into_iter()
        .filter_map(V::as_str)
        .collect::<Vec<_>>();
    let mut o = Channel {
        id: id.into(),
        name: text(&m["title"]),
        description: text(&m["description"]),
        avatar: thumb(&m["avatar"]),
        banner: thumb(&h["banner"]),
        handle: parts
            .iter()
            .find(|s| s.starts_with('@'))
            .copied()
            .unwrap_or_default()
            .into(),
        subscribers: parts
            .iter()
            .find(|s| s.contains("suscrip") || s.contains("subscr"))
            .copied()
            .unwrap_or_default()
            .into(),
        subscribed: first(v, "subscribeButtonRenderer")["subscribed"]
            .as_bool()
            .unwrap_or(false),
    };
    if o.banner.is_empty() {
        o.banner = thumb(&old["banner"]);
    }
    if o.name.is_empty() {
        o.name = text(&h["pageTitle"]);
    }
    o
}
pub fn watch_info(v: &V) -> WatchInfo {
    let primary = first(v, "videoPrimaryInfoRenderer");
    let secondary = first(v, "videoSecondaryInfoRenderer");
    let rc = v
        .pointer("/contents/twoColumnWatchNextResults/secondaryResults/secondaryResults")
        .unwrap_or(&V::Null);
    let section = nodes(v, "itemSectionRenderer")
        .into_iter()
        .find(|x| x["targetId"] == "comments-section")
        .unwrap_or(&V::Null);
    let button = nodes(first(primary, "likeButtonViewModel"), "buttonViewModel")
        .into_iter()
        .find(|v| v["iconName"] == "LIKE")
        .unwrap_or(&V::Null);
    WatchInfo {
        related: page(rc),
        comments: token(section),
        owner: owner(v),
        likes: text(&button["title"]),
        rating: s(&first(v, "likeStatusEntity")["likeStatus"]),
        description: text(
            secondary
                .get("attributedDescription")
                .unwrap_or(&secondary["description"]),
        ),
        date: text(&primary["dateText"]),
        title: text(&primary["title"]),
        views: text(&first(primary, "videoViewCountRenderer")["viewCount"]),
    }
}
