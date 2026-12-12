"""Biblioteca de demonstração (fictícia) para os prints do README. Arquivos esparsos."""
import os, shutil, sys
root = sys.argv[1]
shutil.rmtree(root, ignore_errors=True)
V, H = "Videos", ".Arquivo"
GB = 1024 ** 3
ANIME, SERIE, FILME = int(0.35 * GB), int(1.2 * GB), int(4 * GB)

def add(area, path, n, size, prefix="Ep"):
    d = os.path.join(root, area, path)
    os.makedirs(d, exist_ok=True)
    for i in range(1, n + 1):
        with open(os.path.join(d, f"{prefix} {i:03d}.mkv"), "wb") as f:
            f.truncate(size)

def seasons(area, name, eps, size):
    for i, n in enumerate(eps, 1):
        add(area, f"{name}/Temporada {i:02d}", n, size)

# ── Animes ──
op = [("01 East Blue", 61, V), ("02 Alabasta", 74, V), ("03 Skypiea", 51, H), ("04 Water 7", 118, H),
      ("05 Thriller Bark", 45, H), ("06 Marineford", 105, H), ("07 Ilha dos Tritões", 58, H),
      ("08 Dressrosa", 172, H), ("09 Whole Cake", 117, H), ("10 Wano", 195, H), ("11 Egghead", 154, H)]
for arc, n, a in op: add(a, f"One Piece/{arc}", n, ANIME)
add(V, "Naruto Shippuden", 500, ANIME)
add(V, "Dragon Ball Z", 291, ANIME)
seasons(V, "Frieren", [28, 12], ANIME)
add(V, "Cowboy Bebop", 26, ANIME); add(H, "Cowboy Bebop/Filme", 1, FILME, "Filme")
add(V, "Fullmetal Alchemist Brotherhood", 64, ANIME)
add(H, "Hunter x Hunter (2011)", 148, ANIME)
add(V, "Death Note", 37, ANIME)
seasons(V, "Attack on Titan", [25, 12, 22, 30], ANIME)
add(H, "Pokémon", 1250, ANIME)
add(H, "Trigun [Remaster]", 26, ANIME)
add(V, "Vinland Saga (2019)/Temporada 01", 24, ANIME); add(H, "Vinland Saga (2019)/Temporada 02", 24, ANIME)
# ── Séries ──
seasons(V, "Breaking Bad", [7, 13, 13, 13, 16], SERIE)
seasons(V, "Better Call Saul", [10, 10, 10, 10, 10, 13], SERIE)
add(V, "The Office (US)", 201, SERIE)
seasons(V, "Friends", [24, 24, 25, 24, 24, 25, 24, 24, 24, 18], SERIE)
seasons(V, "Dark", [10, 8, 8], SERIE)
seasons(V, "Stranger Things", [8, 9, 8, 9, 8], SERIE)
seasons(H, "Game of Thrones", [10, 10, 10, 10, 10, 10, 6], SERIE)  # 66
add(H, "Game of Thrones/Extras", 7, SERIE, "Extra")
add(V, "Chernobyl", 5, SERIE)
seasons(V, "Succession", [10, 10, 9, 10], SERIE)
add(V, "Doctor Who", 870, SERIE)
add(V, "Os Simpsons", 760, SERIE)
add(V, "Chaves", 290, SERIE)
add(V, "Grey's Anatomy", 440, SERIE)
add(H, "Law & Order", 456, SERIE)
# ── Filmes ──
add(V, "Filmes/Studio Ghibli", 22, FILME, "Filme")
add(V, "Filmes/Clássicos", 40, FILME, "Filme"); add(H, "Filmes/Clássicos", 45, FILME, "Filme")
add(H, "Filmes/Ação", 60, FILME, "Filme")
add(V, "Filmes/Animação", 70, FILME, "Filme")
add(V, "Filmes/Ficção Científica", 48, FILME, "Filme")
add(H, "Filmes/Terror", 35, FILME, "Filme")
add(V, "Filmes/Nacionais", 54, FILME, "Filme")
add(V, "Filmes", 12, FILME, "Avulso")
add(V, "O Senhor dos Anéis", 6, FILME, "Filme")
add(V, "Star Wars", 11, FILME, "Filme")
add(V, "Harry Potter", 8, FILME, "Filme")
add(H, "Matrix", 4, FILME, "Filme")

cnt = {a: sum(len(fs) for _, _, fs in os.walk(os.path.join(root, a))) for a in (V, H)}
print(cnt, "total", sum(cnt.values()), f"{cnt[V] / 5600:.0%} do limite")
