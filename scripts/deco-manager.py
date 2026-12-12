#!/usr/bin/env python3
"""
Deco DLNA Manager (versão de PC)

Gerencia quais séries ficam visíveis pro servidor DLNA do Deco,
movendo pastas entre Videos/ (ativo) e .Arquivo/ (oculto), com o HD do
Deco montado via SMB em /mnt/deco. Também renomeia pastas com caracteres
que travam o DLNA (e desfaz).

É o script que deu origem ao app Android deste repositório; os dois usam o
mesmo mapa de renomeações e podem ser usados alternadamente.

Configuração: o mesmo .env do app (raiz do repositório) ou variáveis de
ambiente: DECO_HOST, DECO_SHARE e DECO_MAX_VIDEOS.
"""

import os
import sys
import subprocess
import json
import re


def load_env():
    """Lê o .env da raiz do repositório; variáveis de ambiente têm prioridade."""
    env = {}
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".env")
    try:
        with open(path) as f:
            for line in f:
                line = line.strip()
                if line and not line.startswith("#") and "=" in line:
                    k, v = line.split("=", 1)
                    env[k.strip()] = v.strip().strip('"').strip("'")
    except OSError:
        pass
    env.update({k: v for k, v in os.environ.items() if k.startswith("DECO_")})
    return env


ENV = load_env()
DECO_HOST = ENV.get("DECO_HOST", "")
DECO_SHARE = ENV.get("DECO_SHARE", "")

# Fixo: o mapa de renomeações guarda caminhos absolutos com este prefixo,
# e o app Android espera exatamente /mnt/deco.
MOUNT_POINT = "/mnt/deco"
SMB_SHARE = f"//{DECO_HOST or '<DECO_HOST>'}/{DECO_SHARE or '<DECO_SHARE>'}"
VIDEOS_DIR = os.path.join(MOUNT_POINT, "Videos")
ARCHIVE_DIR = os.path.join(MOUNT_POINT, ".Arquivo")
RENAME_MAP_FILE = os.path.join(MOUNT_POINT, ".deco-manager-renames.json")
VIDEO_EXTS = {".mkv", ".avi", ".mp4", ".ts", ".wmv", ".flv", ".mov", ".m4v", ".mpg", ".mpeg", ".vob"}
MAX_VIDEOS = int(ENV.get("DECO_MAX_VIDEOS") or 5600)

# Characters that may crash the DLNA scanner in folder names
PROBLEM_CHARS = re.compile(r'[()[\]{}!@#$%^&+=]')

RESET = "\033[0m"
GREEN = "\033[92m"
YELLOW = "\033[93m"
RED = "\033[91m"
BOLD = "\033[1m"
DIM = "\033[2m"
CYAN = "\033[96m"


# ── Helpers ──────────────────────────────────────────────────────

def count_videos(path):
    total = 0
    try:
        for root, _, files in os.walk(path):
            for f in files:
                if os.path.splitext(f)[1].lower() in VIDEO_EXTS:
                    total += 1
    except OSError:
        pass
    return total


def get_file_size_mb(filepath):
    try:
        return os.path.getsize(filepath) / (1024 * 1024)
    except OSError:
        return 0


def safe_move(src, dest):
    try:
        os.rename(src, dest)
        return True
    except OSError:
        result = subprocess.run(["mv", src, dest], capture_output=True, text=True)
        return result.returncode == 0


def remove_empty_dirs(base_dir, keep_root=False):
    """Apaga as pastas vazias de base_dir, de baixo pra cima (base_dir também, salvo keep_root).

    Confere o conteúdo na hora: a lista do os.walk é lida antes de as filhas serem
    apagadas, então uma pasta-pai que ficou vazia escaparia. Arquivos ocultos que
    sobram (ex.: .DS_Store) não contam."""
    if not os.path.isdir(base_dir):
        return 0
    removed = 0
    for root, _, _ in os.walk(base_dir, topdown=False):
        if keep_root and root == base_dir:
            continue
        try:
            entries = os.listdir(root)
        except OSError:
            continue
        if any(not e.startswith('.') or os.path.isdir(os.path.join(root, e)) for e in entries):
            continue
        try:
            for e in entries:
                os.remove(os.path.join(root, e))
            os.rmdir(root)
            removed += 1
        except OSError:
            pass
    return removed


