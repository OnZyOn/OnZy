# OnZy 0.3

Projekt je uložený v `~/Documents/OnZy-0.3`. Aplikace má identifikátor `local.onzy.app.v03` a vlastní složku `~/Library/Application Support/OnZy 0.3`. Při prvním spuštění si z dat OnZy 0.2 zkopíruje konverzace, přílohy, mapy, prompty, spotřebu a nastavení. Původní data zůstanou na místě. Přihlášení k nástrojům se řídí jejich vlastními účty.

OnZy pro macOS umožňuje přepínat mezi Claude a ChatGPT. Pro textové úkoly můžete zvolit také bezplatné modely.
Používá předplatné přes oficiální nástroje `claude` a `codex`. API klíče nepoužívá a před spuštěním nástrojů je odstraňuje z prostředí.

## Spuštění

    ./scripts/build-app.sh

Skript vypíše přesnou cestu k nové aplikaci. Pokud už cíl existuje, vytvoří další adresář a ponechá starší sestavení na místě.

Stačí Command Line Tools, plný Xcode není potřeba. Testy: `./scripts/test.sh`.
Bez okna: `swift run onzy-cli "zadání"`; bez zadání jen vypíše přihlášení a limity.

## Jak fungují úkoly s více modely

1. **Plán**: model rozdělí úkol na 1 až 6 kroků a určí druh práce.
2. **Práce**: kroky běží po sobě, každý na modelu podle tabulky v Nastavení. Při chybě nebo docházejícím limitu nastoupí záloha.
3. **Kontrola**: nejlepší model výstupy ověří, opraví a složí výsledek.

Pro běžná zadání v Medium a High pracuje samostatně vybraný agent. Prohlížeč a dovednosti mají oddělený postup bez místních nástrojů agenta.
Doplňky a MCP servery z vašeho Codexu (prohlížeč, ovládání počítače) jsou pro běhy z OnZy vypnuté.

## Složky úkolů

Nahoře v levém sloupci jsou složky. Novou založíte ikonou složky vedle „Nový úkol“, úkol do ní přetáhnete nebo přesunete pravým tlačítkem a tlačítkem + v ní založíte nový.

- Modely vidí ostatní úkoly ve stejné složce: seznam všech a společně nejvýš 24 000 znaků obsahu. Agent v Medium a High si celý úkol přečte nástrojem `read_task`.
- Úkoly z různých složek o sobě nevědí. Změní to „Sdílet kontext mezi složkami“ v Nastavení → Historie.
- Úkoly s prohlížečem a ostatní úkoly se nemíchají: text z webu nesmí řídit agenta a web se nesmí dostat k místním datům.
- Bez vybraného projektu pracuje agent v `OnZy 0.3 Projekty/<složka>`. Rozdělaný úkol si po přesunu nechá své původní soubory.
- Zrušení složky úkoly ani soubory nesmaže. Rozdělení je v `slozky.json`.

## Rust

OnZy pozná Rust podle zadání, předchozí konverzace nebo `Cargo.toml` ve složce a modelům samo přidá pravidla pro Rust (`Sources/OnZyCore/Rust.swift`). Nic se nezapíná.

- V Medium a High agent kód i přeloží: `cargo check`, `cargo fmt`, `cargo clippy` a `cargo test`.
- Ve Free modely kód jen napíšou, nepřeloží ho.
- Je potřeba Rust: `brew install rustup && $(brew --prefix rustup)/bin/rustup toolchain install stable --profile minimal -c clippy -c rustfmt`. Bez něj agent kód napíše a řekne, že není přeložený.
- Balíčky se stahují do dočasné složky (`onzy-cargo`), protože do `~/.cargo` agent zapisovat nesmí. Složka `target` se nezálohuje.

## Swift a testy spuštěné agentem

Příkazy agenta běží v sandboxu. Zapisovat smí jen do projektu a do dočasných složek. `scripts/test.sh` a `scripts/build-app.sh` to poznají podle `ONZY_SANDBOX`, sestavují v dočasné složce a vypnou vnitřní sandbox SwiftPM, protože dva sandboxy v sobě macOS nedovolí. Vnější omezení platí dál. Čtyři testy, které samy spouštějí sandbox, se u agenta přeskočí. „Spustit testy“ v OnZy spustí všechny.

## Ovládání z telefonu

Ikona telefonu vpravo nahoře zapne stránku pro telefon a ukáže QR kód. Naskenujte ho fotoaparátem telefonu na stejné Wi-Fi. Z telefonu jde psát zadání, sledovat průběh, číst odpovědi a zastavit úkol. Použije se model a Effort zvolené na Macu.

