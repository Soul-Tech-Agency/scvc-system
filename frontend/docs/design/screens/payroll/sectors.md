# Setores da folha

**Route:** `/folha/configuracoes/setores` ("Setores" in the settings `SectionNav`) · **Permission:** `payroll:read`; "Novo setor" needs `payroll:create`, "Renomear" and "Remover" need `payroll:update` · **Company kinds:** farm and grain merchant

A sector is a cost center (`GET/POST /payroll/cost-centers`, `PATCH/DELETE /payroll/cost-centers/{id}`). The screens say "Setor"; the API and the code say cost center.

- **List:** Setor and Tipo (Talhão, Máquina, Silo, Administrativo), by name. The system's Administrativo has no actions.
- **Novo setor** (`Dialog`): Tipo, then Nome (up to 80 characters), or the talhão, whose name the sector copies. Talhão is offered only to a farm.
- **Renomear:** the name only; a 409 `conflict` shows the `ConflictAlert`.
- **Remover:** `ConfirmDialog`; refused with the API's message while a current employee has it as sector or in a division (`cost_center_in_use`); who ended doesn't count. Someone who chooses the sector at the moment it is removed keeps a removed one: his page shows "Setor removido" and the cost goes to Administrativo, for review.

The sector of each person is chosen in his record (`screens/staff/employee-form.md`); the month's cost is in `relatorios.md` 3.