def prune_empty_dirs(base_dir):
    """Remove empty directories under base_dir (but not base_dir itself)."""
    return remove_empty_dirs(base_dir, keep_root=True)


def move_series(series_item, activate):
    src = series_item["path"]
    dest_dir = VIDEOS_DIR if activate else ARCHIVE_DIR
    os.makedirs(dest_dir, exist_ok=True)
    dest = os.path.join(dest_dir, series_item["name"])
    if not os.path.exists(dest):
        return safe_move(src, dest)
    # Merge: move individual files
    ok = 0
    for root, _, files in os.walk(src):
        for f in files:
            src_file = os.path.join(root, f)
            rel = os.path.relpath(src_file, src)
            dest_file = os.path.join(dest, rel)
            if os.path.exists(dest_file):
                continue
            os.makedirs(os.path.dirname(dest_file), exist_ok=True)
            if safe_move(src_file, dest_file):
                ok += 1
    remove_empty_dirs(src)
    return ok > 0 or not os.path.exists(src)


def confirm(msg="Confirma? (s/n)"):
    try:
        return input(f"  {msg} ").strip().lower() == "s"
    except (KeyboardInterrupt, EOFError):
        print()
        return False


# ── Rename Map ───────────────────────────────────────────────────

def load_rename_map():
    if os.path.exists(RENAME_MAP_FILE):
        try:
            with open(RENAME_MAP_FILE, "r") as f:
                return json.load(f)
        except (json.JSONDecodeError, OSError):
            pass
    return {}


def save_rename_map(rmap):
    try:
        with open(RENAME_MAP_FILE, "w") as f:
            json.dump(rmap, f, indent=2, ensure_ascii=False)
    except OSError as e:
        print(f"  {RED}Erro ao salvar mapa de renames: {e}{RESET}")


def count_renames():
    return len(load_rename_map())


def clean_folder_name(name):
    """Remove special characters from folder name."""
    cleaned = PROBLEM_CHARS.sub('', name)
    cleaned = re.sub(r'\s+', ' ', cleaned).strip()
    # Remove trailing/leading dots and spaces
    cleaned = cleaned.strip('. ')
    return cleaned if cleaned else name


def find_problem_folders(*search_dirs):
    """Find all folders with problematic characters recursively."""
    problems = []
    for search_dir in search_dirs:
        if not os.path.exists(search_dir):
            continue
        for root, dirs, _ in os.walk(search_dir, topdown=True):
            for d in dirs:
                if d.startswith('.'):
                    continue
                if PROBLEM_CHARS.search(d):
                    full_path = os.path.join(root, d)
                    problems.append(full_path)
    return problems


def fix_names():
    """Rename folders with problematic characters, saving a map for undo."""
    rmap = load_rename_map()

    print(f"\n  Buscando pastas com caracteres problemáticos...")
    problems = find_problem_folders(VIDEOS_DIR, ARCHIVE_DIR)

    if not problems:
        print(f"  {GREEN}✔ Nenhuma pasta problemática encontrada.{RESET}")
        return 0

    # Build rename plan (deepest first to avoid parent renames breaking children)
    problems.sort(key=lambda p: p.count(os.sep), reverse=True)

    plan = []
    for full_path in problems:
        parent = os.path.dirname(full_path)
        old_name = os.path.basename(full_path)
        new_name = clean_folder_name(old_name)
        if new_name != old_name:
            new_path = os.path.join(parent, new_name)
            if not os.path.exists(new_path):
                plan.append((full_path, new_path, old_name, new_name))

    if not plan:
        print(f"  {GREEN}✔ Nenhuma renomeação necessária.{RESET}")
        return 0

    print(f"\n  {BOLD}{len(plan)} pasta(s) para renomear:{RESET}")
    for old, new, old_name, new_name in plan:
        short_old = old.replace(MOUNT_POINT + "/", "")
        print(f"    {DIM}{old_name}{RESET} → {GREEN}{new_name}{RESET}")
        print(f"      {DIM}{short_old}{RESET}")

    if not confirm("\n  Renomear?"):
        print("  Cancelado.")
        return 0

    ok = 0
    for old_path, new_path, old_name, new_name in plan:
        print(f"  📝 {old_name} → {new_name}...", end=" ", flush=True)
        if safe_move(old_path, new_path):
            # Store in map: new_path -> old_path (for undo)
            rmap[new_path] = old_path
            print("ok")
            ok += 1
        else:
            print("falhou")

    if ok > 0:
        save_rename_map(rmap)
        print(f"\n  {GREEN}✔ {ok} pasta(s) renomeada(s).{RESET}")
        print(f"  {DIM}Mapa salvo em .deco-manager-renames.json{RESET}")
    return ok


