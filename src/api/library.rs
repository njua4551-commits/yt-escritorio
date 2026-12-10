use super::{Api, renderers::s};
use crate::data::{Card, Kind, Page, Route, valid_id};
use anyhow::{Context, Result, ensure};
use reqwest::Method;
use serde_json::Value;

#[derive(Clone, Copy)]
pub enum LibraryFeed<'a> {
    Subscriptions,
    Playlists,
    Liked,
    Videos(&'a str),
}

impl<'a> LibraryFeed<'a> {
    pub fn for_route(route: &'a Route, account_subs: bool) -> Option<Self> {
        match route {
            Route::Subscriptions if account_subs => Some(Self::Subscriptions),
            Route::Lists => Some(Self::Playlists),
            Route::RemoteList { id, .. } if id == "LL" => Some(Self::Liked),
            Route::RemoteList { id, .. } => Some(Self::Videos(id)),
            _ => None,
        }
    }

    fn card(self, item: &Value) -> Option<Card> {
        let snippet = &item["snippet"];
        let resource = &snippet["resourceId"];
        let (kind, id) = match self {
            Self::Subscriptions => (Kind::Channel, &resource["channelId"]),
            Self::Playlists => (Kind::Playlist, &item["id"]),
            Self::Liked => (Kind::Video, &item["id"]),
            Self::Videos(_) => (Kind::Video, &resource["videoId"]),
        };
        let id = id.as_str().filter(|id| valid_id(id))?;
        let thumb = ["medium", "high", "default"]
            .iter()
            .find_map(|key| snippet["thumbnails"][key]["url"].as_str())
            .unwrap_or_default();
        let mut card = Card {
            kind,
            id: id.into(),
            title: s(&snippet["title"]),
            thumb: thumb.into(),
            ..Default::default()
        };
        match self {
            Self::Subscriptions => card.avatar = card.thumb.clone(),
            Self::Playlists | Self::Liked => {
                card.channel = s(&snippet["channelTitle"]);
                card.channel_id = s(&snippet["channelId"]);
            }
            Self::Videos(_) => {
                card.channel = s(&snippet["videoOwnerChannelTitle"]);
                card.channel_id = s(&snippet["videoOwnerChannelId"]);
            }
        }
        Some(card)
    }

    fn page(self, data: &Value) -> Result<Page> {
        let items = data["items"]
            .as_array()
            .context("YouTube no devolvió la biblioteca solicitada")?;
        Ok(Page {
            items: items.iter().filter_map(|item| self.card(item)).collect(),
            next: s(&data["nextPageToken"]),
            ..Default::default()
        })
    }
}

impl Api {
    pub async fn library_page(&self, feed: LibraryFeed<'_>, token: &str) -> Result<Page> {
        let Some(oauth) = &self.account.oauth else {
            if !token.is_empty() {
                return self.more("browse", token).await;
            }
            return match feed {
                LibraryFeed::Subscriptions => self.feed("subscriptions").await,
                LibraryFeed::Playlists => self.feed("playlists").await,
                LibraryFeed::Liked => self.playlist("LL").await,
                LibraryFeed::Videos(id) => self.playlist(id).await,
            };
        };
        let mut params = vec![("part", "snippet"), ("maxResults", "50")];
        let path = match feed {
            LibraryFeed::Subscriptions => {
                params.extend([("mine", "true"), ("order", "alphabetical")]);
                "subscriptions"
            }
            LibraryFeed::Playlists => {
                params.push(("mine", "true"));
                "playlists"
            }
            LibraryFeed::Liked => {
                params.push(("myRating", "like"));
                "videos"
            }
            LibraryFeed::Videos(id) => {
                ensure!(valid_id(id), "ID de playlist no válido");
                params.push(("playlistId", id));
                "playlistItems"
            }
        };
        if !token.is_empty() {
            params.push(("pageToken", token));
        }
        let data = oauth
            .call(&self.http, Method::GET, path, &params, None)
            .await?;
        feed.page(&data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn library_pages_link_to_the_resource_instead_of_the_membership() -> Result<()> {
        let video = "jNQXAC9IVRw";
        let channel = "UC4QobU6STFB0P71PMvOGN5A";
        let playlist = "PLBCF2DAC6FFB574DE";
        for (feed, item, kind, id) in [
            (
                LibraryFeed::Subscriptions,
                json!({"id":"subscription-id","snippet":{"resourceId":{"channelId":channel}}}),
                Kind::Channel,
                channel,
            ),
            (
                LibraryFeed::Playlists,
                json!({"id":playlist,"snippet":{"channelId":channel}}),
                Kind::Playlist,
                playlist,
            ),
            (
                LibraryFeed::Videos(playlist),
                json!({"id":"playlist-item-id","snippet":{"resourceId":{"videoId":video}}}),
                Kind::Video,
                video,
            ),
            (
                LibraryFeed::Liked,
                json!({"id":video,"snippet":{"channelId":channel}}),
                Kind::Video,
                video,
            ),
        ] {
            let page = feed.page(&json!({"items":[item, {}], "nextPageToken":"page-two"}))?;
            assert_eq!(page.items.len(), 1);
            assert_eq!((page.items[0].kind, page.items[0].id.as_str()), (kind, id));
            assert_eq!(page.next, "page-two");
        }
        assert!(LibraryFeed::for_route(&Route::Subscriptions, false).is_none());
        assert!(LibraryFeed::for_route(&Route::List(1), true).is_none());
        Ok(())
    }
}
