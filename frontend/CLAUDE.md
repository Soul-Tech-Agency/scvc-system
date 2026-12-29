# Frontend

The web app of the system, for farms and grain merchants. It talks only to the Rust API in `backend/`.

**Stack:** Next.js (App Router) with TypeScript in strict mode, pnpm, Tailwind CSS, shadcn/ui (Radix), lucide-react, TanStack Query, TanStack Table, React Hook Form, Zod, nuqs, date-fns with `@date-fns/tz`, sonner, Recharts (through shadcn's charts), and openapi-typescript with openapi-fetch (the API's types and client, generated from the backend's OpenAPI spec). Tests: Vitest, Testing Library, MSW, Playwright, and `@axe-core/playwright`. Use the latest stable versions when the project is created, and keep them pinned in `pnpm-lock.yaml`.

## Docs to read

Read only what the task needs.

| Task | Docs |
|---|---|
| Any task | this file |
| A screen | the index `docs/design/design-system.md`, only the topic files in `docs/design/system/` that the screen uses, and the screen's spec in `docs/design/screens/<module>/` |
| Calling an endpoint | its types in `src/lib/api/schema.ts`, and its usecase rules in `backend/crates/<module>/CLAUDE.md` and the topic file in its `docs/` (only those parts) |
| A feature | its spec in `docs/product/features/` (at the repository root) |

## Structure

```
frontend/
├── CLAUDE.md
├── docs/design/            # design system and screen specs (written by the UX/UI designer)
├── e2e/                    # Playwright tests
├── public/
└── src/
    ├── app/                # routes only: layouts, pages, loading and error files
    │   ├── (public)/       # /entrar, /cadastro, /confirmar
    │   └── (app)/          # the logged-in area, with the active company
    ├── components/
    │   ├── ui/             # shadcn/ui components, as generated; changed only for theming
    │   └── shared/         # app-wide components: DataTable, MoneyInput, DocumentInput, PageHeader...
    ├── features/<module>/  # one folder per backend module: party, auth, inventory, weighing, finance, fiscal, audit, tasks, staff, procurement, farming (drying has no screens since 2026-12-24)
    │   ├── api/            # fetch functions over the typed client, query keys, query and mutation hooks
    │   ├── schemas/        # form schemas (Zod)
    │   └── components/     # the module's components and forms
    ├── lib/                # api/ (generated types and client), query client, formatters, units, masks, utils
    └── test/               # test setup, MSW handlers, factories
```

- URL paths are in pt-BR, because users see them (`/estoque/movimentos`, `/financeiro/contas-a-pagar`); identifiers and file names are in English.
- A feature never imports from another feature's folder: what both need goes to `components/shared/` or `lib/`.

## Data and the API

- **Where data is fetched.** The API lives on its own subdomain (`api.<domain>`) with an `HttpOnly` session cookie that the frontend can't read. So Server Components render the layout, and data comes from TanStack Query in Client Components, calling the API from the browser with `credentials: 'include'`. No Next.js route handlers or server actions for business data.
- **Authentication.** `GET /me` tells whether the user is logged in; a 401 from any request sends the user to `/entrar`, keeping the path to return to (only relative paths). There is no auth logic in Next.js middleware: the cookie belongs to the API's domain.
- **Active company.** Chosen after login (`GET /companies`), kept **per tab** by `lib/active-company.ts` (memory, then `sessionStorage`), and sent in the `X-Company-Id` header on every request. The company a tab shows is the one it reads and writes: a choice in another tab never changes it, and a reload keeps it. `localStorage` holds only `active_company_id` (what a tab without a company opens: the one of the tab last used), `active_user_id` (tells the other tabs that another person signed in; the tab keeps its own in `sessionStorage`, so it also knows after a reload), the member's default harvest (`safra_padrao:{user}:{company}`, `docs/design/system/app-shell.md` 3.3), the last filters of each list (`filtros:{user}:{company}:{path}`, "Remembered filters" in `docs/design/system/patterns-filters.md`), and the choice to turn off the sound of the notices (`som_dos_avisos`, "Som dos avisos" in `docs/design/system/app-shell.md` 3.3: per browser, not per user or company, absent while the sound is on, and kept after signing out, so it also holds for the next person who signs in there). Signing out, or another person signing in, makes every tab drop its company, drafts, and query cache; losing a company clears only the tab that found out. Changing it clears the query cache. A 400 `company_required` opens the company picker. The company's `kind` decides the menu: modules that don't serve that kind are hidden (see Company kinds in `backend/docs/authorization.md`).
- **API types and client** (`lib/api/`):
  - `schema.ts` is generated from `backend/openapi.json` by `pnpm api:types` (openapi-typescript) and never edited by hand. When the backend's spec changes, regenerate it and fix what the compiler points out.
  - `client.ts` is an `openapi-fetch` client typed with it: the base URL from `NEXT_PUBLIC_API_URL`, `credentials: 'include'`, and a middleware that adds `X-Company-Id` and turns `{ error: { code, message, field } }` into an `ApiError` with `status`, `code`, `message`, and `field`.
  - Every call goes through this client, so a path, parameter, or field that doesn't exist in the API fails at compile time.
- **TanStack Query.** Query keys come from a factory per feature (`partnerKeys.list(filters)`). Default `staleTime` of 30 seconds. A mutation invalidates the queries it affects. Never fetch in `useEffect`. A write never waits for the connection: mutations have `networkMode: "always"` (`lib/query-client.ts`), so without internet they fail at once with the network error and are never sent later by themselves; a query read inside a submit, before the write, sets it too. Only the uploads in parts resume on their own (`lib/api/chunked-upload.ts`).
- **Lists.** Paginated and filtered by the API (`page`, `per_page`, filters); the page and the filters live in the URL with nuqs, so a list survives a reload and the back button. TanStack Table in manual mode, with `meta.total`.

## Forms

- React Hook Form with `zodResolver`, one Zod schema per form in `features/<module>/schemas/`, mirroring the backend's validations. The backend is the authority.
- API errors: a 422 `invalid` goes to its field with `setError(field, { message })`; any other error shows the API's `message` (already in pt-BR) in a toast.
- The submit button is disabled while the request runs; a form never submits twice.
- Step forms (design system 6.20) keep a draft of what was typed in `sessionStorage`, never in `localStorage`: one per user, company, and form, not encrypted, expiring 8 hours after the last change, cleared on save, on discard, on "Sair", and when the company changes, and never holding a field marked `sensitive` (documents, PIX keys, the bank's branch and account number, access keys of notas fiscais, files, secrets, codes). It is the only personal data the frontend writes to the browser. The pending key of a register (`chave_envio:`, `title-form.md`) is cleared with the drafts, except when the company changes.

## Formats

Match the backend:

- **Money**: integer cents in the API. Shown with `Intl.NumberFormat('pt-BR', { style: 'currency', currency: 'BRL' })`; inputs take reais and convert to cents with integer math, never floats.
- **Quantities**: the product's smallest unit in the API (grams, milliliters, units). Shown in kg or L, and in sacas of 60 kg for grain where the screen says so. Helpers in `lib/units.ts`. A ticket's discount weights, `final_weight_kg`, and `stock_weight_kg` are decimal strings of up to 3 places (`"857.5"`), read and written with string and integer math, never through a float.
- **Areas**: whole square meters in the API; typed and shown in alqueire paulista (the default), hectares, and alqueire mineiro (design system 7.13). Helpers in `lib/units.ts`.
- **Dates**: the API sends ISO 8601 with offset; they are shown in Brasília time (`America/Sao_Paulo`), as `dd/MM/yyyy` and `HH:mm`. Dates without time are sent as `yyyy-MM-dd`; a month is `yyyy-MM`, shown as `MM/yyyy`.
- **Documents**: CPF and CNPJ inputs with masks; a CNPJ can be alphanumeric (12 letters or digits, then 2 digits), so the mask accepts letters in its first 12 positions. Sent without punctuation, in uppercase.
- **Phones** with a Brazilian mask, sent with `+55`; **CEP** with 8 digits.

## UI

- shadcn/ui components first: compose them, don't fork them. A component used by two modules goes to `components/shared/`.
- Every view has loading (Skeleton), empty, and error states. Destructive actions are confirmed with an `AlertDialog`; success shows a toast.
- Accessible (WCAG 2.2 AA): labels on every input, keyboard navigation, visible focus, enough contrast, and color never as the only signal.
- Designed for desktop first, but every screen works at 360 px wide. The exception is the phone-first screens (design system 6.22), designed at 360 px first: the employee's Início and Meu ponto; Hoje, Minhas tarefas, a task, a new observation, the day's round, and a routine's run of tasks.
- Colors, fonts, spacing, and radius only from the theme tokens in `docs/design/system/tokens-color.md` and `tokens-type-spacing.md`; no hard-coded colors.
- Texts users read are in pt-BR and come from the screen spec.

## Conventions

- Minimal changes: only what the task needs. No inline comments in code.
- TypeScript strict; no `any`; no non-null assertions (`!`) outside tests.
- `"use client"` only on the components that need it, as low in the tree as possible.
- Named exports, except where Next.js requires a default (pages, layouts).
- File names in kebab-case; components in PascalCase.
- The only public environment variables are `NEXT_PUBLIC_API_URL` and `NEXT_PUBLIC_MEDIA_URL` (the video server's origin, ADR 0033 D15); never put a secret in `NEXT_PUBLIC_*`.
- Security headers in `next.config` (CSP, `frame-ancestors 'none'`, `Referrer-Policy`, `Permissions-Policy`, `X-Content-Type-Options`); no `dangerouslySetInnerHTML`.
- A new dependency only with a reason, preferring what is already in the stack.

## Tests

- Unit and integration: Vitest, Testing Library, and MSW, next to the file (`*.test.tsx`). MSW handlers are typed with the generated `paths` (openapi-msw), so they return the backend's exact shapes.
- End to end: Playwright in `e2e/`, with axe on each screen.
- A hook, form, or component is finished only when its tests are written and pass.

## Validation

Before finishing any task, run once from `frontend/`:

```bash
pnpm lint
pnpm typecheck
pnpm test
pnpm build
```

When other agents work on other modules at the same time, a task that owns one module validates only that module, and the full run happens in the integration step (see Parallel work in the root `CLAUDE.md`).

## Pending (do not implement until defined)

Nothing for now.
