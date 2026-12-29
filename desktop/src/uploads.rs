//! Fila de envio de arquivos do PC para o HD do Deco.
//!
//! O envio usa uma conexão SMB própria, separada da do repo: dá para continuar mostrando e
//! ocultando pastas enquanto um envio de horas acontece (o Deco grava a 1–5 MB/s).
//! Cada item é planejado no PC (`upload::plan`), enviado arquivo a arquivo
//! (`upload::send_file`, com `.parcial` e retomada) e, no fim, só a pasta enviada é
//! relida para atualizar o índice. A fila fica salva e pode ser retomada depois.

use crate::app::{AppView, Page};
use crate::settings;
use crate::subs::{is_mkv, overlaps};
use deco_core::suggest;
use deco_core::upload::{self, Sent, UploadFile, UploadPlan};
use deco_core::*;
use gpui::{Context, PathPromptOptions};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpState {
    /// Lendo a pasta no PC.
    Planning,
    Waiting,
    Sending,
    Done,
    /// Pausado no meio: o `.parcial` fica no HD para continuar depois.
    Stopped,
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct UpItem {
    pub id: u64,
    pub src: PathBuf,
    pub name: String,
    pub area: Area,
    /// Pasta de destino, relativa à área.
    pub dest: String,
    pub fix_names: bool,
    /// Destino sugerido pelo nome (motivo), em vez do escolhido na tela.
    pub suggested: Option<String>,
    pub plan: Option<UploadPlan>,
    pub state: UpState,
    /// Bytes dos arquivos já concluídos.
    pub done_bytes: u64,
    /// Bytes do arquivo em andamento que já estão no HD.
    pub cur_bytes: u64,
    /// Próximo arquivo do plano a enviar.
    pub next_file: usize,
    /// O envio já começou alguma vez: pode haver um `.parcial` no HD.
    pub started: bool,
    pub current: Option<String>,
    /// Arquivos que já estavam no HD.
    pub already: usize,
    /// Arquivos que falharam: (caminho, motivo).
    pub errors: Vec<(String, String)>,
}

impl UpItem {
    pub fn total(&self) -> u64 {
        self.plan.as_ref().map_or(0, |p| p.total)
    }

    pub fn sent(&self) -> u64 {
        (self.done_bytes + self.cur_bytes).min(self.total())
    }

    /// Ainda vai (ou pode) ser enviado.
    pub fn is_open(&self) -> bool {
        matches!(self.state, UpState::Planning | UpState::Waiting | UpState::Sending | UpState::Stopped)
    }

    /// Aberto, ou interrompido por erro com arquivos ainda por enviar (dá para retomar).
    fn unfinished(&self) -> bool {
        self.is_open()
            || self.started
                && self.state != UpState::Done
                && self.plan.as_ref().is_some_and(|p| self.next_file < p.files.len())
    }

    /// Onde o item vai ficar no HD (`Videos/Serie`).
    pub fn dest_label(&self) -> String {
        let rel = self.plan.as_ref().map_or_else(|| join_rel(&self.dest, &self.name), |p| p.rel.clone());
        format!("{}/{}", self.area.root(), rel)
    }

    /// O que há logo dentro de uma pasta da fila (`Ep 01.mkv`, `Temporada 01`), sem repetir.
    pub fn contents(&self) -> Vec<&str> {
        let Some(p) = self.plan.as_ref().filter(|p| p.is_dir) else { return Vec::new() };
        let mut out: Vec<&str> = Vec::new();
        for f in &p.files {
            let inside = f.rel.strip_prefix(&p.rel).unwrap_or(&f.rel).trim_start_matches('/');
            let first = inside.split('/').next().unwrap_or(inside);
            if !out.contains(&first) {
                out.push(first);
            }
        }
        out
    }

    fn remaining_videos(&self) -> usize {
        let Some(p) = &self.plan else { return 0 };
        p.files.iter().skip(self.next_file).filter(|f| is_video(&f.rel)).count()
    }
}

/// Uma série ou filme na pasta de downloads do PC.
#[derive(Debug, Clone)]
pub struct PcItem {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    /// Nome que terá no HD (com a correção de nomes, se ligada).
    pub hd_name: String,
    pub size: u64,
    pub videos: usize,
    /// Tem algum MKV (dá para ajustar legendas).
    pub has_mkv: bool,
    /// Última modificação, para listar os mais novos primeiro.
    pub mtime: std::time::SystemTime,
}

/// Lê a pasta de downloads: pastas com vídeos e vídeos soltos, os mais novos primeiro.
fn scan_pc(dir: &std::path::Path, fix: bool) -> std::io::Result<Vec<PcItem>> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        let name = e.file_name().to_string_lossy().into_owned();
        let path = e.path();
        if is_hidden(&name) {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&path) else { continue };
        let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
        if meta.is_dir() {
            let Ok(p) = upload::plan(&path, Area::Videos, "", fix) else { continue };
            if p.videos > 0 {
                let hd_name = p.rel.clone();
                out.push(PcItem {
                    path,
                    name,
                    is_dir: true,
                    hd_name,
                    size: p.total,
                    videos: p.videos,
                    has_mkv: p.files.iter().any(|f| is_mkv(&f.rel)),
                    mtime,
                });
            }
        } else if is_indexed_video(&name) {
            out.push(PcItem {
                path,
                has_mkv: is_mkv(&name),
                hd_name: name.clone(),
                name,
                is_dir: false,
                size: meta.len(),
                videos: 1,
                mtime,
            });
        }
    }
    out.sort_by_key(|i| std::cmp::Reverse(i.mtime));
    Ok(out)
}

