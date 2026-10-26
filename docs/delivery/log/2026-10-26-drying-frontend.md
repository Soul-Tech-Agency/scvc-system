# #38 drying screens (slices 1-2)

- **Scope:** the cost per saca and its categories, dryers and silos, shifts, the shift sheet and the reading form (GrainMerchant only). Spec: [drying-cost](../../product/features/drying-cost.md).
- **Revision:** 83bbb43 on `build/first-round`. It needs the regenerated schema.ts and the navigation of the pending frontend Integration commit to typecheck and to show in the menu.
- **Gates:** frontend QA first Changes Required (4 minor), recheck approved; 113 tests with axe, a fixed clock for the night shift and the next-slot rule. e2e not run. Code Reviewer and QA [Security] not run (frontend only; backend reviewed).
- **Known limitations:** 'Hora' uses a popper on the phone, not a bottom sheet (provisional); a chosen silo can't be cleared.
- **Follow-ups:** designer aligns shifts.md (reading_count) and reading-form.md (200, popper); the weighing 'É umidade' mark (in QA).
