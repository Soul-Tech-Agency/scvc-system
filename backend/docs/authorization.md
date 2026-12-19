# Authorization and company kinds

## Authorization

- Permissions are `resource:action`: the resource is the entity in snake_case (`partner`), and the action is `create` (`register`), `read` (`get` and `list`), `update` (`update`), or `delete` (`remove`); one permission uses the action `use` (`shared_account:use`, finance, ADR 0025: paying with another company's account), one the action `watch` (`camera:watch`, monitoring, ADR 0033: opening a camera's live video), and one the action `post` (`shareholder_account:post`, finance, ADR 0042 D8.1: posting on a sócio's current account). `purge` has no permission: only the company owner runs it. The module's `CLAUDE.md` gives the permission of any other usecase.
- Each module exports its permissions in `pub const PERMISSIONS: &[&str]`. `shared_kernel::value_objects::OWNER_GRANTED_PERMISSIONS` lists the permissions only an owner grants (today `shared_account:use`, `shareholder_account:read` and `shareholder_account:post`, ADR 0042 D8.1, and `manual_ticket:create`, ADR 0049 D5): `party` refuses a non-owner who adds one to a member, and `auth` refuses them on integration keys. `shared_kernel::value_objects::KEY_FORBIDDEN_PERMISSION_PREFIXES` lists the prefixes an integration key may never carry, each with its own refusal text (today `camera:` and `camera_recording:`, ADR 0033, and `manual_ticket:`, ADR 0049 D5; rule B11 in `crates/auth/docs/integration-keys.md`): `auth` refuses them on a key's `register` and `update`, so no key reaches a camera or creates a manual ticket.
- **Implied permissions.** `shared_kernel::value_objects::IMPLIED_PERMISSIONS` lists the permissions that carry another (today `camera:watch` implies `camera:read`, Q163 in `docs/product/features/live-cameras.md`, AC-59). The implication is derived when authorization is checked (`Actor::has` and `require`, see `crates/shared_kernel/docs/caller-and-actor.md`), on every path, and is never stored: granting `camera:watch` stores `camera:watch` only, so the API, the assistant, and a role import or copy give the same access as the permissions screen. For the assistant it is applied to the member's permissions before the scope's cut (Q163-b), once: `NEVER_GRANTED` and the cut apply to the derived set, and `has()` on the assistant's actor doesn't derive again, so an implication never brings back a code the cut removed (ADR 0033 D17.3). An implied code is owner-granted or under a key-forbidden prefix only if its implier is too (a test guards the table): a `read` connection of a member with only `camera:watch` reaches the cameras' list and get (Scopes in `crates/auth/docs/assistant.md`). The API answers both lists (Q163-a, ADR 0033 D17): a member's `permissions` (granted, stored) and `effective_permissions` (granted plus implied, computed by the same kernel function as `Actor::has`, never stored or accepted), and `GET /permissions` carries the map `implied` (`{ "camera:watch": ["camera:read"] }`), so the frontend never re-derives the rule.
- **The catalog doesn't follow the runtime configuration** (Q164, Q164-a, AC-60). Two cases differ:
  - **Feature off** (the system doesn't have the feature: `FEATURE_CAMERAS` off, `app/CLAUDE.md`): the module's permissions are hidden from `GET /permissions`, so they can't be granted.
  - **Feature on, its external service not configured yet** (the cameras with `FEATURE_CAMERAS=true` and no `MEDIA_*`): the permissions stay in `GET /permissions`, and the permissions screen marks them "Ainda não ligadas", so an admin can grant them ahead of time and a removed or broken configuration never hides grants that still exist. `GET /permissions` lists them in `not_configured` as well (Q164-b, ADR 0033 D17): `{ "data": [...], "implied": {...}, "not_configured": ["camera:create", ...] }`, computed at startup, the same for every company; `[]` when every service is configured. Feature off: the codes are in neither list.
- `Owner` has every permission; `Restricted` only those granted to it. Integration keys (programs such as the scale automation) carry a fixed list and are never owners. `System` (subscribers and jobs) passes every check.
- A usecase on a company's data starts with `actor.require("partner:create")?`, or `actor.require_owner()?` when only the owner can run it. A usecase with a `&Caller` that needs a logged-in user starts with `let user_id = caller.require_user()?;`.
- Every table with a company's data has a `company_id`. Usecases always filter by `actor.company_id()`, never by a company id received in the `Request`.

## Company kinds

Each company has a kind (`CompanyKind`, from `shared_kernel`), and each module serves some kinds. A module that doesn't serve the active company's kind doesn't exist for it: the scale is only for grain merchants, and a future livestock module will be only for farms.

- Each module exports the kinds it serves in `pub const COMPANY_KINDS: &[CompanyKind]`.
- `app` answers 404 `not_found` to a module's routes when the active company's kind isn't in its `COMPANY_KINDS` (see `app/docs/middleware.md`). Usecases never check the kind.

| Module | `COMPANY_KINDS` |
|---|---|
| `party`, `auth`, `notification`, `audit`, `inventory`, `finance`, `fiscal`, `data_export`, `tasks`, `staff`, `procurement`, `payroll`, `monitoring` | `Farm`, `GrainMerchant` |
| `weighing`, `drying` | `GrainMerchant` |
| `farming` | `Farm` |

`finance` serves both kinds, but some of its features are a grain merchant's (the lousa, grain purchases, withdrawals, purchase contracts, taxes withheld, the finance settings, the receiving capacity, the harvest closing): for now only the screens restrict them, and the routes answer both kinds (see `crates/finance/docs/company-kinds.md`). Enforcing it in the API, with the permission matrix by kind, comes later (backlog #59).

A new kind means a `CompanyKind` variant, a migration that updates the `CHECK` constraint on `party.companies`, and adding it to the `COMPANY_KINDS` of each module that serves it.