def restore_names(rmap, indent="  "):
    """Desfaz renomeações das mais rasas pras mais fundas, checando a existência na hora:
    restaurar a pasta-pai é o que faz o caminho registrado da filha voltar a existir."""
    ok = 0
    remaining = dict(rmap)
    for new_path, old_path in sorted(rmap.items(), key=lambda x: x[0].count(os.sep)):
        old_name = os.path.basename(old_path)
        new_name = os.path.basename(new_path)
        if not os.path.exists(new_path):
            continue  # some de vez: fica no mapa e aparece como ✘ no info
        print(f"{indent}📝 {new_name} → {old_name}...", end=" ", flush=True)
        if os.path.exists(old_path):
            print("falhou (já existe uma pasta com o nome original)")
        elif safe_move(new_path, old_path):
            del remaining[new_path]
            print("ok")
            ok += 1
        else:
            print("falhou")
    save_rename_map(remaining)
    return ok


def unfix_names():
    """Restore all renamed folders to original names."""
    rmap = load_rename_map()

    if not rmap:
        print(f"  Nenhuma renomeação registrada.")
        return 0

    # Se nenhum caminho existe, o mapa está velho. (Não dá pra filtrar uma a uma aqui:
    # a filha de uma pasta renomeada só "aparece" depois que a pai é restaurada.)
    if not any(os.path.exists(new) for new in rmap):
        print(f"  {DIM}{len(rmap)} renomeação(ões) no mapa, mas os caminhos não existem mais.{RESET}")
        if confirm("Limpar mapa?"):
            save_rename_map({})
            print(f"  {GREEN}✔ Mapa limpo.{RESET}")
        return 0

    print(f"\n  {BOLD}{len(rmap)} renomeação(ões) para desfazer:{RESET}")
    # Shallowest first (reverse of fix order)
    sorted_renames = sorted(rmap.items(), key=lambda x: x[0].count(os.sep))
    for new_path, old_path in sorted_renames:
        new_name = os.path.basename(new_path)
        old_name = os.path.basename(old_path)
        print(f"    {new_name} → {GREEN}{old_name}{RESET}")

    if not confirm("\n  Restaurar nomes originais?"):
        print("  Cancelado.")
        return 0

    ok = restore_names(rmap)
    if ok > 0:
        print(f"\n  {GREEN}✔ {ok} nome(s) restaurado(s).{RESET}")
    return ok


# ── Reset All ────────────────────────────────────────────────────

