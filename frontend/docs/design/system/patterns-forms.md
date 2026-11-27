# Patterns: forms (section 6.3)

### 6.3 Forms

**One page or steps.** A form that registers a new record and has 6 or more questions (counted as 6.20 says) is a step form, `StepForm`, defined in 6.20: its buttons, validation, review, focus, and leaving rules replace the ones below where 6.20 says so. A form with 5 or fewer questions, and every page that edits a record, follows this section as written.

Rules (the same everywhere):

- React Hook Form + Zod, `mode: 'onTouched'` (validates when a field loses focus, then on every change once it was touched). One column. The label is above the control (`FieldLabel`), never inside it; placeholders are examples, not labels.
- **Required is the default, optional is marked:** an optional field ends its label with " (opcional)" in `text-muted-foreground`. No asterisks.
- **Exception, a form generated from a definition (printable forms, `screens/printable_forms/fill.md`):** most fields are optional and "Obrigatório para emitir" is the exception, so the screen marks the **required** ones with " (obrigatório)" in `text-muted-foreground` and nothing on the others; a required message shows only after the field was touched or after "Emitir" was tried. The leaving guard below applies to the fill page ("Descartar o que você preencheu?"), and nothing typed is kept in the browser's storage (personal data).
- **A draft saved as it is edited (the form builder, `screens/printable_forms/builder.md`):** no Save button; `SaveStatus` shows "Salvando…", "Salvo às 14:32", or "Não salvo" (with "Tentar de novo" and retries at 5, 15, and 45 seconds); the save runs 800 ms after the last change and at once when the member leaves; a stale save (409) opens a blocking `AlertDialog` with "Recarregar". Controls apply at once, so `Switch` is the on/off control there (5.1).
- **Helper text** under the control (`FieldDescription`, `text-sm text-muted-foreground`) when a rule or an example prevents an error. Not for the obvious.
- **Error text** under the control (`FieldError`) replaces the helper: `AlertCircle` icon + the message in `text-destructive`, the control gets `aria-invalid="true"` and a destructive border. The message says what to do ("Informe o nome.", "Confira o e-mail. Exemplo: nome@empresa.com.br."). Never "Campo inválido".
- **Masks and paste:** every masked input accepts pasting both formatted and unformatted text, and strips what it does not need.
- **Autocomplete:** identity fields carry the right `autocomplete` (`name`, `email`, `tel-national`, `one-time-code`, `street-address`, `postal-code`, `username`); fields that must not be remembered use `autocomplete="off"`.
- **Autofocus:** the first field of a form that opens on its own (not inside a long page) takes focus.
- **Enter** submits (not inside a `Textarea`). The primary action is the form's `type="submit"` button.
- **Submitting:** the form is wrapped in a `fieldset` that becomes `disabled`; the submit button shows `Spinner` + the pending label ("Salvando…") and is disabled. The form never submits twice.
- **On submit with errors:** focus goes to the first invalid control and it scrolls into view. A form with more than 8 fields also shows an `Alert` (destructive) at the top: "Corrija os campos marcados para continuar."
- **API errors:** a 422 `invalid` goes to its field (`setError(field, { message })`) and the field takes focus; other errors follow section 9.
- **Leaving a dirty form:** `Cancelar` on a form with unsaved changes opens a `ConfirmDialog` ("Descartar as alterações?", "O que você digitou será perdido.", "Descartar" / "Continuar editando"). Closing the tab shows the browser's own warning.
- **Sections:** a long form is divided by `h2` headings and a `Separator`, not by cards. Optional groups the user rarely needs go in a `Collapsible` that starts closed (and opens by itself when it has a value or an error).
- **Field widths:** a field is as wide as its content needs, up to the form's width. Short codes (UF, CEP, number) are narrow (`max-w-32`). Pairs that belong together (cidade and UF, número and complemento) share a row from 768 px (`grid-cols-2` or `sm:grid-cols-[1fr_8rem]`); on phones every field is full width.
- **The one dense numeric form (approved by the user, Q151).** The reading of the drying log (`screens/drying/reading-form.md`: 7 numeric fields, filled every 30 minutes on a phone, outdoors) makes three exceptions that no other form may copy without the user's approval: (1) it is **one page** though it has 7 questions (6.20); (2) on a phone its **short numeric fields sit side by side**, the two moistures in a row and the three temperatures in a row, each at least 100 px wide and 44 px high, becoming a column below 340 px (the rule above says every field is full width on a phone); (3) **Enter moves to the next control** and only the last control submits, with `enterkeyhint="next"` and `"done"`, so a half reading is never saved by a "next" key.

**`FormActions`** (the bar with Save and Cancel):

- From 768 px: at the end of the form, right-aligned: `Cancelar` (`outline`) then the primary button. A form that is also used to enter many records (a clerk's registry) adds a third, `secondary` button "Salvar e cadastrar outro" before the primary; it saves, clears the form, moves focus to the first field, and shows the success toast.
- Below 768 px: a sticky bar at the bottom (`sticky bottom-0`, `bg-background`, `border-t`, padding `p-4` plus the safe-area inset), two buttons side by side (`Cancelar` outline, primary), each `flex-1` and `h-11`. "Salvar e cadastrar outro" moves into the top-right of the page as an `outline` button only if the spec asks for it.
- The primary button's label is the verb + the object ("Salvar parceiro" only when needed; "Salvar" is enough on a page whose title names the object). Creating screens use the creating verb: "Cadastrar parceiro", "Adicionar membro", "Criar chave", "Criar companhia".

Two more rules for forms and detail pages:

- **Fields that appear or go away** (a type that changes the form) are announced politely, in a hidden `aria-live="polite"` paragraph: "Campos de {assunto} mostrados" and "Campos de {assunto} ocultos" ("Campos da conta bancária ocultos", "Campos da nota ocultos"). The word is "ocultos", never "escondidos", the same as the button "Ocultar senha".
- **A copy button** reads "Copiar" with the `Copy` icon and, for 3 seconds after the click, "Copiado" with the `Check` icon, so the state does not depend on the word alone. Its accessible name keeps the visible word first and names what it copies ("Copiar chave de acesso", "Copiar o identificador da balança"; while copied, "Copiado chave de acesso", "Copiado o identificador da balança") and a hidden polite status says what was copied ("Chave de acesso copiada.", "Identificador copiado.").

Read-only mode: when the member may see but not change a record, the same page shows the fields as `LabeledValue`s (no disabled inputs), an `Alert` (`info`) "Você pode ver estes dados, mas não pode alterá-los.", and no `FormActions`, only one `outline` button "Voltar" to the list or the record (full width at 44 px on a phone).
