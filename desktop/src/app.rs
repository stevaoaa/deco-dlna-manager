//! Estado do app e operações (equivalente ao `MainViewModel` do Android).
//!
//! O `DecoRepo` fica atrás de um `Mutex` e só é usado em tarefas de fundo, uma de cada
//! vez (`busy`). A interface nunca espera pela rede: cada operação termina atualizando
//! o estado e chamando `cx.notify()`.

use crate::settings::{self, Settings};
use crate::theme::{self, ThemePref};
use crate::uploads::UploadQueue;
use deco_core::*;
use gpui::{AppContext, Context, Entity, Subscription, Window};
use gpui_component::input::{InputEvent, InputState};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// O app avisa a partir dessa fração do limite.
pub const NEAR_LIMIT: f32 = 0.8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Library,
    Uploads,
    Maintenance,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    Visible,
    Partial,
    Hidden,
}

/// Erro da última tentativa de falar com o Deco. Enquanto existir, as ações ficam bloqueadas.
#[derive(Debug, Clone)]
pub struct ErrorUi {
    pub connection: bool,
    pub message: String,
}

/// Confirmação mostrada antes de executar uma ação.
#[derive(Debug, Clone)]
pub enum SheetUi {
    Move { level_path: String, items: Vec<LevelItem>, visible: bool, from: usize, to: usize },
    Fix(Vec<RenamePlan>),
    Undo(Vec<UnfixEntry>),
    ClearMap(usize),
    HideAll { items: Vec<LevelItem>, from: usize },
    Reset { renames: usize, from: usize, to: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepState {
    Pending,
    Running,
    Ok,
    Failed,
}

#[derive(Debug, Clone)]
pub struct StepUi {
    pub label: String,
    pub state: StepState,
    pub error: Option<String>,
}

/// Execução (em andamento ou terminada) de uma ação, item a item.
#[derive(Debug, Clone)]
pub struct RunUi {
    pub title: String,
    pub steps: Vec<StepUi>,
    pub running: bool,
    pub stop_requested: bool,
    pub stopped: bool,
    pub fatal: Option<String>,
}

impl RunUi {
    pub fn done(&self) -> usize {
        self.steps.iter().filter(|s| matches!(s.state, StepState::Ok | StepState::Failed)).count()
    }
    pub fn failed(&self) -> usize {
        self.steps.iter().filter(|s| s.state == StepState::Failed).count()
    }
    pub fn ok(&self) -> usize {
        self.steps.iter().filter(|s| s.state == StepState::Ok).count()
    }
}

#[derive(Debug, Clone)]
pub struct ConnTestUi {
    pub running: bool,
    pub ok: bool,
    pub message: String,
}

/// Uma etapa de execução, feita em segundo plano com o repo.
#[derive(Debug, Clone)]
enum Job {
    Move { level: String, item: LevelItem, visible: bool },
    Fix(RenamePlan),
    Unfix(UnfixEntry),
    ClearMap,
    Reset(String),
    Rescan,
}

impl Job {
    fn run(&self, repo: &mut DecoRepo, stop: &AtomicBool) -> ItemResult {
        match self {
            Job::Move { level, item, visible } => repo.move_item(level, item, *visible),
            Job::Fix(p) => repo.fix_one(p),
            Job::Unfix(e) => repo.unfix_one(e),
            Job::ClearMap => repo.clear_rename_map(),
            Job::Reset(name) => repo.reset_one(name),
            Job::Rescan => {
                repo.full_scan(&|| stop.load(Ordering::Relaxed), &mut |_| {})?;
                Ok(())
            }
        }
    }
}

/// Campos da tela de Configurações.
pub struct SettingsForm {
    pub host: Entity<InputState>,
    pub share: Entity<InputState>,
    pub user: Entity<InputState>,
    pub password: Entity<InputState>,
    pub max: Entity<InputState>,
}

pub struct AppView {
    pub page: Page,
    pub settings: Settings,
    pub(crate) repo: Arc<Mutex<DecoRepo>>,
    pub index: Option<Arc<MediaIndex>>,
    /// Índice de títulos para sugerir destino, do `index` guardado junto (refeito quando ele muda).
    pub(crate) matcher: std::cell::RefCell<Option<(Arc<MediaIndex>, Arc<deco_core::suggest::Matcher>)>>,
    /// Renomeações registradas: nome atual → nome original.
    pub renames: Vec<(String, String)>,
    pub path: Vec<String>,
    pub selected: BTreeSet<String>,
    pub filter: Filter,
    pub search: Entity<InputState>,
    pub scanning: bool,
    pub scan_progress: Arc<(AtomicUsize, AtomicUsize)>,
    pub preparing: bool,
    pub error: Option<ErrorUi>,
    pub sheet: Option<SheetUi>,
    /// Confirmação extra quando a mudança passa do limite.
    pub over_limit_ack: bool,
    pub run: Option<RunUi>,
    pub loose_open: bool,
    pub conn_test: Option<ConnTestUi>,
    pub message: Option<String>,
    pub form: SettingsForm,
    /// Fila de envio do PC para o HD.
    pub up: UploadQueue,
    /// Painel "Ajustar legendas", se aberto.
    pub subs: Option<crate::subs::SubsUi>,
    pub(crate) subs_session: usize,
    stop: Arc<AtomicBool>,
    message_seq: usize,
    _subs: Vec<Subscription>,
}

fn new_repo(s: &Settings) -> DecoRepo {
    let cfg = s.server();
    let key = cfg.cache_key();
    DecoRepo::new(Box::new(SmbFs::new(cfg)), key, Some(settings::cache_dir()))
}

fn renames_of(r: &DecoRepo) -> Vec<(String, String)> {
    r.rename_map().iter().map(|(n, o)| (base_name(n).to_string(), base_name(o).to_string())).collect()
}

impl AppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = Settings::load();
        let input = |window: &mut Window, cx: &mut Context<Self>, value: String, ph: &str| {
            cx.new(|cx| InputState::new(window, cx).placeholder(ph.to_string()).default_value(value))
        };
        let search = input(window, cx, String::new(), "Buscar neste nível…");
        let form = SettingsForm {
            host: input(window, cx, settings.host.clone(), "ex.: 192.168.x.x"),
            share: input(window, cx, settings.share.clone(), "nome que aparece na rede"),
            user: input(window, cx, settings.user.clone(), "Vazio = convidado"),
            password: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("opcional")
                    .masked(true)
                    .default_value(settings.password.clone())
            }),
            max: input(window, cx, settings.max_videos.to_string(), "5600"),
        };
        let subs = vec![cx.subscribe_in(&search, window, |this: &mut Self, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                this.selected.clear();
                cx.notify();
            }
        })];
        let repo = Arc::new(Mutex::new(new_repo(&settings)));
        let complete = settings.server().is_complete();
        let mut this = AppView {
            page: if complete { Page::Library } else { Page::Settings },
            settings,
            repo,
            index: None,
            matcher: Default::default(),
            renames: Vec::new(),
            path: Vec::new(),
            selected: BTreeSet::new(),
            filter: Filter::All,
            search,
            scanning: false,
            scan_progress: Arc::new((AtomicUsize::new(0), AtomicUsize::new(0))),
            preparing: false,
            error: None,
            sheet: None,
            over_limit_ack: false,
            run: None,
            loose_open: false,
            conn_test: None,
            message: None,
            form,
            up: UploadQueue::default(),
            subs: None,
            subs_session: 0,
            stop: Arc::new(AtomicBool::new(false)),
            message_seq: 0,
            _subs: subs,
        };
        this.load_cache_then_scan(cx);
        this.load_uploads(cx);
        this
    }

    // ── Derivados ────────────────────────────────────────────────

    pub fn busy(&self) -> bool {
        self.scanning || self.preparing || self.run.as_ref().is_some_and(|r| r.running)
    }

    /// Dá para mover/renomear agora?
    pub fn can_act(&self) -> bool {
        self.settings.server().is_complete() && self.index.is_some() && !self.busy() && self.error.is_none()
    }

    pub fn path_string(&self) -> String {
        self.path.join("/")
    }

    pub fn active_total(&self) -> usize {
        self.index.as_ref().map_or(0, |i| i.count(Area::Videos))
    }

    pub fn limit(&self) -> usize {
        self.settings.max_videos
    }

    /// Itens do nível atual, já com busca e filtro.
    pub fn visible_items(&self, cx: &gpui::App) -> Vec<LevelItem> {
        let Some(idx) = &self.index else { return Vec::new() };
        let q = self.search.read(cx).value().to_lowercase();
        idx.level(&self.path_string())
            .into_iter()
            .filter(|i| q.is_empty() || i.name.to_lowercase().contains(&q))
            .filter(|i| match self.filter {
                Filter::All => true,
                Filter::Visible => i.fully_active(),
                Filter::Partial => i.partial(),
                Filter::Hidden => i.active == 0,
            })
            .collect()
    }

    // ── Mensagens ────────────────────────────────────────────────

    /// Aviso curto no rodapé, que some sozinho.
    pub fn show_message(&mut self, msg: impl Into<String>, cx: &mut Context<Self>) {
        self.message = Some(msg.into());
        self.message_seq += 1;
        let seq = self.message_seq;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(4)).await;
            let _ = this.update(cx, |this, cx| {
                if this.message_seq == seq {
                    this.message = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn friendly(&self, e: &FsError) -> ErrorUi {
        match e {
            FsError::Connection(_) => ErrorUi {
                connection: true,
                message: format!("Sem resposta de {}. Você está na rede de casa?", self.settings.host),
            },
            other => ErrorUi { connection: false, message: other.reason() },
        }
    }

    // ── Segundo plano ────────────────────────────────────────────

    /// Roda `op` com o repo numa thread de fundo e entrega o resultado em `done`.
    pub(crate) fn with_repo<R: Send + 'static>(
        &self,
        cx: &mut Context<Self>,
        op: impl FnOnce(&mut DecoRepo) -> R + Send + 'static,
        done: impl FnOnce(&mut Self, R, &mut Context<Self>) + 'static,
    ) {
        let repo = self.repo.clone();
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async move { op(&mut repo.lock().unwrap()) }).await;
            let _ = this.update(cx, |this, cx| {
                done(this, r, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn load_cache_then_scan(&mut self, cx: &mut Context<Self>) {
        self.with_repo(
            cx,
            |r| r.load_cache().cloned(),
            |this, cached, cx| {
                if let Some(idx) = cached {
                    this.index = Some(Arc::new(idx));
                }
                this.rescan(cx);
            },
        );
    }

    pub fn rescan(&mut self, cx: &mut Context<Self>) {
        if self.busy() || !self.settings.server().is_complete() {
            return;
        }
        self.stop.store(false, Ordering::Relaxed);
        self.scanning = true;
        self.scan_progress.0.store(0, Ordering::Relaxed);
        self.scan_progress.1.store(0, Ordering::Relaxed);
        let (stop, progress) = (self.stop.clone(), self.scan_progress.clone());
        // Atualiza o contador na tela enquanto o scan roda.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(150)).await;
                let Ok(scanning) = this.update(cx, |this, cx| {
                    cx.notify();
                    this.scanning
                }) else {
                    break;
                };
                if !scanning {
                    break;
                }
            }
        })
        .detach();
        self.with_repo(
            cx,
            move |r| {
                let res = r
                    .full_scan(&|| stop.load(Ordering::Relaxed), &mut |p| {
                        progress.0.store(p.dirs, Ordering::Relaxed);
                        progress.1.store(p.videos, Ordering::Relaxed);
                    })
                    .cloned();
                (res, renames_of(r))
            },
            |this, (res, renames), cx| {
                this.scanning = false;
                match res {
                    Ok(idx) => {
                        this.index = Some(Arc::new(idx));
                        this.renames = renames;
                        this.error = None;
                        this.fix_path();
                    }
                    Err(FsError::Cancelled) => {
                        this.show_message("Varredura cancelada. Os dados anteriores foram mantidos.", cx)
                    }
                    Err(e) => this.error = Some(this.friendly(&e)),
                }
            },
        );
    }

    pub fn stop_scan(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Se a pasta atual sumiu (ex.: tudo foi movido), sobe até um nível que exista.
    fn fix_path(&mut self) {
        let Some(idx) = &self.index else { return };
        let before = self.path.len();
        while !self.path.is_empty() && idx.level(&self.path.join("/")).is_empty() {
            self.path.pop();
        }
        if self.path.len() != before {
            self.selected.clear();
        }
    }

    // ── Navegação / seleção ──────────────────────────────────────

    pub fn set_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        if page == Page::Uploads {
            self.scan_pc_folder(cx);
        }
        cx.notify();
    }

    fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |s, cx| s.set_value("", window, cx));
    }

    pub fn navigate_into(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.path.push(name.to_string());
        self.selected.clear();
        self.clear_search(window, cx);
        cx.notify();
    }

    pub fn navigate_to(&mut self, depth: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.path.truncate(depth);
        self.selected.clear();
        self.clear_search(window, cx);
        cx.notify();
    }

    pub fn toggle_select(&mut self, name: &str, cx: &mut Context<Self>) {
        if !self.selected.remove(name) {
            self.selected.insert(name.to_string());
        }
        cx.notify();
    }

    pub fn select_all(&mut self, names: Vec<String>, cx: &mut Context<Self>) {
        self.selected = names.into_iter().collect();
        cx.notify();
    }

    pub fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.selected.clear();
        cx.notify();
    }

    pub fn set_filter(&mut self, f: Filter, cx: &mut Context<Self>) {
        self.filter = f;
        self.selected.clear();
        cx.notify();
    }

    pub fn dismiss_restart(&mut self, cx: &mut Context<Self>) {
        self.settings.pending_restart = false;
        self.settings.save();
        cx.notify();
    }

    pub(crate) fn mark_restart(&mut self) {
        self.settings.pending_restart = true;
        self.settings.save();
    }

    // ── Confirmações ─────────────────────────────────────────────

    pub fn dismiss_sheet(&mut self, cx: &mut Context<Self>) {
        if self.run.as_ref().is_some_and(|r| r.running) {
            return;
        }
        self.sheet = None;
        self.run = None;
        self.over_limit_ack = false;
        cx.notify();
    }

    fn open_sheet(&mut self, sheet: SheetUi, cx: &mut Context<Self>) {
        self.sheet = Some(sheet);
        self.over_limit_ack = false;
        cx.notify();
    }

    pub fn request_move(&mut self, items: Vec<LevelItem>, visible: bool, cx: &mut Context<Self>) {
        if !self.can_act() {
            return;
        }
        let to_move: Vec<LevelItem> =
            items.into_iter().filter(|i| if visible { i.inactive > 0 } else { i.active > 0 }).collect();
        if to_move.is_empty() {
            self.show_message(if visible { "Já está tudo visível." } else { "Já está tudo oculto." }, cx);
            return;
        }
        let from = self.active_total();
        let to = to_move.iter().fold(from as isize, |acc, i| {
            acc + if visible { i.inactive as isize } else { -(i.active as isize) }
        }) as usize;
        let level_path = self.path_string();
        self.open_sheet(SheetUi::Move { level_path, items: to_move, visible, from, to }, cx);
    }

    pub fn request_move_selected(&mut self, visible: bool, cx: &mut Context<Self>) {
        let chosen: Vec<LevelItem> =
            self.visible_items(cx).into_iter().filter(|i| self.selected.contains(&i.name)).collect();
        self.request_move(chosen, visible, cx);
    }

    pub fn request_hide_all(&mut self, cx: &mut Context<Self>) {
        if !self.can_act() {
            return;
        }
        let items: Vec<LevelItem> = self
            .index
            .as_ref()
            .map(|i| i.level(""))
            .unwrap_or_default()
            .into_iter()
            .filter(|i| i.active > 0)
            .collect();
        if items.is_empty() {
            self.show_message("Nada visível no momento.", cx);
            return;
        }
        let from = self.active_total();
        self.open_sheet(SheetUi::HideAll { items, from }, cx);
    }

    pub fn request_reset(&mut self, cx: &mut Context<Self>) {
        if !self.can_act() {
            return;
        }
        let total = self.index.as_ref().map_or(0, |i| i.files.len());
        let sheet = SheetUi::Reset { renames: self.renames.len(), from: self.active_total(), to: total };
        self.open_sheet(sheet, cx);
    }

    /// Monta um plano que precisa consultar o HD e mostra a prévia.
    fn prepare<R: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        op: impl FnOnce(&mut DecoRepo) -> FsResult<R> + Send + 'static,
        done: impl FnOnce(&mut Self, R, &mut Context<Self>) + 'static,
    ) {
        if !self.can_act() {
            return;
        }
        self.preparing = true;
        cx.notify();
        self.with_repo(
            cx,
            |r| (op(r), renames_of(r)),
            |this, (res, renames), cx| {
                this.preparing = false;
                this.renames = renames;
                match res {
                    Ok(v) => done(this, v, cx),
                    Err(e) => this.error = Some(this.friendly(&e)),
                }
            },
        );
    }

    pub fn request_fix_names(&mut self, cx: &mut Context<Self>) {
        self.prepare(
            cx,
            |r| r.plan_fix(),
            |this, plan, cx| {
                if plan.is_empty() {
                    this.show_message("Nenhuma pasta com nome problemático.", cx);
                } else {
                    this.open_sheet(SheetUi::Fix(plan), cx);
                }
            },
        );
    }

    pub fn request_undo_names(&mut self, cx: &mut Context<Self>) {
        self.prepare(
            cx,
            |r| r.plan_unfix(),
            |this, entries, cx| {
                if entries.is_empty() {
                    this.show_message("Nenhuma renomeação registrada.", cx);
                } else if entries.iter().all(|e| !e.exists) {
                    this.open_sheet(SheetUi::ClearMap(entries.len()), cx);
                } else {
                    this.open_sheet(SheetUi::Undo(entries), cx);
                }
            },
        );
    }

    // ── Execução ─────────────────────────────────────────────────

    pub fn request_stop(&mut self, cx: &mut Context<Self>) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(r) = &mut self.run {
            r.stop_requested = true;
        }
        cx.notify();
    }

    /// Executa a confirmação aberta.
    pub fn confirm(&mut self, cx: &mut Context<Self>) {
        let Some(sheet) = self.sheet.clone() else { return };
        let mv =
            |level: &str, i: &LevelItem, visible| Job::Move { level: level.into(), item: i.clone(), visible };
        match sheet {
            SheetUi::Move { level_path, items, visible, .. } => {
                let title = if visible { "Tornando visível" } else { "Ocultando" };
                let jobs = items.iter().map(|i| (i.name.clone(), mv(&level_path, i, visible))).collect();
                self.run_jobs(title, jobs, false, cx);
            }
            SheetUi::HideAll { items, .. } => {
                let jobs = items.iter().map(|i| (i.name.clone(), mv("", i, false))).collect();
                self.run_jobs("Ocultando tudo", jobs, false, cx);
            }
            SheetUi::Fix(plan) => {
                let jobs = plan
                    .into_iter()
                    .map(|p| (format!("{} → {}", p.old_name(), p.new_name()), Job::Fix(p)))
                    .collect();
                self.run_jobs("Renomeando", jobs, false, cx);
            }
            SheetUi::Undo(entries) => {
                // Todas, não só as que existem agora: restaurar a pasta-mãe faz o caminho da filha existir.
                let jobs = entries
                    .into_iter()
                    .map(|e| {
                        (format!("{} → {}", base_name(&e.new_path), base_name(&e.old_path)), Job::Unfix(e))
                    })
                    .collect();
                self.run_jobs("Restaurando nomes", jobs, false, cx);
            }
            SheetUi::ClearMap(n) => self.run_jobs(
                "Limpando mapa",
                vec![(format!("Apagar {n} registro(s) antigo(s)"), Job::ClearMap)],
                false,
                cx,
            ),
            SheetUi::Reset { .. } => self.run_jobs("Reset completo", Vec::new(), true, cx),
        }
    }

    fn set_step(&mut self, i: usize, state: StepState, error: Option<String>) {
        if let Some(s) = self.run.as_mut().and_then(|r| r.steps.get_mut(i)) {
            s.state = state;
            s.error = error;
        }
    }

    fn add_steps(&mut self, labels: impl IntoIterator<Item = String>) {
        if let Some(r) = &mut self.run {
            r.steps.extend(labels.into_iter().map(|label| StepUi {
                label,
                state: StepState::Pending,
                error: None,
            }));
        }
    }

    /// Executa as etapas uma a uma em segundo plano, atualizando a lista a cada item.
    /// `reset`: as etapas só se conhecem durante a execução (desfazer nomes, mover tudo, reescanear).
    fn run_jobs(&mut self, title: &str, jobs: Vec<(String, Job)>, reset: bool, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        self.stop.store(false, Ordering::Relaxed);
        self.sheet = None;
        self.selected.clear();
        self.run = Some(RunUi {
            title: title.into(),
            steps: Vec::new(),
            running: true,
            stop_requested: false,
            stopped: false,
            fatal: None,
        });
        let labels: Vec<String> = jobs.iter().map(|(l, _)| l.clone()).collect();
        self.add_steps(labels);
        cx.notify();

        let (repo, stop) = (self.repo.clone(), self.stop.clone());
        cx.spawn(async move |this, cx| {
            let mut next = 0usize;
            let mut fatal: Option<String> = None;

            macro_rules! bg {
                ($body:expr) => {{
                    let repo = repo.clone();
                    let stop = stop.clone();
                    #[allow(unused_variables)]
                    let r = cx
                        .background_executor()
                        .spawn(async move {
                            let mut g = repo.lock().unwrap();
                            let stop: &AtomicBool = &stop;
                            ($body)(&mut *g, stop)
                        })
                        .await;
                    r
                }};
            }

            // Executa jobs (já listados como etapas a partir de `next`).
            async fn run_list(
                jobs: Vec<Job>,
                next: &mut usize,
                this: &gpui::WeakEntity<AppView>,
                cx: &mut gpui::AsyncApp,
                repo: &Arc<Mutex<DecoRepo>>,
                stop: &Arc<AtomicBool>,
            ) -> bool {
                for job in jobs {
                    if stop.load(Ordering::Relaxed) {
                        return false;
                    }
                    let i = *next;
                    *next += 1;
                    if this
                        .update(cx, |t, cx| {
                            t.set_step(i, StepState::Running, None);
                            cx.notify();
                        })
                        .is_err()
                    {
                        return false;
                    }
                    let (repo, stop2) = (repo.clone(), stop.clone());
                    let res = cx
                        .background_executor()
                        .spawn(async move { job.run(&mut repo.lock().unwrap(), &stop2) })
                        .await;
                    let _ = this.update(cx, |t, cx| {
                        match res {
                            Ok(()) => t.set_step(i, StepState::Ok, None),
                            Err(e) => t.set_step(i, StepState::Failed, Some(e.0)),
                        }
                        cx.notify();
                    });
                }
                true
            }

            if !reset {
                let list: Vec<Job> = jobs.into_iter().map(|(_, j)| j).collect();
                run_list(list, &mut next, &this, cx, &repo, &stop).await;
            } else {
                // 1. Desfaz as renomeações (mais rasas primeiro).
                match bg!(|r: &mut DecoRepo, _s: &AtomicBool| r.plan_unfix()) {
                    Err(e) => fatal = Some(e.reason()),
                    Ok(undo) => {
                        let _ =
                            this.update(cx, |t, cx| {
                                t.add_steps(undo.iter().map(|e| {
                                    format!("{} → {}", base_name(&e.new_path), base_name(&e.old_path))
                                }));
                                cx.notify();
                            });
                        let undo_jobs = undo.into_iter().map(Job::Unfix).collect();
                        if run_list(undo_jobs, &mut next, &this, cx, &repo, &stop).await {
                            // 2. Move tudo de .Arquivo/ para Videos/ e reescaneia.
                            match bg!(|r: &mut DecoRepo, _s: &AtomicBool| r.reset_entries()) {
                                Err(e) => fatal = Some(e.reason()),
                                Ok(entries) => {
                                    let _ = this.update(cx, |t, cx| {
                                        t.add_steps(
                                            entries
                                                .iter()
                                                .map(|n| format!("{n} → Videos/"))
                                                .chain(["Atualizar o índice".to_string()]),
                                        );
                                        cx.notify();
                                    });
                                    let mut list: Vec<Job> = entries.into_iter().map(Job::Reset).collect();
                                    list.push(Job::Rescan);
                                    run_list(list, &mut next, &this, cx, &repo, &stop).await;
                                }
                            }
                        }
                    }
                }
            }

            // Fim: grava o cache e atualiza a tela com o índice novo.
            let (idx, renames) = bg!(|r: &mut DecoRepo, _s: &AtomicBool| {
                r.persist();
                (r.index().cloned(), renames_of(r))
            });
            let stopped = stop.load(Ordering::Relaxed);
            let _ = this.update(cx, |t, cx| {
                if let Some(idx) = idx {
                    t.index = Some(Arc::new(idx));
                }
                t.renames = renames;
                if let Some(run) = &mut t.run {
                    run.running = false;
                    run.stopped = stopped;
                    run.fatal = fatal;
                }
                t.fix_path();
                if t.run.as_ref().is_some_and(|r| r.ok() > 0) {
                    t.mark_restart();
                }
                cx.notify();
            });
        })
        .detach();
    }

    // ── Arquivos soltos ──────────────────────────────────────────

    pub fn open_loose(&mut self, cx: &mut Context<Self>) {
        self.loose_open = true;
        cx.notify();
    }

    pub fn close_loose(&mut self, cx: &mut Context<Self>) {
        self.loose_open = false;
        cx.notify();
    }

    // ── Configurações ────────────────────────────────────────────

    fn form_values(&self, cx: &gpui::App) -> (String, String, String, String, usize) {
        let v = |e: &Entity<InputState>| e.read(cx).value().to_string();
        let max = v(&self.form.max).trim().replace('.', "").parse().unwrap_or(self.settings.max_videos);
        (v(&self.form.host), v(&self.form.share), v(&self.form.user), v(&self.form.password), max)
    }

    pub fn save_settings(&mut self, cx: &mut Context<Self>) {
        let (host, share, user, password, max) = self.form_values(cx);
        let server_changed = host.trim() != self.settings.host
            || share.trim() != self.settings.share
            || user.trim() != self.settings.user
            || password != self.settings.password;
        self.settings.host = host.trim().to_string();
        self.settings.share = share.trim().to_string();
        self.settings.user = user.trim().to_string();
        self.settings.max_videos = max.max(1);
        if password != self.settings.password {
            self.settings.password = password;
            self.settings.save_password();
        }
        self.settings.save();
        if server_changed {
            // O envio em andamento usa a conexão antiga: para (o que foi enviado fica guardado).
            if self.up.running {
                self.pause_uploads(cx);
            }
            // Troca de servidor: repo novo, cache do servidor novo e scan.
            self.error = None;
            self.index = None;
            self.path.clear();
            self.selected.clear();
            let repo = new_repo(&self.settings);
            self.repo = Arc::new(Mutex::new(repo));
            self.load_cache_then_scan(cx);
            self.page = Page::Library;
        }
        match &self.settings.keyring_error {
            Some(e) => self.show_message(format!("Salvo, mas a senha não foi para o chaveiro: {e}"), cx),
            None => self.show_message("Configurações salvas.", cx),
        }
    }

    pub fn test_connection(&mut self, cx: &mut Context<Self>) {
        if self.conn_test.as_ref().is_some_and(|t| t.running) {
            return;
        }
        let (host, share, user, password, max) = self.form_values(cx);
        let cfg = settings::server_config(&host, &share, &user, &password, max);
        if !cfg.is_complete() {
            self.conn_test = Some(ConnTestUi {
                running: false,
                ok: false,
                message: "Informe o IP do Deco e o nome do compartilhamento.".into(),
            });
            cx.notify();
            return;
        }
        self.conn_test = Some(ConnTestUi { running: true, ok: false, message: String::new() });
        cx.notify();
        let host_label = host.trim().to_string();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let fs = SmbFs::new(cfg.clone());
                    fs.connect()?;
                    let mut areas = Vec::new();
                    for a in Area::ALL {
                        if fs.exists(a.root())? {
                            areas.push(format!("{}/", a.root()));
                        }
                    }
                    Ok::<_, FsError>((cfg, areas))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.conn_test = Some(match res {
                    Ok((cfg, areas)) => {
                        let who =
                            if cfg.user.is_empty() { "convidado".to_string() } else { cfg.user.clone() };
                        if areas.is_empty() {
                            ConnTestUi {
                                running: false,
                                ok: false,
                                message: format!(
                                    "Conectado como {who}, mas não achei Videos/ nem .Arquivo/ em '{}'.",
                                    cfg.share
                                ),
                            }
                        } else {
                            ConnTestUi {
                                running: false,
                                ok: true,
                                message: format!(
                                    "Conectado a //{host_label}/{} como {who}. Encontrei {}.",
                                    cfg.share,
                                    areas.join(" e ")
                                ),
                            }
                        }
                    }
                    Err(FsError::Connection(_)) => ConnTestUi {
                        running: false,
                        ok: false,
                        message: format!("Sem resposta de {host_label}. Você está na rede de casa?"),
                    },
                    Err(e) => ConnTestUi { running: false, ok: false, message: e.reason() },
                });
                cx.notify();
            });
        })
        .detach();
    }

    pub fn set_theme(&mut self, pref: ThemePref, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.theme = pref;
        self.settings.save();
        theme::apply(pref, Some(window), cx);
        cx.notify();
    }
}