def reset_all():
    """Restore everything to original state."""
    print(f"\n  {BOLD}Reset completo:{RESET}")
    print(f"    1. Desfazer renomeações de pastas")
    print(f"    2. Mover tudo de .Arquivo/ de volta pra Videos/")

    renames = count_renames()
    print(f"\n  Renomeações: {renames}")

    if not confirm("\n  Executar reset completo?"):
        print("  Cancelado.")
        return

    # 1. Unfix renames
    if renames > 0:
        print(f"\n  {BOLD}[1/2] Restaurando nomes...{RESET}")
        ok = restore_names(load_rename_map(), indent="    ")
        print(f"    {GREEN}✔ {ok} nome(s) restaurado(s){RESET}")
    else:
        print(f"\n  {BOLD}[1/2]{RESET} {DIM}Sem renomeações{RESET}")

    # 2. Move/merge all from .Arquivo to Videos
    if os.path.exists(ARCHIVE_DIR):
        print(f"\n  {BOLD}[2/2] Movendo .Arquivo/ → Videos/...{RESET}")
        ok_series = 0
        ok_files = 0
        try:
            entries = sorted(os.listdir(ARCHIVE_DIR))
        except OSError:
            entries = []
        for name in entries:
            src = os.path.join(ARCHIVE_DIR, name)
            if not os.path.isdir(src):
                # Vídeo solto na raiz de .Arquivo/
                dest = os.path.join(VIDEOS_DIR, name)
                if (os.path.splitext(name)[1].lower() in VIDEO_EXTS and not os.path.exists(dest)
                        and safe_move(src, dest)):
                    ok_files += 1
                continue
            dest = os.path.join(VIDEOS_DIR, name)
            if not os.path.exists(dest):
                # Simple move
                print(f"    📂 {name}...", end=" ", flush=True)
                if safe_move(src, dest):
                    print("ok")
                    ok_series += 1
                else:
                    print("falhou")
            else:
                # Merge: move individual files
                print(f"    📂 {name} (mesclando)...", end=" ", flush=True)
                merged = 0
                for root, _, files in os.walk(src):
                    for f in files:
                        src_file = os.path.join(root, f)
                        rel = os.path.relpath(src_file, src)
                        dest_file = os.path.join(dest, rel)
                        if os.path.exists(dest_file):
                            continue
                        os.makedirs(os.path.dirname(dest_file), exist_ok=True)
                        if safe_move(src_file, dest_file):
                            merged += 1
                            ok_files += 1
                remove_empty_dirs(src)
                print(f"{merged} arquivo(s)")
                if merged > 0:
                    ok_series += 1
        print(f"    {GREEN}✔ {ok_series} série(s), {ok_files} arquivo(s) mesclado(s){RESET}")
    else:
        print(f"\n  {BOLD}[2/2]{RESET} {DIM}Nada em .Arquivo/{RESET}")

    print(f"\n  {GREEN}{BOLD}✔ Reset completo!{RESET}")


# ── Scan & Display ───────────────────────────────────────────────

def scan_series():
    # Clean up empty leftover directories before scanning
    prune_empty_dirs(VIDEOS_DIR)
    prune_empty_dirs(ARCHIVE_DIR)

    series = []
    for location, active in [(VIDEOS_DIR, True), (ARCHIVE_DIR, False)]:
        if not os.path.exists(location):
            continue
        try:
            entries = sorted(os.listdir(location))
        except OSError:
            continue
        for name in entries:
            full_path = os.path.join(location, name)
            if os.path.isdir(full_path):
                count = count_videos(full_path)
                if count > 0:
                    series.append(
                        {"name": name, "count": count, "active": active, "path": full_path}
                    )
    series.sort(key=lambda s: (not s["active"], s["name"].lower()))
    return series


def display(series):
    active_total = sum(s["count"] for s in series if s["active"])
    all_total = sum(s["count"] for s in series)
    renames = count_renames()

    print(f"\n{BOLD}{'═' * 65}")
    print(f"  Deco DLNA Manager")
    print(f"{'═' * 65}{RESET}")

    pct = min(active_total / MAX_VIDEOS, 1.0) if MAX_VIDEOS else 0
    bar_len = 40
    filled = int(bar_len * pct)
    bar = "█" * filled + "░" * (bar_len - filled)
    color = GREEN if pct < 0.8 else YELLOW if pct < 1.0 else RED
    print(f"  Ativos: {color}{BOLD}{active_total}{RESET}/{MAX_VIDEOS}  Total no HD: {all_total}")
    print(f"  [{color}{bar}{RESET}]")
    status_parts = []
    if renames > 0:
        status_parts.append(f"📝 {renames} renomeação(ões)")
    if status_parts:
        print(f"  {CYAN}{' | '.join(status_parts)}{RESET}")
    print()

    print(f"  {BOLD}{'#':>3}  {'':2} {'Série':<35} {'Eps':>6}{RESET}")
    print(f"  {'─' * 3}  {'──'}  {'─' * 35} {'─' * 6}")

    for i, s in enumerate(series, 1):
        if s["active"]:
            status = f"{GREEN}✔{RESET}"
            name_fmt = s["name"][:35]
        else:
            status = f"{DIM}✘{RESET}"
            name_fmt = f"{DIM}{s['name'][:35]}{RESET}"
        print(f"  {i:>3}  {status}  {name_fmt:<35} {s['count']:>5}")

    print()
    print(f"  {BOLD}Comandos:{RESET}")
    print(f"    a 5 12 18   → ativar séries")
    print(f"    d 1 2 3     → desativar séries")
    print(f"    da          → desativar todas")
    print(f"    ls 8        → gerenciar subpastas de uma série")
    print(f"    fix         → renomear pastas problemáticas")
    print(f"    unfix       → desfazer renomeações")
    print(f"    reset       → restaurar tudo ao estado original")
    print(f"    info        → ver estado de Videos/ e .Arquivo/")
    print(f"    r           → reescanear")
    print(f"    q           → sair")
    print()


