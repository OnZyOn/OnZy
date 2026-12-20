# OnZy

Verze 0.2, oddělená od ostatních: vlastní data i sestavení. Verze 0.1 je uložená v `~/Documents/OnZy-0.1`.

Aplikace pro macOS, která rozdělí úkol mezi modely Claude a ChatGPT a nechá nejlepší z nich výsledek zkontrolovat. Přidat jde i bezplatné AI.
Používá předplatné přes oficiální nástroje `claude` a `codex`. API klíče nepoužívá a před spuštěním nástrojů je odstraňuje z prostředí.

## Spuštění

    ./scripts/build-app.sh && open "$HOME/Library/Caches/onzy-build-0.2/OnZy 0.2.app"

Stačí Command Line Tools, plný Xcode není potřeba. Testy: `./scripts/test.sh`.
Bez okna: `swift run onzy-cli "zadání"`; bez zadání jen vypíše přihlášení a limity.

## Jak to funguje

1. **Plán**: model rozdělí úkol na 1 až 6 kroků a určí druh práce.
2. **Práce**: kroky běží po sobě, každý na modelu podle tabulky v Nastavení. Při chybě nebo docházejícím limitu nastoupí záloha.
3. **Kontrola**: nejlepší model výstupy ověří, opraví a složí výsledek.

Modely mohou soubory jen číst. Codex v režimu jen pro čtení může číst i mimo vybranou složku.
Doplňky a MCP servery z vašeho Codexu (prohlížeč, ovládání počítače) jsou pro běhy z OnZy vypnuté.

## Bezplatné AI

- **Gemini** přes oficiální Antigravity CLI (`agy`) a účet Google, týdenní limit.
- **Copilot** přes oficiální GitHub Copilot CLI a účet GitHub, malý měsíční limit, model vybírá služba.
- **V Macu**: modely stažené v Ollamě. Cloudové modely Ollamy se vynechávají, protože se platí. OnZy Ollamu při startu sám spustí na pozadí. Malé modely navíc (Gemma 4 e4b, Ministral 3 3b nebo jakýkoli jiný stažený) dostávají jen rychlé, jednoduché kroky. Shrnou text, ale počítají a opravují češtinu chybně, proto je hlídá závěrečná kontrola. Qwen 3.5 4b psal česky nesmysly a byl smazán.

Běžné kroky a plánování dostávají nejdřív bezplatné modely, kroky označené plánovačem jako náročné modely z předplatného.
Uvnitř obou skupin se modely střídají: na řadě je ten, který nejdéle nepracoval. Současné kroky dostanou různé modely.
Závěrečnou kontrolu dělá vždy nejlepší model. Bezplatná služba, která selže, má půl hodiny pauzu. Střídání jde v Nastavení vypnout.
Zkouška všech modelů: tlačítko v Nastavení, věta typu „ověř, zda fungují všechny modely“, nebo `swift run onzy-cli --all-models`.

Hrnek vpravo nahoře (Nevypínat Mac) brání tomu, aby se Mac sám uspal, dokud běží OnZy. Zavření víka ani vypnutí nezastaví a po novém spuštění je vypnutý.
Dostávají jen text, včetně toho, co se přečetlo z fotek. Samotné fotky a kroky se složkou nebo prohlížečem k nim nejdou. Každou službu jde v Nastavení vypnout.
Google a GitHub smějí bezplatná zadání použít ke zlepšování služeb, dokud to ve svém účtu nevypnete.

Vynecháno: OpenCode (jeho bezplatné modely fungují jen v plném OpenCode s nástroji, se zakázanými nástroji odpoví „Free usage limit reached“; ověřeno 19. 12. 2026), Qwen Code (bezplatný přístup skončil v dubnu 2026), model Applu v Macu (neumí česky) a cloud Ollamy (už není zdarma).

Z modelů ChatGPT se používají jen ty, které služba neoznačuje za předchozí nebo zastaralé; čerpají ze stejného limitu jako nové.
Když model dostane nástupce stejné řady, převezme jeho práci sám. `gpt-oss` píše česky s chybami, proto texty dostává, jen když nikdo jiný není.
Zkouška všech modelů proto ověřuje počítání i češtinu.

## Dovednosti

Zapínají se vpravo v Promptech nebo přes plus a platí pro celou konverzaci.

