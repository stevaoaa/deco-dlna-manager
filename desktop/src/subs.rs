//! "Ajustar legendas": deixa a legenda PT-BR como padrão nos MKVs do PC, antes do envio.
//!
//! Análise (só leitura) → prévia por arquivo, em que dá para trocar a escolha → aplicação.
//! O reconhecimento e a troca ficam em `deco_core::mkv`.

use crate::app::AppView;
use crate::uploads::UpState;
use deco_core::mkv::{self, Choice, Dialect, Evidence, SubTrack};
use deco_core::{Area, upload};
use gpui::Context;
use std::path::{Path, PathBuf};

/// Arquivos analisados ao mesmo tempo (cada um é lido inteiro).
const WORKERS: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubState {
    Pending,
    Ready,
    Applying,
    Applied,
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct SubFile {
    pub path: PathBuf,
    /// Caminho dentro do item (`Temporada 01/Ep 01.mkv`).
    pub label: String,
    pub tracks: Vec<SubTrack>,
    pub choice: Choice,
    /// Legenda que vai ficar como padrão. `None` = não mexer.
    pub target: Option<u64>,
    pub state: SubState,
}

/// Grupo de um arquivo na prévia, na ordem em que aparecem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SubKind {
    /// O usuário precisa decidir (ou a análise falhou).
    Attention,
    Change,
    NoPtBr,
    AlreadyOk,
}

impl SubFile {
    pub fn will_change(&self) -> bool {
        self.state == SubState::Ready && self.target.is_some_and(|id| !mkv::is_only_default(&self.tracks, id))
    }

    pub fn kind(&self) -> SubKind {
        match (&self.state, self.target, &self.choice) {
            (SubState::Failed(_), ..) => SubKind::Attention,
            (SubState::Applying | SubState::Applied, ..) => SubKind::Change,
            (_, Some(_), _) if self.will_change() => SubKind::Change,
            (_, Some(_), _) => SubKind::AlreadyOk,
            (_, None, Choice::NotFound) => SubKind::NoPtBr,
            (_, None, _) => SubKind::Attention,
        }
    }

    pub fn track(&self, id: u64) -> Option<&SubTrack> {
        self.tracks.iter().find(|t| t.id == id)
    }