def show_info():
    """Show detailed state of Videos/ and .Arquivo/."""
    print(f"\n{BOLD}{'═' * 65}")
    print(f"  Estado atual das pastas")
    print(f"{'═' * 65}{RESET}")

    for label, path in [("Videos/", VIDEOS_DIR), (".Arquivo/", ARCHIVE_DIR)]:
        if not os.path.exists(path):
            print(f"\n  {BOLD}{label}{RESET} {DIM}(não existe){RESET}")
            continue

        total_files = 0
        total_size = 0
        folders = {}
        for root, _, files in os.walk(path):
            for f in files:
                if os.path.splitext(f)[1].lower() in VIDEO_EXTS:
                    total_files += 1
                    fp = os.path.join(root, f)
                    total_size += get_file_size_mb(fp)
                    # Get top-level subfolder
                    rel = os.path.relpath(root, path)
                    top = rel.split(os.sep)[0]
                    if top == ".":
                        top = "(arquivos soltos)"
                    folders[top] = folders.get(top, 0) + 1

        if total_files == 0:
            print(f"\n  {BOLD}{label}{RESET} {DIM}(vazio){RESET}")
            continue

        print(f"\n  {BOLD}{label}{RESET} — {total_files} vídeo(s), {total_size:.0f} MB")
        for folder, cnt in sorted(folders.items()):
            print(f"    {DIM}{folder}: {cnt} arquivo(s){RESET}")

    rmap = load_rename_map()
    if rmap:
        print(f"\n  {BOLD}Renomeações ativas:{RESET}")
        for new_path, old_path in rmap.items():
            exists = "✔" if os.path.exists(new_path) else "✘"
            print(f"    {exists} {os.path.basename(old_path)} → {os.path.basename(new_path)}")

    print()


# ── Directory Browser (recursivo) ────────────────────────────────

def scan_dir_level(rel_path):
    """Lista o conteúdo de um nível, mesclando Videos/ e .Arquivo/.

    Retorna itens: {name, active (ct em Videos), inactive (ct em .Arquivo),
    is_loose (arquivos soltos neste nível)}.
    """
    entries = {}
    loose = {"active": 0, "inactive": 0}

    for base_dir, key in [(VIDEOS_DIR, "active"), (ARCHIVE_DIR, "inactive")]:
        full = os.path.join(base_dir, rel_path)
        if not os.path.exists(full):
            continue
        try:
            names = sorted(os.listdir(full))
        except OSError:
            continue
        for name in names:
            p = os.path.join(full, name)
            if name.startswith('.'):
                continue
            if os.path.isdir(p):
                cnt = count_videos(p)
                if cnt > 0:
                    e = entries.setdefault(name, {"active": 0, "inactive": 0})
                    e[key] += cnt
            elif os.path.isfile(p) and os.path.splitext(name)[1].lower() in VIDEO_EXTS:
                loose[key] += 1

    items = []
    for name, counts in entries.items():
        items.append({
            "name": name, "active": counts["active"], "inactive": counts["inactive"],
            "is_loose": False,
        })
    items.sort(key=lambda s: s["name"].lower())

    if loose["active"] > 0 or loose["inactive"] > 0:
        items.append({
            "name": "(arquivos soltos)", "active": loose["active"],
            "inactive": loose["inactive"], "is_loose": True,
        })
    return items


