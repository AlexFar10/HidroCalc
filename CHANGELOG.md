# Jurnal de modificări

## Nelansat

**Calcul**
- Verificarea rețelei (pașii 8 și 9, memoriu): presiunea la fiecare nod, traseul cel mai dezavantajat și avertismente.
- Hidranții nu se mai adună toți: pe fiecare tronson se iau cel mult câte incendii simultane sunt alese. **Diametrele din proiectele existente cu mai mulți hidranți pot scădea.**
- Avertisment când debitul rețelei diferă cu peste 5% de Q_dim sau când sunt mai puțini hidranți decât incendii.
- Un tronson fără diametru disponibil nu mai trece drept tronson cu pierdere zero.
- Formula laminară se aplică până la Re = 2300 (înainte 4000).
- „Pierderi totale rețea” (suma tuturor ramurilor) a devenit pierderea pe traseul critic.

## 0.2.0

**Desen 2D**
- Harta e mereu disponibilă în bara laterală; butonul de confirmare se numește „Inserează harta aici”.
- Shift sau Ctrl apăsat: harta stă pe loc, iar tragerea selectează elemente (dreptunghi); click comută selecția.
- Click dreapta: meniu cu Copiază, Taie, Lipește, Duplică, Mută, Aliniază/Distribuie, Rotește 90°, Oglindește, Grupează, Selectează tot, Șterge.
- Scurtături: Ctrl+C/X/V, Ctrl+Shift+Z (refă), Ctrl+G / Ctrl+Shift+G (grupează / desparte).
- Polilinie (P): un singur tronson cu puncte de inflexiune; dublu-click pe tronson adaugă/scoate un punct, punctele se trag cu mouse-ul. Lungimea, exportul DXF și calculele folosesc traseul real.
- Riglă (M): măsoară distanțe pe desen.
- Componentele se pot trage din paletă direct pe desen.
- Tronsoanele cu viteza în afara 0,5–2,5 m/s apar în roșu.
- Mesaj când harta nu se poate încărca (fără internet).
- Bara 2D/3D rămâne vizibilă la derulare; indicator „Salvat / Se salvează” în bara de sus.

**Rezultate (pasul 9)**
- Profil longitudinal, deviz estimativ cu prețuri unitare și comparare de variante.

**Intern**
- `canvas.rs` împărțit în module (`draw`, `edit`, `geometry`, `tests`).
