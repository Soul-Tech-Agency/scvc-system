# Decisions: open, part 3 (14.2, Q135)

### 14.2 Open (continued)

Q124 to Q134 and Q136 to Q140 were open when the tasks, staff, procurement, harvest, and farming specs were merged into the system, and are decided now (14.1, `decisions-decided-4.md`). One question is still open.

| # | Decision | Options | Recommendation (designed so) |
|---|---|---|---|
| Q135 | **"Outro horário" in the reading of the drying log:** a last option of the list of 25 half-hour slots that shows a time field and saves a reading **off the grid**, at its exact time (an operator who measured at 07:48 would not have to record it at 08:00). The module accepts any time within the shift. If it is approved, the sheet of a shift shows the off-grid reading in time order and the `read_at` messages "O horário está fora do turno" and "O horário não pode ser no futuro" exist | A) yes: build it as `screens/drying/reading-form.md` describes · B) no: the reading is always one of the 25 slots; the option, its field, and the extra rows are not built | **Pending the user's answer.** Do not build the option until it is answered; nothing else depends on it (`reading-form.md`, `shift.md`) |
