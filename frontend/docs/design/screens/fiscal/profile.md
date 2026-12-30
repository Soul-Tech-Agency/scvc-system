# Perfil fiscal

**Route:** `/fiscal/perfil` · **Layout:** App · **Users:** the owner, who sets up the company as an issuer of notes, sends the A1 certificate, and chooses the environment. A member with `fiscal_profile:read` (the accountant) sees it read-only · **Permission to open:** owner or `fiscal_profile:read` (the menu item is hidden from everyone else, and a direct link shows `ForbiddenState`) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/fiscal/docs/profile-and-certificate.md` (FiscalProfile, Certificate, Homologation first, Usecases: profile get / update, set certificate, set environment, Routes, Errors), `backend/crates/fiscal/CLAUDE.md` (This module's permissions). Contract: `src/infra/http/profile.rs` (`fiscal_profile_get`, `fiscal_profile_update`, `fiscal_profile_set_certificate`, `fiscal_profile_set_environment`). Features: `docs/product/features/tax-rules.md` (AC-10, a CPF issuer), `docs/product/features/certificate-expiry-warning.md`. Patterns: `design-system.md` 3.5 (Settings), 6.3, 6.5, 6.9 (fiscal), 6.15 (the status block), 6.17, 7.6, 7.11, 8, 9.

## Purpose

Say who issues the notes, prove it with the digital certificate, and choose where the notes go. Three jobs on one settings page, each in its own section with its own button, in the order a company needs them:

1. **Dados do emitente:** the company as the one who issues (razão social, inscrição estadual, regime tributário, address, series, and the number of the last note issued in each environment). The document comes from the company and is never typed here.
2. **Certificado digital:** the A1 certificate (`.pfx` and its password). Without a valid one, no note is issued.
3. **Ambiente das notas:** `Homologação` (test notes sent to SEFAZ's test environment, with no fiscal value) or `Produção`. A new profile starts in homologation.

A status block on top says, in one sentence, whether the company can issue notes and what is missing (6.15). The page never shows the certificate file, its password, or anything but the holder's name and the expiry date (the module never returns more).

Why a page and not a dialog: it has three sections and a full address. The certificate upload is a dialog of its own (`certificate-dialog.md`), because it is one short task.

## Layout

Desktop, a company that already has a profile and a certificate, still in homologation:

```
+------------------------------------------------------------------+
| Perfil fiscal                                                    |
| Os dados com que a companhia emite notas fiscais.                |
|                                                                  |
| +--------------------------------------------------------------+ |
| | (i) Pronto para emitir notas de teste                        | |
| |     A emissão de notas de teste está disponível para         | |
| |     companhias do regime normal, com a regra fiscal, os…     | |
| +--------------------------------------------------------------+ |
|                                                                  |
| Dados do emitente                                                |
|   CNPJ do emitente     12.345.678/0001-95  (da companhia)        |
|   Razão social                                                   |
|   [Cerealista Boa Safra Ltda_______________________]             |
|   Nome fantasia (opcional)                                       |
|   [Boa Safra_______________________________________]             |
|   Inscrição estadual            Regime tributário                |
|   [123456789_________]          [Regime normal           v]      |
|   Meio de pagamento na nota                                      |
|   [Boleto                  v]                                    |
|   Endereço                                                       |
|   CEP [18000-000]  Rua [______________]  Número [___] ...       |
|   Série                                                          |
|   [ 1 ]                                                          |
|   (warning only while the typed series differs; see below)       |
|   Homologação                                                    |
|   Número da última nota emitida nesta série                      |
|   [ 12 ]   A próxima nota será a nº 13.                          |
|   Produção                                                       |
|   Número da última nota emitida nesta série                      |
|   [      ]  nenhuma nota emitida ainda nesta série               |
|                                              [ Salvar ]          |
| ---------------------------------------------------------------- |
| Certificado digital                                              |
|   Titular     BOA SAFRA LTDA:12345678000195                      |
|   Vence em    13/11/2026   [Vence em 30 dias]                    |
|   O arquivo e a senha ficam guardados com criptografia e não     |
|   aparecem em nenhuma tela.                                      |
|                                  [ Trocar certificado ]          |
| ---------------------------------------------------------------- |
| Ambiente das notas                                               |
|   Ambiente atual   [Homologação]                                 |
|   As notas vão para o ambiente de testes da SEFAZ e não têm      |
|   valor fiscal. Antes de passar para produção, preencha as       |
|   regras fiscais com o seu contador.                             |
|                                  [ Passar para produção ]        |
+------------------------------------------------------------------+
```

`max-w-3xl` (it has an address). Sections are separated by `Separator`, with an `h2` each, as in `company-settings.md`. "Salvar" belongs to the first section only and is enabled only when something changed.

A company that has no profile yet opens the same page with the first section empty, the status block saying what is missing, and the second and third sections showing their text without buttons: "Salve os dados do emitente primeiro." (the certificate belongs to the profile).

## Components

`PageHeader`, `Alert` (the status block), `FieldGroup`, `Field`, `Input`, `Select` (regime), `AddressFields` (5.2; every field but the complemento is required here), `LabeledValue`, `Document`, `Badge` (6.9, fiscal), `Button`, `ConfirmDialog` (`strong`), `CertificateDialog` (`certificate-dialog.md`), `Skeleton`, `Spinner`, `RequirePermission` (owner or `fiscal_profile:read`).

## Read-only (`fiscal_profile:read`)

A member who is not an owner gets the same three sections as `LabeledValue` rows: the issuer's data, the address, the series, "Próximo número em homologação", "Próximo número em produção", the certificate's holder and expiry, and the environment. In place of the status block, an `Alert` (`info`) says "Você pode ver estes dados, mas só um dono pode alterá-los." No field, no button, no dialog, not even by `?certificado=enviar`. Without a profile (404): "O perfil fiscal ainda não foi preenchido. Só um dono pode preencher."

## The status block

One `Alert`, always first, whose title (`h2`) is the situation in words with the hidden prefix "Situação: ".

| Situation | Variant | Title and sentence | Button |
|---|---|---|---|
| No profile yet | `info` | "Perfil fiscal ainda não preenchido" · "Para emitir notas, preencha os dados do emitente e envie o certificado digital." and the list "O que falta:" with "Os dados do emitente." and "O certificado digital." | none (the form is right below) |
| Profile saved, no certificate | `warning` | "Falta o certificado digital" · "Sem um certificado válido, não é possível emitir notas fiscais." | "Enviar certificado" (opens the dialog) |
| Certificate expired | `destructive` | "O certificado digital venceu" · "Venceu em {dd/mm/aaaa}. Envie um novo para voltar a emitir notas." | "Enviar novo certificado" |
| Certificate valid, no payment means | `warning` | "Falta o meio de pagamento na nota" · "Sem ele, nenhuma nota é emitida. Escolha em Dados do emitente, no campo Meio de pagamento na nota." | none |
| Ready, Homologação | `info` | "Pronto para emitir notas de teste" · "A emissão de notas de teste está disponível para companhias do regime normal, com a regra fiscal, os produtos e o comprador preenchidos. Elas não têm valor fiscal. A emissão real ainda não está disponível." (test issuing comes before the real one: user, 2026-12-29, FIS-29; the user reviews the text later) | none |
| Ready, Produção, while real issuing is closed | `info` | "Emissão em produção ainda não liberada" · "A emissão real ainda não está disponível, e em produção nenhuma nota sai. As notas de teste são emitidas em homologação." | none |

A certificate that expires within 30 days does not change the block; the certificate section shows the badge and the bell of the header shows the notice (`certificate-expiry-notice.md`).

## Fields

### Dados do emitente

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| CNPJ (or CPF) do emitente | read-only `LabeledValue` with `Document`; the label is "CNPJ" or "CPF" by the company's document, and the hint "Vem do cadastro da companhia." | masked display | — | — | — | the company's `document` |
| Razão social (a company with a CNPJ) or Nome do produtor (a company with a CPF) | text, `autocomplete="organization"`, max 60 characters (the NF-e's limit on the name; the API refuses more, and a control character) | none | yes | the current value | "Informe a razão social." · "Informe o nome do produtor." | `legal_name` |
| Nome fantasia (opcional) | text, max 60 characters (same limit); emptying it sends `null`, which clears it | none | no | the current value | — | `trade_name` |
| Inscrição estadual | text, digits only, `inputMode="numeric"`, `autocomplete="off"` | digits | yes | the current value | "Informe a inscrição estadual. Use só números." | `state_registration` |
| Regime tributário | `Select` with the placeholder "Escolha o regime tributário": "Simples Nacional" (`simples`), "Simples Nacional, excesso de sublimite" (`simples_excess`), "Regime normal" (`normal`), "MEI" (`mei`) | none | yes | none on a new profile | "Escolha o regime tributário." | `tax_regime` |
| Meio de pagamento na nota | `Select` with the placeholder "Escolha o meio de pagamento": "Dinheiro" (`01`), "Cheque" (`02`), "Boleto" (`15`), "Depósito" (`16`), "PIX dinâmico" (`17`), "Transferência bancária" (`18`), "PIX estático" (`20`), "Sem pagamento" (`90`) | "Vai nas parcelas da nota. Sem ele, nenhuma nota é emitida." | no; once set it is changed, never cleared | none | — | `payment_means` |
| Endereço | `AddressFields`: CEP, Rua, Número, Complemento (opcional), Bairro, UF, Município; the messages of `partner-form.md` | as there | every field but the complemento | the current address | as in `partner-form.md` | `address` (`zip`, `street`, `number`, `complement`, `district`, `state`, `city`, `city_code`) |
| Série | `Input`, `inputMode="numeric"`, `max-w-32`, `maxLength` 3 | digits only | no to save, yes to issue (the profile saves without it; a note is refused until it is filled) | **empty, always** (never 1, nothing suggested or copied; an empty value stays empty on screen) | "Informe uma série de 0 a 889." (**approved**; shown on blur and on save when the value is above 889; the same text as the API's 422 `invalid` on `series`) | `series` (`i32`, 0 to 889; `null` when empty) |
| Número da última nota emitida nesta série (**label proposed**), one in "Homologação" and one in "Produção" | `Input`, `inputMode="numeric"`, `max-w-40`, `maxLength` 9, inside a `fieldset` per environment whose `legend` is "Homologação" or "Produção" | digits only | no to save, yes to issue in that environment | **empty, always** (never pre-filled, not even with 0) | "Informe um número de 0 a 999.999.998." (**approved**; on blur and on save when the value is above 999.999.998; the same text as the API's 422 `invalid` on the field) | send: `last_homologation_number`, `last_production_number` (`i64`, 0 to 999.999.998, the number of the **last** note issued, which the API stores plus 1). Read: `next_number` (homologation) and `next_production_number` (production, `null` when empty); the form shows `next_number - 1` as the typed value while the field is open |
| (live line under each last-number field) | text, `aria-live="polite"` | — | — | shown only when the field holds a valid number L | "A próxima nota será a nº {L + 1}." (**approved**; in production the same line, since the dialog of the switch has its own) | computed on screen |
| (hint under an empty last-number field, and when it holds 0) | helper text, `aria-describedby` | — | — | — | "nenhuma nota emitida ainda nesta série" (**proposed**). With 0 typed, the live line says "A próxima nota será a nº 1." | — |
| (the same field after the first note of that environment) | `LabeledValue` replaces the `Input` | — | — | the API's `next_number` / `next_production_number` | "Próximo número: {n}" (**approved**) | `next_number`, `next_production_number` (read only) |

- **The last number of each environment** is typed by the owner, who gives the number of the last note the company issued elsewhere, so the sequence goes on without repeating or skipping one (`nfe-number-voiding.md` AC-25). The screen shows the next number as he types (the live line); the API stores L + 1. The two environments are independent: the owner fills homologation and production on their own, and homologation notes issue with production empty (only the note's own environment counts).
- **Locked after the first note of that environment** (AC-20, AC-27): the field becomes `LabeledValue` "Próximo número: {n}", with no input. The profile's answer says it per environment: `next_number_locked` (homologation) and `next_production_number_locked` (production), true once a note of that environment was issued, so the page shows the field locked without trying a save. The API stays the authority: a change after the first note (for example, a note issued while the page was open) is refused with `next_number_locked` ("O próximo número é controlado pelo sistema depois da primeira nota emitida.", 422): the form shows it under that environment's field, reads the profile again, and shows the field locked. The old call `GET /invoices?direction=issued&per_page=1` is removed from this page: it counted both environments.
- **Série** has no helper "Quase sempre é 1." (it suggested 1) and starts empty. It can be changed at any time, as the module says; changing a stored series shows the warning of "Changing the series" below. The limit 0 to 889 is checked on the value typed at save; a stored series of 890 to 999 is not designed yet (Q-28 (nfe)): until the user decides, the field shows what the API returns and the 422 message on save.
- **Only the owner** edits these fields; a member with `fiscal_profile:read` sees them as text.
- **Empty on screen is empty:** a profile saved before the rule that holds a series (even a 1 filled by the old default) shows it as stored; a missing value is an empty input, never 1.
- **No fiscal data is invented:** no field offers a default for the regime, the IE, or any code.
- A company with a **CPF** (a farm of a rural producer) sees the same form; only the labels of the document and of the name change (AC-10 of `tax-rules.md`).

#### Changing the series (AC-34, AC-35, AC-41; decision C2 (a), 2026-12-18)

A counter belongs to its series. When the owner types in "Série" a value different from a **stored, non-empty** series, the page treats it as a series change:

| Moment | What the screen does |
|---|---|
| The typed series differs from the stored one (on each keystroke, no waiting for blur) | the warning below appears right under "Série"; both counter fields (homologation and production) become empty, editable "Número da última nota emitida nesta série" inputs with the hint "nenhuma nota emitida ainda nesta série", **even those that were locked** (the `LabeledValue` "Próximo número: {n}" is replaced by the input); nothing from the old counters is copied or suggested |
| The typed series equals the stored one again | the warning disappears; the stored counters and their locks come back as they were (what was typed in the counters meanwhile is discarded); nothing was saved |
| The stored series is empty (first time) | **not a change**: no warning; the counters are kept as they are |
| The "Série" field is emptied while a series is stored | not a change: an empty field is not sent (see "Salvar"), so no warning and the stored counters stay (proposed; see Open points) |
| The typed value is above 889 | the warning stays and the error "Informe uma série de 0 a 889." shows too, under the field |
| "Salvar" | sends `series` and the typed counters in the same `PATCH`; the API empties both counters in that save (AC-34) and the typed ones set their environment. After the save the warning is gone (the new series is the stored one), each environment with an empty counter shows the input and the hint, and the page keeps the counters editable until the first note of that environment on the new series (AC-35, `next_number_locked` per environment) |

**The warning:** `Alert`, variant `warning` (icon `TriangleAlert`; never color alone), no title, one sentence, placed **between the "Série" input and the first environment `fieldset`**, so it is read after the field that caused it and before the fields it empties. It is a polite live region (`role="status"`, `aria-live="polite"`), always in the DOM and filled when it applies, so the reader announces it once when it appears and not on each keystroke (the text only changes if the stored series does). The "Série" input points to it with `aria-describedby` (together with its error, when there is one). Focus never moves: the owner keeps typing in "Série". At 360 px it is full width, the same sentence.

Text (approved by the Maestro under the user's delegation of 2026-12-19): "Ao mudar a série, informe o número da última nota emitida na nova série em cada ambiente. O contador da série {antiga} não passa para a nova." (`{antiga}` is the stored series.)

The counter fields keep their live line "A próxima nota será a nº {L + 1}." and their errors. A number below one the system already holds is refused by the API (AC-40), and its message shows under the field. In production, whether the save without the production number is refused (AC-39, Q-30) is open and **not designed**: until the user decides, the form sends what is typed and shows the API's message under the field.

**A counter at the limit (AC-38):** when the counter of an environment is at 1.000.000.000 (the number 999.999.999 was issued), that environment's `LabeledValue` shows, in place of "Próximo número: 1.000.000.000", the text "A série chegou ao último número. Mude a série para continuar emitindo." (**proposed**), with the icon `TriangleAlert` in the warning color and the text in the normal foreground color (contrast), as plain text inside the environment's `fieldset` (no input, no button). It is per environment: the other may still show its next number. The block of the status at the top does not change. When the owner types a new series, the field becomes an input as above. This is the same case as the API's 422 `series_exhausted` at issue ("A série chegou ao último número. Mude a série no perfil fiscal.", as today); the screen's sentence replaces "no perfil fiscal" because the owner is already there.

### Certificado digital

Read-only. Without a certificate: the sentence "Nenhum certificado enviado." and the button "Enviar certificado". With one:

| Label | Content | API field |
|---|---|---|
| Titular | the name in the certificate | `certificate.owner` |
| Vence em | the date `dd/MM/yyyy` (Brasília) and the badge below | `certificate.expires_at` |

Badge (6.9, fiscal): "Válido" (`success`) with more than 30 days left; "Vence em {n} dias" (`warning`) from 30 days down to 2, "Vence amanhã" and "Vence hoje" (`warning`); "Vencido" (`destructive`) once the moment has passed. The days are counted on the Brasília calendar, as the module's warning does.

### Ambiente das notas

| Label | Content | API field |
|---|---|---|
| Ambiente atual | the badge "Homologação" (`warning`, `FlaskConical`) or "Produção" (`success`, `BadgeCheck`) | `environment` |

## Actions

The routes are the module's (Q47 answered as A).

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the profile; a 404 `not_found` means "not set up yet" and shows the empty form | `GET /fiscal-profile` (`fiscal_profile_get`; owner or `fiscal_profile:read`). The answer carries the company's `document` and `document_kind` (`cnpj` or `cpf`) from `party`, and of the certificate only `owner` and `expires_at` |
| Salvar | sends only the changed fields (the whole profile on the first save: every field but `trade_name`, `payment_means`, `series`, and the two last numbers, which may stay empty and are then sent as absent, never as 1 or 0; a field the owner leaves empty is not sent); toast "Alterações salvas." on an update and "Perfil fiscal salvo." on the first save; the status block and the two sections below update | `PATCH /fiscal-profile` with `legal_name`, `trade_name` (`null` clears), `state_registration`, `tax_regime`, `address`, `series`, `last_homologation_number`, `last_production_number`; the environment and the certificate are not accepted here and any other field is a 400 (`fiscal_profile_update`) |
| Enviar certificado, Trocar certificado | opens `CertificateDialog` | see `certificate-dialog.md` |
| Passar para produção | opens the `strong` `ConfirmDialog` below; enabled only when the profile is saved, the certificate exists and has not expired | `POST /fiscal-profile/environment` `{ environment: "production" }` (`fiscal_profile_set_environment`) |

**While production issuing is closed (2026-12-29; `PRODUCTION_ISSUING_OPEN` in `features/fiscal/lib/production-issuing.ts`):**
- "Passar para produção" is always disabled, with the reason under it: "A emissão em produção ainda não está liberada neste sistema." The API refuses the switch too (`production_issuing_closed`). The dialog and the reasons below apply once production opens.
- A company already in production sees "Nenhuma nota sai em produção, porque a emissão ainda não está liberada neste sistema." (never that its notes have fiscal value) and the button "Voltar para homologação" (`outline`). It opens a `ConfirmDialog`: "Voltar para homologação?" · "As próximas notas vão para o ambiente de testes da SEFAZ e não têm valor fiscal. As notas já emitidas em produção não mudam." · "Cancelar" and "Voltar para homologação". `POST /fiscal-profile/environment` `{ environment: "homologation" }`; toast "Ambiente alterado para homologação."; focus goes to the section's heading.

When the button is disabled, the reason is visible text under it, never only a tooltip: "Envie o certificado digital para passar para produção." · "O certificado venceu. Envie um novo para passar para produção." · "Salve os dados do emitente primeiro."

**Passar para produção (`ConfirmDialog`, `strong`):** title "Passar a emitir notas com valor fiscal?"; text "A partir de agora, cada nota emitida vale de verdade e vai para a SEFAZ de produção. Antes de continuar, confira as regras fiscais com o seu contador."; **below it, the production next number: "A próxima nota em produção será a nº {n}." (approved; `n` is `next_production_number`)**; field "Para confirmar, digite PRODUÇÃO" (case-insensitive, trimmed; accents are not required: "producao" matches); buttons "Cancelar" and "Passar para produção" (`default`, disabled until the text matches). Pending: "Alterando…". Success: toast "Ambiente alterado para produção."; the badge, the block, and the section update; the shell's certificate query is refreshed. If the API refuses with `fiscal_profile_incomplete` ("Para emitir notas, complete o perfil fiscal e envie um certificado digital válido.", 422: production without a valid certificate), the message shows in an `Alert` inside the dialog, which stays open, and the page reads the profile again; any other error is a toast (section 9). The button's own reasons above already keep this from happening in the common case.

**Production number empty** (`next_production_number` is `null`; AC-31): the dialog does not show the confirmation field or the sentence "A próxima nota em produção será a nº {n}.". Its title stays, and it shows in an `Alert` (`warning`) "Falta preencher o número da última nota emitida em produção. Preencha no Perfil fiscal antes de passar para produção." (**proposed**), with only the button "Fechar"; on close, focus goes to the production last-number field. The same sentence is shown if the API refuses with 422 `production_number_missing` (the page was stale): the dialog stays open without the confirmation, and the page reads the profile again. This refusal comes after `fiscal_profile_incomplete`. "Passar para produção" itself stays enabled, with the reasons above unchanged. Whether an empty series also refuses the switch is open (Q-29 (nfe)) and not designed.

Once in production, with production issuing open, the section shows the badge, the sentence "As notas vão para a SEFAZ de produção e têm valor fiscal." and no button (Q48); while it is closed, see above.

## States and texts

| State | What the user sees |
|---|---|
| Loading | the real title; skeletons of the status block and of the three sections |
| Not set up (404 on the profile) | the empty form and the status block "Perfil fiscal ainda não preenchido" |
| Loaded | as in the layout |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| Saving | "Salvando…" on the button, the section's fields disabled |
| 422 `invalid` | the API's message under the field in `field`; a field of the address opens nothing (the address is not collapsible here) and takes focus |
| 422 `invalid` on `series` | under "Série": "Informe uma série de 0 a 889." (approved) |
| 422 `invalid` on a last number | under that environment's field: "Informe um número de 0 a 999.999.998." (approved) |
| Series typed different from the stored one | the warning under "Série" and the two counters empty and editable (see "Changing the series") |
| A counter at 1.000.000.000 | in that environment: "A série chegou ao último número. Mude a série para continuar emitindo." (proposed) |
| 422 `next_number_locked` | under the last-number field of the environment that was changed: the API's message; the page reads the profile again and shows that field locked as "Próximo número: {n}" |
| 422 `production_number_missing` | in the dialog of the switch, as described above |
| 403 on a save | `ForbiddenState`/toast as below: only the owner sets the series and the numbers |
| 404 `not_found` on a save (the company was not found in `party`) | `Alert` destructive with the API's message |
| 502 `gateway_error` (the company's document could not be read from `party`) | toast with the API's message; the person tries again |
| 409 `conflict` | `Alert` destructive: the API's message with "Atualizar" |
| 403 | `ForbiddenState` (not an owner); a 403 on an action shows the API's message in a toast |
| Changing the environment | the dialog shows "Alterando…"; on error it stays open and the API's message is a toast |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| Success | the toasts above |

## Responsive

360 px: one column, fields full width at 44 px, the address fields stacked (CEP first), "Salvar", "Enviar certificado", and "Passar para produção" full width. The status block is the first and largest thing on the page. The dialogs are full width with a stacked footer.

## Accessibility

- `h1` "Perfil fiscal" (`<title>` "Perfil fiscal · {APP_NAME}"); each section is an `h2`; the status block title is an `h2` too, with the hidden prefix.
- The certificate's state is a word in a badge with an icon, never color alone; "Vence em 12 dias" is real text.
- The disabled "Passar para produção" keeps its reason as visible text tied to the button with `aria-describedby`. The confirmation field is labelled, and the word to type is in the label.
- Each last-number field is in a `fieldset` with its `legend` ("Homologação", "Produção"); the live line and the hint are tied to the input with `aria-describedby`; an error is under the field with `aria-invalid`, and the first invalid field takes focus on save. The locked value is plain text ("Próximo número: 13"), not a disabled input.
- The environment badge always carries its word ("Homologação", "Produção").
- The series warning is a polite status tied to "Série" with `aria-describedby`; it is announced once, takes no focus, and the swap of a locked value for an input happens while focus stays in "Série". The exhausted-series text is plain text with an icon, read in place of "Próximo número".
- After saving, focus stays on the button; after the environment changes, focus goes to the section's heading and a polite status says "Ambiente: Produção."

## Acceptance criteria covered

From `docs/product/features/tax-rules.md`:

| AC | Where |
|---|---|
| AC-10 (a farm whose document is a CPF issues with it, and its certificate must belong to that CPF) | the "CPF do emitente" row and labels; the certificate dialog's helper names the document |

From `docs/product/features/certificate-expiry-warning.md`: the page shows the certificate's expiry and its badge (the feature leaves "showing the expiry on screen" to the designer); AC-8 (only owners): the page and the menu item are owner only.

From `docs/product/features/nfe-number-voiding.md`: AC-20 (each counter locks after the first note of its environment), AC-21 (the production next number before confirming), AC-24 (a first save without series or numbers), AC-25 (the typed last number, the live line, the two errors), AC-27 (owner only; the locked "Próximo número: {n}"), AC-28 (a stored value is shown as stored), AC-29 (an empty value is shown empty, never 1), AC-31 (the switch refused with the production number empty), AC-34 and AC-35 (a series change empties both counters on screen and they are editable again), AC-38 (the exhausted-series text), AC-41 (the warning and the restore). AC-36, AC-37, AC-42 have no screen of their own. Not designed yet: AC-33 (stored series 890 to 999, Q-28), the empty series at the switch (Q-29), and AC-39 (Q-30).

Derived from the module: a new profile starts in `Homologation`; only the owner switches to `Production`, and only with a complete profile, a valid certificate, and the production number filled; the certificate never goes back in a response; each environment's next number changes only before the first note issued in it.

## Open points

- How the profile is created the first time (the first `PATCH`), the 404 for "not set up", and the routes for the certificate and the environment are answered by the API as built (Q47).
- Whether the environment can go back from production to homologation is not in the docs (Q48): the route takes an `environment` and names only the production refusal, so the page offers no return.
- A clerk with `invoice:create` cannot read the profile (owner only), so they do not know the environment or the certificate's validity before issuing; the API has no status route for them (Q53), and the refusal `fiscal_profile_incomplete` carries the instruction.
- Q-28 and Q-29 (nfe) are open (see above). Whether the status block should say "falta a série / o número" while they are empty is not in the docs: options (a) no, the refusals at issue say it, (b) yes, an `info` line under "O que falta:". Recommendation: (b), because the owner reads the block first.
- Whether an owner may empty a field he filled (send `null`) is not in the docs; today the form sends only what is typed.
- Emptying "Série" while a series is stored: treated as no change, because an empty field is not sent. Options: (a) as is; (b) refuse an empty series on save with a message. Recommendation: (a) until the user decides whether an owner may clear a field (see the point above).
- The exact fields of the tax rules are not here: they are the accountant's (`tax-rule-form.md`, Q51).
