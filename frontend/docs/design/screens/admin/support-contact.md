# Falar com o suporte (no app da companhia)

**Route:** none (an item of the user menu that opens a dialog) · **Layout:** App and Bare (3.3) · **Users:** every member of any company, and a signed-in person with no company · **Permission:** none

Rules: `docs/product/features/platform-admin.md` (D2, AC-14). Patterns: 3.3, 6.4, 6.3 (copy button), 7.7, 7.8. Resolves the open Q12 (a support contact where the screens can not help) for the signed-in app.

## Purpose

Reach the platform's support in one or two clicks: WhatsApp first (where the owners already talk), e-mail second. No history in the system in slice 1 (D2); slice 2 turns this into "Suporte" with requests for owners.

## Where it sits

In the **user menu** (3.3), after "Minhas sessões" (and "Dados exportados" when shown), before a `Separator` and "Sair": item "Falar com o suporte" with the icon `LifeBuoy`. The user menu is in the header of both the App and the Bare layouts, so it is reachable on every signed-in page, on a phone too, without a new header control. Hidden when the platform has no contact set (the API sends neither).

## Layout (the dialog)

```
+--------------------------------------------+
| Falar com o suporte                    [x] |
| Fale com a equipe do SCVC Sistemas por     |
| WhatsApp ou e-mail. Não peça nem envie     |
| códigos de acesso.                         |
|                                            |
| [ (MessageCircle) Abrir o WhatsApp       ] |  primary, full width
| (14) 3333-4444                             |
|                                            |
| E-mail                                     |
| suporte@scvc.com.br        [ Copiar ]      |  mailto link + copy
|                                            |
|                          [ Fechar ]        |
+--------------------------------------------+
```

At 360 px the `Dialog` is full width with the buttons at 44 px.

## Components

`DropdownMenuItem`, `Dialog`, `Button`, `Button` variant `link`, the copy button of 6.3, `Phone` (7.7).

## Content and actions

| Element | What it does | Data |
|---|---|---|
| "Abrir o WhatsApp" (primary, `MessageCircle`) | opens `https://wa.me/{número}?text={mensagem}` in a new tab; the prefilled message is "Olá! Preciso de ajuda com o {APP_NAME}. Companhia: {nome da companhia ativa}." (without the company line when there is no active company). The person edits or sends it in WhatsApp | `whatsapp` |
| the number under it | the WhatsApp number formatted (7.7), selectable | same |
| E-mail | `mailto:` link with the address, and "Copiar" ("Copiar o e-mail do suporte"; hidden status "E-mail copiado.") | `email` |
| Fechar | closes; focus back to the user menu trigger | none |

Only one contact set: only that block shows. API (proposed): `GET /support-contact` → `{ whatsapp: string | null, email: string | null }`, read once after the first paint (`staleTime` 1 hour), from the operator's env (AC-14). The frontend never holds the contacts in its own env (only `NEXT_PUBLIC_API_URL` is public). On an error or with both null, the menu item is not drawn (as 3.7 does for its entries).

## States

| State | What the user sees |
|---|---|
| Contacts loaded | the item and the dialog as above |
| Not configured, or error | no item |
| WhatsApp only / e-mail only | the dialog with that block only (with only e-mail, "Abrir o e-mail" becomes the primary, `Mail`) |

## Accessibility

- The dialog's title is "Falar com o suporte"; focus goes to "Abrir o WhatsApp".
- "Abrir o WhatsApp" says it opens a new tab (hidden " (abre em nova aba)").
- The warning about codes is text in the description, read with the title.

## Acceptance criteria covered

AC-14 (every member, opens the platform's WhatsApp and e-mail set by the operator).

## Open points

- Whether the same contact appears on `/entrar` for a person who cannot sign in (lost access): see the report's question.
- The prefilled WhatsApp text carries the active company's name (the person sees it before sending); `security-qa` reviews it.
