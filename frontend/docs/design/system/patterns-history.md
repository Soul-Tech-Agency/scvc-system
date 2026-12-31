# Patterns: the history of a record, before and after (section 6.27)

### 6.27 History of changes (`ChangeHistory`)

Created for the ticket (`screens/weighing/ticket-scale-status.md`); any record whose changes are kept field by field uses it. It answers three questions in this order: **what changed, who or what changed it and when, and what happened because of it.** It is the page's own history. The audit log (`screens/audit/change-record.md`) stays the place for the full before-and-after of the whole record.

**Anatomy.** A list (`ol`, newest first: the last thing that happened is the first thing read; a screen that receives the API's oldest-first order reverses it). Each item is one **entry**; an entry is one of two kinds:

| Kind | Looks like | Used for |
|---|---|---|
| **Change entry** | icon + header line, optional reason line, the field lines, optional outcome line | a correction by a person, a change from the scale, a fill-in from the scale |
| **Event entry** | icon + one sentence | something that happened with no field changed: detected, reversed, kept, returned, a reason set |

```
 (Scale)      Alterado na balança em 03/12/2026 14:20
              Motivo: Corrigido pela balança
              Peso bruto           34.300 kg  ->  34.180 kg
              Umidade              18% (1.020,5 kg)  ->  16,5% (935,2 kg)
              Estoque estornado e relançado automaticamente.
 (Trash2)     Excluído na balança em 03/12/2026 10:47 por Operador Teste.
```

- **Header line** (`text-sm font-medium`): the origin sentence, with `DateTime` inside the sentence. Fixed sentences: "Alterado na balança em {data hora}", "Corrigido por {nome} em {data hora}" ("Corrigido por um ex-membro em {data hora}" when the name is `null` and the user id is set), "Transporte completado pela balança em {data hora}". The origin is a word, never only the icon.
- **Reason line** (`text-sm text-muted-foreground`): "Motivo: {texto}", only for a correction by a person (the reason typed) and for the scale's own fixed reason.
- **Field line**: field name, "antes", an arrow, "depois". Desktop (from 640 px): a three-column grid, name at 160 px, "antes" and "depois" each with the arrow between them (`ArrowRight`, 16 px, `aria-hidden`). Phone: the name on its own line, then "Antes: {valor}" and "Depois: {valor}" in two lines, so a long value never truncates. The screen-reader text of a line is "{campo}: de {antes} para {depois}" (the two columns are one `li`, the arrow carries no name).
- **Values**: written by the display components of section 7 (`Quantity`, `DateTime`, plates as they are, names as the ticket says). A discount is "{medido}% ({peso} kg)". An empty side is "vazio" in `text-muted-foreground` (not "—": here "—" would read as "no change"). A field line never hides a value or abbreviates it.
- **Outcome line** (`text-sm`): what the system did with the change, in a fixed list that the screen's spec names ("Estoque estornado e relançado automaticamente.", "Enviado para revisão: {motivo}.", "Aceito por {nome} em {data hora}. Motivo: {motivo}", "Mantido como estava por {nome} em {data hora}. Motivo: {motivo}").
- **Rows without values** (a correction saved before the values were kept; `changes` is `null`): the field names in one line, "Campos alterados: Peso bruto, Tara.", and the muted line "Os valores de antes e depois estão no histórico de auditoria." with the link of the screen (`change_record:read`).
- **Personal data** (plates, driver and producer names) show on the page, as the rest of the ticket does; they never go into a toast, a live region, or the page's address.
- **Long histories**: the first 10 entries show; "Mostrar mais antigas" (`outline`, `sm`) shows 10 more. The count is in the section heading ("Histórico (14)").
- **Empty**: the section is not drawn (a record with no history has nothing to say). The screen says so only when its spec says.

**Components**: an `ol`, `Separator` between entries (no card per entry), `lucide-react` icons (`PencilLine` only for a correction by a person; `Scale` for every change or fill-in that comes from the scale, the same icon everywhere; `Trash2` deleted, `Undo2` reversed, `Pin` kept, `RotateCcw` returned, `Replace` redone, `MessageSquareText` reason), `DateTime`, `Quantity`, `Button`. One heading (`h2`) per use; each entry is an `li` whose first element is its header line.

**Accessibility.** The list is a real list with the hidden text "Histórico do ticket, da mais recente para a mais antiga". The icon is decoration (`aria-hidden`); the header line says the origin in words. Phone targets: the only controls are the "Mostrar mais antigas" button (44 px) and links, which sit in lines of their own.
