# OnZy 0.6.8 · macOS & Windows

[**Download · Stáhnout stabilní verzi pro Mac a Windows**](https://github.com/OnZyOn/OnZy/releases/latest) · [Telefon a ZeroTier](docs/telefon.md)

**English** · OnZy is a Rust desktop app for working with multiple AI models. A new profile starts with English selected. Choose your language before connecting services. OnZy supports English, Czech, German, Spanish and French. Change it anytime in **Settings → General → App language**. The paired phone follows your desktop. Switching languages keeps your chats, custom prompts and project rules intact.

**Čeština** · Před připojením služeb si u nového profilu vyberete jazyk. Výchozí volbou je angličtina. Starší české profily si zachovají češtinu. Jazyk změníte v **Nastavení → Obecné → Jazyk aplikace**. Připojený telefon přepne jazyk spolu s počítačem.

**Phone · Telefon** · Pair one browser in **Settings → Phone** on trusted Wi-Fi or a private ZeroTier network. Optional 30-day remote access reconnects when OnZy starts. Keep the computer awake and the desktop app running. [Návod pro telefon, vzdálený přístup a kontrolu spojení](docs/telefon.md)

V prohlížeči telefonu můžete pokračovat v chatu, měnit Effort i modely, používat šablony, sledovat průběh úloh a upravovat Bibli projektu. V **Nastavení → Telefon** vyberte Wi-Fi nebo ZeroTier a naskenujte jednorázový QR kód.

**OnZy 0.6.8 je multiplatformní aplikace v Rustu.**

OnZy spojuje chat, práci na projektech, vestavěný prohlížeč a lokální modely v jedné aplikaci pro macOS 26 na Apple Silicon a Windows 10/11 x64. Modely a služby si vyberete při prvním spuštění nebo později v nastavení.

![Hlavní okno OnZy](docs/onzy.png)

## Videa ze záložky Průběh

Kliknutím na náhled stáhnete celé video ve formátu MP4. První dvě ukázky používají zkušební data. Třetí přehrává skutečný průběh úlohy na třech místních modelech, zrychlený 3×.

| Souběžná práce | Pět způsobů spolupráce | Tři místní modely |
| :---: | :---: | :---: |
| [![Opus rozdělí úkol mezi tři modely a na konci zkontroluje výsledek](docs/prubeh-soubeh.gif)](https://github.com/OnZyOn/OnZy/releases/download/v0.6.2/OnZy-0.6.2-prubeh.mp4) | [![Sonnet a Gemini nejprve odpoví samostatně a potom si navzájem zkontrolují odpovědi](docs/prubeh-kontrola.gif)](https://github.com/OnZyOn/OnZy/releases/download/v0.6.2/OnZy-0.6.2-ukazky.mp4) | [![Gemma a Ministral se vystřídají při práci a gpt-oss převezme závěrečnou kontrolu](docs/prubeh-local.gif)](https://github.com/OnZyOn/OnZy/releases/download/v0.6.2/OnZy-0.6.2-Local.mp4) |
| [Rozdělení úkolu · 11 s](https://github.com/OnZyOn/OnZy/releases/download/v0.6.2/OnZy-0.6.2-prubeh.mp4) | [Všechny scénáře · 50 s](https://github.com/OnZyOn/OnZy/releases/download/v0.6.2/OnZy-0.6.2-ukazky.mp4) | [Záznam testu · 27 s](https://github.com/OnZyOn/OnZy/releases/download/v0.6.2/OnZy-0.6.2-Local.mp4) |

V prostředním videu začíná každých deset sekund další scénář. V čase **0:10** si dva modely kontrolují odpovědi, v **0:20** se zapojí Playwright a Graphify, v **0:30** přichází nezávislý druhý názor a v **0:40** přebírá úkol náhradní model.

## Chat a vytváření projektů

Odeslané zadání se hned zobrazí nahoře v chatu. Pod ním během práce vidíte aktivní modely, aktuální krok a případné čekání. Podrobnosti najdete v záložce **Průběh**.

Při zakládání projektu připojte na počítači cílovou složku a v panelu **Modely** zapněte dostupný model Claude nebo ChatGPT. Projektový agent pracuje v dočasné kopii. Po úspěšném dokončení OnZy automaticky zálohuje projekt a uloží změny do připojené složky, a to i v režimu **Custom**. Pod zadáním uvidíte cestu, počet uložených souborů a tlačítko **Ukázat projekt**. Pod odpovědí můžete použít **Vrátit změny úkolu**.

Pokud se některý cílový soubor mezitím změnil, OnZy zápis zastaví a zobrazí chybu. Ruční režim zapnete v nastavení volbou **Navrhovat změny souborů ke schválení**. Dříve vytvořené návrhy zůstávají ke schválení. U staršího zadání bez připojené složky použijte **Připojit složku a načíst zadání**, zkontrolujte text a odešlete jej znovu.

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

- **Modely → Test** spustí osm kontrol v oddělených dočasných profilech. Zkoušejí rozdělení a zastavení úlohy v Průběhu, přerušení po čtyřech krocích, samotné zopakování závěrečné kontroly, chyby sítě a oprávnění na místním serveru, oba limity, izolaci paměti složek, nezávislé řešení, dokumenty a ukládání českého diktátu. Používají zkušební odpovědi a textové úseky, bez přístupu k mikrofonu nebo domácnosti. Následují skutečné dotazy na dostupné textové modely a kontrola instalace médií. Souhrn zůstane do dalšího testu nebo ukončení aplikace v nabídce **Výsledky posledního testu**. Do historie se nepřidá. Živé dotazy čerpají kvóty.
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
- **Pluginy** se instalují podle identifikátoru \`plugin@marketplace\` z tržišť zvoleného klienta. Instalujte pouze důvěryhodné pluginy. Mohou spouštět vlastní kód. V Claude je lze zapnout i vypnout. V Codexu lze měnit aktivní dovednosti.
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

Na Macu s Xcode Command Line Tools a stabilním Rustem spusťte v kořeni repozitáře `scripts/build-app.sh`. Výsledkem je `dist/OnZy-0.6.8.zip`. Navazující příkaz `scripts/build-mac-installers.sh` vytvoří ze stejného ZIPu PKG s anglickým a českým průvodcem, DMG s návodem a kontrolní součty SHA-256. [Postup testování](#vývoj) najdete níže.

## První spuštění na čistém Macu

OnZy otevřete bez Claude, ChatGPT, Ollamy, Homebrew i Pythonu. V průvodci lze zvolit **Pokračovat do OnZy** a používat například prohlížeč. Průvodce znovu otevřete v Nastavení přes **Nastavit a nainstalovat služby**.

- Pro Claude a ChatGPT nabízí OnZy [Claude Code](https://code.claude.com/docs/en/setup) a [Codex CLI](https://github.com/openai/codex). Po instalaci přímo v průvodci zvolte **Přihlásit** u příslušné služby a dokončete přihlášení v prohlížeči.
- [Ollama](https://ollama.com/download/mac) se instaluje do ~/Applications. V katalogu vyberte **Stáhnout**. Pokud nástroj chybí, potvrďte jeho instalaci. OnZy jej spustí a naváže stahováním zvoleného modelu. Pro místní chat zvolte Free bez projektu.
- Pro modely z Hugging Face je k dispozici [uv](https://docs.astral.sh/uv/getting-started/installation/). Python a knihovny se připravují až se stažením modelu. Některé modely navíc vyžadují vlastní adaptér popsaný v LOCAL.md.
- Instalace vyžaduje internet a samostatné potvrzení. Pro nástroje příkazové řádky se spouštějí instalační skripty vydavatelů, které mohou změnit konfiguraci Terminálu. Při potížích otevřete **Návod** u dané služby.

Desktopové rozhraní egui, řízení úloh, příkazový řádek a modul pro média jsou napsané v Rustu. [Přehled migrace](MIGRACE.md) popisuje změny oproti verzi 0.3.

## Spuštění

Verze 0.6.8 na Macu sdílí profil s verzí 0.4. Při prvním spuštění bez dřívějšího importu se data importují z ~/Library/Application Support/OnZy 0.3 do samostatné složky OnZy 0.4. Připojené projekty zůstávají na původních cestách. Pro samostatný testovací profil nastavte ONZY_DATA na prázdný adresář.

## Modely a stahování

Panel Modely vychází z přihlášených účtů a úplných místních instalací se spouštěcím prostředím. Seznam pro ChatGPT se skládá z modelů vrácených účty přes Codex, u Gemini se ověřují varianty Medium a u Groq připojené klíče. Claude používá názvy rodin modelů, Copilot automatickou volbu. Dostupná kvóta se může změnit i po načtení seznamu. Pro ruční obnovení otevřete Účty a limity.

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

- U jednoduchého samostatného dotazu model s hvězdou odpoví a zkontroluje výsledek najednou. Jednoznačné celočíselné výrazy a některé převody velikosti písmen vyřeší přímo OnZy.
- U složitějšího zadání OnZy seřadí povolené pracovníky podle druhu úlohy. Pro náročné rozbory upřednostní například Opus nebo Astru, pro kód Sonnet, Sol nebo Copilot. Předvolby pro konkrétní druh práce mají přednost před bodováním.
- Model s hvězdou dostane celé zadání i doporučení. Může přiřazení upravit a nakonec zkontroluje odpověď. Plánování a kontrola spotřebovávají další tokeny. Pokud plán nelze přečíst, aplikace předá ostatním samostatné body nebo celé zadání. Zápis do projektu provádí jeden agent.

Nové instalace používají pravidla a souhrnné počty pokusů a správných řešení z testů dvojic na umělých úlohách v `src/routing_evidence.json`. Výsledek patří vždy dané dvojici, její roli a druhu práce. Jediný pokus skóre nemění. Malý vzorek není zárukou správnosti. Ve vlastním profilu OnZy od třetího pokusu zohledňuje také dobu odezvy a chyby volání jednotlivých pracovníků. Tyto ukazatele neměří věcnou správnost. Soubor `routing-stats.json` obsahuje jen označení modelů a druhů práce, počty a časy. Nikam se automaticky neposílá. Pro vynulování místních statistik zavřete aplikaci a smažte tento soubor z datové složky. Historie úloh zůstane zachovaná.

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
