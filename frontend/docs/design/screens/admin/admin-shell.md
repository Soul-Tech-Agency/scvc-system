# Área administrativa: o layout (Admin shell)

**Route:** `/admin` (redirects to `/admin/companhias`) and every `/admin/*` page · **Layout:** Admin (3.8, new) · **Users:** the platform admin · **Permission:** an active admin with a fresh second factor (`admin-verify.md`)

Rules: `docs/product/features/platform-admin.md` (D1, D3, D6). Patterns: 3.1 to 3.5, 3.8.

## Purpose

A place above the companies, visibly different from the company app, so the admin always knows he is not inside a company: no company switcher, no `X-Company-Id`, no company banner, no company menu (D3). It holds only the platform's pages: in slice 1, Companhias and Backups; slice 2 adds Chamados.

## Layout

```
+------------------------------------------------------------------------------+
| [=] (ShieldCheck) Administração da plataforma   Voltar para o sistema  (AS) v |  header h-14
+------------------+-----------------------------------------------------------+
|[S] SCVC Sistemas | (banner slot: only the connection banner)                 |
|  Administração   |                                                           |
|                  | Companhias                                                |
| Plataforma       | 42 companhias                                             |
| |Companhias      | ...                                                       |
|  Backups         |                                                           |
+------------------+-----------------------------------------------------------+
```

Below 768 px: the sidebar is the left `Sheet` (3.1), titled "Menu" with the hidden description "Menu da área administrativa."; the header keeps `[=]`, the `ShieldCheck` icon with "Administração" (the long text from 768 px), and the avatar; "Voltar para o sistema" moves into the user menu.

- **Sidebar** (`AdminSidebar`, the same `Sidebar` composition and amber marker as `AppSidebar`, its own registry in `lib/admin-navigation.ts`, never mixed with the company registry): header with the brand mark, `APP_NAME`, and under it "Administração" in `text-xs text-muted-foreground`. One group "Plataforma":

| Label | Route | Icon |
|---|---|---|
| Companhias | `/admin/companhias` | `Building2` |
| Backups | `/admin/backups` | `DatabaseBackup` |

  No `kinds` and no `requires`: every admin sees both. Slice 2 adds "Chamados" (`LifeBuoy`) first in the group.
- **Header** (left to right): `SidebarTrigger`; the area's mark: `ShieldCheck` (`aria-hidden`) and the text "Administração da plataforma" (`text-sm font-medium`; "Administração" below 768 px); space; `ghost` link "Voltar para o sistema" (`ArrowLeft`, goes to `/`, from 768 px); `AdminUserMenu`.
- **AdminUserMenu** (`DropdownMenu`, the trigger of 3.3): label block with the name and the e-mail; when `GET /admin/me` gives `second_factor_expires_at`, a line in `text-muted-foreground` "Código pedido de novo às {HH:mm}" (or "amanhã às {HH:mm}"); then "Voltar para o sistema" (phones only), "Sair da administração" (`ShieldOff`; `DELETE /admin/second-factor`, then goes to `/`; the elevation ends and the next visit asks the code again; an error shows a toast with the API's message), and, after a separator, "Sair" (the same as 3.3). No "Meu perfil" or "Minhas sessões" here: they belong to the company app, one click away.
- **Banner slot:** only the connection banner (3.4). The company banners (purge, certificate) never show here.
- **Content:** the page templates of 3.5 (List for Companhias, Detail-like sections for Backups), `PageHeader` with exactly one h1. `<title>` is "{Página} · Administração · {APP_NAME}".

## Data

- The admin's queries use their own key prefix (`adminKeys`) and never send `X-Company-Id` (the API ignores it, D1; the client middleware skips it on `/admin/*` paths).
- Entering the area does not change `active_company_id`; "Voltar para o sistema" returns to the company that was active.
- A 404 on any admin call after the area was open (the admin was revoked, AC-2) clears the admin queries and shows the "Página não encontrada" page.

## States

| State | What the user sees |
|---|---|
| Checking, not an admin, code needed | `admin-verify.md` (nothing of this shell is drawn) |
| Page loading | the shell at once, the page's own skeleton (6.6) |
| Offline | the connection banner |

## Accessibility

- The header's area text is real text (not an icon alone), so a screen reader hears where it is; the `nav` of the sidebar is named "Menu da área administrativa".
- Skip link "Ir para o conteúdo" as in the App layout.
- Visual difference from the company app never depends on color alone: the text "Administração da plataforma", the `ShieldCheck`, and the absent company switcher.

## Acceptance criteria covered

AC-1 (nothing drawn for a non-admin), AC-5 (the area gives no company access: no switcher, no company calls), AC-7 (the menu has only Companhias and Backups).

## Open points

- How the admin gets here from the company app: see the question "Entrada da área administrativa" in the report (a menu item for admins needs `GET /me` to say the user is an admin).
