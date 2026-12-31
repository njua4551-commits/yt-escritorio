use crate::{data::*, db::Db, resources::ytdlp};
use anyhow::{Context, Result, ensure};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    sync::{Notify, oneshot},
};

pub const PRESETS: [&str; 6] = ["4K", "1080p", "720p", "480p", "M4A", "MP3"];
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub phase: String,
    pub fraction: Option<f32>,
    pub bytes: u64,
    pub total: u64,
    pub speed: f64,
    pub eta: f64,
}
impl Progress {
    pub fn ratio(&self) -> Option<f32> {
        self.fraction
            .or_else(|| (self.total > 0).then(|| (self.bytes as f32 / self.total as f32).min(0.99)))
    }
    pub fn label(&self) -> &str {
        if self.phase.is_empty() {
            "Preparando"
        } else {
            &self.phase
        }
    }
}
pub fn clip_time(text: &str) -> Option<f64> {
    let text = text.trim();
    if !text.contains(':') {
        return text
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v >= 0.);
    }
    let mut parts = text.split(':');
    let mut seconds = parts.next()?.parse::<u32>().ok()?;
    for (i, part) in parts.enumerate() {
        let n = part.parse::<u32>().ok()?;
        if n >= 60 || i > 1 {
            return None;
        }
        seconds = seconds.checked_mul(60)?.checked_add(n)?;
    }
    Some(seconds.into())
}
#[derive(Clone, Debug)]
pub struct Download {
    pub id: i64,
    pub card: Card,
    pub preset: String,
    pub folder: PathBuf,
    pub start: Option<f64>,
    pub end: Option<f64>,
    pub state: String,
    pub file: Option<String>,
    pub error: String,
    pub progress: Progress,
}
pub fn rows(db: &Db) -> Result<Vec<Download>> {
    db.0.prepare("SELECT d.id,data,preset,folder,start,end,state,file,error,progress FROM downloads d JOIN videos v ON v.id=d.video_id ORDER BY d.id DESC")?.query_map([],|r|Ok((r.get(0)?,r.get::<_,String>(1)?,r.get(2)?,r.get::<_,String>(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?,r.get(8)?,r.get::<_,String>(9)?)))?
    .map(|r|{let (id,s,preset,path,start,end,state,file,error,p)=r?;Ok(Download{id,card:serde_json::from_str(&s)?,preset,folder:path.into(),start,end,state,file,error,progress:serde_json::from_str(&p)?})}).collect()
}
type Active = Arc<Mutex<HashMap<i64, Option<oneshot::Sender<()>>>>>;
#[derive(Clone)]
pub struct Queue {
    active: Active,
    wake: Arc<Notify>,
}
impl Queue {
    pub fn new(p: Paths, ctx: eframe::egui::Context, rt: &tokio::runtime::Runtime) -> Result<Self> {
        let owner = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(p.db.with_extension("lock"))?;
        fs2::FileExt::try_lock_exclusive(&owner)
            .context("La biblioteca ya está abierta en otra ventana de YT Escritorio")?;
        let db = Db::open(&p.db)?;
        db.0.execute(
            "UPDATE downloads SET state='queued' WHERE state='running'",
            [],
        )?;
        let q = Self {
            active: Default::default(),
            wake: Default::default(),
        };
        let queue = q.clone();
        rt.spawn(async move {
            let _owner = owner;
            loop {
                if let Err(e) = queue.schedule(&p, &ctx) {
                    eprintln!("Cola: {e}");
                }
                queue.wake.notified().await;
            }
        });
        Ok(q)
    }
    fn schedule(&self, p: &Paths, ctx: &eframe::egui::Context) -> Result<()> {
        let db = Db::open(&p.db)?;
        let s = db.settings()?;
        let mut jobs = rows(&db)?;
        jobs.reverse();
        for j in jobs.into_iter().filter(|j| j.state == "queued") {
            let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
            if active.len() >= s.concurrency.clamp(1, 8) {
                break;
            }
            if active.contains_key(&j.id) {
                continue;
            }
            if db.0.execute(
                "UPDATE downloads SET state='running',error='',progress='{}' WHERE id=? AND state='queued'",
                [j.id],
            )? != 1
            {
                continue;
            }
            let (tx, rx) = oneshot::channel();
            active.insert(j.id, Some(tx));
            drop(active);
            let queue = self.clone();
            let p = p.clone();
            let ctx = ctx.clone();
            let browser = s.browser.clone();
            tokio::spawn(async move {
                let id = j.id;
                let result = run(&p, &j, &browser, rx, &ctx).await;
                if let Ok(db) = Db::open(&p.db) {
                    let update=match result{
                    Ok(file)=>db.0.execute("UPDATE downloads SET state='done',file=? WHERE id=? AND state='running'",params![file,id]),
                    Err(e)=>db.0.execute("UPDATE downloads SET state='error',error=? WHERE id=? AND state='running'",params![e.to_string(),id])};
                    if let Err(e) = update {
                        eprintln!("Descarga {id}: {e}");
                    }
                }
                queue
                    .active
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&id);
                ctx.request_repaint();
                queue.refresh();
            });
        }
        Ok(())
    }
    pub fn refresh(&self) {
        self.wake.notify_one();
    }
    pub fn busy(&self) -> bool {
        !self
            .active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty()
    }
    pub fn add(
        &self,
        db: &Db,
        c: &Card,
        preset: &str,
        folder: &Path,
        range: Option<(f64, f64)>,
    ) -> Result<()> {
        ensure!(PRESETS.contains(&preset), "Preset no válido");
        if let Some((a, b)) = range {
            ensure!(
                a.is_finite() && b.is_finite() && a >= 0. && b > a,
                "El final debe ser posterior al inicio"
            );
        }
        let tx = db.0.unchecked_transaction()?;
        db.save(c)?;
        tx.execute("INSERT INTO downloads(video_id,preset,folder,start,end,state) VALUES (?,?,?,?,?,'queued')",params![c.id,preset,folder.to_str().context("Ruta inválida")?,range.map(|r|r.0),range.map(|r|r.1)])?;
        tx.commit()?;
        self.refresh();
        Ok(())
    }
    pub fn state(&self, db: &Db, id: i64, state: &str) -> Result<()> {
        ensure!(
            ["paused", "canceled", "queued"].contains(&state),
            "Estado inválido"
        );
        db.0.execute(
            "UPDATE downloads SET state=?,error='' WHERE id=? AND state!='done'",
            params![state, id],
        )?;
        if state != "queued"
            && let Some(tx) = self
                .active
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get_mut(&id)
                .and_then(Option::take)
        {
            let _ = tx.send(());
        }
        self.refresh();
        Ok(())
    }
}
fn format(p: &str) -> String {
    match p {
        "M4A" => "bestaudio[ext=m4a]/bestaudio/best".into(),
        "MP3" => "bestaudio/best".into(),
        p => {
            let h = match p {
                "4K" => 2160,
                "1080p" => 1080,
                "720p" => 720,
                _ => 480,
            };
            format!("bv*[height<={h}]+ba/b[height<={h}]/worst")
        }
    }
}
async fn run(
    p: &Paths,
    j: &Download,
    browser: &str,
    mut stop: oneshot::Receiver<()>,
    ctx: &eframe::egui::Context,
) -> Result<String> {
    let folder = &j.folder;
    tokio::fs::create_dir_all(folder).await?;
    let fmt = format(&j.preset);
    let url = watch(&j.card.id);
    let make = || -> Result<tokio::process::Command> {
        let mut c = ytdlp(p)?;
        c.args(["--no-playlist", "--format", &fmt]);
        if !browser.is_empty() {
            crate::resources::session_args(&mut c, browser, p);
        }
        Ok(c)
    };
    let mut probe = make()?;
    probe.args(["--dump-single-json", "--no-warnings", "--", &url]);
    let output = tokio::select! {_=&mut stop=>anyhow::bail!("Interrumpida"),r=tokio::time::timeout(Duration::from_secs(75),probe.output())=>r??};
    ensure!(output.status.success(), "{}", last_error(&output.stderr));
    let info: Value = serde_json::from_slice(&output.stdout)?;
    let size = info["filesize"]
        .as_u64()
        .or(info["filesize_approx"].as_u64())
        .unwrap_or_else(|| {
            (info["duration"].as_f64().unwrap_or(0.) * info["tbr"].as_f64().unwrap_or(0.) * 125.)
                as u64
        });
    let db = Db::open(&p.db)?;
    let mut notify = move |progress: Progress| -> Result<()> {
        db.0.execute(
            "UPDATE downloads SET progress=? WHERE id=? AND state='running'",
            params![serde_json::to_string(&progress)?, j.id],
        )?;
        ctx.request_repaint();
        Ok(())
    };
    let clip = j.start.zip(j.end);
    let duration = info["duration"].as_f64().unwrap_or_default();
    if let Some((a, b)) = clip {
        ensure!(
            duration > 0. && a < duration && b <= duration + 0.05,
            "El fragmento debe estar dentro del video (duración: {})",
            clock(duration)
        );
    }
    let fraction = clip.map_or(1., |(a, b)| (b - a) / duration);
    let required = (size as f64 * fraction * 2.) as u64 + 32 * 1024 * 1024;
    ensure!(
        fs2::available_space(folder)? > required,
        "No hay espacio suficiente (se estiman {} MiB con temporales)",
        required >> 20
    );
    let Some((start, end)) = clip else {
        return transfer(
            make()?,
            j,
            folder,
            &url,
            &info,
            false,
            &mut stop,
            &mut notify,
        )
        .await;
    };
    let temp = tempfile::Builder::new()
        .prefix(".yt-clip-")
        .tempdir_in(folder)?;
    let length = end - start;
    notify(Progress {
        phase: "Recortando".into(),
        ..Default::default()
    })?;
    let direct = transfer(
        make()?,
        j,
        temp.path(),
        &url,
        &info,
        true,
        &mut stop,
        &mut notify,
    )
    .await;
    let audio = matches!(j.preset.as_str(), "MP3" | "M4A");
    let valid = async |path: &Path| -> bool {
        let Ok(result) = tool("ffprobe")
            .args([
                "-v",
                "error",
                "-protocol_whitelist",
                "file,pipe",
                "-show_entries",
                "format=duration:stream=codec_type",
                "-of",
                "json",
            ])
            .arg(path)
            .output()
            .await
        else {
            return false;
        };
        let Ok(v) = serde_json::from_slice::<Value>(&result.stdout) else {
            return false;
        };
        let has = |kind: &str| {
            v["streams"]
                .as_array()
                .is_some_and(|s| s.iter().any(|x| x["codec_type"] == kind))
        };
        result.status.success()
            && has("audio")
            && (audio || has("video"))
            && v["format"]["duration"]
                .as_str()
                .and_then(|s| s.parse::<f64>().ok())
                .is_some_and(|d| d > 0. && (d - length).abs() <= 0.45)
    };
    let output = match direct {
        Ok(path) if valid(Path::new(&path)).await => PathBuf::from(path),
        _ => {
            ensure!(
                matches!(stop.try_recv(), Err(oneshot::error::TryRecvError::Empty)),
                "Interrumpida"
            );
            ensure!(
                fs2::available_space(folder)? > size.saturating_mul(3).saturating_add(required),
                "No hay espacio para el recorte local"
            );
            let source = temp.path().join("original");
            tokio::fs::create_dir(&source).await?;
            notify(Progress {
                phase: "Bajando original".into(),
                ..Default::default()
            })?;
            let input = transfer(
                make()?,
                j,
                &source,
                &url,
                &info,
                false,
                &mut stop,
                &mut notify,
            )
            .await?;
            let ext = if audio {
                j.preset.to_lowercase()
            } else {
                "mp4".into()
            };
            let out = temp
                .path()
                .join(
                    Path::new(&input)
                        .file_name()
                        .context("Archivo sin nombre")?,
                )
                .with_extension(ext);
            notify(Progress {
                phase: "Recortando".into(),
                fraction: Some(0.99),
                ..Default::default()
            })?;
            let mut ff = tool("ffmpeg");
            ff.args([
                "-nostdin",
                "-v",
                "error",
                "-y",
                "-protocol_whitelist",
                "file,pipe",
                "-ss",
                &start.to_string(),
                "-i",
                &input,
                "-t",
                &length.to_string(),
            ]);
            if audio {
                ff.arg("-vn");
            } else {
                ff.args(["-c:v", "libx264", "-preset", "veryfast", "-c:a", "aac"]);
            }
            ff.arg(&out);
            let result =
                tokio::select! {_=&mut stop=>anyhow::bail!("Interrumpida"),r=ff.output()=>r?};
            ensure!(
                result.status.success(),
                "Error al recortar: {}",
                last_error(&result.stderr)
            );
            ensure!(
                valid(&out).await,
                "No se pudo verificar la duración o las pistas del fragmento"
            );
            out
        }
    };
    let name = output
        .file_stem()
        .context("Fragmento sin nombre")?
        .to_string_lossy();
    let ext = output
        .extension()
        .context("Fragmento sin extensión")?
        .to_string_lossy();
    let dest = folder.join(format!("{name} [{start}-{end}s].{ext}"));
    ensure!(!dest.exists(), "Ya existe un archivo con ese nombre");
    tokio::fs::rename(output, &dest).await?;
    Ok(dest.to_string_lossy().into_owned())
}
fn tool(name: &str) -> tokio::process::Command {
    let exe = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    crate::resources::command(
        crate::resources::sidecar_resource(&exe).unwrap_or_else(|| exe.into()),
    )
}
// yt-dlp restarts its counter for each track. Count each format only once,
// including repeated "finished" events and resumed downloads.
struct TransferProgress {
    parts: Vec<(String, u64, u64)>,
    last: f32,
}
impl TransferProgress {
    fn new(info: &Value) -> Self {
        let parts = info["requested_formats"]
            .as_array()
            .map(Vec::as_slice)
            .filter(|a| !a.is_empty())
            .unwrap_or_else(|| std::slice::from_ref(info))
            .iter()
            .map(|v| {
                let size = v["filesize"]
                    .as_u64()
                    .or(v["filesize_approx"].as_u64())
                    .unwrap_or_else(|| {
                        (info["duration"].as_f64().unwrap_or_default()
                            * v["tbr"].as_f64().unwrap_or_default()
                            * 125.) as u64
                    });
                (
                    v["format_id"].as_str().unwrap_or_default().to_owned(),
                    0,
                    size,
                )
            })
            .collect();
        Self { parts, last: 0. }
    }
    fn update(&mut self, v: &Value, original: bool) -> Progress {
        let id = v["id"].as_str().unwrap_or_default();
        let index = self
            .parts
            .iter()
            .position(|(key, _, _)| key == id)
            .unwrap_or_else(|| {
                self.parts
                    .iter()
                    .position(|(_, n, t)| *t == 0 || n < t)
                    .unwrap_or(0)
            });
        let (key, n, total) = &mut self.parts[index];
        if key != id {
            *key = id.to_owned();
        }
        *n = (*n).max(v["bytes"].as_u64().unwrap_or_default());
        let finished = v["status"] == "finished";
        if finished && *n > 0 {
            *total = *n;
        } else if let Some(size) = v["total"].as_u64().or(v["estimate"].as_u64()) {
            *total = size;
        }
        let bytes = self.parts.iter().map(|p| p.1).sum();
        let total = if self.parts.iter().any(|p| p.2 == 0) {
            0
        } else {
            self.parts.iter().map(|p| p.2.max(p.1)).sum()
        };
        let mut p = Progress {
            bytes,
            total,
            speed: v["speed"].as_f64().unwrap_or_default(),
            eta: v["eta"].as_f64().unwrap_or_default(),
            ..Default::default()
        };
        if let Some(r) = p.ratio() {
            self.last = self.last.max(r);
            p.fraction = Some(self.last);
        }
        p.phase = if finished && index + 1 == self.parts.len() {
            "Procesando"
        } else if original {
            "Bajando original"
        } else {
            "Descargando"
        }
        .into();
        if self.parts.len() > 1 && p.speed > 0. && total > bytes {
            p.eta = (total - bytes) as f64 / p.speed;
        }
        p
    }
}
#[allow(clippy::too_many_arguments)]
async fn transfer(
    mut cmd: tokio::process::Command,
    j: &Download,
    folder: &Path,
    url: &str,
    info: &Value,
    section: bool,
    stop: &mut oneshot::Receiver<()>,
    notify: &mut impl Fn(Progress) -> Result<()>,
) -> Result<String> {
    let mut progress = TransferProgress::new(info);
    // yt-dlp otherwise reports success after skipping missing DASH/HLS fragments.
    if info["is_live"] != true {
        cmd.arg("--abort-on-unavailable-fragments");
    }
    cmd.args(["--newline","--progress","--continue","--no-overwrites","--restrict-filenames","--trim-filenames","150","--paths"]).arg(folder)
        .arg("--paths").arg(format!("temp:{}",folder.join(".yt-parciales").join(j.id.to_string()).display()))
        .arg("-o").arg(format!("%(title).95B [%(id)s]-{}.%(ext)s",j.id))
        // Missing fields otherwise render as bare NA, invalidating the entire JSON line.
        .args(["--output-na-placeholder","null","--progress-template",r#"download:P {"id":%(info.format_id)j,"status":%(progress.status)j,"bytes":%(progress.downloaded_bytes)j,"total":%(progress.total_bytes)j,"estimate":%(progress.total_bytes_estimate)j,"speed":%(progress.speed)j,"eta":%(progress.eta)j}"#,
            "--print","after_move:F %(filepath)j","--no-simulate"]);
    if ["M4A", "MP3"].contains(&j.preset.as_str()) {
        cmd.args(["-x", "--audio-format", &j.preset.to_lowercase()]);
    } else {
        cmd.args(["--merge-output-format", "mkv"]);
    }
    if section && let (Some(a), Some(b)) = (j.start, j.end) {
        cmd.args([
            "--download-sections",
            &format!("*{a}-{b}"),
            "--force-keyframes-at-cuts",
            "--downloader-args",
            "ffmpeg_o:-progress pipe:2 -nostats",
        ]);
    }
    #[cfg(unix)]
    cmd.process_group(0);
    let mut child = cmd
        .args(["--", url])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut lines = BufReader::new(child.stdout.take().context("Sin salida de yt-dlp")?).lines();
    let mut err = BufReader::new(child.stderr.take().context("Sin diagnóstico de yt-dlp")?).lines();
    let mut file = None;
    let mut msg = String::new();
    let (mut stdout, mut stderr) = (true, true);
    while stdout || stderr {
        tokio::select! {
            _=&mut *stop=>{kill_tree(&mut child).await;anyhow::bail!("Interrumpida");}
            line=err.next_line(),if stderr=>match line?{Some(s)=>{
                if section && let Some(us)=s.strip_prefix("out_time_us=").and_then(|s|s.parse::<f64>().ok()) && let Some((a,b))=j.start.zip(j.end){
                    notify(Progress{phase:"Recortando".into(),fraction:Some((us/1e6/(b-a)).clamp(0.,0.99) as f32),..Default::default()})?;
                } else if !s.is_empty() {msg=s;}
            },None=>stderr=false},
            line=lines.next_line(),if stdout=>match line?{Some(s)=>{
                if let Some(v)=s.strip_prefix("F "){file=serde_json::from_str::<String>(v).ok();}
                if !section && let Some(v)=s.strip_prefix("P ") && let Ok(v)=serde_json::from_str::<Value>(v){
                    notify(progress.update(&v,j.start.is_some()))?;
                }
            },None=>stdout=false}
        }
    }
    ensure!(
        child.wait().await?.success(),
        "{}",
        if msg.is_empty() {
            "Falló la descarga"
        } else {
            &msg
        }
    );
    let file = file.context("El extractor no informó la ruta final")?;
    ensure!(Path::new(&file).is_file(), "El archivo final no existe");
    Ok(file)
}
async fn kill_tree(child: &mut tokio::process::Child) {
    if let Some(id) = child.id() {
        #[cfg(unix)]
        unsafe {
            libc::kill(-(id as i32), libc::SIGKILL);
        }
        #[cfg(windows)]
        {
            let _ = crate::resources::command("taskkill")
                .args(["/PID", &id.to_string(), "/T", "/F"])
                .output()
                .await;
        }
    }
    let _ = child.kill().await;
    let _ = child.wait().await;
}
fn last_error(b: &[u8]) -> String {
    String::from_utf8_lossy(b)
        .lines()
        .last()
        .unwrap_or("El extractor falló")
        .chars()
        .take(400)
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unknown_total_does_not_show_a_false_99_percent() {
        let mut t = TransferProgress::new(&serde_json::json!({"format_id":"v"}));
        let p = t.update(
            &serde_json::json!({"id":"v","bytes":4096,"total":null}),
            false,
        );
        assert_eq!(p.ratio(), None);
    }
    #[test]
    fn audio_continues_video_percentage() {
        use serde_json::json;
        let mut t = TransferProgress::new(
            &json!({"requested_formats":[{"format_id":"v","filesize":800},{"format_id":"a","filesize":200}]}),
        );
        for _ in 0..2 {
            let p = t.update(&json!({"id":"v","bytes":800,"status":"finished"}), false);
            assert_eq!(p.ratio(), Some(0.8));
            assert_eq!(p.label(), "Descargando");
        }
        assert_eq!(
            t.update(&json!({"id":"a","bytes":100}), false).ratio(),
            Some(0.9)
        );
        assert_eq!(
            t.update(&json!({"id":"a","bytes":200,"status":"finished"}), false)
                .ratio(),
            Some(0.99)
        );
    }
    #[test]
    fn clip_times_and_legacy_progress() {
        assert_eq!(clip_time(" 1:02:03 "), Some(3723.));
        assert_eq!(clip_time("2,5"), Some(2.5));
        for bad in ["-1:10", "NaN", "1:65", "0:12abc", "1:2:3:4"] {
            assert_eq!(clip_time(bad), None);
        }
        let p: Progress = serde_json::from_str(r#"{"bytes":1,"total":2}"#).unwrap();
        assert_eq!(p.ratio(), Some(0.5));
    }
}