- Ve výchozím stavu je vypnuto. Kód platí 5 minut a jen jednou. Telefon odpojíte v témže panelu.
- OnZy poslouchá jen na adrese Macu v místní síti, port 47303. Když se adresa změní, spárujte telefon znovu.
- Spojení není šifrované. Používejte ho jen na síti, které věříte.
- Z telefonu nejde vývojářský mod, úpravy samotného OnZy ani přístup k celému počítači. Akce, které se potvrzují, se zamítnou.
- Firewall macOS se může zeptat, zda smí OnZy přijímat příchozí spojení. Po každém novém sestavení se může zeptat znovu.
- V `~/Library/Application Support/OnZy 0.3/telefon.json` je jen otisk klíče telefonu, ne klíč.

## Vývojářský mod (kladívko)

Kladívko vpravo nahoře, vedle hrnku, zapne mod, ve kterém každé zadání mění přímo OnZy. Agent upraví zdroje v `~/Documents/OnZy-0.3`, OnZy spustí testy, sestaví novou verzi, ukončí se a znovu se otevře ve stejné konverzaci. Rozepsaný text zůstane. Na samotnou otázku jen odpoví.

- Když testy nebo sestavení neprojdou, agent dostane výpis a zkusí to nejvýš dvakrát opravit. Potom se zdroje vrátí a aplikace zůstane beze změny.
- Když se nová verze do 40 sekund neohlásí, vrátí se předchozí, uložená v `~/Library/Application Support/OnZy 0.3/Predchozi verze`.
- **Vrátit změny…** u úkolu vrátí zdroje a při zapnutém modu znovu sestaví aplikaci.
- Mod potřebuje Medium nebo High. Po běžném spuštění je vypnutý.
- Testy a nová verze běží s právy vašeho účtu, mimo omezení, která platí pro příkazy agenta.

## Odložený start

Tlačítko Odložit odešle zadání za 1 až 12 hodin, nebo podle limitů. Stačí, když podmínku splní Claude, nebo ChatGPT:

- **Až limity < 10 %**: 5hodinový i týdenní limit služby jsou pod 10 %.
- **Až alespoň jeden 5h limit < 10 %**: pod 10 % je 5hodinový limit. Týdenní může být výš, jen nesmí být vyčerpaný.

Mac a OnZy musí zůstat zapnuté. Ukončením OnZy se odložené zadání ztratí.

## Více složek projektu

Ikona složky u zadání připojí jednu nebo více složek z disku, další jde přidat kdykoli. Agent ve všech čte, zapisuje a spouští příkazy; jinam zapisovat nesmí (kromě dočasných souborů).

- První složka je hlavní: začínají v ní příkazy a patří k ní relativní cesty. Dovednosti, například Graphify, pracují jen s ní.
- Složka uvnitř už připojené se nepřidává podruhé.
- Před úkolem se zálohují všechny, dohromady nejvýš 2 GB. „Vrátit změny“ vrátí všechny, nebo žádnou.

## Vývoj OnZy přímo z aplikace

V Nastavení → Vývoj OnZy najdete čtyři akce.

1. **Vylepšit OnZy** připojí zdroje 0.3 a připraví zadání. Zvolte Claude nebo ChatGPT a popište změnu.
2. **Spustit testy** provede `scripts/test.sh` a zobrazí výsledek.
3. **Sestavit novou verzi** vytvoří další `OnZy 0.3.app` pod `~/Applications/OnZy Builds/`. Otevřete ji přes Finder. Běžící aplikace zůstane beze změny.
4. **Obnovit předchozí verzi** po potvrzení obnoví zdroje z Git a uloží i stav před obnovou. Znovu sestavte aplikaci, aby se změna projevila. Obnova používá vlastní dočasný index a odkaz `refs/onzy/previous`. Nemění aktuální větev ani soubory připravené ke commitu. Bez snímku použije HEAD u rozpracovaných změn, jinak jeho rodiče. Zahrnuje Sources, Tests, Resources, scripts, Package.swift, README.md a .gitignore.

Před úpravami 0.3 vznikl commit `e039c9f` s názvem „Výchozí stav před 0.3“. U jiného připojeného projektu lze využít obnovu jednotlivých úkolů.

Úkol agenta dostane jen model vybraný podle Effortu bez předchozí konverzace a webových nástrojů OnZy. Když zvolené službě během práce dojde limit nebo selže, práci převezme druhá služba a naváže na rozpracované změny.

Před spuštěním se běžné soubory včetně skrytých zkopírují do `~/Library/Application Support/OnZy 0.3/Versions/<ID úkolu>/before`. Při startu a vytváření snímků se odstraní snímky starší než 30 dní a nejstarší nad souhrnný limit 2 GB. Příliš velký projekt se nespustí. Vynechávají se složky .git, .build, DerivedData, node_modules, balíčky .app a soubory .DS_Store. Symbolické odkazy se nekopírují. Během úkolu neupravujte projekt souběžně. Porovnání zahrne všechny změny v tomto intervalu.

