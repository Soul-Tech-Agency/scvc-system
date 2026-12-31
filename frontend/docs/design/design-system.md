# Design system

The base of every screen in the web app. Stack: Next.js (App Router), Tailwind CSS v4, shadcn/ui (Radix), lucide-react. Rules for code live in `frontend/CLAUDE.md`; this file says how things look, behave, and read.

Language: this file is in English; every text the user reads is in pt-BR and is written exactly as shown here.

This file is the index. The detailed rules live in the topic files in `system/`, one subject each; read only the ones the task touches (a screen task usually needs `components.md` and two or three others). The section numbers (2.1, 6.9, 7.12, Q66...) are kept inside the topic files, and the text refers to them by number: the table says where each one lives. A question number (Q1 to Q156) is found with `grep -n "| Q66 |" frontend/docs/design/system/decisions-*.md`.

| File in `system/` | What it covers | Read it when |
|---|---|---|
| `tokens-color.md` | 2. Tokens, 2.1 Color: the `globals.css` variables (light and dark, OKLCH), how dark mode is wired, color roles, contrast targets | you touch colors, `globals.css`, themes, charts, or contrast |
| `tokens-type-spacing.md` | 2.2 Typography (with the display figure and the one exception to sentence case), 2.3 Spacing, 2.4 Radius, elevation, motion, icons, 2.5 Brand | you set text sizes, spacing, touch targets, widths, radius, motion, or icons |
| `app-shell.md` | 3. App shell: layouts (Public, Bare, App, Admin), sidebar and its registry (`kinds` per row, `requires`, `alsoActiveFor`), header, company switcher, the bell of notices, user menu, banner slot, page templates, public layout, pages about companies not in use | you build or change the shell, a page template, a page header, a breadcrumb, or a banner |
| `navigation.md` | 4. Navigation by company kind: the groups and their order, the routes, icons, and permissions of every sidebar entry, the tabs of Compras, and the home redirect | you add or check a menu entry, a route, or what a farm or a cerealista sees |
| `components.md` | 5. Components: 5.1 which shadcn component for what, 5.2 the shared components, and the ones local to each feature | you pick a component or use a shared one (almost every screen task) |
| `patterns-lists.md` | 6.1 Lists, 6.2 Filters and search (period filter, month filter, chips, URL parameters) | the screen has a table, a list, a filter, a search, or a period |
| `patterns-filters.md` | 6.26 The filter bar: search + 2 or 3 main filters, "Mais filtros" (popover; sheet on phones), active chips, widths, 6.26a density (height budget per breakpoint, two lines, one trigger look, phone rows), the shared component | the screen has more than one filter, or you migrate a list's filters |
| `filters-rollout.md` | Inventory of the filters of every list, which are main and which go to "Mais filtros", and the migration batches (temporary) | you migrate a list to 6.26 or ask which filters a list shows |
| `patterns-forms.md` | 6.3 Forms: rules, `FormActions`, copy button, read-only mode, the one dense numeric form | the screen has a form |
| `patterns-form-steps.md` | 6.20 Step-by-step forms: when a form has steps (6 questions or more), grouping and naming, the progress, `Voltar` and `Continuar`, validation per step, the review (`Conferir`), what is kept, the draft in the browser, leaving a dirty form, editing, focus and screen reader, texts, and the plan for the existing forms | the screen registers a new record with 6 or more questions, or you convert a form to steps |
| `patterns-dialogs.md` | 6.4 Dialogs and sheets, 6.5 Confirmations (simple, strong, estorno) | the screen opens a dialog or a sheet, confirms a step, or reverses a record |
| `patterns-states.md` | 6.6 Empty, loading, and error states, 6.7 Page-level states, 6.8 Messages: toasts and alerts | the screen shows loading, empty, error, no permission, not found, a toast, or an alert |
| `patterns-badges.md` | 6.9 Badges: variants, and the statuses of stock, tickets, finance, harvest position and closing, fiscal, purge, export, tasks, staff, purchase requests, farming, drying, and cameras | the screen shows a status or a kind as a badge |
| `patterns-permissions-matrix.md` | 6.10 The permissions matrix (`PermissionsField`), the resource labels, the hint lines, and the actions of each resource | the screen chooses permissions (members, integration keys) or a resource label is needed |
| `patterns-pickers.md` | 6.12 Pickers of records: product, partner, harvest, member, plantio, the typed name (`NameInput`), local pickers, scale codes, finance and fiscal pickers | the screen chooses a product, a partner, a harvest, a member, a plantio, an account, a category, a contract, a lousa, a code of the scale, or a tax profile |
| `patterns-async.md` | 6.11 Code confirmation, 6.13 A record waiting for another module, 6.19 Waiting for the effect of a confirmed code | the screen types a 6-digit code, or follows a record that another module or a job changes a moment later |
| `patterns-finance.md` | 6.14 Parcelas (`InstallmentsField`), 6.15 Operations that follow the stock, 6.16 Attention strip, 6.21 Quality items (`QualityItemsField`), 6.24 Harvest figures, 6.25 The stop sign and the risk | the screen splits a conta into parcelas, shows a purchase, sale, withdrawal, or purchase of supplies, needs the attention strip, edits or shows a classification standard, shows a harvest's figures, or needs a state that must not be missed |
| `patterns-period-close.md` | 6.28 Period close: state badges, `PeriodLockNotice` (the lock, disabled with the reason visible), the reason of a reopen, the optional stock notice, who sees what, personal data of statements, standard strings | the screen closes or reopens a month or an account, reconciles a statement, or can write into a closed period |
| `patterns-files.md` | 6.17 Choosing a file to send (`FileInput`, single, multiple, and batch with a drop zone), 6.18 Downloading and viewing a file | the screen sends, downloads, or shows a file, a photo, or a video |
| `patterns-history.md` | 6.27 The history of a record: `ChangeHistory`, change entries and event entries, before → after per field, origin, outcome, phone form | the screen shows what changed in a record, by whom, when, and the values before and after |
| `patterns-not-charged.md` | 6.29 "Não cobrar" (#140): the words, who sees it, the two-step dialog with the preview, the line "Não cobrado", the badge and the selo (status vs selo, W-8), the estorno with a reason | the screen gives up a charge or a debt, shows a "Não cobrado" status, line, or filter, or reverses one |
| `patterns-phone-first.md` | 6.22 Phone-first screens: which screens are designed at 360 px first, the work item card, the sticky bar, confirmations, one-tap writes, focus after an action | the spec of the screen says "Phone-first" |
| `bottom-bar.md` | 3.9 The phone's bottom bar: destinations, "Mais", when it is hidden, safe area | a phone screen has a fixed bottom bar, or the shell changes |
| `patterns-print.md` | 6.23 Printed documents: the page that is printed and signed, `@page`, what prints, row and block breaks | the spec of the screen says it is printed |
| `inputs-numbers-dates.md` | 7 intro, 7.1 Money, 7.2 Quantities (weights, doses, decimal mode, days), 7.3 Percent and counts, 7.4 Dates and times, 7.5 Date and month input, 7.13 Area and doses, 7.14 A decimal with a unit | the screen shows or types money, a quantity, an area, a date, a month, or a time |
| `inputs-documents-contacts.md` | 7.6 Documents (CPF and CNPJ), 7.7 Phone, 7.8 E-mail, CEP, contact, 7.9 Access code, 7.10 Display components (including `Duration`), 7.11 Fiscal and file formats, 7.12 A value too large to show | the screen has a document, a phone, an e-mail, a CEP, a contact, an NCM, an access key, hours worked, or a blank name from the scale |
| `permissions-errors.md` | 8. Permissions in the interface (hide or disable), 9. Errors from the API (the status and code table) | the screen hides actions by permission or handles an API error |
| `accessibility.md` | 10. Accessibility, and the accessible names and small texts of the shared controls | you check accessibility, or name a control, a sheet, or a hidden text |
| `voice-tone.md` | 11. Voice and tone, the glossary of the business's words, the standard strings | you write any text the user reads |
| `assistant-texts.md` | 15. Texts of the assistant (MCP): where they live (tool guidance, preview lines, preview labels), 15.1 Baixas ("Data do pagamento"), lançamentos and transferências | you write what the assistant tells the member or shows in a preview |
| `screen-index.md` | 12. Screen index (every screen, route, and spec; the URL parameters), 13. How to write a screen spec | you look for the spec of a screen or a route, or write a new spec |
| `decisions-decided-1.md`, `decisions-decided-2.md`, `decisions-decided-3.md`, `decisions-decided-4.md` | 14. Decisions, 14.1 Decided: Q1 to Q73, Q34 to Q88, Q69 to Q123, and Q124 to Q151 | a spec cites a question (Q15, Q66, Q99...) or you need why something is the way it is |
| `decisions-open-1.md`, `decisions-open-2.md` | 14.2 Open: Q10 to Q61 and Q67 to Q107 (and Q152 to Q172), with the options and the recommendation each screen was designed with | you design something that depends on an undecided point |

---

## 1. Direction

The product is an instrument, not a showcase: the clerk reads tables for hours, the scale operator reads a ticket in the sun, the farm manager types with one thumb. The look follows the work.

- **Field green and grain amber.** The primary color is a deep silo-and-lavoura green. The only second color of the brand is a grain amber, used in one place: the marker of the active item in the sidebar, and the brand mark. Everything else is green-tinted gray, white, and the status colors.
- **Firm fields.** Inputs have visible borders (3:1 against the page, on purpose): a field must be findable in sunlight. Dividers are light; the edge of a field is not.
- **Numbers first.** Plex Sans has clean tabular figures. Money, weights, and dates are always right-aligned and tabular; units always follow the number.
- **The look of an app** (approved by the user, 2026-12-24). Rounded cards on a quiet page, with a soft shadow in the light theme and a thin line in the dark one, in place of borders everywhere. No gradients, no cards inside cards. The colors are the ones of 2.1, unchanged. On the computer a list never shows fewer rows than before.
- **One memorable thing:** the amber marker. Nothing else competes with the data.

---
