//! Fila de envio de arquivos do PC para o HD do Deco.
//!
//! O envio usa uma conexão SMB própria, separada da do repo: dá para continuar mostrando e
//! ocultando pastas enquanto um envio de horas acontece (o Deco grava a 1–5 MB/s).
//! Cada item é planejado no PC (`upload::plan`), enviado arquivo a arquivo
//! (`upload::send_file`, com `.parcial` e retomada) e, no fim, só a pasta enviada é
//! relida para atualizar o índice. A fila fica salva e pode ser retomada depois.

use crate::app::{AppView, Page};
use crate::settings;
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
    pub plan: Option<UploadPlan>,
    pub state: UpState,
    /// Bytes dos arquivos já concluídos.
    pub done_bytes: u64,
    /// Bytes do arquivo em andamento que já estão no HD.
    pub cur_bytes: u64,
    /// Próximo arquivo do plano a enviar.
    pub next_file: usize,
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

    /// Onde o item vai ficar no HD (`Videos/Serie`).
    pub fn dest_label(&self) -> String {
        let rel = self.plan.as_ref().map_or_else(|| join_rel(&self.dest, &self.name), |p| p.rel.clone());
        format!("{}/{}", self.area.root(), rel)
    }

    fn remaining_videos(&self) -> usize {
        let Some(p) = &self.plan else { return 0 };
        p.files.iter().skip(self.next_file).filter(|f| is_video(&f.rel)).count()
    }
}

/// O que fica salvo da fila entre sessões.
#[derive(Serialize, Deserialize)]
struct Saved {
    src: PathBuf,
    area: Area,
    dest: String,
    fix_names: bool,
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
    /// Lista de pastas do destino aberta.
    pub browsing: bool,
    /// Confirmação de que a fila vai passar do limite do DLNA.
    pub over_limit_ack: bool,
    /// Bytes por segundo, média dos últimos segundos.
    pub speed: Option<f64>,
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
            browsing: false,
            over_limit_ack: false,
            speed: None,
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

    pub fn can_start(&self) -> bool {
        !self.running && self.items.iter().any(|i| matches!(i.state, UpState::Waiting | UpState::Stopped))
    }

    fn save(&self) {
        let saved: Vec<Saved> = self
            .open_items()
            .map(|i| Saved { src: i.src.clone(), area: i.area, dest: i.dest.clone(), fix_names: i.fix_names })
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
            self.push_upload(s.src, s.area, s.dest, s.fix_names, cx);
        }
    }

    /// Adiciona arquivos/pastas do PC na fila, com o destino escolhido agora.
    pub fn add_uploads(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let dest = self.up.dest_path.join("/");
        let (area, fix) = (self.up.dest_area, self.up.fix_names);
        let mut added = 0;
        for p in paths {
            if self.up.open_items().any(|i| i.src == p) {
                continue;
            }
            self.push_upload(p, area, dest.clone(), fix, cx);
            added += 1;
        }
        if added == 0 {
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
            src: src.clone(),
            name,
            area,
            dest: dest.clone(),
            fix_names,
            plan: None,
            state: UpState::Planning,
            done_bytes: 0,
            cur_bytes: 0,
            next_file: 0,
            current: None,
            already: 0,
            errors: Vec::new(),
        });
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
        if let Some(p) = it.plan.filter(|_| it.next_file > 0 || it.state == UpState::Stopped) {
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
        self.up.items.retain(|i| i.is_open());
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
        self.page = Page::Uploads;
        cx.notify();
    }
}
