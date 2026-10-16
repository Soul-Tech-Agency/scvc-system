# Perfil fiscal

**Route:** `/fiscal/perfil` · **Layout:** App · **Users:** the owner, who sets up the company as an issuer of notes, sends the A1 certificate, and moves the notes to production. Nobody else: the module makes the profile and the certificate owner only · **Permission to open:** owner only (the menu item is hidden from everyone else, and a direct link shows `ForbiddenState`) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/fiscal/docs/profile-and-certificate.md` (FiscalProfile, Certificate, Homologation first, Usecases: profile get / update, set certificate, set environment, Routes, Errors), `backend/crates/fiscal/CLAUDE.md` (This module's permissions). Contract: `src/infra/http/profile.rs` (`fiscal_profile_get`, `fiscal_profile_update`, `fiscal_profile_set_certificate`, `fiscal_profile_set_environment`). Features: `docs/product/features/tax-rules.md` (AC-10, a CPF issuer), `docs/product/features/certificate-expiry-warning.md`. Patterns: `design-system.md` 3.5 (Settings), 6.3, 6.5, 6.9 (fiscal), 6.15 (the status block), 6.17, 7.6, 7.11, 8, 9.

## Purpose

Say who issues the notes, prove it with the digital certificate, and choose where the notes go. Three jobs on one settings page, each in its own section with its own button, in the order a company needs them:

1. **Dados do emitente:** the company as the one who issues (razão social, inscrição estadual, regime tributário, address, series, next number). The document comes from the company and is never typed here.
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
| |     A companhia está em homologação: as notas vão para o     | |
| |     ambiente de testes da SEFAZ e não têm valor fiscal.      | |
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
|   Endereço                                                       |
|   CEP [18000-000]  Rua [______________]  Número [___] ...       |
|   Série             Próximo número                               |
|   [ 1 ]             [ 13 ]  Depois da primeira nota, o número    |
|                             é controlado pelo sistema.           |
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

`PageHeader`, `Alert` (the status block), `FieldGroup`, `Field`, `Input`, `Select` (regime), `AddressFields` (5.2; every field but the complemento is required here), `LabeledValue`, `Document`, `Badge` (6.9, fiscal), `Button`, `ConfirmDialog` (`strong`), `CertificateDialog` (`certificate-dialog.md`), `Skeleton`, `Spinner`, `RequirePermission` (owner).

## The status block

One `Alert`, always first, whose title (`h2`) is the situation in words with the hidden prefix "Situação: ".

| Situation | Variant | Title and sentence | Button |
|---|---|---|---|
| No profile yet | `info` | "Perfil fiscal ainda não preenchido" · "Para emitir notas, preencha os dados do emitente e envie o certificado digital." and the list "O que falta:" with "Os dados do emitente." and "O certificado digital." | none (the form is right below) |
| Profile saved, no certificate | `warning` | "Falta o certificado digital" · "Sem um certificado válido, não é possível emitir notas fiscais." | "Enviar certificado" (opens the dialog) |
| Certificate expired | `destructive` | "O certificado digital venceu" · "Venceu em {dd/mm/aaaa}. Envie um novo para voltar a emitir notas." | "Enviar novo certificado" |
| Ready, Homologação | `info` | "Pronto para emitir notas de teste" · "A companhia está em homologação: as notas vão para o ambiente de testes da SEFAZ e não têm valor fiscal." | none |
| Ready, Produção | `success` | "Pronto para emitir notas" · "As notas vão para a SEFAZ de produção e têm valor fiscal." | none |

A certificate that expires within 30 days does not change the block; the certificate section shows the badge and the shell shows the banner (`certificate-expiry-notice.md`).

## Fields

### Dados do emitente

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| CNPJ (or CPF) do emitente | read-only `LabeledValue` with `Document`; the label is "CNPJ" or "CPF" by the company's document, and the hint "Vem do cadastro da companhia." | masked display | — | — | — | the company's `document` |
| Razão social (a company with a CNPJ) or Nome do produtor (a company with a CPF) | text, `autocomplete="organization"`, max 60 characters (the NF-e's limit on the name; the API refuses more, and a control character) | none | yes | the current value | "Informe a razão social." · "Informe o nome do produtor." | `legal_name` |
| Nome fantasia (opcional) | text, max 60 characters (same limit); emptying it sends `null`, which clears it | none | no | the current value | — | `trade_name` |
| Inscrição estadual | text, digits only, `inputMode="numeric"`, `autocomplete="off"` | digits | yes | the current value | "Informe a inscrição estadual. Use só números." | `state_registration` |
| Regime tributário | `Select` with the placeholder "Escolha o regime tributário": "Simples Nacional" (`simples`), "Simples Nacional, excesso de sublimite" (`simples_excess`), "Regime normal" (`normal`), "MEI" (`mei`) | none | yes | none on a new profile | "Escolha o regime tributário." | `tax_regime` |
| Endereço | `AddressFields`: CEP, Rua, Número, Complemento (opcional), Bairro, UF, Município; the messages of `partner-form.md` | as there | every field but the complemento | the current address | as in `partner-form.md` | `address` (`zip`, `street`, `number`, `complement`, `district`, `state`, `city`, `city_code`) |
| Série | `Input`, `inputMode="numeric"`, `max-w-32` | digits | yes (the API defaults it to 1 on the first save; the form sends it) | 1 on a new profile | "Informe a série, um número inteiro de 1 a 999." (the API's own message and range) | `series` (`i32`, 1 to 999) |
| Próximo número | `Input`, `inputMode="numeric"`, `max-w-32` | digits | yes (the API defaults it to 1 on the first save; the form sends it) | 1 on a new profile | "Informe o próximo número, um número inteiro de 1 a 999999999." (the API's own message and range) · from the API (`next_number_locked`, 422, no `field`): "O próximo número é controlado pelo sistema depois da primeira nota emitida." | `next_number` (`i64`, 1 to 999.999.999) |

- **Próximo número** is editable only until the first note is issued, so a company that issued notes in another system can start after its last one. The helper says it: "Se a companhia já emitiu notas em outro sistema, informe o número seguinte ao da última." After the first issued note the field is a `LabeledValue` with "Controlado pelo sistema a cada nota emitida." The page knows by asking the notes for a total (`GET /invoices?direction=issued&per_page=1`, `meta.total` above 0; an owner always has `invoice:read`): the API gives no flag for it, so this call stays (Q50). The API is the authority: a change after the first note is refused with `next_number_locked`, which the form shows under the field, and then locks it.
- **Série** keeps its helper "Quase sempre é 1." and can be changed at any time, as the module says; the page does not warn.
- **No fiscal data is invented:** no field offers a default for the regime, the IE, or any code.
- A company with a **CPF** (a farm of a rural producer) sees the same form; only the labels of the document and of the name change (AC-10 of `tax-rules.md`).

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
| Open the page | loads the profile; a 404 `not_found` means "not set up yet" and shows the empty form | `GET /fiscal-profile` (`fiscal_profile_get`; owner only). The answer carries the company's `document` and `document_kind` (`cnpj` or `cpf`) from `party`, and of the certificate only `owner` and `expires_at` |
| Salvar | sends only the changed fields (the whole profile on the first save: every field but `trade_name`, `series`, and `next_number`, which the API defaults); toast "Alterações salvas." on an update and "Perfil fiscal salvo." on the first save; the status block and the two sections below update | `PATCH /fiscal-profile` with `legal_name`, `trade_name` (`null` clears), `state_registration`, `tax_regime`, `address`, `series`, `next_number`; the environment and the certificate are not accepted here and any other field is a 400 (`fiscal_profile_update`) |
| Enviar certificado, Trocar certificado | opens `CertificateDialog` | see `certificate-dialog.md` |
| Passar para produção | opens the `strong` `ConfirmDialog` below; enabled only when the profile is saved, the certificate exists and has not expired | `POST /fiscal-profile/environment` `{ environment: "production" }` (`fiscal_profile_set_environment`) |

When the button is disabled, the reason is visible text under it, never only a tooltip: "Envie o certificado digital para passar para produção." · "O certificado venceu. Envie um novo para passar para produção." · "Salve os dados do emitente primeiro."

**Passar para produção (`ConfirmDialog`, `strong`):** title "Passar a emitir notas com valor fiscal?"; text "A partir de agora, cada nota emitida vale de verdade e vai para a SEFAZ de produção. Antes de continuar, confira as regras fiscais com o seu contador."; field "Para confirmar, digite PRODUÇÃO" (case-insensitive, trimmed; accents are not required: "producao" matches); buttons "Cancelar" and "Passar para produção" (`default`, disabled until the text matches). Pending: "Alterando…". Success: toast "Ambiente alterado para produção."; the badge, the block, and the section update; the shell's certificate query is refreshed. If the API refuses with `fiscal_profile_incomplete` ("Para emitir notas, complete o perfil fiscal e envie um certificado digital válido.", 422: production without a valid certificate), the message shows in an `Alert` inside the dialog, which stays open, and the page reads the profile again; any other error is a toast (section 9). The button's own reasons above already keep this from happening in the common case.

Once in production the section shows the badge, the sentence "As notas vão para a SEFAZ de produção e têm valor fiscal." and no button: the docs say how to go to production, not how to come back (Q48).

## States and texts

| State | What the user sees |
|---|---|
| Loading | the real title; skeletons of the status block and of the three sections |
| Not set up (404 on the profile) | the empty form and the status block "Perfil fiscal ainda não preenchido" |
| Loaded | as in the layout |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| Saving | "Salvando…" on the button, the section's fields disabled |
| 422 `invalid` | the API's message under the field in `field`; a field of the address opens nothing (the address is not collapsible here) and takes focus |
| 422 `next_number_locked` | under "Próximo número": the API's message; the page reads the profile again and shows the field locked |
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
- The environment badge always carries its word ("Homologação", "Produção").
- After saving, focus stays on the button; after the environment changes, focus goes to the section's heading and a polite status says "Ambiente: Produção."

## Acceptance criteria covered

From `docs/product/features/tax-rules.md`:

| AC | Where |
|---|---|
| AC-10 (a farm whose document is a CPF issues with it, and its certificate must belong to that CPF) | the "CPF do emitente" row and labels; the certificate dialog's helper names the document |

From `docs/product/features/certificate-expiry-warning.md`: the page shows the certificate's expiry and its badge (the feature leaves "showing the expiry on screen" to the designer); AC-8 (only owners): the page and the menu item are owner only.

Derived from the module: a new profile starts in `Homologation`; only the owner switches to `Production`, and only with a complete profile and a valid certificate; the certificate never goes back in a response; `next_number` changes only before the first issued note.

## Open points

- How the profile is created the first time (the first `PATCH`), the 404 for "not set up", and the routes for the certificate and the environment are answered by the API as built (Q47).
- Whether the environment can go back from production to homologation is not in the docs (Q48): the route takes an `environment` and names only the production refusal, so the page offers no return.
- A clerk with `invoice:create` cannot read the profile (owner only), so they do not know the environment or the certificate's validity before issuing; the API has no status route for them (Q53), and the refusal `fiscal_profile_incomplete` carries the instruction.
- The exact fields of the tax rules are not here: they are the accountant's (`tax-rule-form.md`, Q51).