V historii rozbalte **Změny v projektu**. Znaménko + označuje přidání, − smazání a • úpravu. Volba **Vrátit změny** obnoví zdrojové soubory a odstraní nově vytvořené soubory. Při pozdější úpravě dotčeného souboru nebo změně odkazu se obnova zastaví. Prázdné adresáře mohou zůstat. Změny mimo projekt ani instalované aplikace se neobnovují.

Archiv `OnZy-before-agent.tar.gz` obsahuje předchozí sestavení 0.2.1 a jeho zdroje. Archiv `OnZy-0.2-original.tar.gz` obsahuje původní zdroje před přechodem na 0.2.1. Pro návrat jej rozbalte do nové prázdné složky.

## Automatické úpravy projektu

Nad zadáním vyberte Claude nebo ChatGPT: ten dělá závěrečnou kontrolu i práci agenta, konkrétní model se vybírá sám podle Effortu. Když mu dojde limit, přepne se automaticky na druhého, i během spuštěného úkolu. Ve výchozím vývojářském režimu se po odeslání úkolu automaticky zálohuje projekt, upravují soubory a spouštějí běžné příkazy včetně testů a sestavení. V Nastavení → Agent můžete do ukončení OnZy zapnout přístup k celému počítači. V tomto režimu schvalujete každý úkol, příkazy i přístup k souborům mimo projekt. Pokud nevyberete vlastní složku, použije se `~/Library/Application Support/OnZy 0.3 Workspace`. Automatická obnova zahrnuje jen pracovní složku. Přístup k ostatním místům závisí na právech vašeho účtu a souhlasech macOS. Odkaz na Úplný přístup k disku je v Nastavení → Oprávnění.

## Agent a konektory

V nastavení agenta můžete zapnout dotaz při každém volání místního nástroje. Úlohu zastavíte klávesami ⌘. Zastavení nevrací již dokončené operace.

OnZy předává místní nástroje přes dočasný server MCP. Konektor Soubory umí vypsat složku, číst text a zapsat soubor. Klasifikace je heuristická. Rozpoznané nevratné příkazy potvrzujete dvakrát. I běžný příkaz může spustit cizí skript. Automatický režim používejte jen u důvěryhodných projektů. Příkazy mohou číst i mimo projekt a používat síť. OnZy kontroluje komponenty cest a odkazy, omezuje přímý přístup k souborům Klíčenky, .ssh a .gnupg. Audit `agent.jsonl` v datech OnZy eviduje čas, typ operace, rozhodnutí, riziko a otisk detailů.

V Nastavení zapněte pouze požadované konektory. Aplikace poskytují seznam spuštěných aplikací, Obrazovka místní přepis textu, Mail předměty posledních 20 e-mailů, Kalendář názvy událostí na týden, Připomínky nesplněné položky a Poznámky názvy. Každé načtení schvalujete. Přístup může ještě vyžadovat souhlas v macOS. Konektor Prohlížeč je oddělený od pracovního projektu.

Pro vzdálený MCP zadejte jeden důvěryhodný HTTPS endpoint bez tokenů v adrese. Volba Přihlásit přes OAuth spouští přihlášení Codexu s úložištěm `keyring`. Vzdálená služba může mít vlastní oprávnění a její změny nejsou v místním snímku. Obsah webů, příloh a výstupy nástrojů dostávají modely s pokynem zpracovat je pouze jako data.

## Výběr AI a limity

- **Free** upřednostní bezplatné modely. Placené s nižší spotřebou tokenů nastoupí jen jako záloha a pro složky, fotky a prohlížeč.
- **Medium** bezplatné modely nepoužívá, jen placené s nižší spotřebou tokenů: Sonnet, Haiku, Terra a Luna.
- **High** používá jen Opus, Sonnet, Astra a Sol.
- Hloubka uvažování je low, medium nebo high u podporovaných CLI. Ollama používá možnosti svého modelu.
- Staré profily Úsporný, Vlastní a Kvalita se načtou jako Free, Medium a High.

Přepínač Claude / ChatGPT určuje, kdo dělá závěrečnou kontrolu a je první volbou u placených kroků; druhá služba ho automaticky zastoupí, i uprostřed běžícího úkolu. Při dosažení 95 % v libovolném společném okně 5h nebo 7d se služba pozastaví. Návrat nastává po poklesu pod 90 % nebo resetu. Gemini, Copilot a Ollama se používají jen ve Free. OnZy čte limity při spuštění, během práce a po pěti minutách v klidu. Ruční aktualizace je ⌘R.

