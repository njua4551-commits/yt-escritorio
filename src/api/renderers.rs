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
fn members_badge(b: &V) -> bool {
    b.get("badgeStyle")
        .or_else(|| b.get("style"))
        .and_then(V::as_str)
        .is_some_and(|style| style.ends_with("_MEMBERS_ONLY"))
        || b["iconName"] == "SPONSORSHIP_STAR"
        || b["icon"]["iconType"] == "SPONSORSHIP_STAR"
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
            if c.kind == Kind::Channel {
                // Search often uses subscriberCountText for the handle and
                // videoCountText for the subscriber count, unlike older pages.
                let count = text(&v["subscriberCountText"]);
                let (handle, subscribers) = if count.starts_with('@') {
                    (count, text(&v["videoCountText"]))
                } else {
                    (text(&v["handleText"]), count)
                };
                c.profile = Some(Box::new(Channel {
                    id: c.id.clone(),
                    name: c.title.clone(),
                    avatar: c.thumb.clone(),
                    handle,
                    subscribers,
                    description: text(&v["descriptionSnippet"]),
                    verified: verified_badge(&v["ownerBadges"]) || verified_badge(&v["badges"]),
                    subscribed: v["subscriptionButton"]["subscribed"] == true
                        || first(&v["subscribeButton"], "subscribeButtonRenderer")["subscribed"]
                            == true,
                    ..Default::default()
                }));
                return Some(c);
            }
            c.duration = text(&v["lengthText"]);
            c.views = text(&v["shortViewCountText"]);
            if c.views.is_empty() {
                c.views = text(&v["viewCountText"]);
            }
            c.date = text(&v["publishedTimeText"]);
            c.live = nodes(&v["badges"], "style")
                .iter()
                .any(|v| v.as_str() == Some("BADGE_STYLE_TYPE_LIVE_NOW"))
                || nodes(
                    &v["thumbnailOverlays"],
                    "thumbnailOverlayTimeStatusRenderer",
                )
                .iter()
                .any(|b| b["style"] == "LIVE");
            c.members_only = matches!(c.kind, Kind::Video | Kind::Short)
                && nodes(&v["badges"], "metadataBadgeRenderer")
                    .into_iter()
                    .any(members_badge);
        }
        "shortsLockupViewModel" => {
            c.kind = Kind::Short;
            c.id = s(&first(v, "reelWatchEndpoint")["videoId"]);
            c.title = text(&v["overlayMetadata"]["primaryText"]);
            c.views = text(&v["overlayMetadata"]["secondaryText"]);
            if c.views.is_empty() {
                c.views = text(&v["overlayMetadata"]["secondRow"]["metadataParts"][0]["text"]);
            }
            c.thumb = thumb(&v["thumbnailViewModel"]);
            c.members_only = nodes(&v["thumbnailViewModel"], "thumbnailBadgeViewModel")
                .into_iter()
                .chain(nodes(&v["overlayMetadata"], "badgeViewModel"))
                .any(members_badge);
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
            if c.kind == Kind::Channel {
                c.thumb = thumb(&v["contentImage"]);
                let parts = &rows[0]["metadataParts"];
                let first_part = text(&parts[0]["text"]);
                let (handle, subscribers) = if first_part.starts_with('@') {
                    (first_part, text(&parts[1]["text"]))
                } else {
                    (String::new(), first_part)
                };
                c.profile = Some(Box::new(Channel {
                    id: c.id.clone(),
                    name: c.title.clone(),
                    avatar: c.thumb.clone(),
                    handle,
                    subscribers,
                    description: text(&rows[1]["metadataParts"][0]["text"]),
                    verified: verified(&m["title"]),
                    subscribed: first(&v["attachmentSlot"], "subscribeButtonViewModel")["subscribed"]
                        == true,
                    ..Default::default()
                }));
                return Some(c);
            }
            c.channel = text(&rows[0]["metadataParts"][0]["text"]);
            c.channel_id = s(&first(&rows[0], "browseEndpoint")["browseId"]);
            c.views = text(&rows[1]["metadataParts"][0]["text"]);
            c.date = text(&rows[1]["metadataParts"][1]["text"]);
            if c.kind == Kind::Video {
                // Home can put the byline and stats together, or insert badge-only rows.
                let mut parts = rows
                    .as_array()
                    .into_iter()
                    .flatten()
                    .flat_map(|row| row["metadataParts"].as_array().into_iter().flatten())
                    .map(|part| text(&part["text"]))
                    .filter(|t| !t.trim().is_empty());
                let first = parts.next().unwrap_or_default();
                let is_count = |t: &str| {
                    let t = t.to_lowercase();
                    ([
                        " vista",
                        " visualizaci",
                        " view",
                        " mirando",
                        " watching",
                        " espectador",
                    ]
                    .iter()
                    .any(|word| t.contains(word))
                        || [" k", " mil", " m"].iter().any(|unit| t.ends_with(unit)))
                        && (t.starts_with(|ch: char| ch.is_ascii_digit())
                            || t.starts_with("sin ")
                            || t.starts_with("no "))
                };
                let mut info = parts.peekable();
                if c.channel_id.is_empty()
                    && is_count(&first)
                    && !info.peek().is_some_and(|v| is_count(v))
                {
                    c.channel.clear();
                    c.views = first;
                } else {
                    c.channel = first;
                    c.views = info.next().unwrap_or_default();
                }
                c.date = info.next().unwrap_or_default();
                if c.views.starts_with("hace ") || c.views.ends_with(" ago") {
                    std::mem::swap(&mut c.views, &mut c.date);
                }
            }
            c.thumb = thumb(&v["contentImage"]);
            c.avatar = thumb(&m["image"]);
            let badges = nodes(&v["contentImage"], "thumbnailBadgeViewModel");
            c.members_only = c.kind == Kind::Video
                && (nodes(rows, "badgeViewModel")
                    .into_iter()
                    .chain(badges.iter().copied())
                    .any(members_badge));
            c.live = badges.iter().any(|b| {
                b["badgeStyle"]
                    .as_str()
                    .is_some_and(|s| s.split('_').any(|part| part == "LIVE"))
            });
            let badge = badges
                .into_iter()
                .find(|b| !members_badge(b))
                .unwrap_or(&V::Null);
            c.duration = text(&badge["text"]);
        }
        _ => return None,
    }
    if matches!(c.kind, Kind::Video | Kind::Short) {
        let image = match k {
            "lockupViewModel" => &v["contentImage"],
            "shortsLockupViewModel" => &v["thumbnailViewModel"],
            _ => &v["thumbnailOverlays"],
        };
        c.resume.percent = nodes(image, "thumbnailOverlayResumePlaybackRenderer")
            .into_iter()
            .filter_map(|b| number(&b["percentDurationWatched"]))
            .chain(
                nodes(image, "thumbnailOverlayProgressBarViewModel")
                    .into_iter()
                    .filter_map(|b| number(&b["startPercent"])),
            )
            .find(|n| (0. ..=100.).contains(n))
            .map(|n| n.round() as u8);
        let action = if k == "lockupViewModel" {
            &v["rendererContext"]["commandContext"]["onTap"]
        } else {
            &v["navigationEndpoint"]
        };
        // Some channels use a standard video lockup even for a Shorts link.
        // Only inspect this item's navigation, never recommendations or menus.
        if c.kind == Kind::Video
            && (first(action, "reelWatchEndpoint")["videoId"] == c.id.as_str()
                || first(action, "webCommandMetadata")["url"]
                    .as_str()
                    .and_then(|url| url.strip_prefix("/shorts/"))
                    .and_then(|path| path.split(['?', '#', '/']).next())
                    == Some(c.id.as_str()))
        {
            c.kind = Kind::Short;
        }
        c.resume.seconds = nodes(action, "watchEndpoint")
            .into_iter()
            .filter(|e| e["videoId"] == c.id.as_str())
            .find_map(|e| number(&e["startTimeSeconds"]))
            .filter(|n| *n > 0. && *n <= u32::MAX as f64)
            .map(|n| n as u32);
    }
    Some(c)
}
fn number(v: &V) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str()?.parse().ok())
}
fn verified(title: &V) -> bool {
    nodes(&title["attachmentRuns"], "imageName")
        .iter()
        .any(|name| **name == "CHECK_CIRCLE_FILLED")
}
fn verified_badge(badges: &V) -> bool {
    nodes(badges, "style").iter().any(|style| {
        matches!(
            style.as_str(),
            Some("BADGE_STYLE_TYPE_VERIFIED" | "BADGE_STYLE_TYPE_VERIFIED_ARTIST")
        )
    })
}

