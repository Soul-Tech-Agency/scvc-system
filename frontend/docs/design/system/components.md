# Components: what to use for what (section 5)

## 5. Components: what to use for what

shadcn components are used as generated (`components/ui/`), changed only for theming. Anything composed from them and used by more than one module lives in `components/shared/`.

### 5.1 shadcn components

| Need | Component | Notes |
|---|---|---|
| Any button | `Button` | `default` (primary, one per screen), `secondary`, `outline` (cancel, filters, row-level actions), `ghost` (icon buttons, toolbar), `destructive` (only inside the confirmation of a removal, and the "Remover" of a settings danger zone), `link` (inline). Sizes: `sm` (table toolbars), `default`, `lg` (auth pages and mobile sticky bars), `icon`. A pending button shows `Spinner` before the pending label and is `disabled` |
| Text, e-mail, number-like text | `Input` | always inside `Field` |
| Several lines | `Textarea` | reasons, notes |
| Field structure | `Field`, `FieldGroup`, `FieldLabel`, `FieldDescription`, `FieldError`, `FieldSet`, `FieldLegend` | with React Hook Form's `Controller`; `data-invalid` on `Field` and `aria-invalid` on the control |
| A prefix or suffix inside an input (R$, kg, search icon, clear button) | `InputGroup` | |
| Pick one of up to 7 options | `Select`; for 2 to 4 options that matter at a glance, `RadioGroup` | |
| Pick one of many, searchable | `Popover` + `Command` (a combobox) | municipalities, companies when there are many |
| Pick several of a few | group of `Checkbox` inside a `FieldSet` | partner types |
| On or off that applies at once | `Switch` | never inside a form that has a Save button; use `Checkbox` there |
| One option shown as a large card | `RadioGroup` with each item wrapped in a bordered label | company kind, role |
| The 6-digit access code | `InputOTP` | see 7.9 |
| A date | `Input` with mask + `Popover` + `Calendar` (react-day-picker, pt-BR) | see 7.5 |
| A table | `Table` + TanStack Table | see 6.1 |
| Pagination | `Pagination` + `Select` for the page size | |
| A label that states a status | `Badge` | see 6.9 |
| A grouped surface | `Card` | auth card, settings sections that need to be told apart. Never a card inside a card |
| A message inside the page | `Alert` | see 6.8 |
| A short message that goes away | `sonner` (`Toaster`, `theme="system"`) | see 6.8 |
| A loading placeholder | `Skeleton` | shaped like the final content |
| A bar that shows how much of a total was reached (a contract's delivery) | `Progress` | decoration only (`aria-hidden`): the same numbers are always written beside it ("300,00 de 500,00 sc") |
| A spinner in a button | `Spinner` | only inside buttons and inline "salvando"; never alone on a page |
| An empty list or result | `Empty` | see 6.6 |
| A confirmation of a destructive or irreversible step | `AlertDialog` | see 6.5 |
| A dialog with a short form or a result | `Dialog` | one task, at most 4 fields |
| A side panel on desktop, a bottom panel on phones | `Sheet` | filters on phones; never for long forms |
| A menu of actions | `DropdownMenu` | row actions, user menu |
| Help that is not essential | `Tooltip` | desktop only, never the only place for information; it also labels icon-only buttons together with `aria-label` |
| Collapsible optional block | `Collapsible` | the address in the partner form |
| The steps of a form that registers a new record with 6 questions or more | `StepForm` (shared), with `Progress`, `Button`, `LabeledValue` | see 6.20 |
| Navigation structure | `Sidebar`, `Breadcrumb`, `Separator`, `Avatar` | |

Not used: `Tabs` for navigating between routes (its semantics are for panels in one page; see `SectionNav` below), `Tabs` or `Accordion` as the steps of a form (6.20: a sequence is not free access, and an accordion hides the answers already given), `Drawer` (vaul; `Sheet` does the job), hover cards, carousels.

### 5.2 Shared components

Names are the contracts the specs use. Each one is described by behavior, not by code.

| Component | Does |
|---|---|
| `AppShell`, `AppSidebar`, `AppHeader`, `CompanySwitcher`, `CompanyPickerDialog`, `UserMenu`, `AppBanner` | the shell (section 3) |
| `PageHeader` | title, description, count, actions, breadcrumb (3.5) |
| `SectionNav` | links styled as underlined tabs for sibling routes (Perfil, Sessões). A `nav` with `aria-label`, the current link has `aria-current="page"`. Created because `Tabs` is not for routes |
| `DataTable` | TanStack Table in manual mode with `meta.total`, the loading, empty, and error states, the mobile list renderer, and the pagination footer (6.1) |
| `FilterBar`, `SearchInput`, `PeriodFilter` | search box with debounce, filters synced to the URL, and the period filter with presets (6.2). `PeriodFilter` takes `value`, `onChange`, `kind` (`past`, the default, or `due`), `allowAll`, and, optional, `label` and `description` (6.2) |
| `CodeConfirmation` | the step where the person types the 6-digit code they received: `/confirmar`, the contact-change dialog, later the company purge (6.11) |
| `ProductCombobox`, `PartnerCombobox`, `HarvestSelect` | pickers of a product, a partner, and a harvest, for forms and filters (6.12); `PartnerCombobox` can put one type first (`typeFirst="broker"`: the broker of a contract) |
| `EmptyState`, `ErrorState`, `ForbiddenState`, `NotAvailableState` | page-level and table-level states (6.6, 6.7) |
| `FormActions` | the Save and Cancel bar, sticky on phones (6.3) |
| `StepForm`, `StepProgress`, `StepActions`, `StepReview` | the step form of 6.20: the shell with the single form state, the checks per step, the history (`?etapa`), the focus, the draft kept in `sessionStorage` (6.20), and the discard guard of "Cancelar"; the line, bar, and list of steps; the `Voltar` and `Continuar` bar; the groups of `Conferir`. `mode="steps"` for a new record and `mode="page"` for the edit page, from one definition of steps |
| `ConfirmDialog` | `AlertDialog` with the `simple` and `strong` variants (6.5) |
| `ReverseMovementDialog` | the estorno of a stock movement (6.5): a `simple` `ConfirmDialog` with the title, the consequence by kind of movement, and the result; the API takes no reason (Q20). Defined in `screens/inventory/movement.md`; used by that page and by the pages of a purchase, a sale, and a purchase of supplies (finance), so it lives in `components/shared` |
| `MoneyInput`, `QuantityInput`, `PercentInput`, `DateInput`, `DocumentInput`, `PhoneInput`, `CepInput`, `ContactInput`, `CodeInput` | masked inputs (section 7); `PercentInput` is the rate of a tax and the percentage of a commission (7.3) |
| `PermissionsField` | the matrix of permissions (6.10) |
| `LabeledValue` | a read-only label and value pair; an empty value shows "—" with the hidden text "não informado" |
| `StatusBadge` | the badge variants of 6.9 |
| `RequirePermission`, `useCan(permission)` | show or hide by the member's permission (section 8) |
| `Money`, `Quantity`, `DateTime`, `Document`, `Phone` | display components for formatted values (7.10) |
| `PaymentAccountSummary` | one payment account of a partner (PIX, bank account, boleto, cheque, dinheiro) with its copy buttons (7.10): the list of `screens/party/payment-accounts.md` and the "Como pagar" block of `screens/finance/title.md` |
| `SectionNav` on a partner | the partner's pages: Dados, Contas para pagamento, Impostos retidos (`screens/party/partner-form.md`, "The partner's pages") |
| `QualityItemsField`, `QualityItemsList`, `WithholdingTaxesField` | local to `features/finance` (6.21; `screens/finance/purchase-withholding-form.md`): the editor and the read-only list of a classification standard's items, and the checkboxes of the taxes of a purchase |
| `Ncm`, `AccessKey`, `FileSize` | display components for the fiscal and file formats (7.11); `AccessKey` has the "Copiar" button |
| `NcmInput`, `AccessKeyInput` | masked inputs for the NCM and the 44-digit access key (7.11) |
| `FileInput` | choosing a file to send: the certificate, the XML and the PDF of a note (6.17) |
| `AddressFields` | the address group (CEP, rua, número, complemento, bairro, UF, município with its IBGE code): the group of the partner form, moved here because the fiscal profile needs it too. Props: all required but the complemento, or all-or-nothing (the partner form wraps it in its `Collapsible` and "Limpar endereço"). The behavior and messages are those of `screens/party/partner-form.md` |
| `OperationInvoices`, `IssueInvoiceDialog` | the block "Notas fiscais" of a sale, a purchase, a purchase of supplies, and a freight, and the dialog that issues the note of a sale (`screens/fiscal/issue-invoice-dialog.md`); shared because finance pages and the fiscal module meet there, as `ReverseMovementDialog` does |
| `CancelPurgeDialog` | the `simple` `ConfirmDialog` that cancels a company's purge, used by the banner, `/companhia`, `/companhia/apagar`, and the list of removed companies. Props: the target (the active company, or a removed one by id) and its name. The texts of the active company are in `screens/party/purge-banner.md`; those of a removed one, in `screens/party/removed-companies.md` |

---
