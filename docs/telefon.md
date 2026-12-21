# OnZy v telefonu

Telefon ovládá běžící OnZy na počítači. Otevřete odkaz z QR kódu v běžném okně Safari nebo Chromu. Modely i historie zůstávají na počítači, online služby dostávají zadání stejně jako u úkolu z počítače.

| Chaty | Modely | Průběh |
| :---: | :---: | :---: |
| ![Výběr chatu a složky](telefon-chats.png) | ![Řídicí model, kvóty a tokeny](telefon-models.png) | ![Tři souběžné úlohy](telefon-flow.png) |

Snímky obrazovky používají ukázková data.

## Vzdáleně přes ZeroTier

1. V [ZeroTieru](https://docs.zerotier.com/start/) připojte a schvalte telefon i počítač v jedné soukromé síti. Oba musí mít soukromou IPv4 ve stejné podsíti. Pro první párování musí OnZy najít na počítači právě jednu vyhovující adresu ZeroTieru.
2. V OnZy otevřete ikonu telefonu nebo **Nastavení → Telefon**. Zvolte **ZeroTier**. Pokud má přístup přežít restart aplikace, ještě před párováním zaškrtněte **Přístup 24/7 na 30 dní**.
3. Vyberte **Spárovat telefon na 5 minut**. Pět minut platí pro jednorázový QR kód. **Otestovat spojení** ověří server z počítače. Příchozí spojení povolujte pouze aplikaci OnZy. [Nastavení firewallu na Macu](https://support.apple.com/en-euro/guide/mac-help/mh34041/mac)
4. Naskenujte QR kód telefonem. Po zobrazení chatů si ve stejném prohlížeči uložte záložku na zobrazenou adresu končící `:47304/`. Párovací odkaz s kódem za znakem `#` nikomu neposílejte.
5. Ověřte vzdálený přístup. Vypněte v telefonu Wi-Fi, ponechte mobilní data a ZeroTier zapnuté a otevřete záložku. V **Modelech** přepněte zobrazení z dneška na měsíc. Počítač má v nastavení telefonu zobrazit připojení. Pro ověření obousměrného přenosu změňte Effort, ověřte volbu na počítači a vraťte ji zpět. Test nevyžaduje odeslání placeného zadání.

### Co znamená 24/7

- Počítač musí být zapnutý, připojený k síti a OnZy musí běžet v přihlášeném uživatelském účtu. Volba omezuje automatické uspání při nečinnosti. Ruční uspání, zavření víka notebooku nebo vypnutí počítače může spojení přerušit. Pro delší provoz připojte napájení.
- Po restartu počítače znovu spusťte OnZy nebo si ho přidejte do aplikací spouštěných po přihlášení. OnZy systémové nastavení nemění. Po spuštění vyčká na původní síť a adresu. Při výpadku nepřepne na běžnou Wi-Fi.
- Po 30 dnech, smazání cookies, změně adresy ZeroTieru nebo změně prohlížeče spárujte telefon znovu. Na telefonu klepněte na **OnZy → Odpojit telefon**. Na počítači použijte **Odpojit telefon a vypnout server**, také při ztrátě zařízení. Zavřením záložky se přístup neruší.
- Pokud OnZy čeká na síť, zkontrolujte na obou zařízeních autorizaci, stav OK a adresy. Aplikace čte seznam sítí přes [ZeroTier CLI](https://docs.zerotier.com/cli/). Nedostupný klient nebo chybějící oprávnění k němu mohou detekci znemožnit. Port TCP 47304 nepřesměrovávejte do internetu. Firewall nevypínejte.

## Doma přes Wi-Fi

Na vlastní důvěryhodné síti zvolte **Wi-Fi** a naskenujte kód. Tento režim používá nešifrované HTTP a párování nepřežije restart OnZy. Na veřejných sítích používejte soukromou síť ZeroTier. Jedno párování patří jednomu prohlížeči. Přístup povolte jen na vlastním zařízení.

## Co ovládá telefon

- **Chaty** ukazují až 40 posledních nearchivovaných konverzací a 20 posledních zadání v chatu. Můžete zvolit složku, navázat na chat a spustit nebo zastavit textový úkol. Volba **Souběžně** pošle aktuální zprávu bez historie.
- **Modely** sdílejí s počítačem Effort, výběr modelů a preferovanou službu Claude nebo ChatGPT. Uvidíte tokeny a dostupné údaje o kvótách. Úloha může čerpat i placené předplatné.
- **Prompty** vloží vlastní nebo vestavěnou šablonu do rozepsaného zadání.
- **Průběh** ukazuje rozdělování práce, souběh a kontrolu poslední úlohy počítače.
- **Bible** upravuje společná pravidla zvolené složky. Při konfliktu se změnami z počítače se starší úprava automaticky nepřepíše.

Instalace modelů, přihlašování, konektory, přístup k souborům a schvalování akcí zůstávají na počítači. Rozpracovaný text se při dočasné ztrátě sítě uchová v otevřené stránce. Po zavření nebo obnovení stránky se může ztratit.

## Diagnostika

Při vypnutém párování lze na počítači spustit `onzy --phone-check lan` nebo `onzy --phone-check zerotier`. Kontrola na chvíli otevře server s prázdným dočasným profilem na vybrané adrese a ověří odpověď. Úspěch tohoto testu ještě nepotvrzuje dostupnost z jiného zařízení.

### Kontroly pro vývojáře

Běžné testy Rustu běží přes `zsh scripts/test.sh`. Zahrnují mimo jiné jednorázovost QR kódu, zneplatnění relace, dočasný výpadek při čekání na odpověď, soukromí přehledu a konflikt při úpravě pravidel.

Pro test mobilního rozhraní nastavte cestu k balíčku `playwright` v Node.js. Připravte Chrome, případně WebKit pro Playwright. Prohlížeč dostane jen jednorázový odkaz testovacího profilu na lokální smyčce.

```sh
ONZY_OFFLINE=1 ONZY_TEST_LANGUAGE=cs cargo test --locked --release --all-features --bin onzy phone_browser -- --ignored --nocapture
ONZY_OFFLINE=1 ONZY_TEST_LANGUAGE=en ONZY_WEBKIT=1 cargo test --locked --release --all-features --bin onzy phone_browser -- --ignored --nocapture
```

Volitelný test `cargo test --locked --release --bin onzy phone_zerotier_reconnect -- --ignored` potřebuje skutečný privátní adaptér, volný port 47304 a povolený příchozí provoz pro testovací proces. Pravidla pro běžnou aplikaci a testovací proces se mohou lišit. Při časovém limitu ověřte zvlášť dostupnost zabalené aplikace.