/// `path` é a pasta de downloads, ou uma pasta acima dela?
fn holds_downloads(path: &std::path::Path, watch: &std::path::Path) -> bool {
    watch.starts_with(path)
}

/// O que fica salvo da fila entre sessões.
#[derive(Serialize, Deserialize)]
struct Saved {
    src: PathBuf,
    area: Area,
    dest: String,
    fix_names: bool,
    /// Filas salvas por versões antigas não dizem: supõe que já começou.
    #[serde(default = "yes")]
    started: bool,
}

fn yes() -> bool {
    true
}

fn queue_file() -> PathBuf {
    settings::config_dir().join("uploads.json")
}

pub struct UploadQueue {
    pub items: Vec<UpItem>,
    pub running: bool,
    pub stop_requested: bool,
    /// Pasta de destino dos próximos itens (navegada como na biblioteca).
    pub dest_path: Vec<String>,
    pub dest_area: Area,
    pub fix_names: bool,
    /// Escolher a pasta pelo nome quando houver uma parecida no HD.
    pub auto_dest: bool,
    /// Lista de pastas do destino aberta.
    pub browsing: bool,
    /// Confirmação de que a fila vai passar do limite do DLNA.
    pub over_limit_ack: bool,
    /// Bytes por segundo, média dos últimos segundos.
    pub speed: Option<f64>,
    /// Conteúdo da pasta de downloads do PC.
    pub pc: Vec<PcItem>,
    pub pc_scanning: bool,
    pub pc_error: Option<String>,
    /// Mostrar também o que já está no HD.
    pub pc_show_all: bool,
    stop: Arc<AtomicBool>,
    /// Bytes no HD do arquivo em andamento.
    cur: Arc<AtomicU64>,
    /// Bytes de fato transmitidos nesta sessão (para a velocidade).
    moved: Arc<AtomicU64>,
    samples: VecDeque<(Instant, u64)>,
    next_id: u64,
}

impl Default for UploadQueue {
    fn default() -> Self {
        UploadQueue {
            items: Vec::new(),
            running: false,
            stop_requested: false,
            dest_path: Vec::new(),
            dest_area: Area::Videos,
            fix_names: true,
            auto_dest: true,
            browsing: false,
            over_limit_ack: false,
            speed: None,
            pc: Vec::new(),
            pc_scanning: false,
            pc_error: None,
            pc_show_all: false,
            stop: Arc::new(AtomicBool::new(false)),
            cur: Arc::new(AtomicU64::new(0)),
            moved: Arc::new(AtomicU64::new(0)),
            samples: VecDeque::new(),
            next_id: 1,
        }
    }
}

impl UploadQueue {
    pub fn open_items(&self) -> impl Iterator<Item = &UpItem> {
        self.items.iter().filter(|i| i.is_open())
    }

