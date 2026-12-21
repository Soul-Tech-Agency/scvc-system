"use client";

import { ArrowDown, ArrowUp, Braces, Plus, Trash2 } from "lucide-react";
import { useId, useRef, useState, type RefObject } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

import type { DocumentLimits, PlainInline, SignatureLine } from "../../api/types";
import type { ChipCatalog } from "../../lib/catalog";
import { docToPlain, plainTextLength, plainToDoc } from "../../lib/editor/convert";
import { ProseEditor, type ProseEditorHandle } from "../editor/prose-editor";

export const SIGNATURES_TEXTS = {
  heading: "Assinaturas",
  none: "O documento não tem linhas de assinatura.",
  add: "Adicionar assinaturas",
  line: (n: number) => `Linha ${n}`,
  label: "Rótulo",
  caption: "Legenda (opcional)",
  up: (n: number) => `Subir a linha ${n}`,
  down: (n: number) => `Descer a linha ${n}`,
  remove: (n: number) => `Remover a linha ${n}`,
  addLine: "Adicionar linha",
  linesLimit: "As assinaturas têm de 1 a 4 linhas.",
  removeAll: "Remover assinaturas",
  removeAllTitle: "Remover as linhas de assinatura?",
  removeAllBody: "Elas saem do documento.",
  removeConfirm: "Remover",
  helper:
    "As assinaturas saem depois do texto, na ordem de cima para baixo, e nunca ficam partidas entre duas páginas. O texto de cada linha pode crescer se o nome for longo.",
  example: "Exemplo: rótulo VENDEDOR, legenda [Vendedor › Nome] — CPF/CNPJ [Vendedor › CPF/CNPJ].",
  insertIn: (part: "label" | "caption", n: number) =>
    part === "label" ? `Inserir variável no rótulo da linha ${n}` : `Inserir variável na legenda da linha ${n}`,
  labelRequired: "Escreva o rótulo da assinatura.",
  labelTooLong: (max: number) => `O rótulo pode ter no máximo ${max} caracteres.`,
  captionTooLong: (max: number) => `A legenda pode ter no máximo ${max} caracteres.`,
  moved: (from: number, to: number, total: number) => `Linha ${from} movida para a posição ${to} de ${total}.`,
  lineRemoved: (n: number) => `Linha ${n} removida.`,
};

export type LinePart = "label" | "caption";

function InlineVariableField({
  id,
  label,
  value,
  max,
  chips,
  error,
  disabled,
  pickName,
  onChange,
  onBlur,
  onPick,
  fieldRef,
  onHandle,
}: {
  id: string;
  label: string;
  value: PlainInline[];
  max: number;
  chips: ChipCatalog;
  error: string | null;
  disabled: boolean;
  pickName: string;
  onChange: (value: PlainInline[]) => void;
  onBlur: () => void;
  onPick: (handle: ProseEditorHandle, trigger: number | null) => void;
  fieldRef: RefObject<ProseEditorHandle | null>;
  onHandle?: (handle: ProseEditorHandle | null) => void;
}) {
  const [initial] = useState(() => plainToDoc(value));
  const count = plainTextLength(value);
  const pick = (trigger: number | null) => {
    if (fieldRef.current) onPick(fieldRef.current, trigger);
  };
  return (
    <div className="flex flex-col gap-1">
      <label htmlFor={id} className="text-sm font-medium" onClick={() => fieldRef.current?.focus()}>
        {label}
      </label>
      <div
        className={cn(
          "flex items-center gap-1 rounded-md border bg-background px-2 focus-within:ring-2 focus-within:ring-ring",
          error && "border-destructive",
        )}
        onBlur={(event) => {
          if (!event.currentTarget.contains(event.relatedTarget as Node | null)) onBlur();
        }}
      >
        <ProseEditor
          ref={(handle) => {
            fieldRef.current = handle;
            onHandle?.(handle);
          }}
          variant="line"
          id={id}
          initialDoc={initial}
          chips={chips}
          readOnly={disabled}
          ariaLabel={label}
          ariaDescribedBy={`${id}-count${error ? ` ${id}-error` : ""}`}
          ariaInvalid={Boolean(error)}
          onChange={(doc) => onChange(docToPlain(doc))}
          onTrigger={(pos) => pick(pos)}
          className="min-w-0 flex-1 py-1.5"
        />
        <Button type="button" variant="ghost" size="icon" className="size-8 max-md:size-11" disabled={disabled} aria-label={pickName} onClick={() => pick(null)}>
          <Braces aria-hidden="true" />
        </Button>
      </div>
      <p id={`${id}-count`} className="text-xs text-muted-foreground tabular-nums">{`${count}/${max}`}</p>
      {error ? (
        <p id={`${id}-error`} className="text-sm text-destructive">
          {error}
        </p>
      ) : null}
    </div>
  );
}

