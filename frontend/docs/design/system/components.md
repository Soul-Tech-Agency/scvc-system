# Components: what to use for what (section 5)

## 5. Components: what to use for what

shadcn components are used as generated (`components/ui/`), changed only for theming. Three files also carry behavior of ours, each guarded by a test, so generating them again must keep it: `select.tsx` (`e2e/list-closing.spec.ts`), `dropdown-menu.tsx` (`dropdown-menu.test.tsx`) and `calendar.tsx` (`date-input.test.tsx`). Anything composed from them and used by more than one module lives in `components/shared/`.

### 5.1 shadcn components

| Need | Component | Notes |
|---|---|---|
| Any button | `Button` | `default` (primary, one per screen), `secondary`, `outline` (cancel, filters, row-level actions), `ghost` (icon buttons, toolbar), `destructive` (only inside the confirmation of a removal, and the "Remover" of a settings danger zone), `link` (inline). Sizes: `sm` (table toolbars), `default`, `lg` (auth pages and mobile sticky bars), `icon`. A pending button shows `Spinner` before the pending label and is `disabled` |
| Text, e-mail, number-like text | `Input` | always inside `Field` |
| Several lines | `Textarea` | reasons, notes |
| Field structure | `Field`, `FieldGroup`, `FieldLabel`, `FieldDescription`, `FieldError`, `FieldSet`, `FieldLegend` | with React Hook Form's `Controller`; `data-invalid` on `Field` and `aria-invalid` on the control |
| A prefix or suffix inside an input (R$, kg, search icon, clear button) | `InputGroup` | |
| Pick one of up to 7 options | `Select`; for 2 to 4 options that matter at a glance, `RadioGroup` | a fixed, ordered list of more options that is searched by typing (the 25 slots of a shift, `ReadingTimeSelect`) stays a `Select`, and on phones it opens as a bottom `Sheet` (6.12) |
| Pick one of many, searchable | `Popover` + `Command` (a combobox) | municipalities, companies when there are many |
| Pick several of a few | group of `Checkbox` inside a `FieldSet` | partner types |
| On or off that applies at once | `Switch` | never inside a form that has a Save button; use `Checkbox` there |
| One option shown as a large card | `RadioGroup` with each item wrapped in a bordered label | company kind, role |
| The 6-digit access code | `InputOTP` | see 7.9 |
| A date | `Input` with mask + `Popover` + `Calendar` (react-day-picker, pt-BR) | see 7.5. With the calendar or the months open, the first press outside follows the search list (6.12): over a button, a link or a check box it only closes the panel. `Calendar` keeps its parts between renders, so that it never takes the focus back from the field where the person went |
| A table | `Table` + TanStack Table | see 6.1 |
| Pagination | `Pagination` + `Select` for the page size | |
| A label that states a status | `Badge` | see 6.9 |
| A grouped surface | `Card` | auth card, settings sections that need to be told apart. Never a card inside a card |
| A message inside the page | `Alert` | see 6.8 |
| A stop sign: a state that must not be missed (the receiving capacity below zero) | `Alert` with `bg-destructive text-destructive-foreground border-destructive`, `role="alert"` | 6.25; one per page; never for an ordinary error |
| A group of independent figures that will grow | `section`s each with an `h2`, in a responsive grid | 6.25, "A page of blocks" |
| A short message that goes away | `sonner` (`Toaster`, `theme="system"`) | see 6.8 |
| A loading placeholder | `Skeleton` | shaped like the final content |
| A bar that shows how much of a total was reached (a contract's delivery) | `Progress` | decoration only (`aria-hidden`): the same numbers are always written beside it ("300,00 de 500,00 sc") |
| A spinner in a button | `Spinner` | only inside buttons and inline "salvando"; never alone on a page |
| An empty list or result | `Empty` | see 6.6 |
| A confirmation of a destructive or irreversible step | `AlertDialog` | see 6.5 |
| A dialog with a short form or a result | `Dialog` | one task, at most 4 fields |
| A side panel on desktop, a bottom panel on phones | `Sheet` | filters on phones; never for long forms |
| A menu of actions | `DropdownMenu` | row actions, user menu. No submenu: one opens outside the menu, so a touch on it counts as a touch outside and only closes the menu. The first screen that needs one teaches `spendTouchesOutside` to accept it first, with a test by touch |
| Help that is not essential | `Tooltip` | desktop only, never the only place for information; it also labels icon-only buttons together with `aria-label` |
| Collapsible optional block | `Collapsible` | the address in the partner form |
| The steps of a form that registers a new record with 6 questions or more | `StepForm` (shared), with `Progress`, `Button`, `LabeledValue` | see 6.20 |
| Navigation structure | `Sidebar`, `Breadcrumb`, `Separator`, `Avatar` | |
| A choice of 2 or 3 views of the same list that also shows a count (the review's "Para revisar (3)" and "Sem motivo (2)") | `ToggleGroup` (type single, items with `aria-pressed`, 44 px on phones) | a filter written in the page's own address; never for navigation between routes, and never when the options need no count (then a `Select` or `RadioGroup`) |
| Two views of one page (a list that shows "Faltam" or "Todos") | `Tabs` | the panels share one page and one URL parameter; never routes (use `SectionNav`) |

Not used: `Tabs` for navigating between routes (its semantics are for panels in one page: it is used for views of one page only, the row above; routes use `SectionNav` below), `Tabs` or `Accordion` as the steps of a form (6.20: a sequence is not free access, and an accordion hides the answers already given), `Drawer` (vaul; `Sheet` does the job), hover cards, carousels.

### 5.2 Shared components

Names are the contracts the specs use. Each one is described by behavior, not by code.

| Component | Does |
|---|---|
| `AppShell`, `AppSidebar`, `AppHeader`, `CompanySwitcher`, `CompanyPickerDialog`, `OpenClaudeButton`, `NoticeBell`, `UserMenu`, `ShellBanner` | the shell (section 3) |
| `CopyButton`, `ConnectorAddress` | the button that copies a URL and says so (3 seconds of "Copiado", a polite "URL copiada.", an error when the browser refuses); the assistant connector's address with that button (3.3) |
| `PageHeader` | title, description, count, actions, breadcrumb (3.5) |
| `SectionNav` | links styled as underlined tabs for sibling routes (Perfil, Sessões; the two lists of Compras). A `nav` with `aria-label`, the current link has `aria-current="page"`. Created because `Tabs` is not for routes. An item may carry a 16 px icon; one item may be marked **highlighted** (semibold even when it is not the current one: the grain tab of Compras, `screens/procurement/purchase-requests.md`); it is not drawn when only one item is visible; below 640 px the items share the width equally at 44 px and a label that does not fit wraps to two lines |
| `DataTable` | TanStack Table in manual mode with `meta.total`, the loading, empty, and error states, the mobile list renderer (one card per row, 12 px apart), and the pagination footer (6.1). Its container is a `surface` whose corner cells carry the radius: it never clips, so the header stays sticky and widened text is not cut |
| `FilterBar`, `SearchInput`, `PeriodFilter` | search box with debounce, filters synced to the URL, and the period filter with presets (6.2). `PeriodFilter` takes `value`, `onChange`, `kind` (`past`, the default, or `due`), `allowAll`, and, optional, `label` and `description` (6.2) |
| `MonthRangeFilter` | the period filter of months, with presets and two `MonthInput`s (6.2) |
| `CodeConfirmation` | the step where the person types the 6-digit code they received: `/confirmar`, the contact-change dialog, later the company purge (6.11) |
| `ProductCombobox`, `PartnerCombobox`, `HarvestSelect` | pickers of a product, a partner, and a harvest, for forms and filters (6.12); `PartnerCombobox` can put one type first (`typeFirst="broker"`: the broker of a contract; `typeFirst="supplier"`: the supplier of an expense) and can open with a search already typed (`initialSearch`); `ProductCombobox` can leave categories out or take one only (`excludeCategories`, `only`); `HarvestSelect` shows the safra's type and has a required mode with no "Todas as safras" (6.12) |
| `MemberCombobox` | chooses one or several members of the company; the value is the `user_id` (6.12) |
| `PlantingPicker` | the safra and the talhão of a plantio (6.12) |
| `NameInput` | a text field whose value is a typed name (a store, a person) with suggestions of the names already used, so the same name is always typed the same way (6.12) |
| `EmptyState`, `ErrorState`, `ForbiddenState`, `NotAvailableState` | page-level and table-level states (6.6, 6.7) |
| `FormActions` | the Save and Cancel bar, sticky on phones (6.3). It takes an optional `summary` (a line at its left, "2 selecionados · 975,33 sc" or "30 tickets · R$ 22.845,00") and a `sticky` prop that keeps it at the bottom on every width, for a page whose count must stay in view while a long list scrolls (`service-contract-ticket-suggestions.md`, `service-statement-form.md`) |
| `StepForm`, `StepProgress`, `StepActions`, `StepReview` | the step form of 6.20: the shell with the single form state, the checks per step, the history (`?etapa`), the focus, the draft kept in `sessionStorage` (6.20), and the discard guard of "Cancelar"; the line, bar, and list of steps; the `Voltar` and `Continuar` bar; the groups of `Conferir`. `mode="steps"` for a new record and `mode="page"` for the edit page, from one definition of steps |
| `ConfirmDialog` | `AlertDialog` with the `simple` and `strong` variants (6.5); an optional `reason` (label, required message and, when the API asks for a minimum, `help` under the field) adds a required `Textarea`, given trimmed to `onConfirm`. An optional `notice` shows between the text and the buttons; with `noticeDescribes`, a screen reader hears it with the text when the dialog opens (for a warning, not for a list or a field). With `refused`, for an action that this person can't do, the `notice` says why in place of the text, and there is no reason and no confirm, only "Fechar", which takes the focus when the refusal arrives with the dialog open |
| `ReverseMovementDialog` | the estorno of a stock movement (6.5): a `simple` `ConfirmDialog` with the title, the consequence by kind of movement, and the result; a purchase of grain asks the required "Motivo do estorno", a sale and a purchase of supplies ask nothing. Defined in `screens/inventory/movement.md`; used by that page and by the pages of a purchase, a sale, and a purchase of supplies (finance), so it lives in `components/shared`. It takes an optional `extra` notice line, which the page of a purchase of supplies uses to say that the request it is the expense of goes back to «Falta lançar» |
| `MoneyInput`, `QuantityInput`, `PercentInput`, `DateInput`, `MonthInput`, `AreaInput`, `DocumentInput`, `PhoneInput`, `CepInput`, `ContactInput`, `CodeInput` | masked inputs (section 7); `PercentInput` is the rate of a tax and the percentage of a commission (7.3), with whole numbers where a screen asks (`decimals={0}`); `QuantityInput` also has a decimal mode for a quantity that is not in a stock unit (7.2) and the dose units (7.2); `MonthInput` is the month a record refers to, a masked `mm/aaaa` and a grid of months (7.5); `AreaInput` is the area in ha, alq. paulista, and alq. mineiro (7.13) |
| `PermissionsField` | the matrix of permissions (6.10) |
| `LabeledValue` | a read-only label and value pair; an empty value shows "—" with the hidden text "não informado" |
| `StatusBadge` | the badge variants of 6.9 |
| `RequirePermission`, `useCan(permission)` | show or hide by the member's permission (section 8) |
| `Money`, `Quantity`, `DateTime`, `Document`, `Phone` | display components for formatted values (7.10) |
| `ChangeHistory` | the history of a record, newest first, with before and after per field, the origin, and the outcome (6.27, `patterns-history.md`); first used by the ticket |
| `ScaleRemovalReasonFields`, `ScaleRemovalReasonDialog`, `TicketCombobox` | the reason a ticket was deleted at the scale (the `Select`, the optional new ticket, the text of "Outro"), alone in a dialog or inside the decisions of the review; local to `features/weighing` (`screens/weighing/scale-removal-reason.md`) |
| `Duration` | hours worked as `8h04` (7.10) |
| `Area` | an area in ha, alq. paulista, and alq. mineiro (7.13) |
| `PaymentAccountSummary` | one payment account of a partner (PIX, bank account, boleto, cheque, dinheiro) with its copy buttons (7.10): the list of `screens/party/payment-accounts.md` and the "Como pagar" block of `screens/finance/title.md` |
| `SectionNav` on a partner | the partner's pages: Dados, Contas para pagamento, Impostos retidos (`screens/party/partner-form.md`, "The partner's pages") |
| `SectionNav`s of the modules | tasks and routines, talhões and propriedades, dryers and silos, the two lists of Compras, and the payments to employees (navigation, section 4) |
| `QualityItemsField`, `QualityItemsList`, `WithholdingTaxesField` | local to `features/finance` (6.21; `screens/finance/purchase-withholding-form.md`): the editor and the read-only list of a classification standard's items, and the checkboxes of the taxes of a purchase |
| `Ncm`, `AccessKey`, `FileSize` | display components for the fiscal and file formats (7.11); `AccessKey` has the "Copiar" button |
| `NcmInput`, `AccessKeyInput` | masked inputs for the NCM and the 44-digit access key (7.11) |
| `FileInput` | choosing a file to send, in two variants: the single (the certificate, the XML and the PDF of a note) and the multiple (photos and videos, with the camera on phones), 6.17 |
| `AddressFields` | the address group (CEP, rua, número, complemento, bairro, UF, município with its IBGE code): the group of the partner form, moved here because the fiscal profile needs it too. Props: all required but the complemento, or all-or-nothing (the partner form wraps it in its `Collapsible` and "Limpar endereço"). The city comes from the IBGE list, downloaded when its picker (`CityField`) opens, or is typed with its code. The behavior and messages are those of `screens/party/partner-form.md` |
| `OperationInvoices`, `IssueInvoiceDialog` | the block "Notas fiscais" of a sale, a purchase, a purchase of supplies, and a freight, and the dialog that issues the note of a sale (`screens/fiscal/issue-invoice-dialog.md`); shared because finance pages and the fiscal module meet there, as `ReverseMovementDialog` does |
| `CancelPurgeDialog` | the `simple` `ConfirmDialog` that cancels a company's purge, used by the banner, `/companhia`, `/companhia/apagar`, and the list of removed companies. Props: the target (the active company, or a removed one by id) and its name. The texts of the active company are in `screens/party/purge-banner.md`; those of a removed one, in `screens/party/removed-companies.md` |

Components local to a feature (a feature never imports from another, so what two modules need goes to `components/shared`):

- `features/tasks`: `WorkItemCard` (6.22), `AreaSelect`, `SectorSelect`, `SectorCombobox` (6.12), `MediaChooser`, `ObservationFiles`, `PreviewButton`, `SmallPreview` (`screens/tasks/attachments.md`; the viewer is the shared `MediaViewer`), `ChecklistItemsField`, `WeekdaysField` (`screens/tasks/routine-form.md`).
- `features/staff`: `PunchBar` and `TodayPunches` (`screens/staff/employee-home.md`), `MonthNav`, `DayItem`, and `DayDetailSheet` (`my-time.md`; `MonthNav` is also used by `employee-time-sheet.md`), `DayPunchesSheet` and the three dialogs of `punch-adjustments.md`, `DayNav` (`time-clock-day.md`), `EmployeeAccessDialog`, `EmployeeTerminateDialog`, `WorkScheduleDialog` and `AbsenceDialog` (`expected-hours-dialogs.md`), `DaySituationBadge`, `DayFigures`, and `MonthTotals` (`employee-time-sheet.md`, also on `my-time.md`), `CloseTimeSheetDialog`, `ReopenTimeSheetDialog`, and `TimeSheetPaper` (`time-sheet-print.md`, 6.23).
- `features/finance` (#70: `ContractsTotalsPanel`, `ContractsTotalsProduct`, `ContractsTotalsSituation` and `ContractsTotalsCard`, in `screens/finance/contracts-totals.md` and `contracts-totals-home-card.md`; also, besides the quality items and the taxes of a purchase, listed above): `HarvestProductFigures` and `OwnersBalances` (6.24; used by the position, the closing form, and the closing page) and the blocks of the receiving capacity (6.25; `screens/finance/receiving-capacity.md`); the list of sócios of `screens/finance/settings.md` (local to that page); `DaysInput` (7.2); the service contracts (#84, provisional): `ServiceLinesField` (the editor of the two lines, Limpeza and Secagem, with the model, the price, the base moisture and the worked example; `screens/finance/service-contract-form.md`), `ServiceContractName` (the full, sentence, and short forms of a service contract's name), and the preview table of a statement, shared by the form and the statement's page (`ServiceStatementItemsTable`). A small hook that asks the kind of an employee (Registrado or Diarista) from `GET /employees?partner_id=` is in `lib/`, because the payment form needs it and a feature never imports another.
- `features/procurement`: `RequestStatusBadge` (the statuses of 6.9), `QuoteTable` (the comparison of the stores, with its phone blocks), `RequestStatusBlock` and `ExpenseBlock` (`screens/procurement/purchase-request.md`).
- `features/farming`: `FieldCombobox`, `PropertySelect`, `PlantingCombobox` (inside `PlantingPicker`), `PlantingDialog`, `CancelApplicationDialog` (`screens/farming/`).
- `features/monitoring` (#85, provisional): `CameraTile`, `CameraStatus` (the badge and the status line), `CamerasUnavailableState`, `PublishUrlDialog` (the URL shown once), `RotateKeyDialog`, `RemoveCameraDialog`, and `LivePlayer` (WHEP, then `hls.js`; `screens/monitoring/`). `formatElapsed` ("25 min", "2 h 5 min", "3 dias") goes to `lib/` beside the other formatters.
- `DecimalInput` (7.14) moves to `components/shared` when the service contracts' base moisture uses it (a feature never imports another).

---