Codex hlásí `usedPercent`, `windowDurationMins` a `resetsAt`. Claude používá `/usage` a události `rate_limit_event`. Antigravity poskytuje `remaining_fraction` a `reset_time`. Copilot popisuje Session a Weekly v interaktivním `/usage`. OnZy použije jen explicitně identifikované časové údaje z událostí CLI. Z kreditů, tokenů ani z okna neznámé délky podíl neodvozuje. Odpočet je zaokrouhlen na minuty.

## Bezplatné AI

- **Gemini** přes oficiální Antigravity CLI (`agy`) a účet Google, týdenní limit.
- **Copilot** přes oficiální GitHub Copilot CLI a účet GitHub, malý měsíční limit, model vybírá služba.
- **V Macu**: modely stažené v Ollamě. Cloudové modely Ollamy se vynechávají, protože se platí. OnZy Ollamu při startu sám spustí na pozadí.

Bezplatná služba, která selže, má půl hodiny pauzu. Střídání jde v Nastavení vypnout.
Zkouška všech modelů: tlačítko v Nastavení, věta typu „ověř, zda fungují všechny modely“, nebo `swift run onzy-cli --all-models`.

Hrnek vpravo nahoře (Nevypínat Mac) brání tomu, aby se Mac sám uspal, dokud běží OnZy. Zavření víka ani vypnutí nezastaví a po novém spuštění je vypnutý.
Dostávají jen text, včetně toho, co se přečetlo z fotek. Samotné fotky a kroky se složkou nebo prohlížečem k nim nejdou. Každou službu jde v Nastavení vypnout.
Google a GitHub smějí bezplatná zadání použít ke zlepšování služeb, dokud to ve svém účtu nevypnete.

Vynecháno: OpenCode (jeho bezplatné modely fungují jen v plném OpenCode s nástroji, se zakázanými nástroji odpoví „Free usage limit reached“; ověřeno 19. 12. 2026), Qwen Code (bezplatný přístup skončil v dubnu 2026), model Applu v Macu (neumí česky) a cloud Ollamy (už není zdarma).

Z modelů ChatGPT se používají jen ty, které služba neoznačuje za předchozí nebo zastaralé; čerpají ze stejného limitu jako nové.
Když model dostane nástupce stejné řady, převezme jeho práci sám. `gpt-oss` píše česky s chybami, proto texty dostává, jen když nikdo jiný není.
Zkouška všech modelů proto ověřuje počítání i češtinu.

## Dovednosti

Zapínají se vpravo v Promptech nebo tlačítkem s hůlkou a platí pro celou konverzaci.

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

Vložíte je ⌘V (nebo ⌃V) po zkopírování, přetažením, nebo tlačítkem fotografie. K jedné zprávě nejvýš šest.
1. Mac zdarma přečte text a kódy a odhadne, co na fotce je. Fotka přitom Mac neopustí.
2. Plánovač rozhodne, jestli to na úkol stačí.
3. Když ne, fotku zmenšenou na 768 px jednou popíše nejlevnější model. Ostatní modely pracují s textem.
Údaje z fotoaparátu včetně polohy se při vložení zahodí. Sestavené soubory jsou v `~/Library/Caches/onzy-03-build`.

## Služby a diktování

Každý kruh je jeden model, barvy odpovídají tečkám vlevo dole. V klidu se kruhy volně vlní, pracující model kmitá tím víc, čím rychleji píše.
Pět menších kruhů vlevo otevře stav příslušné služby. Mikrofon v zadání nebo velké kolo v Promptech spustí poslech. Po pauze nebo dalším klepnutí zůstane přepis v zadání k úpravě. Odešlete ho šipkou nebo klávesou Return.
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

Vlevo se při spuštění zobrazí celý přehled modelů. Kliknutím na **Modely** ho sbalíte na čtyři součty tokenů za vybrané období. Skupina **Free** zahrnuje Gemini a Copilot, **Local** modely v Ollamě. **Claude** a **ChatGPT** mají každý vlastní skupinu. Dalším kliknutím se vrátíte k jednotlivým modelům a limitům.

Limity hlásí samotné služby (typicky okno 5 hodin a týden) za celé předplatné.
Během práce jsou průběžná čísla odhad (značka ~), po dopsání je nahradí přesné číslo od služby.
Denní a měsíční tokeny počítá OnZy sám a jen za práci, kterou spustil.
Ikonu z dodaného `Resources/OnZy-logo.png` sestaví `swift scripts/make-icon.swift`, zvuk biče při odeslání je nahrávka Tuoma Untinena z https://opengameart.org/content/whip-sound (CC BY 4.0, oříznutá; vypíná se v Nastavení). Data jsou v `~/Library/Application Support/OnZy 0.3`.