- **Grilling**: silný model se v kolech ptá na záměr, dokud nezbývá nic nejasného. Po souhlasu se shrnutím zadání zpracují modely jako obvykle.
- **Domain Modeling**: stejný rozhovor o pojmech projektu. Navrhuje `GLOSSARY.md` a `docs/adr/*.md`; na disk se dostanou až tlačítkem Uložit a soubor, který se mezitím změnil, OnZy nepřepíše.
- **Graphify**: nástroj `graphify` (`uv tool install graphifyy`) zmapuje kód ve složce přímo v Macu a bez tokenů. Plánovač vybere důležité názvy a pracovní kroky dostanou příslušnou část mapy. Mapa je v datech OnZy, složka zůstane beze změny. PDF a obrázky v mapě nejsou. Zobrazení mapy načítá knihovnu vis-network z internetu.
- **Playwright**: `playwright-cli` (`npm install -g @playwright/cli`) a Google Chrome. Skrytý prohlížeč s prázdným profilem, bez vašich přihlášení. Každý web povolíte jednou za úkol, potom na něm modely samy klikají a píší. Snímky se ukážou pod výsledkem. Se složkou se vylučuje ze stejného důvodu jako prohlížeč.

Z příkazové řádky: `onzy-cli --skill graphify --folder <cesta> "otázka"`, u Playwrightu `--allow <web>`.
Grilling a Domain Modeling jsou úpravy dovedností Matta Pococka (MIT), viz `LICENCE-TRETICH-STRAN.md`.

## Stack Overflow

Když plánovač pozná otázku z programování, pošle OnZy krátký obecný dotaz veřejnému API Stack Exchange (bez účtu, 300 požadavků denně,
jedno hledání jsou 2 až 3) a nejlépe hodnocené odpovědi přiloží pracovním krokům. Hledání samo nestojí tokeny, úryvky (nejvýš 3 po 1 500 znacích) ano.
Zdroje s autory se vypíšou pod výsledkem, jak vyžadují podmínky Stack Overflow. V Nastavení jde hledání vypnout.

## Fotky

Vložíte je ⌘V (nebo ⌃V) po zkopírování, přetažením, nebo přes plus. K jedné zprávě nejvýš šest.
1. Mac zdarma přečte text a kódy a odhadne, co na fotce je. Fotka přitom Mac neopustí.
2. Plánovač rozhodne, jestli to na úkol stačí.
3. Když ne, fotku zmenšenou na 768 px jednou popíše nejlevnější model (v Nastavení role Fotky). Ostatní modely pracují s textem.
Údaje z fotoaparátu včetně polohy se při vložení zahodí. Sestavené soubory jsou v `~/Library/Caches/onzy-build-0.2`.

## Kolo vpravo dole

Každý kruh je jeden model, barvy odpovídají tečkám vlevo dole. V klidu se kruhy volně vlní, pracující model kmitá tím víc, čím rychleji píše.
Klepnutím na kolo spustíte poslech. Text se píše do pole pro zadání a po dvou vteřinách ticha se sám odešle; druhé klepnutí ho odešle hned.
Řeč se přepisuje přímo v Macu (macOS 26 a novější). Při prvním použití se stáhne čeština od Applu. Přes osobní hotspot ji macOS nestahuje; do té doby přepisují servery Applu (zvuk tedy odchází k Applu) a čeština se dotáhne na běžné Wi-Fi.

Kroky, které na sobě nezávisí, běží současně (nejvýš tři, s prohlížečem po jednom).

## Prohlížeč

Zeměkoule v poli pro zadání dovolí modelům používat prohlížeč vpravo. Každý web schvalujete jednou za úkol, každé kliknutí na tlačítko
a každý vyplněný text pokaždé. Obyčejné odkazy na schváleném webu projdou bez ptaní.
Prohlížeč a složka se vylučují a Codex při něm nemá příkazovou řádku, aby stránka nemohla model přimět k vynesení souborů.

Hesla: OnZy ukládá přihlášení do Klíčenky macOS a vyplní je po Touch ID. Modely obsah polí s heslem nevidí a nemohou do nich psát.
Hesla z aplikace Hesla (iCloud) macOS jiným aplikacím nezpřístupňuje; tlačítko s klíčem ji jen otevře.
Chybí: stahování souborů, obsah vložených rámců (iframe) a přístupové klíče (passkeys).

## Přihlášení

Tlačítko Přihlásit přes Google otevře v prohlížeči přihlašovací stránku Claude nebo ChatGPT, kde zvolíte Google.
Přihlášení provádějí a ukládají oficiální nástroje; aplikace heslo ani token nevidí.

## Limity a tokeny

Limity hlásí samotné služby (typicky okno 5 hodin a týden) za celé předplatné.
Během práce jsou průběžná čísla odhad (značka ~), po dopsání je nahradí přesné číslo od služby.
Denní a měsíční tokeny počítá OnZy sám a jen za práci, kterou spustil.
Logo kreslí `swift scripts/make-icon.swift`, zvuk biče při odeslání je nahrávka Tuoma Untinena z https://opengameart.org/content/whip-sound (CC BY 4.0, oříznutá; vypíná se v Nastavení). Data jsou v `~/Library/Application Support/OnZy 0.2`.