    pub fn total_bytes(&self) -> u64 {
        self.open_items().map(|i| i.total()).sum()
    }

    pub fn sent_bytes(&self) -> u64 {
        self.open_items().map(|i| i.sent()).sum()
    }

    /// Segundos até terminar a fila, pela velocidade atual.
    pub fn eta_secs(&self) -> Option<u64> {
        let speed = self.speed.filter(|s| *s > 1.0)?;
        Some(((self.total_bytes() - self.sent_bytes()) as f64 / speed) as u64)
    }

    /// Vídeos que a fila ainda vai pôr em `Videos/`.
    pub fn new_visible(&self) -> usize {
        self.open_items().filter(|i| i.area == Area::Videos).map(|i| i.remaining_videos()).sum()
    }

    /// Motivo para não alterar este arquivo ou pasta do PC agora. Com o envio já começado, o
    /// `.parcial` no HD continuaria com o começo do arquivo antigo e o resto do novo.
    pub fn edit_locked(&self, path: &std::path::Path) -> Option<&'static str> {
        for it in self.items.iter().filter(|i| i.state != UpState::Done && overlaps(&i.src, path)) {
            if it.started {
                return Some(
                    "O envio deste item já começou. Para ajustar as legendas, tire-o da fila antes.",
                );
            }
            if self.running && it.is_open() {
                return Some("Pause o envio para ajustar as legendas de um item da fila.");
            }
        }
        None
    }

    pub fn can_start(&self) -> bool {
        !self.running && self.items.iter().any(|i| matches!(i.state, UpState::Waiting | UpState::Stopped))
    }

    fn save(&self) {
        let saved: Vec<Saved> = self
            .items
            .iter()
            .filter(|i| i.unfinished())
            .map(|i| Saved {
                src: i.src.clone(),
                area: i.area,
                dest: i.dest.clone(),
                fix_names: i.fix_names,
                started: i.started,
            })
            .collect();
        let path = queue_file();
        if saved.is_empty() {
            let _ = std::fs::remove_file(path);
            return;
        }
        let _ = std::fs::create_dir_all(settings::config_dir());
        if let Ok(json) = serde_json::to_string_pretty(&saved) {
            let _ = std::fs::write(path, json);
        }
    }

    fn item_mut(&mut self, id: u64) -> Option<&mut UpItem> {
        self.items.iter_mut().find(|i| i.id == id)
    }
}

/// Um arquivo a enviar, com o item a que pertence.
struct Next {
    id: u64,
    area: Area,
    index: usize,
    file: Option<UploadFile>,
}

impl AppView {
    // ── Fila ─────────────────────────────────────────────────────

    /// Recarrega a fila salva (fica parada até o usuário mandar continuar).
    pub(crate) fn load_uploads(&mut self, cx: &mut Context<Self>) {
        let Ok(text) = std::fs::read_to_string(queue_file()) else { return };
        let Ok(saved) = serde_json::from_str::<Vec<Saved>>(&text) else { return };
        for s in saved {
            self.push_upload(s.src, s.area, s.dest, s.fix_names, None, cx);
            if let Some(it) = self.up.items.last_mut() {
                it.started = s.started;
            }
        }
    }

    /// Destino de um item: o sugerido pelo nome (se ligado e houver) ou o escolhido na tela.
    pub fn dest_for(&self, path: &std::path::Path) -> (Area, String, Option<String>) {
        let chosen = (self.up.dest_area, self.up.dest_path.join("/"), None);
        if !self.up.auto_dest {
            return chosen;
        }
        let Some(idx) = &self.index else { return chosen };
        let matcher = {
            let mut cache = self.matcher.borrow_mut();
            match &*cache {
                Some((of, m)) if Arc::ptr_eq(of, idx) => m.clone(),
                _ => {
                    let m = Arc::new(suggest::Matcher::new(idx));
                    *cache = Some((idx.clone(), m.clone()));
                    m
                }
            }
        };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match matcher.suggest(&name, path.is_dir()) {
            Some(s) => (s.area, s.dest, Some(s.reason)),
            None => chosen,
        }
    }

