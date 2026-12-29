use crate::{account::Account, api::Api, data::*, db::Db, downloads, extract::Extractor};
use anyhow::{Context, Result, ensure};
use std::time::Duration;

#[test]
fn youtube_handoff_links_only_to_the_current_public_video() {
    let mut card = Card {
        id: "jNQXAC9IVRw".into(),
        ..Default::default()
    };
    assert_eq!(
        card.public_video_link(7.9).as_deref(),
        Some("https://www.youtube.com/watch?v=jNQXAC9IVRw&t=7s")
    );
    card.live = true;
    assert_eq!(
        card.public_video_link(7.).as_deref(),
        Some("https://www.youtube.com/watch?v=jNQXAC9IVRw")
    );
    card.kind = Kind::Short;
    assert_eq!(
        card.public_video_link(0.).as_deref(),
        Some("https://www.youtube.com/shorts/jNQXAC9IVRw")
    );
    card.kind = Kind::Playlist;
    assert!(card.public_video_link(0.).is_none());
    card.kind = Kind::Video;
    card.local_source = "/media/archivo.mp4".into();
    assert!(card.public_video_link(0.).is_none());
    card.local_source.clear();
    card.id = "abc?extra=x".into();
    assert!(card.public_video_link(0.).is_none());
}

#[test]
fn library_survives_restart_and_restore() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("biblioteca.sqlite3");
    let backup = dir.path().join("respaldo.sqlite3");
    let card = Card {
        id: "jNQXAC9IVRw".into(),
        title: "Me at the zoo".into(),
        ..Default::default()
    };
    let mut db = Db::open(&path)?;
    db.record(&card, 7., 19.)?;
    let list = db.create_list("Para después", None)?;
    db.in_list(list, &card, true)?;
    db.export(&backup)?;
    db.clear_history(None)?;
    db.in_list(list, &card, false)?;
    db.restore(&backup)?;
    drop(db);
    let db = Db::open(&path)?;
    ensure!(db.progress(&card.id)? == 7. && db.contains(list, &card.id)?);
    db.record(&card, 19., 19.)?;
    ensure!(db.progress(&card.id)? == 0. && db.history(true)?.is_empty());
    Ok(())
}

#[test]
fn preferred_audio_survives_restart_and_upgrading_old_settings() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("biblioteca.sqlite3");
    let db = Db::open(&file)?;
    db.0.execute(
        "INSERT INTO settings VALUES ('preferences', ?1)",
        [r#"{"lang":"en","quality":480}"#],
    )?;
    let mut prefs = db.settings()?;
    assert_eq!(prefs.audio_language, "es");
    assert_eq!(prefs.quality, 480);
    for tag in ["fr", "", "es"] {
        prefs.audio_language = tag.into();
        db.save_settings(&prefs)?;
        assert_eq!(Db::open(&file)?.settings()?.audio_language, tag);
    }
    Ok(())
}

#[tokio::test]
#[ignore = "usa YouTube público, sin cuenta"]
async fn public_youtube() -> Result<()> {
    let api = Api::new(Account::default(), "es")?;
    let search = api.search("Me at the zoo", &Filters::default()).await?;
    ensure!(
        !search.items.is_empty() && !search.next.is_empty(),
        "Búsqueda sin resultados o continuación"
    );
    let second = api
        .more("search", &search.next)
        .await
        .context("Continuación de búsqueda")?;
    ensure!(!second.items.is_empty(), "No se pudo paginar la búsqueda");
    let watch = api.watch("jNQXAC9IVRw").await?;
    ensure!(
        !watch.title.is_empty() && !watch.comments.is_empty(),
        "Faltan datos de la página de video"
    );
    let shorts = api.shorts().await.context("Primeros Shorts")?;
    let thread = api
        .comments(&watch.comments)
        .await
        .context("Primeros comentarios")?;
    ensure!(
        !thread.items.is_empty() && !thread.next.is_empty(),
        "Hilo sin comentarios o sin continuación"
    );
    let more = api.comments(&thread.next).await?;
    ensure!(
        more.items
            .iter()
            .any(|c| !thread.items.iter().any(|old| old.id == c.id)),
        "La segunda página no agregó comentarios"
    );
    let parent = thread
        .items
        .iter()
        .find(|c| !c.replies.is_empty())
        .context("Falta un hilo con respuestas")?;
    let replies = api.comments(&parent.replies).await?;
    ensure!(
        !replies.items.is_empty()
            && replies
                .items
                .iter()
                .all(|c| c.id != parent.id && !c.author.is_empty()),
        "Respuestas faltantes"
    );
    println!(
        "Comentarios: {} + {}, respuestas: {}",
        thread.items.len(),
        more.items.len(),
        replies.items.len()
    );
    println!(
        "{}: {} resultados, {} en la segunda página, {} comentarios, {} relacionados",
        watch.title,
        search.items.len(),
        second.items.len(),
        thread.items.len(),
        watch.related.items.len()
    );
    ensure!(
        shorts.items.len() >= 2,
        "El feed de Shorts no permite avanzar: {} elementos",
        shorts.items.len()
    );
    ensure!(
        !shorts.next.is_empty()
            && !api
                .more(&shorts.next_path, &shorts.next)
                .await?
                .items
                .is_empty(),
        "Falló la continuación de Shorts"
    );
    ensure!(
        !api.suggest("documental").await?.is_empty(),
        "No se recibieron sugerencias"
    );
    Ok(())
}