    /// Por que a faixa foi (ou não foi) escolhida.
    pub fn reason(&self) -> String {
        match &self.choice {
            Choice::Found { id, dialect, evidence } if self.target == Some(*id) => {
                let by = match evidence {
                    Evidence::Tags => "pela marcação do arquivo",
                    Evidence::Text => "pelo texto",
                };
                match dialect {
                    Dialect::Brazil => format!("reconhecida {by}"),
                    Dialect::Unknown => format!("reconhecida {by}, sem certeza de ser do Brasil"),
                    Dialect::Portugal => format!("de Portugal, {by}"),
                }
            }
            _ if self.target.is_some() => "escolhida por você".into(),
            Choice::Found { dialect: Dialect::Portugal, .. } => "Só achei português de Portugal".into(),
            Choice::Found { .. } => "Não vai ser alterado".into(),
            Choice::Ambiguous(ids) => format!("{} legendas em PT-BR diferentes e nenhuma ativa", ids.len()),
            Choice::NotFound if self.tracks.is_empty() => "O arquivo não tem legendas".into(),
            Choice::NotFound => "Nenhuma legenda em PT-BR".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubsPhase {
    Analyzing,
    Preview,
    Applying,
    Done,
}

pub struct SubsUi {
    pub name: String,
    /// Pasta ou arquivo do PC.
    pub root: PathBuf,
    pub files: Vec<SubFile>,
    pub phase: SubsPhase,
    pub error: Option<String>,
    /// Arquivo com a lista de faixas aberta.
    pub expanded: Option<usize>,
    /// Mostrar também os que já estão certos.
    pub show_ok: bool,
    pub stop_requested: bool,
    /// Próximo arquivo a analisar.
    next: usize,
    /// Distingue este painel de um anterior, já fechado, com tarefas terminando.
    session: usize,
}

impl SubsUi {
    pub fn analyzed(&self) -> usize {
        self.files.iter().filter(|f| f.state != SubState::Pending).count()
    }

    pub fn count(&self, kind: SubKind) -> usize {
        self.files.iter().filter(|f| f.kind() == kind).count()
    }

    pub fn to_change(&self) -> usize {
        self.files.iter().filter(|f| f.will_change()).count()
    }

    pub fn applied(&self) -> usize {
        self.files.iter().filter(|f| f.state == SubState::Applied).count()
    }

    pub fn failed(&self) -> usize {
        self.files.iter().filter(|f| matches!(f.state, SubState::Failed(_))).count()
    }
}

pub fn is_mkv(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".mkv")
}

/// MKVs de um arquivo ou pasta do PC (os mesmos que o envio mandaria).
fn mkvs(root: &Path) -> std::io::Result<Vec<SubFile>> {
    let plan = upload::plan(root, Area::Videos, "", false)?;
    let prefix = format!("{}/", plan.rel);
    Ok(plan
        .files
        .into_iter()
        .filter(|f| is_mkv(&f.rel))
        .map(|f| SubFile {
            label: f.rel.strip_prefix(&prefix).unwrap_or(&f.rel).to_string(),
            path: f.src,
            tracks: Vec::new(),
            choice: Choice::NotFound,
            target: None,
            state: SubState::Pending,
        })
        .collect())
}

pub(crate) fn overlaps(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

impl AppView {
    pub fn subs_busy(&self) -> bool {
        self.subs.as_ref().is_some_and(|s| matches!(s.phase, SubsPhase::Analyzing | SubsPhase::Applying))
    }

    pub(crate) fn subs_applying(&self) -> bool {
        self.subs.as_ref().is_some_and(|s| s.phase == SubsPhase::Applying)
    }

    /// Motivo para não mexer nas legendas deste item agora.
    pub fn subs_locked(&self, path: &Path) -> Option<&'static str> {
        self.up.edit_locked(path)
    }

    fn subs_in(&mut self, session: usize) -> Option<&mut SubsUi> {
        self.subs.as_mut().filter(|s| s.session == session)
    }

    /// Abre o painel e analisa os MKVs do item.
    pub fn open_subs(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        if self.subs_applying() {
            return;
        }
        if let Some(why) = self.subs_locked(&root) {
            self.show_message(why, cx);
            return;
        }
        self.subs_session += 1;
        let session = self.subs_session;
        self.subs = Some(SubsUi {
            name: root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            root: root.clone(),
            files: Vec::new(),
            phase: SubsPhase::Analyzing,
            error: None,
            expanded: None,
            show_ok: false,
            stop_requested: false,
            next: 0,
            session,
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    if !mkv::available() {
                        return Err(format!("{}.", mkv::MkvError::MissingTool));
                    }
                    mkvs(&root).map_err(|e| format!("Não consegui ler no PC: {e}"))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let Some(s) = this.subs_in(session) else { return };
                match res {
                    Ok(files) if !files.is_empty() => {
                        s.files = files;
                        for _ in 0..WORKERS {
                            this.analyze_next(session, cx);
                        }
                    }
                    Ok(_) => {
                        s.error = Some("Nenhum arquivo MKV aqui.".into());
                        s.phase = SubsPhase::Preview;
                    }
                    Err(e) => {
                        s.error = Some(e);
                        s.phase = SubsPhase::Preview;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Analisa o próximo arquivo e, no fim, passa para o seguinte.
    fn analyze_next(&mut self, session: usize, cx: &mut Context<Self>) {
        let Some(s) = self.subs_in(session) else { return };
        let n = s.next;
        let Some(path) = s.files.get(n).map(|f| f.path.clone()) else { return };
        s.next += 1;
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let tracks = mkv::subtitles(&path)?;
                    let choice = mkv::find_ptbr(&path, &tracks)?;
                    Ok::<_, mkv::MkvError>((tracks, choice))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let Some(s) = this.subs_in(session) else { return };
                let f = &mut s.files[n];
                match res {
                    Ok((tracks, choice)) => {
                        f.target = match choice {
                            // O pedido é PT-BR: a de Portugal só entra se o usuário escolher.
                            Choice::Found { dialect: Dialect::Portugal, .. } => None,
                            Choice::Found { id, .. } => Some(id),
                            _ => None,
                        };
                        (f.tracks, f.choice, f.state) = (tracks, choice, SubState::Ready);
                    }
                    Err(e) => f.state = SubState::Failed(e.to_string()),
                }
                if s.analyzed() == s.files.len() {
                    s.phase = SubsPhase::Preview;
                }
                this.analyze_next(session, cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn close_subs(&mut self, cx: &mut Context<Self>) {
        if !self.subs_applying() {
            self.subs = None;
            cx.notify();
        }
    }

    pub fn toggle_subs_tracks(&mut self, n: usize, cx: &mut Context<Self>) {
        if let Some(s) = &mut self.subs {
            s.expanded = if s.expanded == Some(n) { None } else { Some(n) };
            cx.notify();
        }
    }

    /// Troca a legenda escolhida de um arquivo (`None` = não mexer).
    pub fn choose_sub(&mut self, n: usize, id: Option<u64>, cx: &mut Context<Self>) {
        if let Some(s) = self.subs.as_mut().filter(|s| s.phase == SubsPhase::Preview)
            && let Some(f) = s.files.get_mut(n).filter(|f| f.state == SubState::Ready)
        {
            f.target = id;
            s.expanded = None;
            cx.notify();
        }
    }

    pub fn toggle_subs_ok(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = &mut self.subs {
            s.show_ok = !s.show_ok;
            cx.notify();
        }
    }

    pub fn stop_subs(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = &mut self.subs {
            s.stop_requested = true;
            cx.notify();
        }
    }

    /// Aplica a prévia, um arquivo por vez.
    pub fn apply_subs(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.subs.as_ref().map(|s| s.root.clone()) else { return };
        // A fila pode ter andado com o painel aberto.
        if let Some(why) = self.subs_locked(&root) {
            self.show_message(why, cx);
            return;
        }
        let Some(s) = self.subs.as_mut().filter(|s| s.phase == SubsPhase::Preview && s.to_change() > 0)
        else {
            return;
        };
        s.phase = SubsPhase::Applying;
        s.expanded = None;
        let session = s.session;
        let jobs: Vec<(usize, PathBuf, u64)> = s
            .files
            .iter()
            .enumerate()
            .filter(|(_, f)| f.will_change())
            .filter_map(|(n, f)| Some((n, f.path.clone(), f.target?)))
            .collect();
        cx.notify();
        cx.spawn(async move |this, cx| {
            for (n, path, id) in jobs {
                let go = this.update(cx, |this, cx| {
                    let Some(s) = this.subs_in(session).filter(|s| !s.stop_requested) else { return false };
                    s.files[n].state = SubState::Applying;
                    cx.notify();
                    true
                });
                if !matches!(go, Ok(true)) {
                    break;
                }
                let res = cx.background_executor().spawn(async move { mkv::set_default(&path, id) }).await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(s) = this.subs_in(session) {
                        let f = &mut s.files[n];
                        f.state = match res {
                            Ok(_) => SubState::Applied,
                            Err(e) => SubState::Failed(e.to_string()),
                        };
                    }
                    cx.notify();
                });
            }
            let _ = this.update(cx, |this, cx| {
                if let Some(s) = this.subs_in(session) {
                    s.phase = SubsPhase::Done;
                }
                // O tamanho pode ter mudado: refaz o plano de quem está na fila e relê a pasta.
                this.replan_uploads(&root, cx);
                this.scan_pc_folder(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn replan_uploads(&mut self, root: &Path, cx: &mut Context<Self>) {
        let ids: Vec<u64> = self
            .up
            .items
            .iter()
            .filter(|i| i.state == UpState::Waiting && !i.started && overlaps(&i.src, root))
            .map(|i| i.id)
            .collect();
        for id in ids {
            self.plan_item(id, cx);
        }
    }
}
