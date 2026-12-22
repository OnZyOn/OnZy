# OnZy 0.6.12 pro Windows x64

Určeno pro Windows 10 22H2 a Windows 11 na procesorech Intel nebo AMD x64. Grafické rozhraní vyžaduje ovladač s podporou OpenGL 3.3. Toto vydání nemá podpis Authenticode.

## Instalace

- Spusťte `OnZy-0.6.12-Windows-x64-Setup.exe`. Instalátor uloží program do `%LOCALAPPDATA%\Programs\OnZy` a přidá zástupce do nabídky Start. Před ruční instalací aplikaci ukončete.
- Nebo rozbalte celý přenosný ZIP do samostatné složky a spusťte `OnZy.exe`. Ponechte u něj WebView2Loader.dll i onzy_media.pyd.
- Uživatelská data jsou pro obě varianty v `%LOCALAPPDATA%\OnZy`. Odinstalace v Nastavení → Aplikace je zachová. Pro vlastní profil nastavte proměnnou ONZY_DATA.
- Prohlížeč vyžaduje [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). Pokud chybí, použijte instalátor Evergreen pro x64.

## Aktualizace

Od 0.6.7 zvolte **Aktualizovat a restartovat**. Po ověření balíčku instalátor počká na ukončení OnZy a nahradí soubory v původní složce. Přenosná instalace zůstane přenosná. Při přechodu ze starší verze použijte ještě jednou ruční instalaci.

## První použití

Při prvním spuštění si vyberte služby. Pomocí WinGet lze na vyžádání instalovat Claude Code, Codex CLI, Ollamu a uv. Pokud WinGet není dostupný, aktualizujte Instalátor aplikací z Microsoft Store nebo použijte odkaz na návod u služby. Po instalaci může být potřeba restartovat OnZy. Pro další nástroje musí být jejich .exe v PATH. Pro Playwright lze použít i globální instalaci balíčku @playwright/cli s Node.js.

Textové modely využívají Ollamu. Pro experimentální generování obrázků a videa přes Diffusers je nutná NVIDIA s kompatibilním PyTorch a CUDA. Modely MLX Audio jsou dostupné pouze na Macu. Vlastní adaptéry pro Windows mají příponu .exe. Obrázky přikládejte jako PNG nebo JPEG.

Klíče Groq spravuje Správce přihlašovacích údajů Windows. Diktování vyžaduje podporovaný jazyk, povolení mikrofonu a souhlas s přepisem. Pro čtení snímků obrazovky použijte Win + Shift + S a v konektorech zvolte Obrázek ze schránky. Konektory Apple a terminál agenta jsou dostupné pouze v macOS. K ovládání z telefonu povolte přístup pouze v důvěryhodné soukromé síti.