def display_dir_level(rel_path, items):
    active_total = sum(s["active"] for s in items)
    all_total = sum(s["active"] + s["inactive"] for s in items)

    print(f"\n{BOLD}{'═' * 65}")
    print(f"  /{rel_path}")
    print(f"{'═' * 65}{RESET}")
    print(f"  Ativos: {BOLD}{active_total}{RESET}/{all_total}")
    print()

    print(f"  {BOLD}{'#':>3}  {'':2} {'Pasta':<42} {'Ativos':>10}{RESET}")
    print(f"  {'─' * 3}  {'──'}  {'─' * 42} {'─' * 10}")

    for i, s in enumerate(items, 1):
        total = s["active"] + s["inactive"]
        if s["inactive"] == 0:
            status = f"{GREEN}✔{RESET}"
            name_fmt = s["name"][:42]
        elif s["active"] == 0:
            status = f"{DIM}✘{RESET}"
            name_fmt = f"{DIM}{s['name'][:42]}{RESET}"
        else:
            status = f"{YELLOW}◐{RESET}"
            name_fmt = f"{YELLOW}{s['name'][:42]}{RESET}"
        print(f"  {i:>3}  {status}  {name_fmt:<42} {s['active']:>4}/{total}")

    print()
    print(f"  {BOLD}Comandos:{RESET}")
    print(f"    a 1 2 3     → ativar pastas")
    print(f"    d 1 2 3     → desativar pastas")
    print(f"    da          → desativar todas deste nível")
    print(f"    ls 3        → entrar na pasta 3")
    print(f"    ..          → subir um nível / voltar")
    print(f"    r           → reescanear nível")
    print(f"    q           → sair do programa")
    print()


def _merge_move_tree(src_root, dest_root):
    """Move todos os arquivos de src_root pra dest_root preservando estrutura."""
    moved = 0
    if not os.path.exists(src_root):
        return moved
    for root, _, files in os.walk(src_root):
        for f in files:
            src_file = os.path.join(root, f)
            rel = os.path.relpath(src_file, src_root)
            dest_file = os.path.join(dest_root, rel)
            if os.path.exists(dest_file):
                continue
            os.makedirs(os.path.dirname(dest_file), exist_ok=True)
            if safe_move(src_file, dest_file):
                moved += 1
    remove_empty_dirs(src_root)
    return moved


def move_dir_item(rel_path, item, activate):
    """Move uma pasta (ou os arquivos soltos) entre Videos/ e .Arquivo/."""
    if activate:
        src_base, dest_base = ARCHIVE_DIR, VIDEOS_DIR
    else:
        src_base, dest_base = VIDEOS_DIR, ARCHIVE_DIR

    if item["is_loose"]:
        src_dir = os.path.join(src_base, rel_path)
        dest_dir = os.path.join(dest_base, rel_path)
        if not os.path.exists(src_dir):
            return False
        os.makedirs(dest_dir, exist_ok=True)
        moved = 0
        try:
            names = sorted(os.listdir(src_dir))
        except OSError:
            return False
        for name in names:
            p = os.path.join(src_dir, name)
            if os.path.isfile(p) and os.path.splitext(name)[1].lower() in VIDEO_EXTS:
                dest = os.path.join(dest_dir, name)
                if not os.path.exists(dest) and safe_move(p, dest):
                    moved += 1
        return moved > 0

    item_rel = os.path.join(rel_path, item["name"])
    src = os.path.join(src_base, item_rel)
    dest = os.path.join(dest_base, item_rel)

    if not os.path.exists(src):
        return False
    if not os.path.exists(dest):
        os.makedirs(os.path.dirname(dest), exist_ok=True)
        return safe_move(src, dest)
    moved = _merge_move_tree(src, dest)
    return moved > 0 or not os.path.exists(src)