function SignatureLineFields({
  baseId,
  index,
  line,
  limits,
  chips,
  errors,
  showRequired,
  disabled,
  onChange,
  onPick,
  onLabelHandle,
}: {
  baseId: string;
  index: number;
  line: SignatureLine;
  limits: DocumentLimits;
  chips: ChipCatalog;
  errors: Readonly<Record<string, string>>;
  showRequired: boolean;
  disabled: boolean;
  onChange: (line: SignatureLine) => void;
  onPick: (handle: ProseEditorHandle, trigger: number | null) => void;
  onLabelHandle: (handle: ProseEditorHandle | null) => void;
}) {
  const labelRef = useRef<ProseEditorHandle | null>(null);
  const captionRef = useRef<ProseEditorHandle | null>(null);
  const [touched, setTouched] = useState(false);
  const n = index + 1;
  const labelLength = plainTextLength(line.label);
  const captionLength = plainTextLength(line.caption);
  const labelError =
    labelLength > limits.signature_label
      ? SIGNATURES_TEXTS.labelTooLong(limits.signature_label)
      : line.label.length === 0 && (touched || showRequired)
        ? SIGNATURES_TEXTS.labelRequired
        : (errors[`signatures.lines.${index}.label`] ?? null);
  const captionError =
    captionLength > limits.signature_caption
      ? SIGNATURES_TEXTS.captionTooLong(limits.signature_caption)
      : (errors[`signatures.lines.${index}.caption`] ?? null);
  return (
    <>
      <InlineVariableField
        id={`${baseId}-${index}-label`}
        label={SIGNATURES_TEXTS.label}
        value={line.label}
        max={limits.signature_label}
        chips={chips}
        error={labelError}
        disabled={disabled}
        pickName={SIGNATURES_TEXTS.insertIn("label", n)}
        onChange={(label) => onChange({ ...line, label })}
        onBlur={() => setTouched(true)}
        onPick={onPick}
        fieldRef={labelRef}
        onHandle={onLabelHandle}
      />
      <InlineVariableField
        id={`${baseId}-${index}-caption`}
        label={SIGNATURES_TEXTS.caption}
        value={line.caption}
        max={limits.signature_caption}
        chips={chips}
        error={captionError}
        disabled={disabled}
        pickName={SIGNATURES_TEXTS.insertIn("caption", n)}
        onChange={(caption) => onChange({ ...line, caption })}
        onBlur={() => undefined}
        onPick={onPick}
        fieldRef={captionRef}
      />
    </>
  );
}