    /// Adiciona arquivos/pastas do PC na fila. Cada um vai para a pasta sugerida pelo nome,
    /// se houver, ou para o destino escolhido agora.
    pub fn add_uploads(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let fix = self.up.fix_names;
        let mut added = 0;
        if self.subs_applying() {
            self.show_message("Espere terminar o ajuste das legendas.", cx);
            return;
        }
        // O seletor devolve a pasta aberta quando nada dentro dela foi marcado: sem isto, a
        // pasta de downloads inteira iria para a fila como se fosse uma série.
        let watch = self.settings.watch_dir();
        let (whole, paths): (Vec<_>, Vec<_>) =
            paths.into_iter().partition(|p| watch.as_ref().is_some_and(|w| holds_downloads(p, w)));
        for p in paths {
            if self.up.open_items().any(|i| i.src == p) {
                continue;
            }
            let (area, dest, suggested) = self.dest_for(&p);
            self.push_upload(p, area, dest, fix, suggested, cx);
            added += 1;
        }
        if !whole.is_empty() {
            self.show_message(
                "Essa é a pasta de downloads inteira. Escolha uma série ou um arquivo dentro dela.",
                cx,
            );
        } else if added == 0 {
            self.show_message("Esses itens já estão na fila.", cx);
        }
        self.up.over_limit_ack = false;
        self.page = Page::Uploads;
        cx.notify();
    }