#[test]
#[ignore = "descarga real de un video público corto con yt-dlp y FFmpeg"]
fn download_and_decode() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_owned();
    let paths = Paths {
        db: root.join("biblioteca.sqlite3"),
        cache: root.join("cache"),
        tools: root.join("bin"),
        downloads: root.join("videos"),
    };
    let db = Db::open(&paths.db)?;
    let rt = tokio::runtime::Runtime::new()?;
    let extractor = Extractor::default();
    let m = rt.block_on(extractor.resolve(&paths, "jNQXAC9IVRw", "", false))?;
    for music in [true, false] {
        crate::player::check_stream(&m, music)?;
    }
    let (video, audio) = m.pick(480, "es", |_| Some(true))?;
    ensure!(video.audio || audio.is_some(), "Falta el audio");
    if m.formats.iter().any(|f| f.mime == "video/avc") {
        let (legacy, _) = m.pick(480, "es", |mime| (mime == "video/avc").then_some(false))?;
        ensure!(
            legacy.mime == "video/avc",
            "Se eligió un códec no instalado"
        );
    }
    ensure!(m.pick(480, "es", |_| None).is_err());
    let sound = m.audio_track("es")?;
    ensure!(
        sound.audio && (!m.formats.iter().any(|f| f.audio && !f.video) || !sound.video),
        "Modo música eligió video aunque existía una pista de audio"
    );
    let queue = downloads::Queue::new(paths.clone(), Default::default(), &rt)?;
    queue.add(&db, &m.card, "480p", &paths.downloads, None)?;
    let file = rt.block_on(async {
        tokio::time::timeout(Duration::from_secs(150), async {
            loop {
                let j = downloads::rows(&db)?.pop().context("Descarga ausente")?;
                ensure!(j.state != "error", "{}", j.error);
                if j.state == "done" {
                    ensure!(
                        j.progress.bytes > 0 && j.progress.ratio().is_some(),
                        "Se perdió el progreso de yt-dlp"
                    );
                    return j.file.context("Descarga sin archivo");
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        })
        .await?
    })?;
    let decoded = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file,pipe",
            "-i",
            &file,
            "-t",
            "1",
            "-f",
            "null",
            "-",
        ])
        .status()?;
    ensure!(
        decoded.success(),
        "El archivo no se pudo decodificar sin red"
    );
    queue.add(&db, &m.card, "480p", &paths.downloads, Some((4., 10.)))?;
    let clip = rt.block_on(async {
        tokio::time::timeout(Duration::from_secs(150), async {
            loop {
                let j = downloads::rows(&db)?.remove(0);
                ensure!(j.state != "error", "{}", j.error);
                if j.state == "done" {
                    return j.file.context("Fragmento sin archivo");
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        })
        .await?
    })?;
    let probe = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "csv=p=0",
            &clip,
        ])
        .output()?;
    let seconds = std::str::from_utf8(&probe.stdout)?.trim().parse::<f64>()?;
    ensure!((seconds - 6.).abs() < 0.45 && clip != file && std::path::Path::new(&file).is_file());
    println!("Fragmento 4–10 s: {seconds} s");
    println!(
        "{}: {} calidades, {} idiomas, archivo decodificado sin protocolos de red",
        m.card.title,
        m.heights().len(),
        m.subs.len()
    );
    Ok(())
}
