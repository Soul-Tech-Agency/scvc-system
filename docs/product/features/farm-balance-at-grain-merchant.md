# The farm's balance at the cerealista

**Status:** specified; slices 1 and 2 ready once Q1 to Q5 are answered (recommendations in place) · **Modules:** `party` (the link between companies), `inventory` (the partner's grain balance read from the other company), `finance` (the farm's harvest position), frontend · **Company kinds:** the link joins a `Farm` and a `GrainMerchant` · **Backlog:** #61; the link also serves #50 · Rules: [party, company links](../../backend/crates/party/docs/company-links.md), [finance, the farm's harvest position](../../backend/crates/finance/docs/harvest-position.md#the-farms-harvest-position), [inventory, transfer between companies](../../backend/crates/inventory/docs/transfers-and-reversals.md#transfer-between-companies), [farm-vs-grain-merchant](farm-vs-grain-merchant.md)

## Problem

A farm stores its grain at a cerealista, where the farm is a partner (a producer) and its balance is that partner's stock. The farm's harvest position shows produced × sold by contract, but not what is left at the cerealista: that balance lives in the cerealista's company, and the only read across companies is the transfer between companies of the same document root, which a farm on the owner's CPF and a cerealista on a CNPJ never share.

## Decisions (user, 2026-10-27, `docs/delivery/decisions.md`)

| Topic | Decision |
|---|---|
| How the farm reads the balance | option (a): a link between companies set by the owner, the farm ↔ its partner record in the cerealista |
| Who reads | a member of both companies, reusing the transfer's membership check (the active company through its own permissions, the other through `MembershipDirectory`) |
| Reuse | the same link serves #50 (the harvest per field read from the cerealista's tickets) |
| Rejected | widening the same-root rule; typing the balance by hand |

## User stories

- As the owner of a cerealista and of a farm stored in it, I want to link the farm to its record in the cerealista, so that the farm sees its own grain there without anyone typing it.
- As the farm's owner, I want my harvest position to show my balance at the cerealista next to what I produced and sold, so that I know what grain I still have stored.
- As the cerealista's owner, I want only the linked partner's balance to cross to the farm, so that no other producer's data leaves my company.

## Slices

| Slice | What | Status | Depends on |
|---|---|---|---|
| 1 | The link: create, list, remove, audit (AC-1 to AC-8) | ready after Q1, Q2, Q5 | the designer's screen (where the owner manages links) |
| 2 | The balance in the farm's harvest position (AC-9 to AC-15) | ready after Q3, Q4 | slice 1; #58 slice 2 (the farm's harvest position) |

## Acceptance criteria

The behaviors marked with a question follow the recommendation; they change if the user answers otherwise.

### Slice 1: the link

- **AC-1** (Q1, Q2) Given the owner of cerealista C, who is also a member of farm F, and partner P of C whose document is F's document, when they link F to P, then the link is created, shown in both companies, and audited in both (`party.company_link.create`).
- **AC-2** (Q2) Given P's document isn't F's, then 422 `link_partner_not_company` ("O cadastro escolhido na cerealista não tem o documento da fazenda.") and nothing is created.
- **AC-3** (Q1) Given a member of C who isn't its owner, or the owner of C who isn't a member of F, or an integration key, then 403 and nothing is created.
- **AC-4** Given F is not a `Farm` or C is not a `GrainMerchant`, then 422 `invalid_company_kind` ("O vínculo liga uma fazenda a uma cerealista.").
- **AC-5** (Q5) Given F already linked to C, then a second link between them answers 409 `company_link_exists` ("Esta fazenda já está vinculada a esta cerealista."); F linked to cerealista D too is allowed.
- **AC-6** Given a link, when the owner of F or of C removes it, then reads through it stop at once, audited in both companies.
- **AC-7** Given P removed in C, then the link stays but reads show "O cadastro da fazenda na cerealista foi removido."; given P purged, or F or C purged, then the link is deleted.
- **AC-8** Given a member of F only, then they see that F is linked to C by C's name, and nothing of C's data.

### Slice 2: the balance in the farm's harvest position

- **AC-9** (Q3) Given F's safra "Soja 2025/26" (soja, 1ª safra, 01/09/2025 to 31/08/2026) and C's harvest "Soja 25/26" (soja, 1ª safra, overlapping dates), and P's balance in C of C's soja products in it of 3.000.000 kg, when a member of both opens F's "Posição da safra", then it shows "Saldo na cerealista" 50.000 sacas, with C's name and harvest name ([The farm's harvest position](../../backend/crates/finance/docs/harvest-position.md#the-farms-harvest-position)).
- **AC-10** (Q4) Given the reader is a member of F but not of C, or lacks the permission in C, then the block reads "Para ver o saldo na {cerealista}, peça acesso a ela ao dono." and the rest of the position shows.
- **AC-11** Given F has no link, then the block reads "Vincule a fazenda ao cadastro dela na cerealista para ver o saldo." (only to F's owner; hidden for other members).
- **AC-12** (Q5) Given F linked to C (50.000 sacas) and D (10.000 sacas), then one line each and the total, 60.000 sacas.
- **AC-13** Given C has no harvest matching F's safra, then C's line reads "Sem safra correspondente na {cerealista}." with 0 counted.
- **AC-14** Given the read, then only P's balance crosses: no other partner, no movement, ticket, price, or value of C; nothing is written in either company.
- **AC-15** Given sacas, then the balance is in sacas of 60 kg from the final weight, as the rest of the position, rounded on screen only.

## Out of scope

- #50 itself (the colheitas read from C's tickets): it reuses this link later.
- The farm moving or selling grain at C from F's company.
- A link between two farms, or two cerealistas.
- Enforcing the farm's screens in the API (#59).

## Open questions

1. **Who creates the link.** (a) the owner of C who is also a member of F: C owns the data that crosses, so its owner consents [recommended]; (b) the owner of both companies (blocks a family where the son owns C and the father owns F); (c) either owner, confirmed by the other.
2. **The partner's document.** (a) P's document must be F's document, so only the farm's own balance can cross [recommended: guards the LGPD, a cerealista owner can't show another producer's balance]; (b) the same document root; (c) no check.
3. **Which of C's harvests match F's safra.** (a) automatic: C's harvests of the same crop whose dates overlap, and the same season when both have one; each shown by name [recommended]; (b) the owner maps each safra to a C harvest; (c) every balance of P in the crop, harvests ignored.
4. **The permission in C.** (a) owner or `stock_balance:read` in C, and in F the harvest position's own (`contract:read` or `field_cost:read`, or owner) [recommended, as the transfer checks its own permission in both]; (b) any member of C.
5. **Several cerealistas.** (a) one link per farm and cerealista, several cerealistas allowed, each shown and summed [recommended]; (b) one cerealista per farm.

## Notes for the team

- Which module holds the link and how the read crosses companies is for the Software Architect; the specs say only who may do it and what crosses.
- `inventory`'s doc says the transfer's reads are its only ones outside the active company; slice 2 adds this one, and that sentence changes with it.
