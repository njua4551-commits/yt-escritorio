use super::*;
use rusqlite::OptionalExtension;

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Bookmark {
    pub video: String,
    pub seconds: f64,
    loaded: usize,
    order: Vec<String>,
}

fn list_key(route: &Route) -> Option<String> {
    match route {
        Route::List(id) => Some(format!("playlist:local:{id}")),
        Route::RemoteList { id, .. } => Some(format!("playlist:youtube:{id}")),
        _ => None,
    }
}

impl Db {
    pub(super) fn bookmark(&self, route: &Route) -> Result<Option<Bookmark>> {
        let Some(key) = list_key(route) else {
            return Ok(None);
        };
        let json: Option<String> = self
            .0
            .query_row("SELECT value FROM settings WHERE key=?", [key], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(json.map(|s| serde_json::from_str(&s)).transpose()?)
    }

    fn write_bookmark(&self, key: &str, mark: Option<&Bookmark>) -> Result<()> {
        if let Some(mark) = mark {
            self.0.execute(
                "INSERT OR REPLACE INTO settings VALUES (?,?)",
                [key, &serde_json::to_string(mark)?],
            )?;
        } else {
            self.0.execute("DELETE FROM settings WHERE key=?", [key])?;
        }
        Ok(())
    }
}

fn playable(c: &&Card) -> bool {
    matches!(c.kind, Kind::Video | Kind::Short)
}

impl App {
    pub(super) fn save_list_position(&mut self) {
        let (Some((key, shuffled)), Some(p), Some(w)) =
            (&self.list_context, &self.player, &self.watch)
        else {
            return;
        };
        if self.settings.pause_history || (!p.ended && (!p.ready || p.pos <= 0.)) {
            return;
        }
        // Commit the next track before opening it, including on a slow connection.
        let track = if p.ended {
            self.next_list_index().map(|i| (&self.playing_list[i], 0.))
        } else {
            Some((&w.card, if w.card.live { 0. } else { p.pos }))
        };
        let mark = track.map(|(c, seconds)| Bookmark {
            video: c.id.clone(),
            seconds,
            loaded: self.playing_list.len(),
            order: if *shuffled {
                self.playing_list.iter().map(|c| c.id.clone()).collect()
            } else {
                vec![]
            },
        });
        let result = self.db.write_bookmark(key, mark.as_ref());
        if result.is_ok() && list_key(&self.route).as_ref() == Some(key) {
            self.list_bookmark = mark;
        }
        self.feedback(result);
    }

    pub fn start_list(&mut self, from: usize, shuffle: bool) {
        let sequence = self.page.items.iter().take(from).filter(playable).count();
        let mut items: Vec<_> = self.page.items.iter().filter(playable).cloned().collect();
        if shuffle {
            use rand::seq::SliceRandom;
            items.shuffle(&mut rand::rng());
        }
        self.play_queue(items, sequence, shuffle, 0.);
    }

    pub fn continue_list(&mut self) {
        self.finding_bookmark = false;
        let Some(mark) = &self.list_bookmark else {
            return;
        };
        // Restore the loaded portion, even when the shuffled current item
        // happens to appear on the first page.
        if !self.page.next.is_empty()
            && (self.page.items.iter().filter(playable).count() < mark.loaded
                || !self.page.items.iter().any(|c| c.id == mark.video))
        {
            self.finding_bookmark = true;
            self.more();
            return;
        }
        let mut items: Vec<_> = self.page.items.iter().filter(playable).cloned().collect();
        let shuffled = !mark.order.is_empty();
        if shuffled {
            let ranks: HashMap<_, _> = mark
                .order
                .iter()
                .enumerate()
                .map(|(i, id)| (id, i))
                .collect();
            items.sort_by_key(|c| ranks.get(&c.id).copied().unwrap_or(usize::MAX));
        }
        if let Some(i) = items.iter().position(|c| c.id == mark.video) {
            self.play_queue(items, i, shuffled, mark.seconds);
        } else {
            self.message("El video guardado ya no está disponible en esta playlist.");
        }
    }

    fn play_queue(&mut self, items: Vec<Card>, index: usize, shuffled: bool, seconds: f64) {
        let (Some(key), Some(card)) = (list_key(&self.route), items.get(index)) else {
            return;
        };
        self.open_track(card.clone(), None, Some(seconds));
        self.list_context = Some((key, shuffled));
        self.sequence = index;
        self.playing_list = items;
    }

    pub(super) fn step_list(&mut self, index: usize) {
        self.open_track(self.playing_list[index].clone(), None, Some(0.));
        self.sequence = index;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separate_playlists_survive_restart_and_outside_playback() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("library.db");
        let db = Db::open(&path)?;
        let card = Card {
            id: "shared".into(),
            ..Default::default()
        };
        let a = Route::List(1);
        let b = Route::RemoteList {
            id: "1".into(),
            title: "B".into(),
        };
        for (route, pos) in [(&a, 21.), (&b, 58.)] {
            let mark = Bookmark {
                video: card.id.clone(),
                seconds: pos,
                loaded: 2,
                order: vec!["shared".into(), "next".into()],
            };
            db.write_bookmark(&list_key(route).unwrap(), Some(&mark))?;
        }
        drop(db);
        let db = Db::open(&path)?;
        db.record(&card, 92., 120.)?;
        assert_eq!(db.progress("shared")?, 92.);
        let mark = db.bookmark(&a)?.unwrap();
        assert_eq!(mark.seconds, 21.);
        assert_eq!(mark.order, ["shared", "next"]);
        db.write_bookmark(&list_key(&a).unwrap(), None)?;
        assert!(db.bookmark(&a)?.is_none());
        assert_eq!(db.bookmark(&b)?.unwrap().seconds, 58.);
        assert!(db.bookmark(&Route::Home)?.is_none());
        Ok(())
    }
}
