use super::renderers::*;
use crate::data::*;
use serde_json::Value as V;
use std::collections::HashMap;

fn author_channel(id: &V, command: &V) -> String {
    // A comment can also link to other channels in its body or replies.
    [id, &first(command, "browseEndpoint")["browseId"]]
        .into_iter()
        .filter_map(V::as_str)
        .find(|id| id.starts_with("UC") && id.len() == 24 && valid_id(id))
        .unwrap_or_default()
        .into()
}

fn action(v: &V, name: &str, path: &str) -> Option<Action> {
    let body = first(v, name);
    (!body.is_null()).then(|| Action {
        path: path.into(),
        body: body.clone(),
    })
}
pub fn parse(v: &V) -> Comments {
    let mut out = Comments::default();
    let entities = nodes(v, "mutations")
        .into_iter()
        .filter_map(V::as_array)
        .flatten()
        .filter_map(|m| Some((m["entityKey"].as_str()?, &m["payload"])))
        .collect::<HashMap<_, _>>();
    // YouTube representa las filas y sus entidades en dos colecciones paralelas.
    for group in nodes(v, "continuationItems") {
        for row in group.as_array().into_iter().flatten() {
            if let Some(ct) = row.get("continuationItemRenderer") {
                out.next = token(ct);
                continue;
            }
            let thread = row.get("commentThreadRenderer").unwrap_or(row);
            let vm = nodes(thread, "commentViewModel")
                .into_iter()
                .find(|m| m["commentKey"].is_string());
            let mut c = Comment::default();
            if let Some(m) = vm {
                let lookup = |key: &str, kind: &str| {
                    entities
                        .get(m[key].as_str().unwrap_or(""))
                        .map(|v| &v[kind])
                        .unwrap_or(&V::Null)
                };
                let e = lookup("commentKey", "commentEntityPayload");
                let state = lookup("toolbarStateKey", "engagementToolbarStateEntityPayload");
                let bar = lookup("toolbarSurfaceKey", "engagementToolbarSurfaceEntityPayload");
                c.id = s(&e["properties"]["commentId"]);
                c.author = s(&e["author"]["displayName"]);
                c.channel_id =
                    author_channel(&e["author"]["channelId"], &e["author"]["channelCommand"]);
                c.avatar = s(&e["author"]["avatarThumbnailUrl"]);
                c.text = text(&e["properties"]["content"]);
                c.likes = text(&e["toolbar"]["likeCountNotliked"]);
                if c.likes.is_empty() {
                    c.likes = text(&e["toolbar"]["likeCountA11y"]);
                }
                c.date = s(&e["properties"]["publishedTime"]);
                c.liked = state["likeState"] == "TOOLBAR_LIKE_STATE_LIKED";
                c.like = action(
                    &bar["likeCommand"],
                    "performCommentActionEndpoint",
                    "comment/perform_comment_action",
                );
                c.unlike = action(
                    &bar["unlikeCommand"],
                    "performCommentActionEndpoint",
                    "comment/perform_comment_action",
                );
                c.reply = action(
                    bar,
                    "createCommentReplyEndpoint",
                    "comment/create_comment_reply",
                );
            } else {
                let e = first(thread, "commentRenderer");
                c.id = s(&e["commentId"]);
                c.author = text(&e["authorText"]);
                c.channel_id = author_channel(
                    &e["authorEndpoint"]["browseEndpoint"]["browseId"],
                    &e["authorText"],
                );
                c.avatar = thumb(&e["authorThumbnail"]);
                c.text = text(&e["contentText"]);
                c.date = text(&e["publishedTimeText"]);
                c.likes = text(&e["voteCount"]);
                let b = first(e, "commentActionButtonsRenderer");
                let like = first(&b["likeButton"], "toggleButtonRenderer");
                c.liked = like["isToggled"].as_bool().unwrap_or(false);
                c.like = action(
                    &like["defaultServiceEndpoint"],
                    "performCommentActionEndpoint",
                    "comment/perform_comment_action",
                );
                c.unlike = action(
                    &like["toggledServiceEndpoint"],
                    "performCommentActionEndpoint",
                    "comment/perform_comment_action",
                );
                c.reply = action(
                    b,
                    "createCommentReplyEndpoint",
                    "comment/create_comment_reply",
                );
            }
            if !c.id.is_empty() {
                c.replies = token(&thread["replies"]);
                out.items.push(c);
            }
        }
    }
    for menu in nodes(v, "sortFilterSubMenuRenderer") {
        for item in menu["subMenuItems"].as_array().into_iter().flatten() {
            let t = token(item);
            if !t.is_empty() {
                out.sorts.push((text(&item["title"]), t));
            }
        }
    }
    out.post = action(
        first(v, "commentsHeaderRenderer"),
        "createCommentEndpoint",
        "comment/create_comment",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn links_only_the_author_of_a_comment_or_reply() {
        let id = "UC4QobU6STFB0P71PMvOGN5A";
        let endpoint = json!({"browseEndpoint":{"browseId":id}});
        let page = json!({
            "continuationItems":[
                {"commentThreadRenderer":{"commentViewModel":{"commentKey":"root"}}},
                {"commentViewModel":{"commentKey":"reply"}},
                {"commentRenderer":{"commentId":"legacy","authorEndpoint":endpoint}},
                {"commentRenderer":{"commentId":"deleted","contentText":{"runs":[{"navigationEndpoint":endpoint}]}}}
            ],
            "mutations":[
                {"entityKey":"root","payload":{"commentEntityPayload":{
                    "properties":{"commentId":"one"},"author":{"channelId":id}
                }}},
                {"entityKey":"reply","payload":{"commentEntityPayload":{
                    "properties":{"commentId":"two"},"author":{"channelCommand":{"innertubeCommand":endpoint}}
                }}}
            ]
        });
        let comments = parse(&page);
        assert_eq!(
            comments
                .items
                .iter()
                .map(|c| c.channel_id.as_str())
                .collect::<Vec<_>>(),
            [id, id, id, ""]
        );
    }
}