fn watch_owner(secondary: &V, info: &mut WatchInfo) {
    let o = &secondary["owner"]["videoOwnerRenderer"];
    let sub = &secondary["subscribeButton"]["subscribeButtonRenderer"];
    let title = &o["attributedTitle"];
    info.byline = text(title);
    info.membership = o["membershipButton"].is_object();
    let stack = &o["avatarStack"]["avatarStackViewModel"]["avatars"];
    // Collaboration videos put the individual channel links in a dialog.
    // Keep their identities separate: never subscribe to a combined display name.
    let mut channels = Vec::new();
    if stack.is_array() || !info.byline.is_empty() {
        for item in first(&o["navigationEndpoint"], "listItems")
            .as_array()
            .into_iter()
            .flatten()
        {
            let item = &item["listItemViewModel"];
            let avatar = &item["leadingAccessory"]["avatarViewModel"];
            let id = s(&first(&item["title"], "browseEndpoint")["browseId"]);
            let name = text(&item["title"]);
            if !valid_id(&id) || name.is_empty() {
                continue;
            }
            let mut image = thumb(&avatar["image"]);
            if image.is_empty() {
                image = thumb(&stack[channels.len()]);
            }
            channels.push(Channel {
                id,
                name,
                avatar: image,
                verified: verified(&item["title"]),
                subscribed:
                    first(&item["trailingButtons"], "subscribeButtonViewModel")["subscribed"]
                        .as_bool()
                        .unwrap_or(false),
                ..Default::default()
            });
        }
    }
    let mut channels = channels.into_iter();
    info.owner = channels.next().unwrap_or_else(|| {
        let name = text(&o["title"]);
        let mut avatar = thumb(&o["thumbnail"]);
        if avatar.is_empty() {
            avatar = thumb(&stack[0]);
        }
        Channel {
            id: s(sub
                .get("channelId")
                .unwrap_or(&o["navigationEndpoint"]["browseEndpoint"]["browseId"])),
            name: if name.is_empty() {
                info.byline.clone()
            } else {
                name
            },
            avatar,
            subscribers: text(&o["subscriberCountText"]),
            subscribed: sub["subscribed"].as_bool().unwrap_or(false),
            verified: verified(title) || verified_badge(&o["badges"]),
            ..Default::default()
        }
    });
    info.collaborators = channels.collect();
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
        verified: false,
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
pub(super) fn watch_rating(v: &V) -> Option<Rating> {
    let primary = first(v, "videoPrimaryInfoRenderer");
    let button = first(&primary["videoActions"], "likeButtonViewModel");
    let inline = first(button, "likeStatusEntity");
    let key = inline["key"]
        .as_str()
        .or_else(|| first(button, "likeStatusEntityKey").as_str());
    let update = key.and_then(|key| {
        nodes(&v["frameworkUpdates"], "likeStatusEntity")
            .into_iter()
            .find(|entity| entity["key"].as_str() == Some(key))
    });
    update.unwrap_or(inline)["likeStatus"]
        .as_str()
        .and_then(Rating::parse)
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
    let mut info = WatchInfo {
        related: page(rc),
        comments: token(section),
        likes: text(&button["title"]),
        rating: watch_rating(v),
        rating_error: String::new(),
        description: text(
            secondary
                .get("attributedDescription")
                .unwrap_or(&secondary["description"]),
        ),
        date: text(&primary["dateText"]),
        title: text(&primary["title"]),
        views: text(&first(primary, "videoViewCountRenderer")["viewCount"]),
        ..Default::default()
    };
    watch_owner(secondary, &mut info);
    info
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn home_stats_in_one_row_or_after_a_badge() {
        for rows in [
            json!([{"metadataParts":[{"text":{"content":"Canal"}},{"text":{"content":"94 K vistas"}},{"text":{"content":"hace 2 días"}}]}]),
            json!([{"metadataParts":[{"text":{"content":"Canal"}}]},{"metadataParts":[{"badge":{}}]},{"metadataParts":[{"text":{"content":"94 K vistas"}},{"text":{"content":"hace 2 días"}}]}]),
        ] {
            let item = json!({"lockupViewModel":{"contentId":"jNQXAC9IVRw","contentType":"LOCKUP_CONTENT_TYPE_VIDEO","metadata":{"lockupMetadataViewModel":{"title":{"content":"Video"},"metadata":{"contentMetadataViewModel":{"metadataRows":rows}}}}}});
            let c = &page(&item).items[0];
            assert_eq!(
                (c.channel.as_str(), c.views.as_str(), c.date.as_str()),
                ("Canal", "94 K vistas", "hace 2 días")
            );
        }
    }

    #[test]
    fn live_overlay_without_channel_badges() {
        let v = serde_json::json!({"videoId":"aaaaaaaaaaa","title":{"simpleText":"Radio"},"thumbnailOverlays":[{"thumbnailOverlayTimeStatusRenderer":{"style":"LIVE"}}]});
        assert!(card("videoRenderer", &v).unwrap().live);
    }
    #[test]
    fn shorts_use_the_cards_own_destination_not_its_title_or_menu() {
        let id = "jNQXAC9IVRw";
        let mut item = json!({"lockupViewModel":{
            "contentType":"LOCKUP_CONTENT_TYPE_VIDEO","contentId":id,
            "metadata":{"lockupMetadataViewModel":{"title":{"content":"#shorts"}}},
            "menu":{"reelWatchEndpoint":{"videoId":id}},
            "rendererContext":{"commandContext":{"onTap":{"innertubeCommand":{
                "watchEndpoint":{"videoId":id}
            }}}}
        }});
        assert_eq!(page(&item).items[0].kind, Kind::Video);
        item["lockupViewModel"]["rendererContext"]["commandContext"]["onTap"]["innertubeCommand"] =
            json!({"reelWatchEndpoint":{"videoId":id}});
        assert_eq!(page(&item).items[0].kind, Kind::Short);
        let legacy = json!({"videoRenderer":{"videoId":id,"navigationEndpoint":{
            "commandMetadata":{"webCommandMetadata":{"url":format!("/shorts/{id}?feature=share")}}
        }}});
        assert_eq!(page(&legacy).items[0].kind, Kind::Short);
    }

    #[test]
    fn mixed_and_filtered_search_return_the_same_channel_profile() {
        let id = "UC4QobU6STFB0P71PMvOGN5A";
        let legacy = json!({"channelRenderer":{
            "channelId":id,"title":{"simpleText":"Canal"},
            "thumbnail":{"thumbnails":[{"url":"//example.org/avatar"}]},
            "ownerBadges":[{"metadataBadgeRenderer":{"style":"BADGE_STYLE_TYPE_VERIFIED"}}],
            "subscriberCountText":{"simpleText":"@canal"},
            "videoCountText":{"simpleText":"10 suscriptores"},
            "descriptionSnippet":{"runs":[{"text":"Descripción"}]}
        }});
        let modern = json!({"lockupViewModel":{
            "contentId":id,"contentType":"LOCKUP_CONTENT_TYPE_CHANNEL",
            "contentImage":{"decoratedAvatarViewModel":{"sources":[{"url":"https://example.org/avatar"}]}},
            "metadata":{"lockupMetadataViewModel":{
                "title":{"content":"Canal","attachmentRuns":[{"imageName":"CHECK_CIRCLE_FILLED"}]},
                "metadata":{"contentMetadataViewModel":{"metadataRows":[
                    {"metadataParts":[{"text":{"content":"@canal"}},{"text":{"content":"10 suscriptores"}}]},
                    {"metadataParts":[{"text":{"content":"Descripción"}}]}
                ]}}
            }}
        }});
        for renderer in [modern, legacy] {
            let results = page(&json!([renderer,{"videoRenderer":{"videoId":"test"}}]));
            assert_eq!(results.items[0].kind, Kind::Channel);
            let profile = results.items[0].profile.as_deref().unwrap();
            assert_eq!(profile.id, id);
            assert_eq!(profile.avatar, "https://example.org/avatar");
            assert_eq!(profile.handle, "@canal");
            assert_eq!(profile.subscribers, "10 suscriptores");
            assert_eq!(profile.description, "Descripción");
            assert!(profile.verified);
            assert!(results.items[1].profile.is_none());
        }
    }

    #[test]
    fn watch_collaboration_keeps_channel_links_and_avatars_separate() {
        let item = |id: &str, name: &str| {
            json!({"listItemViewModel":{
                "title":{"content":name,"commandRuns":[{"browseEndpoint":{"browseId":id}}]},
                "leadingAccessory":{"avatarViewModel":{"image":{"sources":[{"url":format!("//img/{id}")}]}}}
            }})
        };
        let info = watch_info(&json!({
            "related":{"subscribeButtonRenderer":{"channelId":"unrelated"}},
            "videoSecondaryInfoRenderer":{"owner":{"videoOwnerRenderer":{
                "attributedTitle":{"content":"Uno y Dos"},
                "navigationEndpoint":{"showDialogCommand":{"listItems":[item("UC1","Uno"),item("UC2","Dos")]}}
            }}}
        }));
        assert_eq!(info.byline, "Uno y Dos");
        assert_eq!(info.owner.id, "UC1");
        assert_eq!(info.owner.avatar, "https://img/UC1");
        assert_eq!(info.collaborators[0].id, "UC2");
        assert_eq!(info.collaborators[0].avatar, "https://img/UC2");
    }

    #[test]
    fn single_channel_keeps_subscribers_and_verification() {
        let info = watch_info(&json!({"videoSecondaryInfoRenderer":{
            "owner":{"videoOwnerRenderer":{
                "title":{"simpleText":"Solista"},"subscriberCountText":{"simpleText":"100"},
                "badges":[{"metadataBadgeRenderer":{"style":"BADGE_STYLE_TYPE_VERIFIED"}}]
            }},
            "subscribeButton":{"subscribeButtonRenderer":{"channelId":"UC3","subscribed":true}}
        }}));
        assert_eq!(info.owner.name, "Solista");
        assert_eq!(info.owner.subscribers, "100");
        assert!(info.owner.subscribed && info.owner.verified);
        assert!(info.collaborators.is_empty());
    }

    #[test]
    fn account_history_reads_only_the_selected_videos_resume_point() {
        let id = "jNQXAC9IVRw";
        let legacy = json!({"videoId":id, "navigationEndpoint":{"watchEndpoint":{"videoId":id,"startTimeSeconds":60}},
            "thumbnailOverlays":[{"thumbnailOverlayResumePlaybackRenderer":{"percentDurationWatched":50}}]});
        let c = card("videoRenderer", &legacy).unwrap();
        assert_eq!(c.resume.seconds, Some(60));
        assert_eq!(c.resume.fraction("2:00"), 0.5);
        assert!(c.resume.confirms(60., 120., false));
        assert!(!c.resume.confirms(20., 120., false));
        assert!(serde_json::to_value(c).unwrap().get("resume").is_none());
        let modern = json!({"contentType":"LOCKUP_CONTENT_TYPE_VIDEO","contentId":id,
            "contentImage":{"thumbnailOverlayProgressBarViewModel":{"startPercent":"50"}},
            "rendererContext":{"commandContext":{"onTap":{"watchEndpoint":{"videoId":"other-video","startTimeSeconds":30}}}}});
        let resume = card("lockupViewModel", &modern).unwrap().resume;
        assert_eq!(resume.seconds, None);
        assert_eq!(resume.percent, Some(50));
        assert!(resume.confirms(60., 120., false));
        assert!(!resume.confirms(120., 120., true));
        let absent = Card::default().resume;
        assert!(!absent.confirms(60., 120., false));
        assert!(absent.confirms(120., 120., true));
    }

    #[test]
    fn rating_belongs_to_the_video_button_and_unknown_is_not_an_unlike() {
        let mut doc = json!({
            "videoPrimaryInfoRenderer": {"videoActions": {"likeButtonViewModel": {
                "likeStatusEntity": {"key":"video-vote","likeStatus":"INDIFFERENT"}
            }}},
            "frameworkUpdates":{"mutations":[
                {"likeStatusEntity":{"key":"other-vote","likeStatus":"DISLIKE"}},
                {"likeStatusEntity":{"key":"video-vote","likeStatus":"LIKE"}}
            ]}
        });
        assert_eq!(watch_rating(&doc), Some(Rating::Like));
        doc["frameworkUpdates"] = V::Null;
        assert_eq!(watch_rating(&doc), Some(Rating::None));
        doc["videoPrimaryInfoRenderer"] = V::Null;
        assert_eq!(watch_rating(&doc), None);
    }

    #[test]
    fn membership_uses_video_badges_not_titles_or_channel_badges() {
        let legacy = json!({"videoId":"member-test","badges":[{"metadataBadgeRenderer":{
            "style":"BADGE_STYLE_TYPE_MEMBERS_ONLY"
        }}]});
        assert!(card("videoRenderer", &legacy).unwrap().members_only);
        let mut lockup = json!({"contentId":"member-test","contentType":"LOCKUP_CONTENT_TYPE_VIDEO",
            "metadata":{"lockupMetadataViewModel":{"title":{"content":"Solo miembros"},
            "metadata":{"contentMetadataViewModel":{"metadataRows":[{"badges":[{"badgeViewModel":{
                "badgeStyle":"BADGE_MEMBERS_ONLY","iconName":"SPONSORSHIP_STAR"
            }}]}]}}}},
            "contentImage":{"thumbnailBadgeViewModel":{"text":"4:32"}}
        });
        let item = card("lockupViewModel", &lockup).unwrap();
        assert!(item.members_only);
        assert_eq!(item.duration, "4:32");
        lockup["metadata"]["lockupMetadataViewModel"]["metadata"] = V::Null;
        assert!(!card("lockupViewModel", &lockup).unwrap().members_only);
        assert!(!card("channelRenderer", &legacy).unwrap().members_only);
        assert!(
            !serde_json::from_value::<Card>(json!({"title":"Solo miembros"}))
                .unwrap()
                .members_only
        );
    }
}
