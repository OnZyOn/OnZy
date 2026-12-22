# OnZy 0.6.12 · macOS & Windows

[**Download · Stáhnout stabilní verzi pro Mac a Windows**](https://github.com/OnZyOn/OnZy/releases/latest) · [Telefon a ZeroTier](docs/telefon.md)

**English** · OnZy is a Rust desktop app for working with multiple AI models. A new profile starts with English selected. Choose your language before connecting services. OnZy supports English, Czech, German, Spanish and French. Change it anytime in **Settings → General → App language**. The paired phone follows your desktop. Switching languages keeps your chats, custom prompts and project rules intact.

**Čeština** · Před připojením služeb si u nového profilu vyberete jazyk. Výchozí volbou je angličtina. Starší české profily si zachovají češtinu. Jazyk změníte v **Nastavení → Obecné → Jazyk aplikace**. Připojený telefon přepne jazyk spolu s počítačem.

**Phone · Telefon** · Pair one browser in **Settings → Phone** on trusted Wi-Fi or a private ZeroTier network. Optional 30-day remote access reconnects when OnZy starts. Keep the computer awake and the desktop app running. [Návod pro telefon, vzdálený přístup a kontrolu spojení](docs/telefon.md)

V prohlížeči telefonu můžete pokračovat v chatu, měnit Effort i modely, používat šablony, sledovat průběh úloh a upravovat Bibli projektu. V **Nastavení → Telefon** vyberte Wi-Fi nebo ZeroTier a naskenujte jednorázový QR kód.

**OnZy 0.6.12 je multiplatformní aplikace v Rustu.**

OnZy spojuje chat, práci na projektech, vestavěný prohlížeč a lokální modely v jedné aplikaci pro macOS 26 na Apple Silicon a Windows 10/11 x64. Modely a služby si vyberete při prvním spuštění nebo později v nastavení.

**Novinky v 0.6.12** · V záložce Skripty najdete 38 ověřených postupů pro úpravy dat, faktury, sklady a kontrolu časových limitů. Fungují i bez připojení. Při kombinaci s modelem zůstanou výsledky skriptů při závěrečné kontrole zachované.

**Claude 5.6** · V panelu **Modely** zapněte Opus 5.6 pro rozbor a kontrolu nebo Sonnet 5.6 pro kód a psaní. Můžete zapnout oba. Hvězda označuje řídicí model. Výběr se ukládá pro každý režim Effort zvlášť. Tlačítko **Test** prověří všechny připojené služby a může čerpat jejich kvóty. Kliknutím na zelenou značku u Claude zjistíte také identifikátor modelu, pokud ho služba vrátila jednoznačně.

![Hlavní okno OnZy](docs/onzy.png)

## Videa ze záložky Průběh

Kliknutím na náhled stáhnete celé video ve formátu MP4. První dvě ukázky používají zkušební data. Třetí přehrává skutečný průběh úlohy na třech místních modelech, zrychlený 3×.

| Souběžná práce | Pět způsobů spolupráce | Tři místní modely |
| :---: | :---: | :---: |
| [![Opus rozdělí úkol mezi tři modely a na konci zkontroluje výsledek](docs/prubeh-soubeh.gif)](https://github.com/OnZyOn/OnZy/releases/download/v0.6.2/OnZy-0.6.2-prubeh.mp4) | [![Sonnet a Gemini nejprve odpoví samostatně a potom si navzájem zkontrolují odpovědi](docs/prubeh-kontrola.gif)](https://github.com/OnZyOn/OnZy/releases/download/v0.6.2/OnZy-0.6.2-ukazky.mp4) | [![Gemma a Ministral se vystřídají při práci a gpt-oss převezme závěrečnou kontrolu](docs/prubeh-local.gif)](https://github.com/OnZyOn/OnZy/releases/download/v0.6.2/OnZy-0.6.2-Local.mp4) |
| [Rozdělení úkolu · 11 s](https://github.com/OnZyOn/OnZy/releases/download/v0.6.2/OnZy-0.6.2-prubeh.mp4) | [Všechny scénáře · 50 s](https://github.com/OnZyOn/OnZy/releases/download/v0.6.2/OnZy-0.6.2-ukazky.mp4) | [Záznam testu · 27 s](https://github.com/OnZyOn/OnZy/releases/download/v0.6.2/OnZy-0.6.2-Local.mp4) |

V prostředním videu začíná každých deset sekund další scénář. V čase **0:10** si dva modely kontrolují odpovědi, v **0:20** se zapojí Playwright a Graphify, v **0:30** přichází nezávislý druhý názor a v **0:40** přebírá úkol náhradní model.

## Chat a vytváření projektů

Odeslané zadání se hned zobrazí nahoře v chatu. Pod ním během práce vidíte aktivní modely, aktuální krok a případné čekání. Podrobnosti najdete v záložce **Průběh**. U podporovaných služeb se text výsledné odpovědi v chatu objevuje už během psaní. Pracovní návrhy a výstupy nástrojů zůstávají oddělené.

V dlouhém chatu OnZy při každém dotazu znovu vybírá podstatné části historie. Vyhradí místo pro původní cíl a poslední výměnu. Podle aktuálního dotazu dohledá starší rozhodnutí, opravy a nedokončené úkoly. U souborů připojeného projektu rozlišuje uložené změny a pouhé návrhy. Výběr probíhá přímo v počítači bez dalšího volání modelu. Celá historie zůstává uložená.

Výběr může některý detail vynechat. V dotazu pomůže uvést konkrétní název souboru nebo označení úkolu. Trvalé požadavky uložte do **Bible** projektu. Pokud povolíte sdílení historie, může se výběr rozšířit i o jiné konverzace. Archivované chaty, webové úlohy a záznamy hromadného testu modelů se vynechávají.

Při zakládání projektu připojte na počítači cílovou složku a v panelu **Modely** zapněte dostupný model Claude nebo ChatGPT. Pro místní práci nastavte **Custom** a vyberte pouze stažený textový model **Local**. Projektový agent pracuje v dočasné kopii. Po úspěšném dokončení OnZy automaticky zálohuje projekt a uloží změny do připojené složky, a to i v režimu **Custom**. Pod zadáním uvidíte cestu, počet uložených souborů a tlačítko **Ukázat projekt**. Pod odpovědí můžete použít **Vrátit změny úkolu**.

Pokud se některý cílový soubor mezitím změnil, OnZy zápis zastaví a zobrazí chybu. Ruční režim zapnete v nastavení volbou **Navrhovat změny souborů ke schválení**. Dříve vytvořené návrhy zůstávají ke schválení. U staršího zadání bez připojené složky použijte **Připojit složku a načíst zadání**, zkontrolujte text a odešlete jej znovu.

### Práce na existujícím kódu

V jednom vlákně můžete nejdřív zadat „Vysvětli mi tuto funkci. Nic neměň.“ a potom „Teď ji uprav pro prázdný vstup a otestuj projekt.“ Pro kódování zvolte agenta ručně nebo ponechte automatický režim. U úkolů s citlivým obsahem zvolte předem jen místní model.

Místní agent umí hledat výskyt textu, číst od vybraného řádku, měnit přesné úseky a zakládat textové soubory. Malé projekty načte najednou. U větších si postupně vyžádá potřebné části. V jednom návrhu zvládne až 20 úprav. Po třech neúspěšných pokusech nebo deseti krocích skončí bez zápisu. U složitějšího úkolu zkuste vybrat menší složku. Soubory nesmaže ani nepřejmenuje. Podporované automatické testy na Macu popisuje oddíl o ověřování.

Při úpravě existujícího projektu v Rustu na Macu požádejte také o spuštění testů. Pokud překladač odhalí typovou chybu na nových řádcích v jediné funkci, OnZy může ponechat rozpracované změny v paměti a dalšímu místnímu modelu předat jen dotčenou funkci a hlášení překladače. U některých nadbytečných referencí zkusí opravu sám bez dalšího volání modelu. Počítá se do stejných tří pokusů. Před zápisem OnZy znovu ověří celý návrh. U jednoznačných menších úprav dlouhého souboru dostane závěrečný kontrolor změněné úseky s okolním kódem.

Z příkazové řádky lze pokračovat v rozhovoru přes `--thread UUID`. OnZy po odpovědi vypíše identifikátor do chybového výstupu, samotná odpověď zůstává na standardním výstupu. Složku je potřeba výslovně připojit pro každý příkaz. Příkaz `onzy-cli --skill agent --folder CESTA -- "ZADÁNÍ"` připraví návrh. Přepínač `--apply` před oddělovačem `--` požádá také o uložení po úspěšné kontrole. V režimu ručního schvalování zůstává automatický zápis vypnutý.

### Nová samostatná aplikace pro Mac

V desktopovém chatu zadejte například „Vytvoř v Rustu samostatnou aplikaci pro Mac na převod jednotek.“ Zvolte jeden nebo více dostupných modelů. Použije se řídicí model podle nastavení, v režimu **Custom** stačí i samotný Local. Automatický agent musí být povolený, případně zvolte agenta ručně. Nepoužívejte režim návrhů, přístup k celému počítači, přílohy ani další nástroje.

OnZy založí nový adresář v připojené složce. Bez připojené složky použije vlastní prostor pro projekty. Model obdrží zadání a případná pravidla z Bible. Nečte okolní projekty. Pro jednoduché programy má k dispozici jeden soubor Rust 2024, standardní knihovnu, eframe a rust_decimal. Vytvoří zdrojový kód, testy a návrh ikony. Pro sestavení na Macu potřebujete stabilní Rust včetně rustfmt a Clippy, Xcode Command Line Tools a dostupný sandbox macOS. První sestavení může stáhnout závislosti určené v Cargo.lock.

OnZy formátuje kód, spouští Clippy a testy v odděleném prostředí a vrací chyby modelu k opravě. Požaduje také test `ui_interaction`, ve kterém má model vyzkoušet ovládání klávesnicí a myší v paměti bez otevření okna. Do záznamu úkolu se uloží názvy úspěšných testů a kontrolní součet zdrojového souboru. Po sestavení ještě model kontroluje kód proti zadání. Testy vytvořené modelem nemusejí pokrýt všechny situace.

Tlačítko **Ukázat aplikaci** otevře složku `dist` s aplikací a ověřeným ZIPem. OnZy používá lokální podpis bez notarizace. Program je sestavený pro architekturu daného Macu. Před prvním spuštěním si prohlédněte zdrojový kód. Při běžném otevření programu už omezení testovacího prostředí neplatí.

V příkazové řádce vyžaduje zápis nový přepínač `onzy-cli --build-app --folder CESTA -- "zadání"`. Po chybě při balení můžete znovu odeslat stejné zadání ve stejném chatu se stejnou složkou a modelem. Z příkazové řádky použijte na místě přepínače `--build-app` volbu `--retry-app UUID` s identifikátorem neúspěšného běhu. OnZy znovu provede kontroly a sestavení. Běžné použití příkazové řádky zůstává beze změny.

### Ověřování a opravy v macOS

V **Nastavení → Obecné → Kontrola a oprava kódu** vyberte důvěryhodnou složku se zdroji. Testy spouštějí kód projektu v dočasné pracovní kopii pod omezeními macOS.

- **Otestovat projekt** spustí bez modelu Clippy, testy a sestavení jednoho projektu Cargo s `Cargo.lock`, případně testy Pythonu přes `unittest` a JavaScriptu přes `node --test`. Externí závislosti Rustu musí být v místní mezipaměti. Python používá systémový interpret, Node.js musí být nainstalovaný. Testy skriptů pracují s textovými soubory bez `node_modules` a virtuálních prostředí ve skrytých složkách. Vlastní příkazy z balíčků ani návody v README se nespouštějí.
- **Opravit OnZy** vyžaduje složku se zdrojovým kódem této vývojové verze, shodné `Cargo.toml` a `Cargo.lock`, stabilní Rust s rustfmt a Clippy a Xcode Command Line Tools. Diagnostika zahrnuje místní testovací servery. Při opravě z OnZy.app vznikne po úspěšných kontrolách samostatná lokálně podepsaná kopie. Najdete ji pod **Ukázat aplikaci**. Spuštěná instalace zůstane beze změny. Před otevřením zkontrolujte rozdíly v kódu.
- **Opravit projekt v Rustu** hledá příčinu v jedné funkci. Při selhání dostane vybraný model tělo funkce, potřebný úryvek testu nebo hlášení překladače. U online modelu tyto údaje opouštějí počítač. Pro místní práci nastavte **Custom** a vyberte jen model Local. Zdravý projekt nezavolá žádný model.

OnZy smí navrhnout změnu těla jediné jednoznačně určené funkce. U sebe opravuje jen vybrané části aplikace. Testy, závislosti, přístupy k účtům, instalátor a samotný mechanismus oprav zůstávají mimo rozsah. OnZy zkusí nejvýše tři návrhy. Při neúspěchu nebo nejednoznačné příčině nic do projektu nezapíše. Před uložením vyberte **Změny** a zkontrolujte návrh. **Použít opravu** uloží ověřený soubor. **Vrátit opravu** funguje do zahájení další opravy nebo zavření aplikace, pokud se soubor mezitím nezměnil. Záloha zůstává ve složce `Repairs` v datech OnZy.

Pro příkazovou řádku použijte `onzy-cli --verify-project --folder CESTA`, `onzy-cli --repair-project --folder CESTA` nebo `onzy-cli --self-repair --folder CESTA`. Opravy zapisují do zdrojové složky až s přepínačem `--apply`. Žádný z těchto příkazů nic nepublikuje.

Projektový agent kontroluje syntaxi změněných souborů JSON. Po výslovném zadání „otestuj“ ověří v macOS i navržené změny podporovaného kódu v pracovní kopii. Pokyn „Neměň původní testy“ při zadání změny dovolí doplnit nový test a chrání původní testovací funkce v Rustu. Výsledky kontrol přidává OnZy samostatně, aby zachovalo výstupy požadované v čistém JSON.

U řádkového programu v Rustu můžete na macOS zadat i konkrétní vstup a očekávaný výstup. Na konec zadání přidejte jeden blok ve tvaru

```text
Otestuj CLI:
stdin: ["1 + 2", "", " 4 + 5 "]
stdout: ["3", "ERR", "9"]
```

Obě pole obsahují 1 až 64 řetězců JSON. Každý prvek je jeden řádek, `""` znamená prázdný řádek. Funguje i nadpis `Test CLI:`. OnZy po úspěšných jednotkových testech spustí jediný výsledný program z pracovní kopie v samostatném sandboxu bez přístupu k projektu a síti. Celý vstup dostane program najednou. Limit je 3 sekundy a 16 KiB standardního výstupu. Při chybě programu, chybějícím či nadbytečném řádku nebo rozdílu včetně mezer se návrh neuloží. V přehledu kontrol číslo u CLI udává počet ověřených výstupních řádků.

Místní projektový agent má na úpravu nejvýše tři pokusy. Pokud dva návrhy neprojdou kontrolou a máte zapnutý další stažený model Local, převezme poslední pokus tento model. Dostane stejnou pracovní kopii a popis chyby. Po úspěšné změně provede závěrečnou kontrolu původní řídící model. Místní modely pracují postupně. Stejné omezení na tři pokusy včetně případného předání platí i při místní opravě projektu v Rustu.

Na macOS můžete v zadání určit název nového testu v Rustu, například „Přidej jeden test s názvem test_poradi. Spusť cargo test.“ OnZy ověří, že přibyl test s přesně tímto názvem a že ho Cargo skutečně spustilo. Pokud záleží na konkrétní situaci, popište ji v zadání a přidejte očekávaný výstup. Samotné jméno testu nezaručuje, že ověřuje správný případ.

Když se místní agent při převodu součtu časů na celé jednotky zeptá na zaokrouhlení, stačí v dalším kroku napsat „Nahoru“, „Dolů“ nebo „Na nejbližší, poloviny nahoru“. Pokračujte ve stejném chatu se stejnou složkou a povolením úprav. Pokud se mezitím změnil zdrojový soubor nebo zadání, zadejte převod znovu.

## Skripty

Příkaz `/calc: (3 + 4) * -2` vrátí `-14`. OnZy respektuje přednost násobení a dělení. Každý mezivýsledek musí být celé číslo v rozsahu i64. Příklady zakončené rovnítkem lze psát přímo do chatu. Skript `/boolean: not (True and False)` zpracuje logické výrazy s operátory NOT, AND a OR.

Příkaz `/sort-words: dub buk dub` vrátí `buk dub dub`. Slova se řadí podle Unicode, včetně duplicit. Pro řazení podle českých jazykových pravidel zadejte požadavek modelu.

Když je vybrán jediný místní model, OnZy u jednoduchých anglických výčtů s požadavkem na samotné číslo umí oddělit rozpoznání kategorie od součtu. Například u dotazu „I have two cars, a pear and three buses. How many vehicles do I have? Return only the number.“ model zařadí položky a Rust sečte jejich množství. Zařazení do kategorie může být chybné.

Verze 0.6.10 rozpozná jednoduché dotazy nad jedním sloupcem CSV a porovná měření s mezemi včetně převodu jednotek. Například příkaz `Rozsah 1 až 3 m včetně. Naměřeno 125 cm. Při shodě vrať OK, jinak STOP.` vrátí `OK`. U krátkých samostatných otázek nad CSV a návratovou hodnotou Pythonu OnZy vynechává samostatné volání pro plánování. Pokud úlohu převezme tým, řídicí model výsledek zkontroluje.

V příkazové řádce můžete zadat `onzy --script-only -- "/words: OnZy umí Rust"`. Při nerozpoznaném zadání skončí příkaz chybou bez volání modelu. Lze použít i `onzy --script-only --input data.csv -- /csv-count`. Samotná proměnná `ONZY_OFFLINE` běžná volání poskytovatelů přes CLI neblokuje.

Skript `/csv-query` umí také porovnat dva číselné sloupce po řádcích. Například následující dotaz vrátí `1` bez volání modelu.

```text
CSV:
Kolik řádků má výdaje > příjmy?
příjmy;výdaje
50;60
40;40
35;20
```

Názvy sloupců musí být jednoznačné a bez mezer. Použijte `>`, `<` nebo `=` a pro desetinná čísla tečku. Při chybějících nebo nečíselných hodnotách OnZy automatický výpočet přeskočí. Pro vynucení místního výpočtu bez předání modelu začněte příkazem `/csv-query:`.

Dotaz `Which product has the lowest price?` nad sloupci `product,price` vrátí název výrobku, pokud je nejnižší cena jednoznačná. Při shodě více řádků na prvním místě automatický výpočet předá rozhodnutí modelu. Použijete-li `--script-only`, OnZy místo toho oznámí chybu.

Příkaz `/python-literal` umí určit návratovou hodnotu jednoduché textové funkce. Například pro následující vstup vrátí `"RUST"`.

```text
Co vrátí tato funkce?
def normalize(word):
    return word.strip().upper()

normalize(' Rust ')
```

OnZy přečte podporované operace v Rustu bez spouštění Pythonu. Podporuje jednořádkové výrazy s řetězci ASCII, jednoduché seznamy, přiřazení a vybrané metody jako `strip`, `replace`, `join`, `find` a `count`. Mez je 4 096 bajtů vstupu a 12 příkazů v těle funkce. U větvení, cyklů, importů nebo neznámých metod se běžný dotaz předá modelu. Pro čistě lokální zpracování použijte `--script-only`.

V pravém panelu zvolte **Skripty → Použít**. Příkaz se vloží před rozepsaný text. Na spárovaném telefonu najdete stejný seznam v záložce **Skripty**. Samostatný příkaz běží v Rustu bez modelu, účtu a tokenů. Výsledek zůstane v historii chatu.

- `/words: Mám tři slova` vrátí `3`. V chatu bez pravidel Bible můžete také napsat `Spočítej slova: Mám tři slova`.
- `/slug: Český Krumlov 2026` vrátí `cesky-krumlov-2026`.
- `/trim|lower|unique: …` ořízne okraje řádků, převede písmena na malá a odstraní duplicitní řádky. Při prvním úspěšném použití si OnZy uloží postup jako `/trim-lower-unique`.

Na počítači zvolte **+ Nový skript**, pojmenujte příkaz, popište jeho účel a vyberte 1 až 8 kroků. Výsledek ověříte přímo ve zkušebním vstupu. Vlastní a automaticky uložené skripty můžete upravit nebo smazat. Katalog v profilu uchovává až 80 vlastních postupů a jejich popisy. Zkušební vstupy ani text ze zprávy se do katalogu neukládají.

U kombinovaných textových úloh může řídící model dostat názvy a popisy relevantních skriptů a zadat jim samostatnou část práce nad úryvkem zprávy. Do popisů proto nevkládejte tajné údaje. Za plánování a další kroky provedené modely se tokeny spotřebují obvyklým způsobem.

### Ověřené postupy od Claude a ChatGPT

Novému uživateli stačí otevřít **Skripty**. Vestavěné postupy fungují bez přihlášení i offline. V chatu bez pravidel Bible můžete například připojit soubor se stavy objednávek a zadat „Spočítej výskyty stavů“. S textem přímo ve zprávě oddělte zadání od dat novým řádkem.

| Příkaz | Co provede |
| --- | --- |
| `/clean-codes` | Ořízne a sjednotí kódy na velká písmena, odstraní prázdné řádky a duplicity a kódy seřadí podle Unicode. |
| `/duplicate-ids` | Vypíše opakovaná ID malými písmeny podle druhého výskytu. |
| `/status-counts` | Sečte výskyty stavů a vypíše počty a názvy oddělené tabulátorem. |
| `/event-count` | Spočítá různé hodnoty JSONL kromě `null`. |
| `/event-export` | Převede pole JSON na JSONL, vynechá `null` a zachová první výskyty. |
| `/tsv-export` | Převede tabulku TSV s hlavičkou na JSONL, zachová textové hodnoty a vynechá opakované řádky. |
| `/stock-net` a `/stock-net-tsv` | Sečtou příjmy a výdeje podle `sku`. Každý pohyb má textové `id`, textové `sku` a celé číslo `qty` se znaménkem. |
| `/team-errors` a `/team-errors-tsv` | Spočítají události se stavem `error` podle týmu. Záznam má textové `id`, `team` a `status` s hodnotou `ok` nebo `error`. |
| `/mass-net` a `/mass-net-tsv` | Sečtou čistou změnu hmotnosti v gramech podle `sku`. Nulový součet ponechají. |
| `/mass-returns` a `/mass-returns-tsv` | Sečtou pouze vratky podle `sku` a vrátí jejich hmotnost jako kladný počet gramů. |
| `/error-mass-jsonl` a `/error-mass-tsv` | Sečtou čistou hmotnost pohybů se stavem `error` v gramech podle SKU včetně nulových součtů. |
| `/error-returns-jsonl` a `/error-returns-tsv` | Ze záznamů se stavem `error` sečtou jen vratky a uvedou je v kladných gramech podle SKU. |
| `/team-returns-jsonl` a `/team-returns-tsv` | Spočítají události vrácení zboží podle týmu bez ohledu na stav. |
| `/team-error-returns-jsonl` a `/team-error-returns-tsv` | Spočítají podle týmu jen vratky se stavem `error`. |
| `/sla-count-jsonl` a `/sla-count-tsv` | Spočítají podle týmu, kolikrát doba zpracování překročila sjednaný limit. |
| `/sla-excess-jsonl` a `/sla-excess-tsv` | Sečtou podle týmu jen čas nad limitem v milisekundách. |
| `/sla-error-count-jsonl` a `/sla-error-count-tsv` | Spočítají podle týmu překročení limitu pouze u požadavků se stavem `error`. |
| `/sla-error-excess-jsonl` a `/sla-error-excess-tsv` | Sečtou podle týmu čas nad limitem v milisekundách pouze u požadavků se stavem `error`. |
| `/total-share` | Vypočítá zadané procento ze součtu částek. |
| `/total-discount` | Od součtu odečte procentní slevu a vrátí zbývající částku. |
| `/discount-tax` | Odečte slevu a připočte daň ze zlevněné částky. |
| `/tax-only` | Vrátí pouze daň ze zlevněné částky. |
| `/invoice-total-tsv` a `/invoice-total-jsonl` | Spočítají celkovou cenu faktury po slevách na jednotlivých řádcích včetně daně. |
| `/invoice-tax-tsv` a `/invoice-tax-jsonl` | Vrátí pouze daň ze součtu zlevněných položek. |

Pro SLA uveďte textové `id` a `team`, nezápornou celočíselnou dobu `duration` s jednotkou `unit` a nezáporný celočíselný limit `limit` s jednotkou `limitUnit`. Každá z jednotek může být `ms`, `s`, `min` nebo `h`. Například při době 62 s a limitu 1 min se započítá jedno překročení a 2 000 ms. Přesné splnění limitu se vynechá. Příkazy `/sla-error-…` navíc vyžadují na každém řádku pole `status` s hodnotou `ok` nebo `error`. Kontrolují i časové údaje požadavků se stavem `ok`. Stejný záznam se počítá jednou, rozdílné údaje pod stejným ID výpočet zastaví.

Pro `/total-share` a `/total-discount` uveďte na prvním řádku sazbu od 0 do 100 se znakem `%`. Níže napište částky oddělené mezerou nebo novým řádkem. Sazba i částky mohou mít až dvě desetinná místa. Mezera mezi čísly vždy odděluje částky. Nepoužívejte oddělovače tisíců ani označení měny. Výsledek se nezaokrouhluje na haléře.

```text
/total-discount: 12,5 %
200 80 -20
```

Toto zadání vrátí `227.5`. Stejné hodnoty s `/total-share` vrátí `32.5`. Aplikace rozumí i některým navazujícím příkazům bez uvedení názvu postupu.

```text
Úkoly:
- /sum: 200 80 -20
- Z této částky odečti 12,5 %. Vrať pouze výsledné číslo.
```

U `/discount-tax` a `/tax-only` napište na první řádek dvě sazby oddělené mezerou. První je sleva, druhá daň. Obě zadejte v rozmezí 0 až 100 % s nejvýše dvěma desetinnými místy. Níže zadejte částky před slevou a daní. Zaokrouhluje se jen konečný výsledek na setiny, přesná polovina směrem od nuly.

```text
/discount-tax: 12,5 % 21 %
100 -0,05
```

Celková cena je `105.82`. Příkaz `/tax-only` se stejnými hodnotami vrátí `18.37`.

Pro jednu fakturu použijte TSV s hlavičkou nebo JSONL s jedním objektem na řádek. Hodnoty všech pěti povinných polí jsou textové. Každá položka má vlastní `id`, částku před slevou a daní `amount`, měnu `currency` ve tvaru tří velkých písmen, procentní slevu `discount` a procentní sazbu `tax`. Slevy se mohou lišit, měna a sazba daně musí být společné. Částky i procenta mohou mít nejvýše dvě desetinná místa. Daň se počítá až ze součtu a zaokrouhluje se jen konečný výsledek na setiny, poloviny směrem od nuly.

```text
/invoice-total-jsonl:
{"id":"A","amount":"10","currency":"CZK","discount":"10%","tax":"21%"}
{"id":"B","amount":"5","currency":"CZK","discount":"20%","tax":"21%"}
```

Výsledek je `15.73`. Příkaz `/invoice-tax-jsonl` pro stejná data vrátí `2.73`. Opakované shodné řádky se počítají jen jednou. Rozdíl u stejného ID i v doplňkovém sloupci výpočet zastaví. Samostatné hodnoty `null` v JSONL se přeskočí.

U přehledů počtu vratek se každé záporné `qty` počítá jako jedna událost bez ohledu na hmotnost. Vstup obsahuje `id`, `team`, `sku`, celé `qty` a jednotku `unit` (g, kg nebo t). Varianta s filtrem potřebuje také stav `status` na všech řádcích. Například dva různé záznamy stejného týmu s hodnotami −3 kg a −200 g dávají počet 2.

U přehledů chybných pohybů přidejte k polím `id`, `sku`, `qty` a `unit` také `status` s hodnotou `ok` nebo `error`. Před výběrem chyb se ověří všechny řádky včetně jednotek (g, kg, t) a shody každého opakovaného ID. Stejná událost se započítá pouze jednou.

Příkazy `/stock-net`, `/stock-net-tsv` a `/sum-qty` kontrolují jednotky pro každé SKU samostatně. Pokud u některého záznamu stejného SKU uvedete `unit`, musí ji se stejnou hodnotou obsahovat i ostatní záznamy tohoto SKU.

Pro pohyby s různými jednotkami použijte `mass-net` nebo `mass-returns`. Vyžadují textová pole `id`, `sku`, celočíselné `qty` a jednotku `unit` ve tvaru `g`, `kg` nebo `t`. Kladná množství znamenají příjem, záporná vratku. Kontrola ID předchází převodu i výběru vratek. Záznamy se stejným ID a rozdílným zápisem hmotnosti jsou rozporné i při shodě počtu gramů. Opakované klíče ve vstupních objektech JSON výpočet zastaví.

Například pro export se dvěma pohyby

```jsonl
{"id":"S1","sku":"K","qty":2,"unit":"kg"}
{"id":"S2","sku":"K","qty":-300,"unit":"g"}
```

vrátí `/mass-net` výsledek `{"K":1700}` a `/mass-returns` výsledek `{"K":300}`.

U skladových pohybů a incidentů použijte JSONL nebo variantu `-tsv` s hlavičkou. Přesná opakování téhož ID se započítají jednou. Rozdílné údaje u stejného ID zastaví celý výpočet, i když jde jen o změnu v doplňkovém sloupci. V JSONL se vynechávají prázdné řádky a hodnoty `null`.

První tři příkazy ignorují prázdné řádky a mezery na okrajích. Oba exporty vyžadují vstup do 128 KiB. Ostatní postupy včetně všech čtyř procentních výpočtů umožňují číst přílohy do 64 MiB po částech. U číselných vstupů je povolen jeden podpis UTF-8 (BOM) na začátku souboru. Při seskupování platí limit jednoho milionu různých položek. Výsledek smí mít nejvýše 128 KiB. U JSONL a TSV je limit jednoho řádku 128 KiB. Příklad z terminálu používá výhradně místní skripty.

```sh
onzy --script-only --input stavy.txt -- "Spočítej výskyty stavů"
```

**Pro správce knihovny** je určen samostatný příkaz `onzy --learn-procedures`. Spotřebovává kvótu zapnutých služeb Claude a ChatGPT. Nejprve znovu ověří místní a vestavěné postupy. Oběma službám předá jen chybějící cvičení z pevné sady v kódu. Pokud má všechna řešení, žádný model nezavolá. Nečte zadání z historie ani osobní dokumenty. Každý návrh musí používat povolené operace a projít kontrolou na nezveřejněných příkladech. Při shodě chyb obou modelů nebo chybějícím řešení se neúplná sada neuloží.

Po získání nových řešení uloží ověřenou sadu v aktuálním profilu do `learned-procedures.json` a vypíše ji na standardní výstup. Pro sdílení s dalšími uživateli zkontrolujte tento výstup v samostatném souboru, nahraďte jím `src/scripts/verified.json` a spusťte `scripts/test.sh`. Výstup nepřesměrovávejte přímo do zdrojového souboru, protože při neúspěchu by se vyprázdnil. Uživatelé získají zkontrolovanou sadu s novým sestavením. Žádné konverzace se mezi profily nesynchronizují.

### Přesné vyhodnocení limitů

Skript `/threshold-code` rozpozná i některé běžné formulace v češtině a angličtině. Pro celočíselný podíl vad porovnává součiny bez zaokrouhlení. Pro stav a naměřenou hodnotu rozlišuje spojky „a“ a „nebo“ a vyžaduje shodné jednotky. Při shodě s limitem není splněna podmínka „přesáhne“. Kódy musí být dvě různá slova o 2 až 32 znacích, začínat velkým písmenem A–Z a obsahovat jen velká písmena A–Z, číslice nebo podtržítko. Při dalších podmínkách nebo nejednoznačnosti se automatický skript nepoužije.

```sh
onzy --script-only -- "250 ks, z toho 8 vadných. Pokud podíl vad přesáhne 3 %, vrať STOP, jinak OK. Vrať pouze kód."
```

### Souběžné skripty a modely

OnZy rozpozná také některé obměny ověřených příkazů, například „Prosím, spočítej četnosti stavů“ nebo „Could you please clean and sort product codes?“. U přílohy můžete doplnit „v přiloženém souboru“. Samostatný skript musí pokrýt celé zadání. Pro úlohu s dalším požadavkem, například vysvětlením příčin, použijte samostatné body.

Pokud mají nezávislé body předem určené skripty a k dispozici je jediný lokální model, OnZy je mimo režim High rozdělí přímo. Model řeší zbývající textové body a provádí závěrečnou kontrolu. Odpadá jedno volání pro výběr pracovníka.

V chatu bez připojené složky, nástrojů, příloh a pravidel Bible můžete poslat dva až šest nezávislých bodů. Každý bod napište na vlastní řádek, například

```text
Nezávislé úkoly:
- Spočítej slova: červená modrá zelená
- Napiš jen název hlavního města Francie.
- Sečti čísla: 18 24
```

V **Průběhu** jsou skripty vpravo žlutě. Ukázku spustíte tlačítkem **Přehrát ukázku**. Skripty mohou běžet současně až se třemi modely. Lokální model běží vždy jen jeden. Závislé části čekají na své podklady.

Pokud všechny body odpovídají známým skriptům, OnZy je spustí přímo bez modelu. U rozpoznaného smíšeného seznamu dostane koordinátor názvy skriptů a body určené modelům. Výsledky skriptů se do odpovědi vkládají přímo v pořadí zadání. Závěrečná kontrola může opravit textové odpovědi. Pokud vrátí neplatný formát, OnZy zachová původní odpovědi pracovníků. U volně psaného zadání může koordinátor dostat celé zadání.

### Nabídka v chatu

V desktopovém chatu zkuste napsat `Vyčisti seznam:` a pod něj vložit řádky se jmény. OnZy rozpoznává konkrétní české a anglické formulace i kombinace názvů kroků. Nabídne odpovídající postup a zobrazí vybraný kontrolní model. Napište **Ano** nebo klikněte na **Ano, vytvořit a spustit**. Odpověď **Ne** vrátí původní zadání do editoru. Nabídka funguje bez aktivní Bible, pracovního adresáře, nástrojů a paralelního režimu. Při výběru má přednost povolený lokální model.

U podporovaných řádkových dat kontroluje model první 3 záznamy, poté 32 a nakonec výsledek. Krátké vstupy mají méně kontrol. U CSV se pro kontrolu počtu nebo statistik předávají pouze souhrny ze dvou výpočtů. U jiných postupů může model dostat až 240 znaků vstupu a výsledku za kontrolu. U citlivých údajů zvolte lokální model. První kontrola spotřebuje tokeny. Po úspěchu lze shodný uložený postup opakovat bez dalšího volání modelu.

OnZy skládá skripty z povolených operací v Rustu. Umí vyzkoušet osm rozšíření vstupního formátu a omezené změny postupu. Při opravě začne znovu od prvního vzorku, nejvýše dvakrát. Pokud výsledek neprojde kontrolou, nový skript se neuloží. Naučená rozšíření můžete v záložce Skripty vypnout.

U podporovaných výpočtů, počítání položek a čištění seznamů ověří OnZy celý právě zpracovaný vstup druhým výpočtem v Rustu. Rozpor zablokuje výsledek ještě před předáním modelu. Pokud model rozpor ohlásí i přes shodu obou výpočtů, dostane jednou čisté porovnání obou hodnot. Bez potvrzení se nový skript neuloží. U operací bez druhého výpočtu zůstává kontrola omezená na náhled.

V režimu souběžné práce může OnZy rozdělit dvě nezávislé textové části mezi různé dostupné pracovníky, i když plánovač vybral stejného pracovníka dvakrát. Skripty mohou běžet při práci modelu. Místní modely se nadále v paměti střídají po jednom.

U krátkých rozhodovacích úloh s hranicemi včetně může OnZy doplnit počet hodnot mimo rozsah. Celá čísla s jednotkou psanou zvlášť převede u hmotnosti, délky a času na stejnou jednotku. Při nejasném zápisu nebo neslučitelných jednotkách pomocný výpočet vynechá. Konečné rozhodnutí provádí model.

### Větší vstupy

K příkazu lze místo textu přiložit jeden soubor UTF-8 ve formátu TXT, MD, CSV, TSV, JSON nebo JSONL. Například `/csv-stats` nebo příkaz terminálu `onzy --input export.csv /csv-stats` spočítá počet, minimum, maximum, průměr a součet posledního sloupce tabulky s hlavičkou. Tento sloupec musí obsahovat čísla. Pro české exporty se středníkem lze použít desetinnou čárku.

Pro vstupy do 64 MiB je k dispozici 15 úvodních operací `words`, `chars`, `bytes`, `lines`, `letters`, `sum`, `mean`, `min`, `max`, `range`, `sha256`, `csv-count`, `csv-headers`, `csv-stats` a `csv-stats-grouped`. Poslední varianta přijímá i částky s tisíci oddělenými mezerou, například `1 234,50`. Fungují také kombinace `unique|lines`, `nonempty|lines` a `word-list|unique|lines` s omezením počtu položek. Běžné skripty a mezivýsledky jsou omezeny na 128 KiB. Přímý příkaz s lomítkem zpracuje vstup doslova i v projektu s Biblí. Operace nemají přístup k síti ani systémovým příkazům.

Živé testy používají samostatné dočasné profily. Název v proměnné `ONZY_SCRIPT_MODEL` musí odpovídat nainstalovanému modelu Ollama. Každý příkaz spusťte zvlášť.

```sh
export ONZY_SCRIPT_MODEL='gemma4:e4b'
cargo test --locked --lib live_guarded_pairs -- --ignored --nocapture
ONZY_TEAM=gemma4:e4b,ministral-3:3b,gpt-oss:20b ONZY_COLD_CHAIN=1 cargo test --locked --bin onzy live_mixed_business -- --ignored --nocapture
ONZY_TEAM=gemma4:e4b,ministral-3:3b ONZY_PACKING=over cargo test --locked --bin onzy live_mixed_business -- --ignored --nocapture
cargo test --locked --bin onzy live_script_chat -- --ignored --nocapture
cargo test --locked --bin onzy live_chat_files -- --ignored --nocapture
cargo test --locked --bin onzy live_late_csv -- --ignored --nocapture
cargo test --locked --bin onzy live_mixed_script_chat -- --ignored --nocapture
ONZY_MIX_BULK=1 cargo test --locked --bin onzy live_mixed_script_chat -- --ignored --nocapture
cargo test --locked --lib scripts::live -- --ignored --nocapture --test-threads=1
```

## Bible projektu

V pravém panelu vedle **Průběhu** otevřete **Bibli**. Nahoře vidíte název složky OnZy. Každý požadavek napište na samostatný řádek a zvolte **Přidat** nebo stiskněte Enter. Shift + Enter vloží nový řádek. Najednou můžete vložit několik bodů. Celkový limit je 4 096 znaků.

- Kliknutím na bod jej upravíte. Nabídka **•••** slouží i k přesunutí a odebrání bodu. Volba **Vrátit** obnoví poslední změnu v dané Bibli.
- Každá složka OnZy má vlastní Bibli. Původní pravidla z Paměti projektu se zobrazí automaticky. **Nový úkol**, ⌘N na Macu i Ctrl+N ve Windows zachovají aktivní složku. Tlačítkem **+** u jiné složky začnete nový chat v ní. Chaty mimo složky mají samostatnou společnou Bibli **Mimo složky**.
- Uložená pravidla se připojí při odeslání nového zadání včetně pokračování v chatu z telefonu. Dostávají je zapojené modely při plánování, řešení i kontrole, včetně online služeb. Do Bible neukládejte hesla ani klíče. Přesun chatu změní pravidla pro příští zprávy. Probíhající úlohu ani starší odpovědi úprava nezmění.
- Volba **Vynechat jednou** u názvu složky vynechá pravidla pro jedno zadání. Změnu projektu nebo pravidel nelze uplatnit zpětně při obnově rozpracované úlohy.

## Průběh úlohy v OnZy 0.6.2

V pravém panelu zvolte **Průběh → Mapa**. V prázdném panelu klikněte na **Přehrát ukázku**, po dokončení úlohy na **Ukázka**. V horní nabídce si vyberte jeden z pěti scénářů z [videa](#videa-ze-záložky-průběh).

Ukázky přehrávají připravené události a nemění výběr modelů ani nastavení. **Zavřít** vás vrátí k vlastnímu záznamu. Když odešlete nový úkol, ukázku nahradí skutečné události. Počet modelů a postup při práci určuje plán úlohy a dostupné služby.

- Nahoře je řídicí model s hvězdou. Světelné impulzy postupují dolů k modelům, které právě pracují. Modrá označuje ChatGPT, oranžová až červená Claude, zelená Free a odstíny šedé Local. Souběžné kroky se otáčejí vedle sebe. Místní modely se střídají.
- Při předání práce se kruh předchozího modelu zklidní a po příchodu impulzu se roztočí další. Pokud krok převezme jiný model, kruh plynule změní barvu. V záložce **Modely** se zvýrazní řádky právě pracujících modelů.
- Pod volbami **Mapa** a **Kroky** najdete souhrn známých kroků. Během práce mohou přibýt další, třeba volání nástrojů. Při přehrávání ukazují počty i čas stav ve vybraném okamžiku.
- Přerušované spoje u čekajících kroků ukazují plán. Další řada může navazovat na několik výsledků. Nezávislé řešení dostává původní zadání přímo od koordinátora. Větve se sbíhají dole při závěrečné kontrole. Samotná shoda modelů nedokazuje správnost odpovědi.
- U požadavků na Playwright, Graphify, práci s dokumenty a další nástroje vidíte druh operace. Konektory a místní instalace mají samostatný přehled. Mapa zachytí operace řízené OnZy. Modely mohou mít i interní činnosti, které jejich rozhraní nezveřejní.
- V **Krocích** najdete čas, pořadí, stav a návaznosti. Po 45 sekundách bez nových údajů se během práce objeví upozornění. **Zastavit** požádá o zrušení běhu. **Přehrát** zobrazí dokončené kroky ve zkráceném čase bez dalšího volání služeb. Kliknutím na krok záznam pozastavíte.
- Přehled v paměti obsahuje nejvýše 160 posledních událostí daného běhu bez zadání, obsahu odpovědí a parametrů nástrojů. Nová úloha jej nahradí. Ukládání vlastních konverzací funguje dál.
- V **Nastavení → Obecné** lze omezit pohyb paprsků, kruhů a počítadel. V **Nastavení → Modely a effort** můžete upřednostnit zapnuté pomocníky Local a Free i před dosažením 80 % kvóty. U krátkých samostatných textových úloh tím také omezíte počty dílčích volání. Volba nemění řídicí model. Plánování, kontrola, testy a další služby mohou dál čerpat kvótu.

## Obnova úkolů a kontroly

- **Modely → Test** spustí jedenáct kontrol v oddělených dočasných profilech. Zkoušejí spuštění skriptu bez modelu, opakované použití uloženého postupu, úpravu více souborů místním agentem, odmítnutí chybného JSONu, opravu a vrácení změny, rozdělení a zastavení úlohy v Průběhu, přerušení po čtyřech krocích, samotné zopakování závěrečné kontroly, chyby sítě a oprávnění na místním serveru, oba limity, izolaci paměti složek, nezávislé řešení, dokumenty a ukládání českého diktátu. Používají zkušební odpovědi a textové úseky, bez přístupu k mikrofonu nebo domácnosti. Následují skutečné dotazy na dostupné textové modely a kontrola instalace médií. Souhrn zůstane do dalšího testu nebo ukončení aplikace v nabídce **Výsledky posledního testu**. Do historie se nepřidá. Živé dotazy čerpají kvóty.
- **Pokračovat od posledního hotového kroku** najdete u přerušeného textového úkolu v historii. OnZy obnoví místně uložený plán, výsledky a kontext. Pokud schází jen závěrečná kontrola, nabídne její zopakování. Použije pouze modely povolené původně i nyní. Změna pravidel nebo přesun úkolu vyžaduje nové zadání. Zápisy do projektu, ovládání počítače a webové akce se automaticky neopakují.
- **Limity.** Při využití alespoň 80 % známé kvóty hlavního modelu OnZy upřednostní zapnuté pomocníky Free a Local pro přípravu. Z posledních 32 kontrol obdobných úloh odhaduje rozsah potřebných tokenů. Jde o odhad bez garance dostupnosti. Při známém čase obnovení limitu můžete pokračování odložit. Během čekání ponechte aplikaci spuštěnou.
- **Bibli projektu** otevřete také pravým tlačítkem na složce nebo u zadání ve složce.
- **Nezávislé řešení.** U velmi náročných textových úloh se dvěma či více modely může další model samostatně vyřešit původní zadání bez první odpovědi. Koordinátor obdrží oba výstupy a pokyn k ověření rozdílů. Shoda sama správnost nezaručuje. Další dotaz lze vypnout v **Nastavení → Modely a effort**.
- **+ Dokument** přijímá PDF, DOCX, PPTX, TXT, CSV a MD. Přiložte nejvýše šest souborů po 64 MiB bez dalších nástrojů a fotografií. OnZy lokálně vybere až osm odpovídajících částí z každého dokumentu nebo po zaškrtnutí **Celý dokument** zpracuje všechny části. Při větším objemu přibudou dotazy na výtahy, celkem nejvýše 120 bloků. Odkazy označují stránky PDF, snímky prezentace nebo textové oddíly. Skeny a grafy vyžadují zvláštní kontrolu. Vybraný obsah dostanou zapnuté modely, pro místní zpracování zvolte pouze Local.
- **Diktování.** Dokončené úseky se ukládají do posledního místního konceptu. Po přerušení se ve stejném vlákně nabízí **Obnovit diktát**. Před odesláním text upravte. V nabídce **Nastavení → Konektory a hlas** najdete vlastní slovník. Dostupnost řeči závisí na systému. Windows používá nastavený jazyk řeči, Mac vyžádá češtinu.
- **Otestovat připojení** v konektorech samostatně ověří čtení Home Assistantu nebo přístup k vybranému repozitáři GitHubu. U MCP načtěte stav a nástroje příslušného profilu.

## Konektory, pluginy a dovednosti

V nabídce **Konektory a hlas → Otevřít konektory** zvolte Claude nebo ChatGPT, účet a **Načíst z účtu**. Každý profil používá vlastní nativní nastavení. Načítání může spustit místní MCP servery. Otevřený seznam bez vybraného konektoru se obnovuje po dvou minutách. Katalog aplikací obnovte ručně.

- **Claude Code** zpřístupňuje připojené služby, pluginy a příkazy. Zadání zpracuje Sonnet. U každého požadavku nástroje zkontrolujte obsah před potvrzením.
- **ChatGPT přes Codex** nabízí dynamický seznam serverů a nástrojů. Vyberte nástroj a zadejte parametry JSON ručně, nebo si je nechte připravit z textu přes ChatGPT. Příprava čerpá limit. Volání služby potvrďte až po kontrole parametrů. Výsledek se zobrazí v náhledu.
- **Pluginy** se instalují podle identifikátoru `plugin@marketplace` z tržišť zvoleného klienta. Instalujte pouze důvěryhodné pluginy. Mohou spouštět vlastní kód. V Claude je lze zapnout i vypnout. V Codexu lze měnit aktivní dovednosti.
- **Home Assistant** vyžaduje [aktivní integraci MCP](https://www.home-assistant.io/integrations/mcp_server/). V části *Home Assistant · místní síť* uložte základní URL svého serveru. V části *Přidat a spravovat MCP* zvolte *Přidat* a *Přihlásit*. Pro místní síť použijte nativní klienty. Pro samotné čtení stavů lze použít i token z profilu HA. Zadávejte ho pouze do maskovaného pole, nikdy do chatu. Použijte HTTPS, pokud je dostupné. Přes HTTP se token přenáší nešifrovaně.
- **GitHub** lze připojit pomocí předvolby MCP nebo načítat repozitáře, issues a pull requesty přes přihlášené [GitHub CLI](https://cli.github.com/) nezávisle na účtech AI.

OnZy pracuje se službami a oprávněními, které [Claude Code](https://code.claude.com/docs/en/mcp) a [Codex](https://developers.openai.com/codex/app-server/) poskytují. Konfigurace MCP v místním klientovi se automaticky nepřenáší do druhého poskytovatele ani do webového účtu. Nové služby v katalogu mohou vyžadovat připojení na webu nebo souhlas správce. OnZy nepřenáší přihlašovací údaje mezi účty.

## Instalace na Macu

Pro macOS 26 a novější na čipech Apple Silicon si ve [posledním stabilním vydání](https://github.com/OnZyOn/OnZy/releases/latest) vyberte jednu z následujících možností podle dostupných souborů.

- **macOS-Installer.zip** – rozbalte archiv. Nejdříve otevřete **1 – Začněte zde** a poté přiložený PKG.
- **PKG** – otevřete instalační balíček a zvolte **Pokračovat → Instalovat**. Instalátor umístí OnZy do Aplikací. Může vyžadovat potvrzení správce.
- **DMG** – otevřete obraz disku a návod **1 – Začněte zde**. Přetáhněte OnZy na zástupce **Aplikace** a obraz vysuňte.
- **ZIP** – rozbalte archiv s aplikací a přetáhněte ji do Aplikací. Archivy označené „source“ obsahují zdrojový kód.

Otevřete OnZy ve Finderu ze složky **Aplikace**.

### Když Apple nemůže ověřit aplikaci nebo instalátor

Vydání bez certifikátu Developer ID a notarizace může macOS zablokovat už při otevření instalačního balíčku. Následující postup použijte jen pro ověřený soubor OnZy, jehož zdroji důvěřujete.

1. V upozornění klikněte na **Hotovo**.
2. Otevřete ** → Nastavení systému → Soukromí a zabezpečení**.
3. Dole u názvu zablokovaného souboru zvolte **Přesto otevřít**. Pokud tlačítko chybí, zopakujte pokus o otevření a vraťte se do nastavení.
4. Potvrďte totožnost a klikněte na **Otevřít**. U PKG dokončete instalaci.

Pokud systém hlásí škodlivý kód nebo poškozený soubor, zastavte instalaci. [Podrobnosti a obrázky na webu Apple](https://support.apple.com/cs-cz/102445).

## Windows 10 a 11

Spusťte instalátor s koncovkou `-Windows-x64-Setup.exe` nebo rozbalte přenosný ZIP a spusťte `OnZy.exe`. [Návod, požadavky a rozdíly oproti Macu](WINDOWS.md).

Na Windows s Rustem a Microsoft C++ Build Tools sestavíte vývojovou verzi pomocí `cargo build --locked --release`. Pro média spusťte také `cargo build --manifest-path media/Cargo.toml --locked --release` a zkopírujte `media/target/release/onzy_media.dll` jako `target/release/onzy_media.pyd`. Testy spustíte přes `cargo test --locked --release`.

Pro vytvoření instalátoru a ZIPu na Macu potřebujete MinGW-w64, NSIS, Python 3, dokumentaci Rustu a cíl `rustup target add x86_64-pc-windows-gnu`. Spusťte `scripts/build-windows.sh`. Výstup najdete v `dist`.

## Jazyky

Všechny standardní instalátory a sestavení aplikace zahrnují angličtinu, češtinu, němčinu, španělštinu a francouzštinu. Kontrolu všech jazyků spustíte přes `cargo test --release --locked`. Jazykový balíček funguje bez připojení k internetu. Vlastní texty a hlášení externích služeb zůstávají v původním jazyce.

## Sestavení pro macOS

Na Macu s Xcode Command Line Tools a stabilním Rustem spusťte v kořeni repozitáře `scripts/build-app.sh`. Výsledkem je `dist/OnZy-0.6.12.zip`. Navazující příkaz `scripts/build-mac-installers.sh` vytvoří ze stejného ZIPu PKG s anglickým a českým průvodcem, DMG s návodem a kontrolní součty SHA-256. [Postup testování](#vývoj) najdete níže.

## První spuštění na čistém Macu

OnZy otevřete bez Claude, ChatGPT, Ollamy, Homebrew i Pythonu. V průvodci lze zvolit **Pokračovat do OnZy** a používat například prohlížeč. Průvodce znovu otevřete v Nastavení přes **Nastavit a nainstalovat služby**.

- Pro Claude a ChatGPT nabízí OnZy [Claude Code](https://code.claude.com/docs/en/setup) a [Codex CLI](https://github.com/openai/codex). Po instalaci přímo v průvodci zvolte **Přihlásit** u příslušné služby a dokončete přihlášení v prohlížeči.
- [Ollama](https://ollama.com/download/mac) se instaluje do ~/Applications. V katalogu vyberte **Stáhnout**. Pokud nástroj chybí, potvrďte jeho instalaci. OnZy jej spustí a naváže stahováním zvoleného modelu. Pro místní chat zvolte Free bez projektu.
- Pro modely z Hugging Face je k dispozici [uv](https://docs.astral.sh/uv/getting-started/installation/). Python a knihovny se připravují až se stažením modelu. Některé modely navíc vyžadují vlastní adaptér popsaný v LOCAL.md.
- Instalace vyžaduje internet a samostatné potvrzení. Pro nástroje příkazové řádky se spouštějí instalační skripty vydavatelů, které mohou změnit konfiguraci Terminálu. Při potížích otevřete **Návod** u dané služby.

Desktopové rozhraní egui, řízení úloh, příkazový řádek a modul pro média jsou napsané v Rustu. [Přehled migrace](MIGRACE.md) popisuje změny oproti verzi 0.3.

## Spuštění

Verze 0.6.12 na Macu sdílí profil s verzí 0.4. Při prvním spuštění bez dřívějšího importu se data importují z ~/Library/Application Support/OnZy 0.3 do samostatné složky OnZy 0.4. Připojené projekty zůstávají na původních cestách. Pro samostatný testovací profil nastavte ONZY_DATA na prázdný adresář.

## Modely a stahování

Panel Modely vychází z přihlášených účtů a úplných místních instalací se spouštěcím prostředím. Seznam pro ChatGPT se skládá z modelů vrácených účty přes Codex, u Gemini se ověřují varianty Medium a u Groq připojené klíče. Claude používá [Opus 5.6 a Sonnet 5.6](https://www.anthropic.com/claude-opus-5-6-and-sonnet-5-6) s přesnými identifikátory a pro Haiku ponechává verzi na Claude Code. Výběr v Effort a součty spotřeby zůstávají podle rodiny modelu. Copilot používá automatickou volbu. Dostupná kvóta se může změnit i po načtení seznamu. Pro ruční obnovení otevřete Účty a limity.

U Ollamy se průběh zobrazuje po vrstvách. U Hugging Face se odhaduje z velikosti souborů na disku. Rychlost a zbývající čas se zpřesňují během přenosu. U instalačních nástrojů, které neposkytují velikost ani stav přenosu, se zobrazuje jen probíhající krok.

V katalogu Free najdete i odkazy na webové služby. Ty se otevírají samostatně, mají vlastní cenové podmínky a neúčastní se automatického zpracování úloh.

## Aktualizace a kontakt

Od 0.6.7 zvolte **Aktualizovat a restartovat**. OnZy ověří velikost a SHA-256 balíčku, nahradí aplikaci na původním místě a znovu ji spustí. Dokončete nejdřív běžící úlohy a uložte rozepsané změny. Tlačítko **Pouze stáhnout a ověřit** ponechá balíček pro ruční instalaci ve složce Updates v profilu OnZy.

**První přechod z 0.6.6 a starších verzí** vyžaduje ještě jednu ruční instalaci. Ukončete starou verzi. Na Macu nainstalujte `OnZy.app` do stejné složky Aplikace jako dříve. Při spuštění můžete ověřené starší kopie s číslem verze přesunout najednou do koše. Historie, nastavení i stažené modely zůstávají mimo balíček. Další aktualizace používají stejný název `OnZy.app`. Pokud do této složky nemáte právo zápisu, použijte PKG.

OnZy kontroluje stabilní vydání na [GitHubu](https://github.com/OnZyOn/OnZy/releases/latest) při spuštění a potom každých 24 hodin. Kontrolu můžete spustit v **Nastavení → Obecné → Aktualizace**. Pokud vydání neobsahuje vhodný balíček s kontrolním součtem, můžete otevřít stránku vydání. Režim ONZY_OFFLINE automatickou i ruční kontrolu vypne.

Pro vydání změňte verzi v Cargo.toml, aktualizujte Cargo.lock a sestavte aplikaci. V GitHub Releases publikujte stabilní vydání se stejnou verzí, například v0.6.2, a přiložte instalační ZIP. Samotné odeslání změn do repozitáře upozornění nevyvolá.

Kliknutím na podpis vpravo dole zobrazíte kontakt na autora. Adresu můžete zkopírovat nebo otevřít v poštovní aplikaci.

## Účty a modely

V nastavení povolte jen služby, kterým chcete svěřit zadání včetně kontextu. Při chybě může úkol převzít další povolená služba. Podle výběru potřebujete nainstalovaný nástroj codex, claude, agy, copilot nebo Ollama.

V panelu **Účty** použijte **Přidat účet** nebo **Odhlásit** u příslušného profilu. První profil sdílíte s Terminálem. Další profily mají samostatné adresáře pro [Claude Code](https://code.claude.com/docs/en/env-vars) a [Codex](https://developers.openai.com/codex/auth). Přihlášení spravuje příslušný nástroj.

Při více profilech má přednost první dostupný účet s volným pětihodinovým i týdenním limitem. Po vyčerpání limitu přejde výběr na další dostupný profil. Po obnově limitu má opět přednost první účet. Zobrazení využití závisí na údajích služby. Operace agenta s možnými vedlejšími účinky se nemusí automaticky zopakovat.

**Katalog** nabízí jednotlivá stažení. **Local** zobrazuje stažené modely. Podrobnosti o nárocích a dalších závislostech jsou v [návodu Local](LOCAL.md).

### Bezplatné online modely

V **Modely → Free → Katalog** vyberte **Přidat**. Použijte [API klíč Groq](https://console.groq.com/keys) z organizace s tarifem **Free** bez platební metody. Ověřte si [tarif](https://console.groq.com/settings/billing) před připojením. OnZy ověřuje dostupnost modelu, tarif z klíče nerozpozná. Klíče placených organizací mohou způsobit poplatky. Před změnou tarifu modely odhlaste. Klíče jsou uložené v Klíčence macOS samostatně pro každý model. Klíče OpenRouteru se nepoužívají a lze je v katalogu místně odebrat.

Groq nabízí [bezplatné kvóty](https://console.groq.com/docs/rate-limits) pro GPT-OSS 120B, Qwen 3.8 27B a GPT-OSS 20B. Zadání a kontext obdrží vybraný poskytovatel. Nevkládejte citlivé údaje.

V režimu **Free** se ve výchozím stavu pro textový chat používají připojené modely Groq, Gemini bez dokupování kreditů a Local. Po ručním zapnutí Claude, ChatGPT nebo Copilotu mohou úlohy čerpat předplatné. Po vyčerpání dostupných možností se úloha zastaví.

**Test** prověří všechny modely povolených služeb odspodu nahoru bez ohledu na režim Effort i zapnutí modelu pro běžné úlohy. Může čerpat placené kvóty i ve Free a Custom. U místních mediálních modelů ověří instalaci.

## Výběr modelů podle režimu

Vpravo v panelu **Modely** kliknutím na název textového modelu nebo na barevnou značku přepnete jeho účast. Každý režim Free, Medium, High a Custom ukládá vlastní volby. Custom začíná prázdný. Ve Free aplikace vyžádá potvrzení před zapnutím služby s předplatným. Pro projekty a obrázky se zvýrazní jen modely, které daný vstup podporují.

Hvězdu získá nejvýše umístěný vhodný zapnutý model služby zvolené přepínačem **Claude / ChatGPT**. Pokud vybraná služba nemá vhodný zapnutý model, vybírá se z ostatních povolených služeb. V čistě místním týmu má pro kontrolu přednost gpt-oss:20b a malý ministral-3:3b je na konci. Filtr služeb výběr nemění.

### Jak OnZy rozděluje práci

Ještě před prvním dotazem na model OnZy na počítači odhadne náročnost a rozpozná například psaní textu, analýzu nebo programování. Zohlední kontext, přílohy, práci se soubory a návaznost kroků. Jde o odhad podle pravidel, který se může splést.

- U krátkého samostatného textu nebo pozdravu může odpověď i kontrolu zvládnout jediné volání menšího zapnutého modelu. OnZy může vybrat místní Gemmu, Haiku v rámci Claude nebo Lunu v rámci ChatGPT. Režim High, přiřazení rolí, návazné dotazy, přílohy a projektové úkoly tuto zkratku nepoužívají. U Custom se změna týká místního výběru nebo výslovně zapnuté úsporné přípravy. Při chybě může přijít na řadu původní řídicí model.
- Jednoznačné celočíselné výrazy a některé převody velikosti písmen vyřeší přímo OnZy. U krátkého týmového výpočtu může pracovník předat výraz. OnZy ověří, že čísla odpovídají zadání, a spočítá součet nebo rozdíl v Rustu. Význam operací stále posuzuje řídicí model.
- Místní projektový agent nejprve hledá výslovně pojmenovanou funkci v pracovní kopii. Pokud se celá definice i všechny odkazy vejdou do kontextu, nemusí se na jejich umístění ptát modelu. Mezi bezprostředně navazujícími kroky může OnZy podržet stejný model v paměti až tři sekundy pomocí [nastavení `keep_alive` v Ollamě](https://docs.ollama.com/faq#how-do-i-keep-a-model-loaded-in-memory-or-make-it-unload-immediately). Při dokončení ho uvolní. Lokální modely se nadále spouštějí jednotlivě.
- U složitějšího zadání OnZy seřadí povolené pracovníky podle druhu úlohy. Pro náročné rozbory upřednostní například Opus nebo Astru, pro kód Sonnet, Sol nebo Copilot. Předvolby pro konkrétní druh práce mají přednost před bodováním.
- Model s hvězdou dostane celé zadání i doporučení. Může přiřazení upravit a nakonec zkontroluje odpověď. Plánování a kontrola spotřebovávají další tokeny. Pokud plán nelze přečíst, aplikace předá ostatním samostatné body nebo celé zadání. Zápis do projektu provádí jeden agent.

Nové instalace používají pravidla a souhrnné počty pokusů a správných řešení z testů dvojic na umělých úlohách v `src/routing_evidence.json`. Výsledek patří vždy dané dvojici, její roli a druhu práce. Jediný pokus skóre nemění. Malý vzorek není zárukou správnosti. Ve vlastním profilu OnZy od třetího pokusu zohledňuje také dobu odezvy, chyby a průměrnou spotřebu tokenů u obdobných úloh. Tyto ukazatele neměří věcnou správnost. Soubor `routing-stats.json` obsahuje jen označení modelů a druhů práce, počty, součty tokenů a časy. Nikam se automaticky neposílá. Pro vynulování místních statistik zavřete aplikaci a smažte tento soubor z datové složky. Historie úloh zůstane zachovaná.

Nad seznamem modelů můžete zaškrtnout Graphify i Playwright současně. Vyberte jednu složku projektu, vyplňte povolenou doménu a do zadání vložte úplnou adresu webu. Prohlížeč pracuje odděleně od projektu. Po ukončení webové části dostane model s hvězdou její výsledek spolu s mapou projektu. V terminálu použijte oba přepínače `--skill graphify --skill playwright`. V telefonu změňte Effort v pravém horním rohu. Volba se ukládá společně s aplikací na počítači a platí pro další zadání.

## Souběžné zpracování

V textovém chatu bez projektu, příloh a dovedností zapněte **Souběžně** pro jednu zprávu. V terminálu použijte přepínač --parallel. OnZy využije jen zapnuté modely aktuálního režimu. Vypnuté služby vynechá. Historii konverzace nepřikládá.

V samostatném chatu může OnZy rozeznat nezávislé body automaticky. Napište společný pokyn zakončený dvojtečkou a 2 až 6 odrážek. Nový řádek vložíte pomocí Shift+Enter. Před plánováním OnZy doporučí pracovníka pro každý bod. Současně smějí pracovat až tři různí pracovníci, z toho nejvýše jeden místní model. Navazující krok může začít hned, jak má potřebné výsledky a volného pracovníka. Při chybě může bod převzít jiný povolený model. Při výslovném použití volby **Souběžně** u takto rozděleného seznamu dostane pracovník společný pokyn a vlastní bod.

V připojeném projektu může Agent rozdělit analýzu až mezi tři modely, které mají soubory jen pro čtení. U jednoduché úpravy může jeden model projekt prozkoumat i upravit v jediném volání. Změny připravuje vždy jeden agent a výsledek kontroluje model s hvězdou. Výslovně určené pořadí, úlohy s obrázky a ovládání webu nebo počítače zůstávají sériové.

Při zapnutém střídání mají v rámci zvolené služby a úrovně přednost méně využité modely. Zkouška všech modelů ověřuje i jednotlivé varianty GPT. Tlačítko **Test** nahoře v záložce **Modely** spustí kontrolu všech povolených textových modelů a ověří instalaci místních modelů pro média. Zelená fajfka značí úspěch. Kliknutím na červený křížek zjistíte důvod selhání. Značky po minutě od dokončení celé kontroly zmizí.

## Vývoj

Použijte aktuální stabilní Rust s komponentami rustfmt a clippy a nástroje Xcode Command Line Tools. V kořeni projektu spusťte následující příkazy.

```sh
scripts/test.sh
scripts/build-app.sh
target/release/onzy --help
```

Skript pro sestavení připraví aplikaci v uživatelské cache a archiv v dist. Při nastavení ONZY_OUTPUT uloží aplikaci do zvoleného adresáře a vynechá ZIP. CLI najdete také v Contents/MacOS/onzy-cli uvnitř aplikace.

## Vydání pro macOS

Běžný `scripts/build-app.sh` vytváří místní balíček s podpisem ad hoc. Pro distribuci mimo App Store slouží `scripts/release.sh`. Tento skript **odesílá podepsanou aplikaci společnosti Apple k notarizaci**. GitHub zůstává samostatným krokem.

1. Na Macu s Apple Silicon připravte Xcode s nástroji `notarytool` a `stapler`, certifikát Developer ID Application s privátním klíčem v Klíčence a dokumentaci Rustu (`rustup component add rust-docs`).
2. Profil pro notarizaci vytvořte interaktivně pomocí `xcrun notarytool store-credentials OnZy`. Do proměnné prostředí `ONZY_NOTARY_PROFILE` nastavte název profilu a do `ONZY_SIGN_ID` celý název identity včetně týmu podle `security find-identity -v -p codesigning`. Hesla ani privátní klíče do projektu neukládejte.
3. Po kontrole verze v Cargo.toml spusťte `scripts/release.sh`. Skript spustí testy, podepíše modul a aplikaci, připojí potvrzení od Apple a zkontroluje rozbalený ZIP pomocí Gatekeeperu. Nový archiv s kontrolním součtem uloží do `dist/release/` až po úspěšném ověření.
4. Vyzkoušejte instalaci ze staženého archivu na čistém Macu. Pro aktualizace použijte stabilní GitHub Release v repozitáři OnZyOn/OnZy se značkou odpovídající verzi, například `v0.6.2`. Přiložte ověřený ZIP a soubor SHA-256.

## Autorská práva

© 2026 Ondřej Zýka. Všechna práva k vlastnímu kódu vyhrazena. Podmínky převzatých součástí najdete v [licencích třetích stran](LICENCE-TRETICH-STRAN.md) a v přehledech závislostí pro [macOS](LICENCE-RUST.txt) a [Windows](LICENCE-WINDOWS.txt). Po změně závislostí aktualizujte seznam i odpovídající texty. Testy na Macu porovnávají jména a verze s výstupem Cargo pro oba balíčky.
