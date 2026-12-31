# Bug: what was typed is lost when a lavoura form remounts (backlog #116)

**Status:** slices 1 and 2 built (on `main`; read against every criterion on 2026-12-31, nothing missing) · **Track:** Normal · **Modules:** frontend (`farming` screens; `components/shared/planting-dialog.tsx` is a shared file) · **Company kinds:** `Farm` · **Rule:** what a person typed is never erased by a load that ends later (user, 2026-11-27, row P-083)

As a farm's member, I want what I typed to stay on the form while the page finishes loading, so that I don't type it again or save the wrong thing.

## Cause

| Form | File (`frontend/src/`) | What happens |
|---|---|---|
| Nova aplicação, opened from a plantio (`?plantio=`) | `features/farming/components/application-form.tsx`, `ApplicationFormLoader` | while the plantio loads, the form is drawn with `key="loading"`; when it arrives, another is drawn with `key="ready"`. React discards the first, with everything typed in step 1 ("Talhão") |
| Nova colheita, opened from a plantio | `features/farming/components/harvest-record-form.tsx`, `CreateLoader` | the same two keys |
| Both, after the plantio failed to load | same loaders | a failed query without data goes back to pending when it is read again (returning to the window, the connection coming back), so the open form is swapped again; an error other than 404 replaces the form by the error alert |
| Editar plantio | `features/farming/components/planting-page.tsx` and `harvest-comparison-page.tsx` (`EditPlanting`), into `components/shared/planting-dialog.tsx` | when the talhão's area failed to load, the dialog opens; a later reload puts `field.isPending` back to true and the form, or the whole dialog, is unmounted |

Read in the code, not reproduced in a browser: the developer starts with a failing test for each. "Novo talhão" and "Editar talhão" (`field-form.tsx`) keep a stable key and don't lose data; the row's "talhão form" is the applications' step "Talhão".

## Acceptance criteria

- **AC-1** Given "Nova aplicação" opened from a plantio that is still loading, when the person changes "Início" and types "Observações" and the plantio then arrives, then both stay as typed, focus stays where it was, and Safra, Talhão, and "Área aplicada" are filled from the plantio.
- **AC-2** Given the same in "Nova colheita" with "Data da colheita" and "Destino", then both stay and Safra and Talhão are filled.
- **AC-3** Given a field the person already changed by hand, then the plantio's load never overwrites it: a typed "Área aplicada" stays; if he changed Safra, his Safra stays and Talhão is left empty for him to choose.
- **AC-4** Given the plantio's load fails, then the form stays with what was typed, with the message and "Tentar de novo" above it; a 404 leaves Safra and Talhão to be chosen, as today.
- **AC-5** Given the form open after a failed load, when the person leaves the window and comes back and the load runs again, then nothing typed is lost.
- **AC-6** Given "Editar plantio" open and typed in, when the talhão's area is read again, with success or not, then the dialog stays open with what was typed.
- **AC-7** Given nothing typed when the plantio arrives, then the form opens on step 2 as today (`hasPreset` in `components/shared/step-form.tsx`); given something typed, it stays on step 1. Submitting stays disabled while the plantio loads.
- **AC-8** Changing the active company still starts an empty form (`key={companyId}` stays).

No new text. Tests: the existing "shows a skeleton only in the talhão field while the preset loads" (`application-form.test.tsx`) holds the load with a gate; type before releasing it.

## Slices

1. The two registration forms (AC-1 to AC-5, AC-7, AC-8). 2. The plantio dialog (AC-6), an integration task if it edits the shared file.

## Existing production data

None touched: only the screen's memory. What was lost before was never sent, so it can't be recovered.

## Out of scope

- "Atualizar" after a conflict in "Editar plantio", which reloads the record because the person asked.
- Restoring drafts on forms opened from a plantio; forms of other modules.

## Open questions

None.
