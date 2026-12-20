# OnZy 0.4 pro macOS

## První spuštění na čistém Macu

OnZy otevřete bez Claude, ChatGPT, Ollamy, Homebrew i Pythonu. V průvodci lze zvolit **Pokračovat do OnZy** a používat například prohlížeč. Průvodce znovu otevřete v Nastavení přes **Nastavit a nainstalovat služby**.

- Pro Claude a ChatGPT nabízí OnZy [Claude Code](https://code.claude.com/docs/en/setup) a [Codex CLI](https://github.com/openai/codex). Po instalaci otevřete **Účty a přihlášení**, zvolte **Přihlásit** u příslušné služby a dokončete přihlášení v prohlížeči.
- [Ollama](https://ollama.com/download/mac) se instaluje do ~/Applications. Vyberte **Spustit**, potvrďte případný dotaz macOS a v katalogu stáhněte konkrétní model. Pro místní chat zvolte Free bez projektu.
- Pro modely z Hugging Face je k dispozici [uv](https://docs.astral.sh/uv/getting-started/installation/). Python a knihovny se připravují až se stažením modelu. Některé modely navíc vyžadují vlastní adaptér popsaný v LOCAL.md.
- Instalace vyžaduje internet a samostatné potvrzení. Pro nástroje příkazové řádky se spouštějí instalační skripty vydavatelů, které mohou změnit konfiguraci Terminálu. Při potížích otevřete **Návod** u dané služby.

Verze 0.3 zůstala v samostatné složce. Desktopová aplikace, CLI a modul pro média jsou v Rustu. Cargo sestavuje oba cíle. Pomocné shellové skripty spouštějí testy, podepisují a balí aplikaci. Telefon používá HTML a JavaScript.

## Rozhraní

Rustové rozhraní egui přebírá z 0.3 logo, světlou a tmavou paletu, výchozí rozměry okna 1240 × 780 bodů, šířku historie 276 bodů, sloupec odpovědí 720 bodů i rozmístění ovládacích prvků. Používá ikony macOS. Liší se vykreslení písma, navigační lišty, nastavení a systémových dialogů.

- Nastavení má devět sekcí v levém sloupci. Volby se ukládají při změně. Klávesou Esc nastavení zavřete. Vlastní prompt uložíte pod seznamem šablon a odeberete přes místní nabídku pravým tlačítkem.
- Vlevo najdete složky, historii, účty a nastavení. Modely, katalog a prompty najdete vpravo. Úkol lze přetáhnout na složku nebo přesunout místní nabídkou. Archivace umožňuje obnovení. Přesun do koše se týká záznamů konverzace, soubory projektu zůstávají na místě.
- V přehledu Modely přepnete mezi všemi službami a jednotlivými skupinami Claude, ChatGPT, Free a Local. Local ukazuje jen instalované modely. Pod názvem Claude a ChatGPT se u přihlášených účtů zobrazí tarif a dostupné údaje o využití. Tarif se načítá přímo od služby.
- Vpravo nahoře otevřete prompty, web, konektory, telefon nebo zabráníte uspání Macu. Panel promptů obsahuje původních devět šablon a dovednosti. Barevné kruhy v Modelech se rozkmitají při aktivitě odpovídajících modelů. Po vložení šablony můžete rovnou přepsat první údaj v hranatých závorkách.
- ⌘N zahájí nový úkol, ⌘R obnoví limity, ⌘. zastaví běh a ⌘, zobrazí nastavení. Enter odešle zadání, Shift+Enter vloží řádek. Odložený start vyžaduje otevřenou aplikaci. Můžete počkat 1 až 12 hodin nebo na pokles využití předplatného pod 10 %. Neznámé využití se nepovažuje za nulu.
- V záložce Modely se otáčením číslic zobrazuje součet včetně odhadu běžící úlohy. V nastavení je tento odhad označený ≈. OnZy vychází z textu a dostupných průběžných údajů služby. Když služba posílá jen hotové odpovědi, může do jejich přijetí zůstat vidět pouze odhad vstupu. Do historie se zapíšou údaje nahlášené službou po dokončení.
- U jednotlivých předplatných ukazují procenta vyčerpanou část limitu. Odpočet je do obnovy daného časového okna. Přesné datum najdete pod ukazatelem myši. Gemini může sdílet jednu kvótu mezi modely. Copilot zobrazí dostupné kvóty účtu přes account.getQuota. Chybějící údaje neznamenají nulovou spotřebu.
- Zkouška všech modelů prochází pravý seznam odspodu nahoru. Otestuje jednou každý povolený textový model včetně placených i při zvoleném Free. Poslední model zároveň ověří očíslované výsledky předchozích testů. Dostane jen čísla a označení chyb. OnZy porovná jeho závěr se záznamy testů. Vyžaduje přihlášení u používaných služeb a spuštěnou Ollamu pro místní textové modely. Modely pro média vyžadují specifické vstupy a do textové zkoušky nepatří.

## Projekty a vývoj

Agent v Medium a High nebo u připojených projektů pracuje v dočasné kopii. Automatický výběr lze vypnout v nastavení. Při zapnutém plánování více modelů či samostatném režimu návrhů mají přednost tyto režimy. Bez připojené složky se vytvoří projekt v datovém adresáři aplikace. CLI přijímá více výskytů volby --folder.

- Připojit lze až 12 projektů. V pracovní kopii se objeví jako projekt-1, projekt-2 a další. Specializované dovednosti pracují s hlavním projektem. Kopie zahrnuje běžné textové soubory do 1 MiB, celkem nejvýše 64 MiB. Skryté soubory, symbolické odkazy, binární data a sestavené výstupy se vynechávají.
- ChatGPT může měnit pracovní kopii. Claude předává návrhy souborů. Změny lze ukládat a vracet jednotlivě i společně. Před hromadným zápisem aplikace zkontroluje všechny dotčené soubory. Při konfliktu nic nepřepíše. U ručně zvoleného agenta lze zapnout automatické uložení pro jeden úkol.
- Před zápisem se zálohují běžné soubory včetně binárních a jejich přístupových práv, nejvýše 2 GB dohromady. Vynechávají se odkazy, chráněné cesty, .git, .build, DerivedData, node_modules, výstupy Cargo a balíčky aplikací. V konverzaci rozbalte **Záloha** a zvolte **Obnovit ze zálohy**. Obnova zkontroluje otisky souborů napříč projekty. Poslední záloha úkolu je dostupná do promazání starších verzí při překročení 2 GB nebo 30 dnů.
- V nastavení **Agent a MCP** můžete do ukončení OnZy povolit **Agent · celý Mac**. Platí jen pro ručně vybraného Agenta bez fotek. Potvrzujete úkol a každou akci, zápisy a příkazy dvakrát. Výstupy předáváte modelu. Příkazy běží v zsh bez přímého síťového přístupu a se zápisem omezeným na pracovní složku. Citlivé cesty jsou omezené. Pečlivě kontrolujte celý příkaz. Mimo připojené projekty se změny nezálohují. Během úkolu neupravujte projekt souběžně, do zálohy tohoto režimu se započítají všechny změny v projektu. Záznam rozhodnutí je v agent-audit.jsonl.
- Nová verze nepřepisuje nainstalovaný balíček v Applications. Místní konektory před vložením zobrazí náhled. Externí MCP lze povolit agentovi ChatGPT.

## Web, hlas a soukromí

- Hvězdička uloží nebo odebere aktuální stránku. Záložky najdete pod ikonou knih nebo v novém panelu. Můžete je hledat, upravit název, otevřít v dalším panelu nebo smazat. Soubor bookmarks.json obsahuje přesné adresy včetně parametrů a názvy stránek. Neukládejte soukromé přihlašovací odkazy.
- V prohlížeči slouží ⌘T pro nový panel, ⌘W pro zavření panelu, ⌘L pro adresu, ⌘D pro záložku, ⌘R pro obnovení a ⌘F pro hledání. Zkratky obsluhuje OnZy, při zaměření přímo ve WebKitu lze použít také tlačítka. Šířku panelu upravíte tažením okraje.
- V okně Konektory přejděte na **Konektory Claude**. Vyberte účet přihlášený přes Claude Code, přidejte služby v [katalogu Claude](https://claude.ai/connectors) nebo ve [správě připojení](https://claude.ai/customize/connectors) a zvolte **Načíst konektory**. Oprávnění musí mít tentýž účet a organizace. Katalog v dočasném prohlížeči má vlastní přihlášení. Pokud služba nepovolí přihlášení ve WebKitu, otevřete odkaz v systémovém prohlížeči.
- Seznam se načítá z Claude Code přes MCP. Nabídka závisí na účtu, pravidlech správce a [podpoře Claude Code](https://code.claude.com/docs/en/mcp#use-mcp-servers-from-claudeai). Vyžaduje CLI s podporou potvrzování nástrojů přes PreToolUse. Vývoj probíhal s verzí 2.1.345. Načtení i dotaz používají nastavení profilu včetně uživatelských automatizací a mohou spustit místní servery. Připojujte jen důvěryhodné služby.
- Vyberte službu, zadejte úkol a stiskněte **Spustit přes Claude**. Samostatný dotaz čerpá limit Sonnetu. Potvrzujete každou akci služby před provedením. Odmítnutí nebo zavření okna ukončí práci, dříve provedené akce zůstanou v platnosti. Výsledek můžete v náhledu upravit a vložit do chatu. OnZy zobrazuje textové výstupy nástrojů, interaktivní aplikace Claude a servery bez nástrojů vyžadují původní rozhraní.
- Ruční prohlížeč WebKit má dočasné panely. Na HTTPS otevřete Klíčenku, zadejte jméno a heslo a zvolte Uložit. Při vyplnění a smazání ověřuje macOS uživatele pomocí Touch ID nebo hesla k Macu. Vyplnění je omezeno na stejný web s jedním viditelným polem hesla a formulář neodesílá. Hesla z 0.3 se automaticky nepřenášejí. Nabídku zachycení hesla ze stránky nahrazuje ruční uložení.
- Dovednost Playwright vyžaduje playwright-cli a Chrome. Do zadání vložte úplnou adresu a v poli schváleného webu vyplňte doménu včetně případného portu. Model používá oddělené okno bez přihlášení z WebKitu. V aplikaci potvrzujete každou akci kromě čtení. Limit je deset kol. CLI poskytuje čtení stránky. Dialogy a výpis konzole z 0.3 nejsou dostupné.
- Hledání na Stack Overflow je volitelné. Automatické hledání posílá pouze rozpoznané výrazy z pevného seznamu technologií. Ruční hledání odesílá zadaný dotaz. Výpis uvádí zdroj a autora.
- Fotky přidejte přetažením, tlačítkem nebo přes ⌘V v zadání. Vision zpracuje text, kódy a kategorie přímo v Macu. Volba u fotek umožňuje předat modelu jen rozpoznaná data. Jinak obdrží ChatGPT zmenšenou fotku. Rozhodnutí dělá uživatel.
- Diktování používá AVAudioRecorder a český přepis přes Speech. Po pauze přidá text do zadání. Nahrávka je dočasná. Pokud místní služba není dostupná, aplikace před přepisem přes Apple požádá o souhlas. Délka jednoho diktátu je nejvýše 55 sekund.
- Telefon spárujte znovu pomocí QR kódu. Párování je platné do odpojení nebo ukončení aplikace. Přenos používá HTTP bez šifrování. Používejte jej pouze na důvěryhodné soukromé síti.
- Běžné rozhraní a CLI fungují bez Pythonu. Volitelné stahování z Hugging Face a zpracování médií vyžadují externí prostředí a podle modelu další adaptér. Podrobnosti jsou v [LOCAL.md](LOCAL.md).
