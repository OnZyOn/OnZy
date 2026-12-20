# Local v OnZy 0.4

Katalog zpřístupňuje každou variantu samostatně. V místním panelu vyberte výstup a zadejte úlohu. Zpracování spustíte tlačítkem **Zpracovat místně**. Požadavek z tohoto panelu se neposílá na placené služby. V běžném chatu mohou v režimu Free pracovat i jiné služby. Pro přepis připojte nahrávku, pro 3D obrázek.

Textové modely vyžadují [Ollamu](https://ollama.com/download/mac). Pro ostatní položky potřebujete [uv](https://docs.astral.sh/uv/). Při stažení se připraví prostředí Pythonu a stáhne se celý repozitář z Hugging Face. Přerušené stažení zopakujte. U omezených repozitářů nejprve potvrďte licenci na stránce modelu a přihlaste se pomocí [hf auth login](https://huggingface.co/docs/huggingface_hub/guides/cli). Názvy modelů níže vedou k podmínkám a konkrétním variantám. RAM je orientační doporučení pro plánování, nikoli údaj o velikosti stahování nebo záruka běhu. Výsledek závisí i na délce kontextu, rozlišení, verzi knihoven a GPU.

OnZy zamyká místní výpočet napříč svými okny, procesy a CLI. Před spuštěním kontroluje obsazení Ollamy, po odpovědi žádá [uvolnění paměti](https://docs.ollama.com/faq) pomocí `keep_alive=0`. Běžící cizí modely nevypíná. Jiné aplikace nemohou být tímto zámkem řízeny. Stahování, otevření seznamu ani kontrola stavu nespouštějí inferenci. Výslovný test všech modelů odesílá skutečné dotazy postupně i místním textovým modelům.

[MLX Audio](https://github.com/Blaizzy/mlx-audio) a [Diffusers](https://huggingface.co/docs/diffusers/) jsou experimentální na Apple Silicon. Některé verze knihoven nemusí podporovat konkrétní architekturu nebo všechny operace na Metal. Pro Fibo lze vložit přímo VGL JSON. Modely označené „Adaptér“ vyžadují další místní software a případně další váhy či CUDA. Samotné stažení jim nezajistí kompatibilitu s Macem.

## Výběr a odinstalace

V **Katalogu ke stažení** jsou všechny položky seřazené podle doporučené RAM od nejmenší. Filtr kategorie pořadí zachovává. V záhlaví vidíte čip a celkovou kapacitu RAM svého Macu. Oranžový údaj ukazuje, kolik paměti chybí do doporučení. Zobrazené čipy jsou příklady konfigurací. Uvedená RAM je odhad pro celý počítač. VRAM patří grafické kartě. [Ollama](https://docs.ollama.com/gpu) a [MPS](https://huggingface.co/docs/diffusers/main/optimization/mps) mohou využít integrovanou grafiku Apple. CUDA vyžaduje jinou grafiku. U adaptérů se požadavky vztahují k uvedenému postupu.

V **Local** nebo v katalogu zvolte u stažené položky **Odinstalovat** a potvrďte její název. U médií zmizí složka konkrétního modelu v Models včetně jejího obsahu. Envs, Runners a Outputs zůstanou. [Odstranění z Ollamy](https://docs.ollama.com/api/delete) se týká i dalších aplikací používajících stejnou místní službu. Sdílené vrstvy zůstanou. Katalog umožňuje nové stažení.

## Text

| Model | Doporučená RAM | Zpracování | Použití |
|---|---:|---|---|
| [Gemma 4 12B](https://ollama.com/library/gemma4:12b) | 16 GB | Ollama | Psaní, poznámky a e-maily |
| [gpt-oss-20b](https://ollama.com/library/gpt-oss:20b) | 24 GB | Ollama | Analýza a plánování |
| [Inkling 2 Mini](https://ollama.com/library/inkling-2-mini:latest) | 32 GB | Ollama | Kód a vícekrokové úkoly |
| [Qwen4-35B-A3B](https://ollama.com/library/qwen4:35b-a3b) | 48 GB | Ollama | Dlouhé dokumenty a shrnutí |

## Obrázky

| Model | Doporučená RAM | Zpracování | Použití |
|---|---:|---|---|
| [Z-Image Turbo](https://huggingface.co/Tongyi-MAI/Z-Image-Turbo) | 32 GB | Diffusers | Ilustrace z popisu |
| [Ming-Image 0.2 Design](https://huggingface.co/inclusionAI/Ming-Image-0.2-Design) | 64 GB | Adaptér | Plakáty a grafika s textem |
| [Fibo 2.0](https://huggingface.co/briaai/Fibo-2.0-dev) | 64 GB | Diffusers | Kompozice · VGL JSON · dev · schválení licence |
| [MiniMax H3-Image](https://huggingface.co/MiniMaxAI/MiniMax-H3-Image) | 192 GB | Adaptér | Produktové fotografie · včetně textového enkodéru |

## Video

| Model | Doporučená RAM | Zpracování | Použití |
|---|---:|---|---|
| [Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers) | 32 GB | Diffusers | Krátké video z popisu |
| [FramePack](https://huggingface.co/lllyasviel/FramePackI2V_HY) | 32 GB | Adaptér | Animace fotky · vyžaduje základní komponenty |
| [HunyuanVideo 1.5](https://huggingface.co/tencent/HunyuanVideo-1.5) | 48 GB | Adaptér | Filmové záběry |
| [LTX-2.5](https://huggingface.co/Lightricks/LTX-2.5) | 96 GB | Adaptér | Video se zvukem · schválení licence |

## Text na řeč

| Model | Doporučená RAM | Zpracování | Použití |
|---|---:|---|---|
| [Qwen3-TTS](https://huggingface.co/mlx-community/Qwen3-TTS-12Hz-0.6B-CustomVoice-8bit) | 8 GB | MLX Audio | Dabing · CustomVoice 0.6B |
| [Chatterbox](https://huggingface.co/mlx-community/chatterbox-4bit) | 8 GB | MLX Audio | Expresivní hlas · 4 bity |
| [VoxCPM2](https://huggingface.co/mlx-community/VoxCPM2-4bit) | 16 GB | MLX Audio | Vyprávění · 4 bity |
| [MOSS-TTS](https://huggingface.co/mlx-community/MOSS-TTS-8B-8bit) | 24 GB | MLX Audio | Delší přednes · 8 bitů |

## 3D

| Model | Doporučená RAM | Zpracování | Použití |
|---|---:|---|---|
| [Stable Fast 3D](https://huggingface.co/stabilityai/stable-fast-3d) | 16 GB | Adaptér | Prototypy z fotky · schválení licence |
| [TripoSG](https://huggingface.co/VAST-AI/TripoSG) | 24 GB | Adaptér | Geometrie pro tisk · CUDA |
| [TRELLIS.2](https://huggingface.co/microsoft/TRELLIS.2-4B) | 48 GB | Adaptér | Objekt s texturou z fotky · CUDA 24 GB VRAM |
| [Hunyuan3D 2.1](https://huggingface.co/tencent/Hunyuan3D-2.1) | 48 GB | Adaptér | Materiály a textury · podle adaptéru |

## Řeč na text

| Model | Doporučená RAM | Zpracování | Použití |
|---|---:|---|---|
| [Parakeet v3](https://huggingface.co/mlx-community/parakeet-tdt-0.6b-v3) | 8 GB | MLX Audio | Přepis schůzek |
| [Canary-Qwen 2.5B](https://huggingface.co/nvidia/canary-qwen-2.5b) | 16 GB | Adaptér | Přepis angličtiny · NeMo |
| [Voxtral Realtime](https://huggingface.co/mlx-community/Voxtral-Mini-4B-Realtime-2602-4bit) | 16 GB | MLX Audio | Přepis diktátu · 4 bity |

## Hudba

| Model | Doporučená RAM | Zpracování | Použití |
|---|---:|---|---|
| [ACE-Step 1.5](https://huggingface.co/mlx-community/ACE-Step1.5-MLX-4bit) | 16 GB | MLX Audio | Hudba a zpěv · MLX |
| [HeartMuLa](https://huggingface.co/HeartMuLa/HeartMuLa-oss-3B) | 24 GB | Adaptér | Hudba podle žánru a textu |
| [DiffRhythm](https://huggingface.co/ASLP-lab/DiffRhythm-base) | 24 GB | Adaptér | Návrhy skladeb |
| [YuE2](https://huggingface.co/m-a-p/YuE2-3B) | 32 GB | Adaptér | Skladba z textu písně |

## Místní adaptéry

Soubory jsou v `~/Library/Application Support/OnZy 0.4/Local`. Adresář Models obsahuje váhy, Envs prostředí a Outputs výsledky. Vlastní důvěryhodný spustitelný soubor umístěte do Runners pod názvem zdroje, ve kterém lomítko nahradíte dvěma pomlčkami. Přesný název ukazuje katalog. Adaptér se spustí se stejnými právy jako aplikace. Musí pracovat offline, spustit jen vybraný model, vyčkat na dokončení a uvolnit paměť před ukončením. OnZy neinstaluje spustitelný kód z repozitářů modelů jako adaptéry.

Na standardním vstupu obdrží JSON s poli `source`, `model` (adresář vah), `group`, `prompt`, `input` (cesta nebo prázdný řetězec) a `output` (cílová cesta). Výstup má podle kategorie formát PNG, MP4, WAV, GLB nebo TXT. Úspěch znamená návratový kód 0 a neprázdný soubor. Při chybě použijte stderr a nenulový kód.

Pro [Stable Fast 3D](https://github.com/Stability-AI/stable-fast-3d) obsahuje modul v Rustu vlastní podporu. Připravte prostředí s Pythonem 3.11 nebo novějším v `Local/Envs/SF3D/bin/python`, s balíčkem sf3d, jeho závislostmi a místními podpůrnými soubory. Použijte vstupní PNG s průhledným pozadím.
