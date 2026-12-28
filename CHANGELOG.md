# Jurnal de modificări

## Corecturi după proiectele de probă

- Variante: costul spune câte articole nu au preț, în loc să le socotească gratis.
- Când calculul nu se poate face (tronsoane în cerc, constante greșite), nu mai rămân în tabel cifrele vechi.
- „Rețeaua este în regulă” nu mai apare dacă sunt tronsoane cu viteza în afara limitelor.
- Etichetele tronsoanelor nu se mai suprapun în rețelele mari, nici pe planșa A3, unde nu mai taie conductele.
- Mesaje corectate la constante și la exportul profilului; rețelele mari încap în previzualizări.
- Proiecte de probă generate automat, câte unul pe caz (`app/demo.rs`).

## Interfața nouă (decembrie 2026)

**Interfață**
- Unsprezece pași scurți, grupați pe Date, Debite, Rețea și Predare. Fostul pas 8 e împărțit în Traseu și Dimensionare, iar fostul pas 9 în Rezultate și Documente.
- Fără bară laterală: numele proiectului din stânga sus deschide meniul (istoric, duplicare, import, limbă).
- Fiecare pas arată datele alături de un desen care se schimbă odată cu ele: creșterea populației, drumul apei, hidrantul, rezervorul pe deal.
- Traseu: desenul ocupă tot ecranul, cu uneltele deasupra lui; datele tronsonului ales apar în dreapta.
- Dimensionare: tabel scurt, cu diametrul ales direct din listă; „Toate coloanele” arată tabelul complet. Catalogul de conducte e desenat la scară.
- Rezultate: lista problemelor cu „Rezolvă”, care duce la pasul lor, și presiunea de-a lungul traseului cel mai dezavantajat.
- Documente: câte un card cu previzualizare pentru fiecare fișier și „Exportă tot dosarul”.
- Ecranul de start: proiectul la care s-a lucrat ultima dată, apoi celelalte, cu desenul rețelei și stadiul lor.
- Formulele se văd cu „Arată calculul”.

**Exporturi și iconiță**
- Imaginile și modelele 3D arată toată rețeaua, la cotele reale ale terenului (înainte erau capturi de ecran, iar conductele din STL stăteau sub teren).
- Iconița stă pe o plăcuță deschisă, ca pe macOS.

## 0.3.0

**Funcții noi**
- Proiecte: coș cu „Anulează” și recuperare 30 de zile, duplicare, căutare și sortare, proiecte recente în meniu.
- Copie de siguranță zilnică a tuturor proiectelor (ultimele 14) și recuperarea unui proiect din ea.
- Istoric: versiuni automate și cu nume, care se pot readuce.
- Desen colorat după viteză, presiune sau diametru, cu legendă.
- Debitul distribuit lipsă se completează cu un click; variantele salvate se pot redeschide.
- Exporturi: Excel (cu formule), EPANET (.inp), raport PDF, planșă A3 cu cartuș, profil longitudinal DXF pe orice traseu.
- Importuri: trasee din DXF, GeoJSON și Shapefile, orientate dinspre rezervor; rețele EPANET ca proiecte noi.
- Harta poate veni de la un serviciu de satelit ales de utilizator sau dintr-un fișier MBTiles, fără internet.
- Fișierele importate au limite de mărime. La fiecare push pe GitHub rulează testele și se publică un release.

**Calcul**
- Verificarea rețelei (pașii 8 și 9, memoriu): presiunea la fiecare nod, traseul cel mai dezavantajat și avertismente.
- Hidranții nu se mai adună toți: pe fiecare tronson se iau cel mult câte incendii simultane sunt alese. **Diametrele din proiectele existente cu mai mulți hidranți pot scădea.**
- Avertisment când debitul rețelei diferă cu peste 5% de Q_dim sau când sunt mai puțini hidranți decât incendii.
- Un tronson fără diametru disponibil nu mai trece drept tronson cu pierdere zero.
- Formula laminară se aplică până la Re = 2300 (înainte 4000).
- „Pierderi totale rețea” (suma tuturor ramurilor) a devenit pierderea pe traseul critic.

**Interfață**
- Bara de pași e mare și centrată, cu numele sub cercuri; arată ce e completat, de verificat sau gol. În ferestre înguste rămâne doar numele pasului curent.
- Ferestrele (ajutor, istoric, copii de siguranță, import) au aspectul paginilor și se închid cu Esc. Starea salvării e în bara laterală.
- Ecranul de start are aceeași bară laterală ca proiectele și arată stadiul fiecărui proiect. Clickul pe logo duce din nou la el.
- Paginile se rearanjează pe lățimea ferestrei: câmpurile trec pe mai puține coloane, fără derulare laterală.
- Paletă nouă, „grafit și oțel”: griuri neutre cu un accent stins, și pe desen, grafice și vederea 3D (inclusiv exporturile 3D).
- Rezumatul verificării stă lângă desen, iar roșul înseamnă doar problemă.
- Rezultatele sunt pe taburi: Sumar, Rețea, Deviz și variante, Export. Profilul longitudinal urmează traseul critic.
- Bara laterală din pasul Rețea are secțiuni pliabile.
- Denumiri întregi lângă simboluri, virgulă zecimală în română, mai puține zecimale (precizia completă e în formule).
- Proiectele fără consumatori arată „-” și îndrumare, nu cifre care par reale.
- Contur mai vizibil la câmpuri, text de minimum 12 px, etichete de grafic care nu se mai taie.

**Hartă și desen**
- La scări de 1:500 și mai mari, harta avea altă scară decât desenul (100 m pe desen = 157 m pe hartă la 1:500). **Verificați lungimile și cotele proiectelor desenate peste hartă la aceste scări.**
- Schimbarea scării cu harta ancorată redimensionează desenul: conductele rămân pe străzile lor, cu aceleași lungimi.
- „Din schemă” scoate din tabel hidranții și legăturile care au dispărut din desen; ce s-a ales manual rămâne.
- Avertismente când desenul s-a schimbat față de tabel și când un tronson nu e legat la rezervor. Lipirea capetelor e pornită implicit la proiectele noi.
- Vederea 3D, exporturile 3D, încadrarea și lungimea afișată urmează punctele de inflexiune.

**Date**
- Un proiect cu modificări care nu se pot salva nu se mai închide fără confirmare.
- Proiectele aplicației vechi se importă o singură dată (cele șterse nu mai reapar).
- Prețurile din deviz nu se mai pierd la schimbarea limbii sau a volumului rezervorului.
- Navigarea între pași nu mai schimbă data proiectului.
- Import topo: se acceptă „Nr X Y Z Cod”. Cotele de teren și dalele stricate se cer din nou după o eroare de internet.
- Câmpurile refuză valorile negative acolo unde nu au sens.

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