def browse_loop(start_rel):
    """Navegador recursivo de pastas com ativação em qualquer nível."""
    stack = [start_rel]

    while stack:
        rel_path = stack[-1]
        items = scan_dir_level(rel_path)

        if not items:
            print(f"  {DIM}Pasta vazia.{RESET}")
            stack.pop()
            continue

        display_dir_level(rel_path, items)

        redisplay = False
        while not redisplay:
            try:
                raw = input(f"  {BOLD}/{rel_path}>{RESET} ").strip()
            except (KeyboardInterrupt, EOFError):
                print()
                return

            if not raw:
                continue

            if raw in ("..", "back", "voltar"):
                stack.pop()
                redisplay = True
                continue

            parts = raw.split()
            cmd = parts[0].lower()

            if cmd == "q":
                sys.exit(0)

            if cmd == "r":
                redisplay = True
                continue

            if cmd == "ls":
                if len(parts) < 2:
                    print(f"  Informe o número. Ex: ls 3")
                    continue
                try:
                    idx = int(parts[1])
                except ValueError:
                    print(f"  Use um número. Ex: ls 3")
                    continue
                if idx < 1 or idx > len(items):
                    print(f"  Índice fora do range.")
                    continue
                target = items[idx - 1]
                if target["is_loose"]:
                    print(f"  Arquivos soltos não são uma pasta.")
                    continue
                stack.append(os.path.join(rel_path, target["name"]))
                redisplay = True
                continue

            if cmd == "da":
                to_move = [s for s in items if s["active"] > 0]
                if not to_move:
                    print("  Nada ativo neste nível.")
                    continue
                total = sum(s["active"] for s in to_move)
                print(f"\n  Desativar {BOLD}tudo deste nível{RESET} ({total} vídeos)")
                if not confirm():
                    print("  Cancelado.")
                    continue
                for s in to_move:
                    print(f"  📦 {s['name']}...", end=" ", flush=True)
                    print("ok" if move_dir_item(rel_path, s, False) else "falhou")
                print(f"\n  {BOLD}→ Para ver na TV, saia e entre de novo no app de mídia.{RESET}")
                redisplay = True
                continue

            if cmd not in ("a", "d"):
                print(f"  Use a/d/da/ls/r/.. ")
                continue

            try:
                indices = [int(x) for x in parts[1:]]
            except ValueError:
                print(f"  Use números. Ex: {cmd} 1 2")
                continue

            if not indices:
                print(f"  Informe os números. Ex: {cmd} 1 2")
                continue

            invalid = [i for i in indices if i < 1 or i > len(items)]
            if invalid:
                print(f"  Índices fora do range: {invalid}")
                continue

            selected = [items[i - 1] for i in indices]
            activate = cmd == "a"
            action_word = "Ativar" if activate else "Desativar"

            if activate:
                to_move = [s for s in selected if s["inactive"] > 0]
            else:
                to_move = [s for s in selected if s["active"] > 0]

            if not to_move:
                print(f"  Já {'ativo(s)' if activate else 'desativado(s)'}.")
                continue

            names = ", ".join(s["name"] for s in to_move)
            print(f"\n  {action_word}: {BOLD}{names}{RESET}")

            if not confirm():
                print("  Cancelado.")
                continue

            for s in to_move:
                print(f"  {'📂' if activate else '📦'} {s['name']}...", end=" ", flush=True)
                print("ok" if move_dir_item(rel_path, s, activate) else "falhou")

            print(f"\n  {BOLD}→ Para ver na TV, saia e entre de novo no app de mídia.{RESET}")
            redisplay = True


# ── Main Loop ────────────────────────────────────────────────────

