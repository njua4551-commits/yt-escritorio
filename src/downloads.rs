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
    pub bytes: u64,
    pub total: u64,
    pub speed: f64,
    pub eta: f64,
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
                "UPDATE downloads SET state='running',error='' WHERE id=? AND state='queued'",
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
    let fraction = match (j.start, j.end, info["duration"].as_f64()) {
        (Some(a), Some(b), Some(d)) if d > 0. => ((b - a) / d).min(1.),
        _ => 1.,
    };
    let required = (size as f64 * fraction * 2.) as u64 + 32 * 1024 * 1024;
    ensure!(
        fs2::available_space(folder)? > required,
        "No hay espacio suficiente (se estiman {} MiB con temporales)",
        required >> 20
    );
    let mut cmd = make()?;
    cmd.args(["--newline","--progress","--continue","--no-overwrites","--restrict-filenames","--trim-filenames","150","--paths"]).arg(folder)
        .arg("--paths").arg(format!("temp:{}",folder.join(".yt-parciales").join(j.id.to_string()).display()))
        .arg("-o").arg(format!("%(title).95B [%(id)s]-{}.%(ext)s",j.id))
        .args(["--progress-template",r#"download:P {"bytes":%(progress.downloaded_bytes)j,"total":%(progress.total_bytes)j,"estimate":%(progress.total_bytes_estimate)j,"speed":%(progress.speed)j,"eta":%(progress.eta)j}"#,
            "--print","after_move:F %(filepath)j","--no-simulate"]);
    if ["M4A", "MP3"].contains(&j.preset.as_str()) {
        cmd.args(["-x", "--audio-format", &j.preset.to_lowercase()]);
    } else {
        cmd.args(["--merge-output-format", "mkv"]);
    }
    if let (Some(a), Some(b)) = (j.start, j.end) {
        cmd.args([
            "--download-sections",
            &format!("*{a}-{b}"),
            "--force-keyframes-at-cuts",
        ]);
    }
    #[cfg(unix)]
    cmd.process_group(0);
    let mut child = cmd
        .args(["--", &url])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut lines = BufReader::new(child.stdout.take().context("Sin salida de yt-dlp")?).lines();
    let mut err = BufReader::new(child.stderr.take().context("Sin diagnóstico de yt-dlp")?).lines();
    let db = Db::open(&p.db)?;
    let mut file = None;
    let mut msg = String::new();
    let (mut stdout, mut stderr) = (true, true);
    while stdout || stderr {
        tokio::select! {
            _=&mut stop=>{kill_tree(&mut child).await;anyhow::bail!("Interrumpida");}
            line=err.next_line(),if stderr=>match line?{Some(s)=>msg=s,None=>stderr=false},
            line=lines.next_line(),if stdout=>match line?{Some(s)=>{
                if let Some(v)=s.strip_prefix("F "){file=serde_json::from_str::<String>(v).ok();}
                if let Some(v)=s.strip_prefix("P ") && let Ok(v)=serde_json::from_str::<Value>(v){
                    let progress=Progress{bytes:v["bytes"].as_u64().unwrap_or(0),total:v["total"].as_u64().or(v["estimate"].as_u64()).unwrap_or(size),speed:v["speed"].as_f64().unwrap_or(0.),eta:v["eta"].as_f64().unwrap_or(0.)};
                    db.0.execute("UPDATE downloads SET progress=? WHERE id=? AND state='running'",params![serde_json::to_string(&progress)?,j.id])?;ctx.request_repaint();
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
