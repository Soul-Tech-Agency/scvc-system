# 2026-10-28 — Screen texts aligned with the updated specs, and the money cap on the screens

- Scope: settings: "Sócio (nome não disponível)" when the partner name can't be read, the 50 sócios cap ("Informe no máximo 50 sócios."), the farm's description, the national holidays texts (settings.md, receiving-capacity.md); every MoneyInput and money schema refuses more than R$ 100.000.000.000,00 with the backend's message, both typing and pasting; the harvest closing's partial lines name the product when there is more than one. Already right before: the sign-up claim error under the channel.
- Revision: build/fe-text-align 886b5be, f07c239, ff488e7, 2754f83 (on build/brand-name).
- Gates: Code Reviewer changes required (1 medium: typing past the cap dropped digits silently and broke a QA test), fixed and approved 2754f83; QA [Frontend] approved 2754f83 (finance vitest in chunks; three load timeouts pass alone). No security review (texts and client validation; the backend enforces the cap).
- PROVISÓRIA: typing past the cap keeps the value at the cap and shows the message.
- Not done: harvest-closing.md doesn't ask the closing page to name the product (left as is).
