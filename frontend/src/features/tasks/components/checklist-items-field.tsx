"use client";

import { ChevronDown, ChevronUp, Plus, Trash2 } from "lucide-react";
import { useId, useRef, useState, type ClipboardEvent, type KeyboardEvent } from "react";
import { useFieldArray, useFormState, type UseFormReturn } from "react-hook-form";

import { FieldErrorMessage, FormField } from "@/components/shared/form-field";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";

import { TEXT_MAX } from "../lib/labels";
import { MAX_ITEMS, ROUTINE_MESSAGES, type RoutineInput, type RoutineValues } from "../schemas/routine-schema";

export const CHECKLIST_TEXTS = {
  legend: "Itens da lista",
  add: "Adicionar item",
  onlyThirty: "Só cabem 30 itens. Os que passaram foram ignorados.",
};

export function ChecklistItemsField({ form }: { form: UseFormReturn<RoutineInput, unknown, RoutineValues> }) {
  const id = useId();
  const { fields, append, insert, remove, move } = useFieldArray({ control: form.control, name: "items" });
  const { errors } = useFormState({ control: form.control, name: "items" });
  const [said, setSaid] = useState("");
  const [leftOut, setLeftOut] = useState(false);
  const addButton = useRef<HTMLButtonElement>(null);
  const message = errors.items?.root?.message ?? errors.items?.message;
  const errorId = `${id}-error`;
  const fullId = `${id}-full`;
  const count = fields.length;
  const full = count >= MAX_ITEMS;

  const later = (focus: () => void) => window.setTimeout(focus, 0);

  const addRow = () => {
    append({ item_id: null, text: "" }, { shouldFocus: false });
    later(() => form.setFocus(`items.${count}.text`));
  };

  const removeRow = (index: number) => {
    setLeftOut(false);
    remove(index);
    later(() => (index + 1 < count ? form.setFocus(`items.${index}.text`) : addButton.current?.focus()));
  };

  const moveRow = (from: number, to: number, key: string) => {
    move(from, to);
    setSaid(`Item ${from + 1} movido para a posição ${to + 1} de ${count}.`);
    const canGoOn = to > 0 && to < count - 1;
    const button = canGoOn ? (to < from ? "up" : "down") : to === 0 ? "down" : "up";
    later(() => document.getElementById(`${id}-${key}-${button}`)?.focus());
  };

  const pasteLines = (index: number, event: ClipboardEvent<HTMLInputElement>) => {
    const lines = event.clipboardData
      .getData("text")
      .split(/[\r\n]+/)
      .map((line) => line.trim())
      .filter(Boolean);
    if (lines.length < 2) return;
    event.preventDefault();
    const { selectionStart, selectionEnd, value } = event.currentTarget;
    const replaces = value.trim() === "" || (selectionStart === 0 && selectionEnd === value.length);
    if (replaces) form.setValue(`items.${index}.text`, lines[0], { shouldDirty: true, shouldValidate: true });
    const rest = replaces ? lines.slice(1) : lines;
    const room = MAX_ITEMS - count;
    setLeftOut(rest.length > room);
    insert(
      index + 1,
      rest.slice(0, room).map((text) => ({ item_id: null, text })),
      { shouldFocus: false },
    );
  };

  const goOn = (index: number, event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key !== "Enter") return;
    event.preventDefault();
    if (event.nativeEvent.isComposing) return;
    if (index + 1 < count) {
      form.setFocus(`items.${index + 1}.text`);
      return;
    }
    if (event.currentTarget.value.trim() === "") return;
    if (!full) {
      addRow();
      return;
    }
    setSaid("");
    later(() => setSaid(ROUTINE_MESSAGES.tooManyItems));
  };

  return (
    <fieldset className="flex min-w-0 flex-col gap-3" aria-describedby={message ? errorId : undefined}>
      <legend className="sr-only">{CHECKLIST_TEXTS.legend}</legend>
      <p role="status" className="text-sm text-muted-foreground tabular-nums">
        {`${count} de ${MAX_ITEMS} itens`}
      </p>
      {count > 0 ? (
        <ol className="flex flex-col gap-3">
          {fields.map((item, index) => {
            const number = index + 1;
            return (
              <li key={item.id} className="flex items-start gap-2 max-md:flex-wrap">
                <span aria-hidden="true" className="w-6 shrink-0 pt-2 text-right text-sm text-muted-foreground tabular-nums max-md:pt-3">
                  {number}
                </span>
                <FormField
                  control={form.control}
                  name={`items.${index}.text`}
                  label={`Item ${number}`}
                  hideLabel
                  className="min-w-0 flex-1"
                  render={({ field, controlProps }) => (
                    <Input
                      {...controlProps}
                      {...field}
                      maxLength={TEXT_MAX}
                      autoComplete="off"
                      enterKeyHint="next"
                      data-enter-hint="next"
                      onKeyDown={(event) => goOn(index, event)}
                      onPaste={(event) => pasteLines(index, event)}
                      className="max-md:h-11"
                    />
                  )}
                />
                <div className="flex shrink-0 gap-1 max-md:w-full max-md:pl-8">
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    id={`${id}-${item.id}-up`}
                    aria-label={`Subir o item ${number}`}
                    disabled={index === 0}
                    onClick={() => moveRow(index, index - 1, item.id)}
                    className="max-md:size-11"
                  >
                    <ChevronUp aria-hidden="true" />
                  </Button>
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    id={`${id}-${item.id}-down`}
                    aria-label={`Descer o item ${number}`}
                    disabled={number === count}
                    onClick={() => moveRow(index, index + 1, item.id)}
                    className="max-md:size-11"
                  >
                    <ChevronDown aria-hidden="true" />
                  </Button>
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    aria-label={`Remover o item ${number}`}
                    onClick={() => removeRow(index)}
                    className="max-md:size-11"
                  >
                    <Trash2 aria-hidden="true" />
                  </Button>
                </div>
              </li>
            );
          })}
        </ol>
      ) : null}
      {message ? <FieldErrorMessage id={errorId} message={message} /> : null}
      <Button
        ref={addButton}
        type="button"
        variant="outline"
        disabled={full}
        aria-describedby={full ? fullId : undefined}
        onClick={addRow}
        className="max-md:w-full md:self-start"
      >
        <Plus aria-hidden="true" data-icon="inline-start" />
        {CHECKLIST_TEXTS.add}
      </Button>
      <p id={fullId} role="status" className={full ? "text-sm text-muted-foreground" : "sr-only"}>
        {full ? (leftOut ? CHECKLIST_TEXTS.onlyThirty : ROUTINE_MESSAGES.tooManyItems) : null}
      </p>
      <p role="status" aria-live="polite" className="sr-only">
        {said}
      </p>
    </fieldset>
  );
}