export function SignaturesPanel({
  signatures,
  limits,
  chips,
  errors,
  showRequired,
  disabled,
  onChange,
  onPick,
  firstLabelRef,
}: {
  signatures: { lines: SignatureLine[] } | null;
  limits: DocumentLimits;
  chips: ChipCatalog;
  errors: Readonly<Record<string, string>>;
  showRequired: boolean;
  disabled: boolean;
  onChange: (signatures: { lines: SignatureLine[] } | null) => void;
  onPick: (handle: ProseEditorHandle, trigger: number | null) => void;
  firstLabelRef?: RefObject<Map<number, ProseEditorHandle | null>>;
}) {
  const id = useId();
  const [generation, setGeneration] = useState(0);
  const [confirming, setConfirming] = useState(false);
  const [status, setStatus] = useState("");
  const labelHandles = useRef(new Map<number, ProseEditorHandle | null>());
  const pendingFocus = useRef<number | null>(null);

  const registerLabel = (index: number) => (handle: ProseEditorHandle | null) => {
    labelHandles.current.set(index, handle);
    firstLabelRef?.current.set(index, handle);
  };

  const lines = signatures?.lines ?? [];
  const max = limits.signature_lines.max;

  const setLines = (next: SignatureLine[], remount: boolean) => {
    onChange(next.length === 0 ? null : { lines: next });
    if (remount) setGeneration((value) => value + 1);
  };

  const focusLater = (index: number) => {
    pendingFocus.current = index;
    window.setTimeout(() => {
      if (pendingFocus.current === null) return;
      labelHandles.current.get(pendingFocus.current)?.focus();
      pendingFocus.current = null;
    }, 0);
  };

  const move = (index: number, delta: number) => {
    const next = [...lines];
    const [line] = next.splice(index, 1);
    next.splice(index + delta, 0, line);
    setLines(next, true);
    setStatus(SIGNATURES_TEXTS.moved(index + 1, index + delta + 1, next.length));
  };

  const empty = lines.every((line) => line.label.length === 0 && line.caption.length === 0);

  return (
    <section aria-labelledby={`${id}-heading`} className="flex flex-col gap-3">
      <h3 id={`${id}-heading`} className="text-base font-semibold">
        {SIGNATURES_TEXTS.heading}
      </h3>
      <p className="sr-only" role="status">
        {status}
      </p>
      {signatures === null ? (
        <>
          <p className="text-sm text-muted-foreground">{SIGNATURES_TEXTS.none}</p>
          <Button
            type="button"
            variant="outline"
            size="sm"
            className="self-start max-md:h-11"
            disabled={disabled}
            onClick={() => {
              setLines([{ label: [], caption: [] }], true);
              focusLater(0);
            }}
          >
            <Plus aria-hidden="true" data-icon="inline-start" />
            {SIGNATURES_TEXTS.add}
          </Button>
        </>
      ) : (
        <>
          <ol className="flex flex-col gap-3">
            {lines.map((line, index) => (
              <li key={`${generation}-${index}`}>
                <fieldset className="flex flex-col gap-2 rounded-md border p-3">
                  <legend className="px-1 text-sm font-medium">{SIGNATURES_TEXTS.line(index + 1)}</legend>
                  <SignatureLineFields
                    baseId={id}
                    index={index}
                    line={line}
                    limits={limits}
                    chips={chips}
                    errors={errors}
                    showRequired={showRequired}
                    disabled={disabled}
                    onPick={onPick}
                    onLabelHandle={registerLabel(index)}
                    onChange={(changed) => {
                      const next = [...lines];
                      next[index] = changed;
                      setLines(next, false);
                    }}
                  />
                  <div className="flex flex-wrap gap-1">
                    <Button type="button" variant="ghost" size="icon" className="size-8 max-md:size-11" disabled={disabled || index === 0} aria-label={SIGNATURES_TEXTS.up(index + 1)} onClick={() => move(index, -1)}>
                      <ArrowUp aria-hidden="true" />
                    </Button>
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon"
                      className="size-8 max-md:size-11"
                      disabled={disabled || index === lines.length - 1}
                      aria-label={SIGNATURES_TEXTS.down(index + 1)}
                      onClick={() => move(index, 1)}
                    >
                      <ArrowDown aria-hidden="true" />
                    </Button>
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon"
                      className="size-8 max-md:size-11"
                      disabled={disabled || lines.length <= limits.signature_lines.min}
                      aria-label={SIGNATURES_TEXTS.remove(index + 1)}
                      onClick={() => {
                        setLines(lines.filter((_, at) => at !== index), true);
                        setStatus(SIGNATURES_TEXTS.lineRemoved(index + 1));
                      }}
                    >
                      <Trash2 aria-hidden="true" />
                    </Button>
                  </div>
                </fieldset>
              </li>
            ))}
          </ol>
          <div className="flex flex-col items-start gap-1">
            <Button
              type="button"
              variant="outline"
              size="sm"
              className="max-md:h-11"
              disabled={disabled || lines.length >= max}
              onClick={() => {
                setLines([...lines, { label: [], caption: [] }], false);
                focusLater(lines.length);
              }}
            >
              <Plus aria-hidden="true" data-icon="inline-start" />
              {SIGNATURES_TEXTS.addLine}
            </Button>
            {lines.length >= max ? <p className="text-sm text-muted-foreground">{SIGNATURES_TEXTS.linesLimit}</p> : null}
          </div>
          <p className="text-sm text-muted-foreground">{SIGNATURES_TEXTS.helper}</p>
          <p className="text-sm text-muted-foreground">{SIGNATURES_TEXTS.example}</p>
          <Button
            type="button"
            variant="ghost"
            size="sm"
            className="self-start text-destructive max-md:h-11"
            disabled={disabled}
            onClick={() => (empty ? setLines([], true) : setConfirming(true))}
          >
            {SIGNATURES_TEXTS.removeAll}
          </Button>
        </>
      )}
      <ConfirmDialog
        open={confirming}
        onOpenChange={setConfirming}
        variant="default"
        title={SIGNATURES_TEXTS.removeAllTitle}
        description={SIGNATURES_TEXTS.removeAllBody}
        confirmLabel={SIGNATURES_TEXTS.removeConfirm}
        onConfirm={() => setLines([], true)}
      />
    </section>
  );
}