    fn push_upload(
        &mut self,
        src: PathBuf,
        area: Area,
        dest: String,
        fix_names: bool,
        suggested: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let id = self.up.next_id;
        self.up.next_id += 1;
        let name = src
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| src.display().to_string());
        self.up.items.push(UpItem {
            id,
            src,
            name,
            area,
            dest,
            fix_names,
            suggested,
            plan: None,
            state: UpState::Planning,
            done_bytes: 0,
            cur_bytes: 0,
            next_file: 0,
            started: false,
            current: None,
            already: 0,
            errors: Vec::new(),
        });
        self.plan_item(id, cx);
    }

    /// Lê o item no PC (em segundo plano) e monta o plano de envio.
    pub(crate) fn plan_item(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(it) = self.up.item_mut(id) else { return };
        it.state = UpState::Planning;
        it.plan = None;
        let (src, area, dest, fix_names) = (it.src.clone(), it.area, it.dest.clone(), it.fix_names);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { upload::plan(&src, area, &dest, fix_names) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(it) = this.up.item_mut(id) {
                    match res {
                        Ok(p) if p.files.is_empty() => {
                            it.state = UpState::Failed(
                                "Nada para enviar (pasta vazia ou só arquivos ignorados)".into(),
                            )
                        }
                        Ok(p) => {
                            it.plan = Some(p);
                            it.state = UpState::Waiting;
                        }
                        Err(e) => it.state = UpState::Failed(format!("Não consegui ler no PC: {e}")),
                    }
                }
                this.up.save();
                cx.notify();
            });
        })
        .detach();
    }

    /// Troca o destino sugerido de um item pelo escolhido na tela.
    pub fn use_chosen_dest(&mut self, id: u64, cx: &mut Context<Self>) {
        let (area, dest) = (self.up.dest_area, self.up.dest_path.join("/"));
        let Some(it) = self.up.item_mut(id) else { return };
        if !matches!(it.state, UpState::Waiting | UpState::Planning | UpState::Failed(_)) || it.next_file > 0
        {
            return;
        }
        it.area = area;
        it.dest = dest;
        it.suggested = None;
        self.plan_item(id, cx);
        self.up.over_limit_ack = false;
        cx.notify();
    }

    pub fn toggle_auto_dest(&mut self, cx: &mut Context<Self>) {
        self.up.auto_dest = !self.up.auto_dest;
        cx.notify();
    }

    pub fn pick_uploads(&mut self, folders: bool, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: !folders,
            directories: folders,
            multiple: true,
            prompt: Some("Enviar para o HD".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let _ = this.update(cx, |this, cx| this.add_uploads(paths, cx));
            }
        })
        .detach();
    }

    /// Tira um item da fila. Se ficou `.parcial` no HD, apaga.
    pub fn remove_upload(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(pos) = self.up.items.iter().position(|i| i.id == id) else { return };
        if self.up.items[pos].state == UpState::Sending {
            return;
        }
        let it = self.up.items.remove(pos);
        if let Some(p) = it.plan.filter(|_| it.started) {
            let partials: Vec<String> = p
                .files
                .iter()
                .skip(it.next_file)
                .map(|f| format!("{}{}", smb_path(p.area, &f.rel), upload::PARTIAL_SUFFIX))
                .collect();
            self.with_repo(
                cx,
                move |r| {
                    for path in partials {
                        let _ = r.fs().remove_file(&path);
                    }
                },
                |_, _, _| {},
            );
        }
        self.up.save();
        cx.notify();
    }

    pub fn clear_finished_uploads(&mut self, cx: &mut Context<Self>) {
        self.up.items.retain(|i| i.unfinished());
        cx.notify();
    }

    pub fn pause_uploads(&mut self, cx: &mut Context<Self>) {
        self.up.stop.store(true, Ordering::Relaxed);
        self.up.stop_requested = true;
        cx.notify();
    }

    /// Projeção de visíveis depois da fila.
    pub fn uploads_projection(&self) -> (usize, usize) {
        let from = self.active_total();
        (from, from + self.up.new_visible())
    }

    pub fn start_uploads(&mut self, cx: &mut Context<Self>) {
        if !self.up.can_start() || !self.settings.server().is_complete() {
            return;
        }
        if self.subs_applying() {
            self.show_message("Espere terminar o ajuste das legendas.", cx);
            return;
        }
        let (_, to) = self.uploads_projection();
        if to > self.limit() && !self.up.over_limit_ack {
            self.show_message("Confirme que a fila vai passar do limite do DLNA.", cx);
            return;
        }
        for it in &mut self.up.items {
            if it.state == UpState::Stopped {
                it.state = UpState::Waiting;
            }
        }
        self.up.running = true;
        self.up.stop_requested = false;
        self.up.stop.store(false, Ordering::Relaxed);
        self.up.samples.clear();
        self.up.speed = None;
        cx.notify();

        let fs: Arc<dyn Fs> = Arc::new(SmbFs::new(self.settings.server()));
        let (stop, cur, moved) = (self.up.stop.clone(), self.up.cur.clone(), self.up.moved.clone());

        // Atualiza progresso e velocidade na tela enquanto envia.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(500)).await;
                let Ok(running) = this.update(cx, |this, cx| {
                    this.tick_uploads();
                    cx.notify();
                    this.up.running
                }) else {
                    break;
                };
                if !running {
                    break;
                }
            }
        })
        .detach();

        cx.spawn(async move |this, cx| {
            let mut uploaded_visible = false;
            loop {
                // Próximo arquivo (ou fim de um item).
                let Ok(Some(next)) = this.update(cx, |this, cx| {
                    let r = this.next_upload_file();
                    cx.notify();
                    r
                }) else {
                    break;
                };
                let Some(file) = next.file else {
                    // Item terminou: relê só a pasta enviada para atualizar o índice.
                    let refresh = this.update(cx, |this, _| {
                        this.up.items.iter().find(|i| i.id == next.id).and_then(|i| i.plan.clone())
                    });
                    if let Ok(Some(plan)) = refresh {
                        let repo = this.update(cx, |this, _| this.repo.clone());
                        if let Ok(repo) = repo {
                            let idx = cx
                                .background_executor()
                                .spawn(async move {
                                    let mut r = repo.lock().unwrap();
                                    let _ = r.refresh_uploaded(plan.area, &plan.rel, plan.is_dir);
                                    r.index().cloned()
                                })
                                .await;
                            let _ = this.update(cx, |this, cx| {
                                if let Some(idx) = idx {
                                    this.index = Some(Arc::new(idx));
                                }
                                this.finish_upload_item(next.id);
                                cx.notify();
                            });
                        }
                    }
                    continue;
                };
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                cur.store(0, Ordering::Relaxed);
                let (fs2, stop2, cur2, moved2) = (fs.clone(), stop.clone(), cur.clone(), moved.clone());
                let f2 = file.clone();
                let res = cx
                    .background_executor()
                    .spawn(async move {
                        let mut last: Option<u64> = None;
                        upload::send_file(
                            fs2.as_ref(),
                            next.area,
                            &f2,
                            &|| stop2.load(Ordering::Relaxed),
                            &mut |n| {
                                if let Some(l) = last {
                                    moved2.fetch_add(n.saturating_sub(l), Ordering::Relaxed);
                                }
                                last = Some(n);
                                cur2.store(n, Ordering::Relaxed);
                            },
                        )
                    })
                    .await;
                let fatal = this
                    .update(cx, |this, cx| {
                        let fatal = this.file_finished(next.id, next.index, &file, res);
                        if next.area == Area::Videos {
                            uploaded_visible = true;
                        }
                        cx.notify();
                        fatal
                    })
                    .unwrap_or(true);
                if fatal {
                    break;
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.up.running = false;
                this.up.speed = None;
                for it in &mut this.up.items {
                    if it.state == UpState::Sending {
                        it.state = UpState::Stopped;
                        it.current = None;
                    }
                }
                if uploaded_visible
                    && this.up.items.iter().any(|i| i.state == UpState::Done && i.area == Area::Videos)
                {
                    this.mark_restart();
                }
                this.up.save();
                cx.notify();
            });
        })
        .detach();
    }

    fn tick_uploads(&mut self) {
        let cur = self.up.cur.load(Ordering::Relaxed);
        if let Some(it) = self.up.items.iter_mut().find(|i| i.state == UpState::Sending) {
            it.cur_bytes = cur;
        }
        let now = Instant::now();
        let moved = self.up.moved.load(Ordering::Relaxed);
        self.up.samples.push_back((now, moved));
        while self.up.samples.front().is_some_and(|(t, _)| now.duration_since(*t) > Duration::from_secs(20)) {
            self.up.samples.pop_front();
        }
        if let (Some((t0, b0)), Some((t1, b1))) = (self.up.samples.front(), self.up.samples.back()) {
            let dt = t1.duration_since(*t0).as_secs_f64();
            if dt >= 2.0 {
                self.up.speed = Some((b1 - b0) as f64 / dt);
            }
        }
    }

    /// Escolhe o próximo arquivo. `file: None` = o item `id` acabou de terminar.
    fn next_upload_file(&mut self) -> Option<Next> {
        if self.up.stop.load(Ordering::Relaxed) {
            return None;
        }
        let pos = match self.up.items.iter().position(|i| i.state == UpState::Sending) {
            Some(p) => p,
            None => {
                let p = self.up.items.iter().position(|i| i.state == UpState::Waiting)?;
                self.up.items[p].state = UpState::Sending;
                self.up.items[p].started = true;
                // Já salvo como começado, mesmo que o app feche no meio.
                self.up.save();
                p
            }
        };
        let it = &mut self.up.items[pos];
        let plan = it.plan.as_ref()?;
        let file = plan.files.get(it.next_file).cloned();
        it.current = file.as_ref().map(|f| base_name(&f.rel).to_string());
        it.cur_bytes = 0;
        Some(Next { id: it.id, area: it.area, index: it.next_file, file })
    }

    /// Registra o resultado de um arquivo. Devolve `true` se a fila deve parar.
    fn file_finished(&mut self, id: u64, index: usize, f: &UploadFile, res: FsResult<Sent>) -> bool {
        let Some(it) = self.up.item_mut(id) else { return false };
        it.cur_bytes = 0;
        match res {
            Ok(sent) => {
                if sent == Sent::AlreadyThere {
                    it.already += 1;
                }
                it.done_bytes += f.size;
                it.next_file = index + 1;
                false
            }
            Err(FsError::Cancelled) => {
                it.state = UpState::Stopped;
                it.current = None;
                true
            }
            Err(e @ FsError::Connection(_)) => {
                it.state = UpState::Failed(format!(
                    "{}. O que já foi enviado fica guardado: é só continuar.",
                    e.reason()
                ));
                it.current = None;
                true
            }
            Err(e) => {
                it.errors.push((f.rel.clone(), e.reason()));
                it.done_bytes += f.size;
                it.next_file = index + 1;
                false
            }
        }
    }

    fn finish_upload_item(&mut self, id: u64) {
        if let Some(it) = self.up.item_mut(id) {
            it.current = None;
            it.state = if it.errors.is_empty() {
                UpState::Done
            } else {
                UpState::Failed(format!("{} arquivo(s) não foram enviados", it.errors.len()))
            };
        }
        self.up.save();
    }

    // ── Pasta de downloads do PC ─────────────────────────────────

    /// Relê a pasta de downloads (em segundo plano).
    pub fn scan_pc_folder(&mut self, cx: &mut Context<Self>) {
        if self.up.pc_scanning {
            return;
        }
        let Some(dir) = self.settings.watch_dir() else {
            self.up.pc_error = Some("Escolha a pasta de downloads do PC.".into());
            cx.notify();
            return;
        };
        self.up.pc_scanning = true;
        let fix = self.up.fix_names;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx.background_executor().spawn(async move { scan_pc(&dir, fix) }).await;
            let _ = this.update(cx, |this, cx| {
                this.up.pc_scanning = false;
                match res {
                    Ok(items) => {
                        this.up.pc = items;
                        this.up.pc_error = None;
                    }
                    Err(e) => {
                        this.up.pc.clear();
                        this.up.pc_error = Some(format!("Não consegui ler a pasta: {e}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn pick_pc_folder(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Pasta de downloads".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = rx.await
                && let Some(dir) = paths.pop()
            {
                let _ = this.update(cx, |this, cx| this.set_pc_folder(Some(dir), cx));
            }
        })
        .detach();
    }

    /// `None` volta para a pasta Vídeos do sistema.
    pub fn set_pc_folder(&mut self, dir: Option<PathBuf>, cx: &mut Context<Self>) {
        self.settings.watch_dir = dir;
        self.settings.save();
        self.up.pc.clear();
        self.scan_pc_folder(cx);
    }

    pub fn toggle_pc_show_all(&mut self, cx: &mut Context<Self>) {
        self.up.pc_show_all = !self.up.pc_show_all;
        cx.notify();
    }

    /// Nomes (em minúsculas) de pastas e vídeos que já existem no HD, em qualquer nível e área.
    pub fn hd_names(&self) -> std::collections::HashSet<String> {
        let Some(idx) = &self.index else { return Default::default() };
        idx.dirs
            .iter()
            .map(|d| base_name(&d.rel).to_lowercase())
            .chain(idx.files.iter().map(|f| f.name().to_lowercase()))
            .collect()
    }

    pub fn pc_on_hd(names: &std::collections::HashSet<String>, it: &PcItem) -> bool {
        names.contains(&it.hd_name.to_lowercase()) || names.contains(&it.name.to_lowercase())
    }

    pub fn pc_in_queue(&self, it: &PcItem) -> bool {
        self.up.open_items().any(|q| q.src == it.path)
    }

    /// Põe na fila os itens que ainda não estão no HD nem na fila.
    pub fn add_new_from_pc(&mut self, cx: &mut Context<Self>) {
        let names = self.hd_names();
        let paths: Vec<PathBuf> = self
            .up
            .pc
            .iter()
            .filter(|it| !Self::pc_on_hd(&names, it) && !self.pc_in_queue(it))
            .map(|it| it.path.clone())
            .collect();
        if !paths.is_empty() {
            self.add_uploads(paths, cx);
        }
    }

    // ── Destino ──────────────────────────────────────────────────

    pub fn up_navigate_into(&mut self, item: &LevelItem, cx: &mut Context<Self>) {
        self.up.dest_path.push(item.name.clone());
        // Vai para a área onde a pasta está; se ela está nas duas, mantém a escolha.
        if item.active == 0 {
            self.up.dest_area = Area::Arquivo;
        } else if item.inactive == 0 {
            self.up.dest_area = Area::Videos;
        }
        cx.notify();
    }

    pub fn up_navigate_to(&mut self, depth: usize, cx: &mut Context<Self>) {
        self.up.dest_path.truncate(depth);
        cx.notify();
    }

    pub fn set_dest_area(&mut self, area: Area, cx: &mut Context<Self>) {
        self.up.dest_area = area;
        self.up.over_limit_ack = false;
        cx.notify();
    }

    pub fn toggle_dest_browser(&mut self, cx: &mut Context<Self>) {
        self.up.browsing = !self.up.browsing;
        cx.notify();
    }

    pub fn toggle_fix_names(&mut self, cx: &mut Context<Self>) {
        self.up.fix_names = !self.up.fix_names;
        self.scan_pc_folder(cx);
        cx.notify();
    }

    pub fn toggle_upload_ack(&mut self, cx: &mut Context<Self>) {
        self.up.over_limit_ack = !self.up.over_limit_ack;
        cx.notify();
    }

    /// "Enviar para cá" na biblioteca: a pasta aberta vira o destino.
    pub fn upload_here(&mut self, cx: &mut Context<Self>) {
        self.up.dest_path = self.path.clone();
        if let Some(idx) = &self.index {
            let (active, total) = idx
                .files
                .iter()
                .filter(|f| {
                    let p = self.path.join("/");
                    p.is_empty() || f.rel.starts_with(&format!("{p}/"))
                })
                .fold((0, 0), |(a, t), f| (a + (f.area == Area::Videos) as usize, t + 1));
            if !self.path.is_empty() && total > 0 {
                self.up.dest_area = if active == 0 { Area::Arquivo } else { Area::Videos };
            }
        }
        self.set_page(Page::Uploads, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn item(src: &str, state: UpState, started: bool) -> UpItem {
        UpItem {
            id: 1,
            src: src.into(),
            name: String::new(),
            area: Area::Videos,
            dest: String::new(),
            fix_names: true,
            suggested: None,
            plan: None,
            state,
            done_bytes: 0,
            cur_bytes: 0,
            next_file: 0,
            started,
            current: None,
            already: 0,
            errors: Vec::new(),
        }
    }

    #[test]
    fn nao_edita_arquivo_com_envio_comecado() {
        let mut q = UploadQueue::default();
        let (dir, ep) = (Path::new("/dl/Serie"), Path::new("/dl/Serie/01.mkv"));
        assert!(q.edit_locked(dir).is_none());

        // Esperando na fila: pode, menos enquanto ela roda.
        q.items = vec![item("/dl/Serie", UpState::Waiting, false)];
        assert!(q.edit_locked(dir).is_none());
        q.running = true;
        assert!(q.edit_locked(dir).is_some());
        q.running = false;

        // Começado e parado (inclusive por erro): não, nem a pasta nem um arquivo dela.
        for state in [UpState::Stopped, UpState::Waiting, UpState::Failed("caiu".into())] {
            q.items = vec![item("/dl/Serie", state, true)];
            assert!(q.edit_locked(dir).is_some() && q.edit_locked(ep).is_some());
            assert!(q.edit_locked(Path::new("/dl/Serie 2")).is_none());
        }
        q.items = vec![item("/dl/Serie", UpState::Done, true)];
        assert!(q.edit_locked(dir).is_none());
    }

    #[test]
    fn nao_poe_a_pasta_de_downloads_inteira() {
        let watch = Path::new("/home/x/Vídeos");
        assert!(holds_downloads(watch, watch) && holds_downloads(Path::new("/home/x"), watch));
        assert!(!holds_downloads(Path::new("/home/x/Vídeos/Serie"), watch));
        assert!(!holds_downloads(Path::new("/home/x/Vídeos 2"), watch));
    }

    #[test]
    fn mostra_o_que_ha_na_pasta() {
        let dir = std::env::temp_dir().join(format!("deco-fila-{}", std::process::id()));
        let root = dir.join("Serie [x]");
        std::fs::create_dir_all(root.join("T1")).unwrap();
        for f in ["T1/a.mkv", "T1/b.mkv", "filme.mkv"] {
            std::fs::write(root.join(f), "x").unwrap();
        }
        let mut it = item("", UpState::Waiting, false);
        it.plan = Some(upload::plan(&root, Area::Videos, "", true).unwrap());
        assert_eq!(it.contents(), ["T1", "filme.mkv"]);
        it.plan = Some(upload::plan(&root.join("filme.mkv"), Area::Videos, "", true).unwrap());
        assert!(it.contents().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn fila_salva_antiga_conta_como_comecada() {
        let old = r#"{"src":"/dl/a.mkv","area":"Videos","dest":"","fix_names":true}"#;
        assert!(serde_json::from_str::<Saved>(old).unwrap().started);
    }
}