def main():
    if not os.path.exists(VIDEOS_DIR) and not os.path.exists(ARCHIVE_DIR):
        print(f"\n  {RED}Erro:{RESET} {MOUNT_POINT} não parece estar montado.")
        if not DECO_HOST or not DECO_SHARE:
            print(f"  {YELLOW}Preencha DECO_HOST e DECO_SHARE no .env (veja .env.example).{RESET}")
        print(f"  Monte o share primeiro:\n")
        print(f"    sudo mkdir -p {MOUNT_POINT}")
        print(
            f"    sudo mount -t cifs {SMB_SHARE} {MOUNT_POINT}"
            f" -o guest,uid={os.getuid()},gid={os.getgid()}"
        )
        print(f"\n  {DIM}Se der mount error(2), o nome do share mudou. Confira com:{RESET}")
        print(f"    smbclient -L //{DECO_HOST or '<DECO_HOST>'} -N")
        sys.exit(1)
    os.makedirs(VIDEOS_DIR, exist_ok=True)

    print(f"\n  Escaneando vídeos... {DIM}(pode levar um momento via SMB){RESET}")
    series = scan_series()
    display(series)

    while True:
        try:
            raw = input(f"  {BOLD}>{RESET} ").strip()
        except (KeyboardInterrupt, EOFError):
            print()
            break

        if not raw:
            continue

        parts = raw.split()
        cmd = parts[0].lower()

        if cmd == "q":
            break

        if cmd == "r":
            print(f"  Reescaneando...")
            series = scan_series()
            display(series)
            continue

        if cmd == "ls":
            if len(parts) < 2:
                print(f"  Informe o número da série. Ex: ls 8")
                continue
            try:
                idx = int(parts[1])
            except ValueError:
                print(f"  Use um número. Ex: ls 8")
                continue
            if idx < 1 or idx > len(series):
                print(f"  Índice fora do range.")
                continue
            s = series[idx - 1]
            browse_loop(s["name"])
            series = scan_series()
            display(series)
            continue

        if cmd == "fix":
            fix_names()
            series = scan_series()
            display(series)
            continue

        if cmd == "unfix":
            unfix_names()
            series = scan_series()
            display(series)
            continue

        if cmd == "reset":
            reset_all()
            series = scan_series()
            display(series)
            continue

        if cmd == "info":
            show_info()
            continue

        if cmd == "da":
            to_move = [s for s in series if s["active"]]
            if not to_move:
                print("  Nenhuma série ativa.")
                continue
            total = sum(s["count"] for s in to_move)
            print(f"\n  Desativar {BOLD}todas as {len(to_move)} séries{RESET} ({total} vídeos)")
            if not confirm():
                print("  Cancelado.")
                continue
            ok_count = 0
            for s in to_move:
                print(f"  📦 {s['name']}...", end=" ", flush=True)
                if move_series(s, False):
                    print("ok")
                    ok_count += 1
                else:
                    print("falhou")
            if ok_count > 0:
                print(f"\n  {GREEN}✔ {ok_count} série(s) movida(s).{RESET}")
            series = scan_series()
            display(series)
            continue

        if cmd not in ("a", "d"):
            print(f"  Comando inválido.")
            continue

        try:
            indices = [int(x) for x in parts[1:]]
        except ValueError:
            print(f"  Use números. Ex: {cmd} 5 12")
            continue

        if not indices:
            print(f"  Informe os números. Ex: {cmd} 5 12")
            continue

        invalid = [i for i in indices if i < 1 or i > len(series)]
        if invalid:
            print(f"  Índices fora do range: {invalid}")
            continue

        selected = [series[i - 1] for i in indices]
        activate = cmd == "a"
        action_word = "Ativar" if activate else "Desativar"

        to_move = [s for s in selected if s["active"] != activate]
        if not to_move:
            already = "ativa(s)" if activate else "desativada(s)"
            print(f"  Série(s) já {already}.")
            continue

        active_total = sum(s["count"] for s in series if s["active"])
        delta = sum(s["count"] for s in to_move)
        new_total = active_total + delta if activate else active_total - delta

        names = ", ".join(s["name"] for s in to_move)
        print(f"\n  {action_word}: {BOLD}{names}{RESET}")
        print(f"  Vídeos após mudança: {new_total}/{MAX_VIDEOS}")

        if activate and new_total > MAX_VIDEOS:
            excesso = new_total - MAX_VIDEOS
            print(f"  {YELLOW}⚠  Excede o limite em {excesso} vídeos!{RESET}")

        if not confirm():
            print("  Cancelado.")
            continue

        ok_count = 0
        for s in to_move:
            print(f"  {'📂' if activate else '📦'} {s['name']}...", end=" ", flush=True)
            if move_series(s, activate):
                print("ok")
                ok_count += 1
            else:
                print("falhou")

        if ok_count > 0:
            print(f"\n  {GREEN}✔ {ok_count} série(s) movida(s).{RESET}")
            print(f"  {BOLD}→ Para ver na TV, saia e entre de novo no app de mídia.{RESET}")

        series = scan_series()
        display(series)


if __name__ == "__main__":
    main()