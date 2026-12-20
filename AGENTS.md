# Vydávání OnZy

Před každým odesláním na GitHub zkontrolujte `python3 scripts/check-history.py --git HEAD` a před nahráním vydání také všechny výsledné ZIPy přes `python3 scripts/check-history.py dist/OnZy-VERZE*.zip` s aktuální verzí. V novém klonu lze pro automatickou kontrolu před odesláním zkopírovat `scripts/pre-push` do volného umístění `.git/hooks/pre-push`.

Sestavujte z čisté dočasné složky. Do vydání ani zdrojového archivu nezahrnujte historii, soukromé prompty, osobní nastavení a účty. Při nálezu odstraňte data z připravovaného obsahu a sestavte vydání znovu. Zachovejte uživatelovy místní konverzace i vlastní prompty a vestavěné šablony. Ověřování modelů nesmí přidat záznam do historie.
