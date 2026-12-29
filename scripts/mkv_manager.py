#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
MKV Manager — Gerenciador de legendas e arquivos MKV
Analisa, edita individualmente e processa em lote arquivos do mesmo diretório.

Uso: python3 mkv_manager.py [pasta]   (sem argumento, usa a pasta atual)

Guardado como referência histórica: deu origem ao "Ajustar legendas" do app desktop
(core/src/mkv.rs), que só troca a legenda padrão. Diferenças para o original:
  - o lote acha as faixas de cada arquivo por idioma e nome, não pelo ID do primeiro
    arquivo (a ordem muda entre episódios e a legenda errada podia ser removida);
  - o lote respeita a legenda escolhida, mesmo que não seja a PT-BR;
  - avisos do mkvmerge (código 1) não contam como falha;
  - a pasta é passada na linha de comando.
"""

import os
import re
import json
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Dict, List, Optional, Tuple

# ==================== CAMINHOS AUTO-CONFIGURÁVEIS ====================

# Diretório de trabalho = argumento da linha de comando ou a pasta atual
WORK_DIR = Path(sys.argv[1] if len(sys.argv) > 1 else ".").expanduser().resolve()

# Subpasta de saída criada automaticamente (evita sobrescrever originais)
OUTPUT_DIR = WORK_DIR / "_processados"

# Padrões para limpar nomes de arquivos em lote
CLEANUP_PATTERNS = [
    r'\[.*?\]',                                      # [Judas], [1080p], etc.
    r'\(.*?bit.*?\)',                                 # (10bit), etc.
    r'\(.*?Audio.*?\)',                               # (Dual-Audio), etc.
    r'\(.*?Subs.*?\)',                                # (Multi-Subs), etc.
    r'\b(HEVC|x265|x264|AVC|h\.?264|h\.?265)\b',    # codecs
    r'\b(1080p|720p|480p|2160p|4K)\b',               # resoluções
]


def find_mkvmerge() -> Optional[str]:
    """Detecta o mkvmerge automaticamente: PATH do sistema ou instalações padrão Windows."""
    found = shutil.which("mkvmerge")
    if found:
        return found
    for candidate in [
        r"C:\Program Files\MKVToolNix\mkvmerge.exe",
        r"C:\Program Files (x86)\MKVToolNix\mkvmerge.exe",
    ]:
        if os.path.exists(candidate):
            return candidate
    return None


MKVMERGE_PATH = find_mkvmerge()


# ==================== ANÁLISE ====================

def get_mkv_info(file_path: Path) -> Optional[Dict]:
    """Obtém metadados do arquivo MKV via mkvmerge -J."""
    try:
        result = subprocess.run(
            [MKVMERGE_PATH, "-J", str(file_path)],
            capture_output=True, text=True, check=True,
        )
        return json.loads(result.stdout)
    except (subprocess.CalledProcessError, json.JSONDecodeError) as e:
        print(f"  ❌ Erro ao analisar {file_path.name}: {e}")
        return None


def display_tracks(info: Dict, filename: str):
    """Exibe as faixas do arquivo de forma formatada."""
    print(f"\n{'='*72}")
    print(f"  {filename}")
    print(f"{'='*72}")
    icons = {"video": "📹 VÍDEO", "audio": "🔊 ÁUDIO", "subtitles": "💬 LEGENDAS"}
    for ttype, label in icons.items():
        subset = [t for t in info.get("tracks", []) if t["type"] == ttype]
        if not subset:
            continue
        print(f"\n{label}:")
        for t in subset:
            p = t.get("properties", {})
            flags = []
            if p.get("default_track"):
                flags.append("⭐ PADRÃO")
            if p.get("forced_track"):
                flags.append("🔒 FORÇADA")
            print(
                f"  ID {t['id']:>2} │ {p.get('codec_id','—'):<20} │ "
                f"Lang: {p.get('language','und'):<8} │ "
                f"Nome: {p.get('track_name','—'):<26} "
                + ("  ".join(flags))
            )


def detect_pt_subtitle(info: Dict) -> Optional[int]:
    """
    Detecta automaticamente a faixa de legenda em português.
    Retorna o ID se houver exatamente um candidato, None caso contrário.
    """
    pt_langs = {"pt", "por", "pt-br", "pt_br"}
    pt_name_re = re.compile(r"portugu[eê]s|pt[-_]?br|legenda.*br", re.IGNORECASE)

    candidates = [
        t for t in info.get("tracks", [])
        if t["type"] == "subtitles"
        and (
            t.get("properties", {}).get("language", "").lower() in pt_langs
            or pt_name_re.search(t.get("properties", {}).get("track_name", ""))
        )
    ]
    return candidates[0]["id"] if len(candidates) == 1 else None


def match_track(info: Dict, ref_info: Dict, ref_id: int) -> Optional[int]:
    """
    Acha em outro arquivo a faixa equivalente à faixa `ref_id` da referência.

    Compara tipo, idioma e nome; se o nome variar, aceita o idioma quando só há uma faixa
    dele nos dois arquivos. Na dúvida retorna None: o ID sozinho não identifica nada.
    """
    def by_name(t: Dict):
        p = t.get("properties", {})
        return t["type"], p.get("language", "und").lower(), p.get("track_name", "").strip().lower()

    def by_lang(t: Dict):
        return by_name(t)[:2]

    ref = next((t for t in ref_info.get("tracks", []) if t["id"] == ref_id), None)
    if ref is None:
        return None

    same_ref = [t["id"] for t in ref_info["tracks"] if by_name(t) == by_name(ref)]
    same = [t["id"] for t in info.get("tracks", []) if by_name(t) == by_name(ref)]
    if same and len(same) == len(same_ref):
        return same[same_ref.index(ref_id)]

    if by_lang(ref)[1] != "und":
        same_ref = [t["id"] for t in ref_info["tracks"] if by_lang(t) == by_lang(ref)]
        same = [t["id"] for t in info.get("tracks", []) if by_lang(t) == by_lang(ref)]
        if len(same) == 1 and len(same_ref) == 1:
            return same[0]
    return None


def plan_for_file(
    info: Dict, ref_info: Dict, default_sub_id: Optional[int], remove_ids: List[int]
) -> Tuple[Optional[int], List[int], List[int]]:
    """
    Traduz as escolhas feitas na referência para outro arquivo.
    Retorna (legenda padrão, IDs a remover, IDs da referência sem correspondente).
    """
    sub_id = None
    if default_sub_id is not None:
        sub_id = match_track(info, ref_info, default_sub_id)
        if sub_id is None and detect_pt_subtitle(ref_info) == default_sub_id:
            sub_id = detect_pt_subtitle(info)

    remove, missing = set(), []
    for ttype in ("video", "audio", "subtitles"):
        ref_ids = [t["id"] for t in ref_info.get("tracks", []) if t["type"] == ttype]
        chosen = [i for i in ref_ids if i in remove_ids]
        if chosen and chosen == ref_ids:
            # Remover todas de um tipo vale para todas as deste arquivo.
            remove.update(t["id"] for t in info.get("tracks", []) if t["type"] == ttype)
            continue
        if ttype == "subtitles" and default_sub_id is not None and sub_id is None:
            # Sem achar a legenda escolhida, não dá para saber quais das outras são dispensáveis.
            missing += chosen
            continue
        for ref_id in chosen:
            track_id = match_track(info, ref_info, ref_id)
            if track_id is None:
                missing.append(ref_id)
            else:
                remove.add(track_id)
    if default_sub_id not in remove_ids:
        remove.discard(sub_id)
    return sub_id, sorted(remove), missing


# ==================== CONSTRUÇÃO DO COMANDO ====================

def build_command(
    input_path: Path,
    output_path: Path,
    info: Dict,
    remove_ids: Optional[List[int]] = None,
    keep_audio: Optional[List[int]] = None,
    keep_subs: Optional[List[int]] = None,
    default_sub_id: Optional[int] = None,
) -> List[str]:
    """Constrói o comando mkvmerge de forma genérica a partir das opções."""
    tracks = info.get("tracks", [])
    removed = set(remove_ids or [])

    def all_ids_of(ttype: str) -> List[int]:
        return [t["id"] for t in tracks if t["type"] == ttype]

    def ids_of(ttype: str) -> List[int]:
        return [i for i in all_ids_of(ttype) if i not in removed]

    all_video = all_ids_of("video")
    all_audio = all_ids_of("audio")
    all_subs = all_ids_of("subtitles")

    video_ids = ids_of("video")
    audio_ids = [i for i in (keep_audio if keep_audio is not None else ids_of("audio")) if i not in removed]
    sub_ids   = [i for i in (keep_subs  if keep_subs  is not None else ids_of("subtitles")) if i not in removed]

    cmd = [
        MKVMERGE_PATH,
        "--ui-language", "pt_BR",
        "--priority", "lower",
        "--output", str(output_path),
    ]

    # IMPORTANTE: se existiam faixas desse tipo mas todas foram removidas,
    # não basta omitir a flag --*-tracks (isso faz o mkvmerge manter TODAS
    # as faixas por padrão). Nesse caso é preciso usar --no-video/--no-audio/
    # --no-subtitles explicitamente para de fato zerar o tipo.
    if video_ids:
        cmd += ["--video-tracks", ",".join(map(str, video_ids))]
    elif all_video:
        cmd += ["--no-video"]

    if audio_ids:
        cmd += ["--audio-tracks", ",".join(map(str, audio_ids))]
    elif all_audio:
        cmd += ["--no-audio"]

    if sub_ids:
        cmd += ["--subtitle-tracks", ",".join(map(str, sub_ids))]
    elif all_subs:
        cmd += ["--no-subtitles"]

    # Define qual legenda é padrão e desativa as demais
    if default_sub_id is not None:
        for sid in sub_ids:
            flag = "yes" if sid == default_sub_id else "no"
            cmd += ["--default-track", f"{sid}:{flag}"]

    # Ordem explícita: vídeo → áudio → legendas
    track_order = [f"0:{i}" for i in video_ids + audio_ids + sub_ids]
    if track_order:
        cmd += ["--track-order", ",".join(track_order)]

    cmd.append(str(input_path))
    return cmd


def run_mkvmerge(cmd: List[str], label: str) -> bool:
    # 0 = ok, 1 = terminou com avisos (o arquivo foi gerado), 2 = erro.
    code = subprocess.run(cmd).returncode
    if code == 1:
        print(f"  ⚠️  {label}: concluído com avisos.")
    elif code != 0:
        print(f"  ❌ Falha: mkvmerge terminou com código {code}")
    return code in (0, 1)


# ==================== HELPERS DE INTERFACE ====================

def list_mkv_files() -> List[Path]:
    return sorted(WORK_DIR.glob("*.mkv"))


def pick_file(files: List[Path]) -> Optional[Path]:
    """Exibe lista numerada de arquivos e retorna o escolhido."""
    print(f"\n📂 Arquivos disponíveis ({len(files)}):")
    for i, f in enumerate(files, 1):
        print(f"  [{i}] {f.name}")
    try:
        raw = input("\nNúmero do arquivo (ou Enter para voltar): ").strip()
        if not raw:
            return None
        idx = int(raw) - 1
        if 0 <= idx < len(files):
            return files[idx]
    except ValueError:
        pass
    print("❌ Opção inválida.")
    return None


def pick_subtitle(info: Dict, prompt: str = "Escolha a legenda padrão") -> Optional[int]:
    """Exibe as legendas disponíveis e retorna o ID escolhido."""
    subs = [t for t in info.get("tracks", []) if t["type"] == "subtitles"]
    if not subs:
        print("  ⚠️  Nenhuma faixa de legenda encontrada.")
        return None
    print(f"\n💬 {prompt}:")
    for i, t in enumerate(subs, 1):
        p = t.get("properties", {})
        default = " ⭐" if p.get("default_track") else ""
        print(f"  [{i}] ID {t['id']:>2}  Lang: {p.get('language','und'):<8}  Nome: {p.get('track_name','—')}{default}")
    try:
        raw = input("\nNúmero (ou Enter para cancelar): ").strip()
        if not raw:
            return None
        idx = int(raw) - 1
        if 0 <= idx < len(subs):
            return subs[idx]["id"]
    except ValueError:
        pass
    print("❌ Opção inválida.")
    return None


ID_LIST_KEYWORDS = {
    "legenda": "subtitles", "legendas": "subtitles", "sub": "subtitles", "subs": "subtitles",
    "audio": "audio", "áudio": "audio", "audios": "audio", "áudios": "audio",
    "video": "video", "vídeo": "video", "videos": "video", "vídeos": "video",
}


def parse_id_list(prompt: str, info: Optional[Dict] = None) -> List[int]:
    """
    Lê uma lista de IDs separados por vírgula digitada pelo usuário.

    Além de números, aceita palavras-chave que expandem para todos os IDs
    daquele tipo (requer 'info'): 'legendas', 'audio', 'video'.
    Pode misturar, ex: "legendas, 3" remove todas as legendas + a faixa 3.
    """
    raw = input(prompt).strip()
    if not raw:
        return []

    ids: List[int] = []
    for token in raw.split(","):
        token = token.strip().lower()
        if not token:
            continue
        if token in ID_LIST_KEYWORDS:
            if info is None:
                print(f"⚠️  Palavra-chave '{token}' não suportada aqui, ignorando.")
                continue
            ttype = ID_LIST_KEYWORDS[token]
            matched = [t["id"] for t in info.get("tracks", []) if t["type"] == ttype]
            if not matched:
                print(f"⚠️  Nenhuma faixa do tipo '{token}' encontrada.")
            ids.extend(matched)
            continue
        try:
            ids.append(int(token))
        except ValueError:
            print(f"⚠️  Token inválido ignorado: '{token}'")

    return sorted(set(ids))


# ==================== AÇÕES ====================

def action_analyze():
    """Analisa e exibe as faixas de um arquivo."""
    files = list_mkv_files()
    if not files:
        print("⚠️  Nenhum arquivo MKV encontrado.")
        input("\nPressione Enter para continuar...")
        return
    chosen = pick_file(files)
    if not chosen:
        return
    info = get_mkv_info(chosen)
    if info:
        display_tracks(info, chosen.name)
    input("\nPressione Enter para continuar...")


def action_change_subtitle():
    """Altera a legenda padrão de um arquivo individual."""
    files = list_mkv_files()
    if not files:
        print("⚠️  Nenhum arquivo MKV encontrado.")
        input("\nPressione Enter para continuar...")
        return
    chosen = pick_file(files)
    if not chosen:
        return
    info = get_mkv_info(chosen)
    if not info:
        input("\nPressione Enter para continuar...")
        return

    display_tracks(info, chosen.name)
    sub_id = pick_subtitle(info)
    if sub_id is None:
        return

    OUTPUT_DIR.mkdir(exist_ok=True)
    output_path = OUTPUT_DIR / chosen.name
    cmd = build_command(chosen, output_path, info, default_sub_id=sub_id)

    print(f"\n🔄 Processando {chosen.name}...")
    if run_mkvmerge(cmd, chosen.name):
        print(f"  ✅ Salvo em: {output_path}")
    input("\nPressione Enter para continuar...")


def action_setup_pt_br():
    """
    Fluxo único: define a legenda PT-BR como padrão E remove todas as
    demais faixas de legenda do arquivo (junta o que antes eram as ações
    'Alterar legenda padrão' + 'Remover faixas').
    """
    files = list_mkv_files()
    if not files:
        print("⚠️  Nenhum arquivo MKV encontrado.")
        input("\nPressione Enter para continuar...")
        return
    chosen = pick_file(files)
    if not chosen:
        return
    info = get_mkv_info(chosen)
    if not info:
        input("\nPressione Enter para continuar...")
        return

    display_tracks(info, chosen.name)

    # Tenta detectar a legenda PT-BR automaticamente
    auto_id = detect_pt_subtitle(info)
    if auto_id is not None:
        sub_track = next(t for t in info["tracks"] if t["id"] == auto_id)
        p = sub_track.get("properties", {})
        print(f"\n✨ Legenda PT-BR detectada: ID {auto_id}  Lang: {p.get('language','?')}  Nome: {p.get('track_name','—')}")
        confirm = input("Usar esta como padrão e remover as demais? (S/n): ").strip().lower()
        default_id = auto_id if confirm != "n" else pick_subtitle(
            info, "Escolha a legenda a manter como padrão (as demais serão removidas)"
        )
    else:
        print("\n⚠️  Legenda PT-BR não detectada automaticamente.")
        default_id = pick_subtitle(
            info, "Escolha a legenda a manter como padrão (as demais serão removidas)"
        )

    if default_id is None:
        return

    other_sub_ids = [
        t["id"] for t in info.get("tracks", [])
        if t["type"] == "subtitles" and t["id"] != default_id
    ]

    print(f"\n{'─'*72}")
    print(f"  Legenda padrão (mantida) : ID {default_id}")
    print(f"  Legendas removidas       : {other_sub_ids or 'nenhuma'}")
    print(f"{'─'*72}")

    OUTPUT_DIR.mkdir(exist_ok=True)
    output_path = OUTPUT_DIR / chosen.name
    cmd = build_command(
        chosen, output_path, info,
        remove_ids=other_sub_ids,
        default_sub_id=default_id,
    )

    print(f"\n🔄 Processando {chosen.name}...")
    if run_mkvmerge(cmd, chosen.name):
        print(f"  ✅ Salvo em: {output_path}")
    input("\nPressione Enter para continuar...")


def action_remove_tracks():
    """Remove faixas específicas de um arquivo individual."""
    files = list_mkv_files()
    if not files:
        print("⚠️  Nenhum arquivo MKV encontrado.")
        input("\nPressione Enter para continuar...")
        return
    chosen = pick_file(files)
    if not chosen:
        return
    info = get_mkv_info(chosen)
    if not info:
        input("\nPressione Enter para continuar...")
        return

    display_tracks(info, chosen.name)
    remove_ids = parse_id_list(
        "\nIDs a remover (ex: 5,7,9 | ou 'legendas'/'audio'/'video' para remover tudo de um tipo "
        "| pode combinar: 'legendas,3' — Enter para cancelar): ",
        info=info,
    )
    if not remove_ids:
        return

    OUTPUT_DIR.mkdir(exist_ok=True)
    output_path = OUTPUT_DIR / chosen.name
    cmd = build_command(chosen, output_path, info, remove_ids=remove_ids)

    print(f"\n🔄 Processando {chosen.name}...")
    if run_mkvmerge(cmd, chosen.name):
        print(f"  ✅ Salvo em: {output_path}")
    input("\nPressione Enter para continuar...")


def action_batch_process():
    """
    Processamento em lote de todos os MKVs do diretório.

    Analisa o primeiro arquivo como referência para configurar:
      - Qual legenda definir como padrão (auto-detecta PT-BR ou pede ao usuário)
      - Quais faixas remover

    Nos demais arquivos, cada faixa escolhida é localizada por idioma e nome
    (nunca pelo ID, que muda entre episódios). O que não tiver correspondente
    claro fica como está, com um aviso.
    """
    files = list_mkv_files()
    if not files:
        print("⚠️  Nenhum arquivo MKV encontrado na pasta.")
        input("\nPressione Enter para voltar...")
        return

    print(f"\n🔄 PROCESSAMENTO EM LOTE")
    print(f"📁 Diretório: {WORK_DIR}")
    print(f"📦 {len(files)} arquivo(s) encontrado(s)\n")

    # ── Referência: analisa o primeiro arquivo ──────────────────────────────
    ref = files[0]
    print(f"🔍 Analisando referência: {ref.name}")
    ref_info = get_mkv_info(ref)
    if not ref_info:
        print("❌ Não foi possível analisar o arquivo de referência.")
        input("\nPressione Enter para voltar...")
        return

    display_tracks(ref_info, ref.name)

    # ── Selecionar legenda padrão ───────────────────────────────────────────
    auto_sub_id = detect_pt_subtitle(ref_info)
    if auto_sub_id is not None:
        sub_track = next(t for t in ref_info["tracks"] if t["id"] == auto_sub_id)
        sub_props = sub_track.get("properties", {})
        sub_desc = f"ID {auto_sub_id}  Lang: {sub_props.get('language','?')}  Nome: {sub_props.get('track_name','—')}"
        print(f"\n✨ Legenda PT-BR detectada: {sub_desc}")
        confirm = input("Usar esta como padrão para todos os arquivos? (S/n): ").strip().lower()
        default_sub_id = auto_sub_id if confirm != "n" else pick_subtitle(ref_info)
    else:
        print("\n⚠️  Legenda PT-BR não detectada automaticamente.")
        print("   (Enter aqui NÃO cancela o lote — só pula a definição de padrão;")
        print("    você ainda poderá remover legendas no próximo passo)")
        default_sub_id = pick_subtitle(ref_info, "Escolha a legenda padrão para todos os arquivos")

    # ── Faixas a remover ────────────────────────────────────────────────────
    print("\n🗑️  Deseja remover alguma faixa de todos os arquivos?")
    print("   (baseado nos IDs do arquivo de referência abaixo)")
    display_tracks(ref_info, ref.name)
    remove_ids = parse_id_list(
        "\nIDs a remover (ex: 5,7,9 | ou 'legendas'/'audio'/'video' para remover tudo de um tipo "
        "| pode combinar: 'legendas,3' — ou Enter para pular): ",
        info=ref_info,
    )

    # ── Confirmar ───────────────────────────────────────────────────────────
    OUTPUT_DIR.mkdir(exist_ok=True)
    print(f"\n{'─'*72}")
    print(f"  Legenda padrão : {'ID ' + str(default_sub_id) if default_sub_id is not None else 'sem alteração'}")
    print(f"  Faixas removidas: {remove_ids or 'nenhuma'}")
    print(f"  Saída           : {OUTPUT_DIR}")
    print(f"  Arquivos        : {len(files)}")
    print(f"{'─'*72}")

    confirm = input(f"\nProcessar {len(files)} arquivo(s)? (s/N): ").strip().lower()
    if confirm != "s":
        print("Operação cancelada.")
        input("\nPressione Enter para voltar...")
        return

    # ── Processar cada arquivo ──────────────────────────────────────────────
    ok = 0
    for i, mkv in enumerate(files, 1):
        print(f"\n[{i}/{len(files)}] {mkv.name}")
        file_info = ref_info if mkv == ref else get_mkv_info(mkv)
        if not file_info:
            print("  ⚠️  Pulando (erro na análise).")
            continue

        sub_id, file_remove, missing = default_sub_id, remove_ids, []
        if mkv != ref:
            sub_id, file_remove, missing = plan_for_file(file_info, ref_info, default_sub_id, remove_ids)
        if default_sub_id is not None and sub_id is None:
            print("  ⚠️  Legenda escolhida não encontrada neste arquivo; padrão sem alteração.")
        if missing:
            print(f"  ⚠️  Sem correspondente claro para as faixas {missing} da referência; não removidas.")

        output_path = OUTPUT_DIR / mkv.name
        cmd = build_command(mkv, output_path, file_info, remove_ids=file_remove, default_sub_id=sub_id)

        if run_mkvmerge(cmd, mkv.name):
            print(f"  ✅ OK")
            ok += 1
        else:
            print(f"  ❌ Falha")

    print(f"\n{'='*72}")
    print(f"✅ Concluído: {ok}/{len(files)} arquivo(s) processado(s)")
    print(f"📁 Saída em : {OUTPUT_DIR}")
    input("\nPressione Enter para voltar...")


def action_batch_rename():
    """Renomeia arquivos em lote removendo tags de codec/resolução/grupo."""
    files = list_mkv_files()
    if not files:
        print("⚠️  Nenhum arquivo MKV encontrado.")
        input("\nPressione Enter para continuar...")
        return

    rename_map = []
    for f in files:
        stem = f.stem
        for pattern in CLEANUP_PATTERNS:
            stem = re.sub(pattern, " ", stem, flags=re.IGNORECASE)
        stem = re.sub(r"[-_\s]+", " ", stem).strip(" -_")
        new_name = stem + f.suffix
        if new_name != f.name:
            rename_map.append((f, f.parent / new_name))

    if not rename_map:
        print("✅ Todos os arquivos já têm nomes limpos.")
        input("\nPressione Enter para continuar...")
        return

    print(f"\n📝 {len(rename_map)} arquivo(s) serão renomeados:\n")
    for old, new in rename_map:
        print(f"  🔹 {old.name}")
        print(f"     → {new.name}\n")

    confirm = input(f"Renomear? (s/N): ").strip().lower()
    if confirm == "s":
        for old, new in rename_map:
            try:
                old.rename(new)
                print(f"  ✅ {new.name}")
            except OSError as e:
                print(f"  ❌ {old.name}: {e}")
        print(f"\n✅ {len(rename_map)} arquivo(s) renomeado(s).")
    input("\nPressione Enter para continuar...")


# ==================== MENU PRINCIPAL ====================

def main():
    if not MKVMERGE_PATH:
        print("❌ mkvmerge não encontrado.")
        print("   Instale o MKVToolNix ou adicione-o ao PATH do sistema.")
        return

    if not WORK_DIR.is_dir():
        print(f"❌ Pasta não encontrada: {WORK_DIR}")
        return

    while True:
        print(f"\n{'='*72}")
        print("  🎬  MKV MANAGER — Gerenciador de Legendas e Arquivos MKV")
        print(f"{'='*72}")
        print(f"  📁 Diretório : {WORK_DIR}")
        print(f"  🔧 mkvmerge  : {MKVMERGE_PATH}")
        print(f"{'─'*72}")
        print("  [1] Analisar arquivo")
        print("  [2] Definir legenda PT-BR  ← padrão + remove as demais (arquivo individual)")
        print("  [3] Alterar legenda padrão, sem remover nada (arquivo individual)")
        print("  [4] Remover faixas específicas (arquivo individual)")
        print("  [5] Processar em lote  ← legenda padrão + remoção para todos os MKVs")
        print("  [6] Renomear arquivos em lote (limpar nomes)")
        print("  [0] Sair")
        print(f"{'─'*72}")

        choice = input("  Opção: ").strip()

        if   choice == "0": print("👋 Até logo!"); break
        elif choice == "1": action_analyze()
        elif choice == "2": action_setup_pt_br()
        elif choice == "3": action_change_subtitle()
        elif choice == "4": action_remove_tracks()
        elif choice == "5": action_batch_process()
        elif choice == "6": action_batch_rename()
        else: print("❌ Opção inválida.")


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        print("\n\n👋 Interrompido pelo usuário.")