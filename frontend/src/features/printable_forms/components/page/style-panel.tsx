"use client";

import { Check } from "lucide-react";
import { RadioGroup as RadioGroupPrimitive, ToggleGroup } from "radix-ui";
import { useId, useState } from "react";

import { Button } from "@/components/ui/button";
import { Field, FieldDescription, FieldError, FieldLabel, FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { RadioGroup } from "@/components/ui/radio-group";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { cn } from "@/lib/utils";

import type { DocumentFont, DocumentStyle, SectionLook, Spacing, StylePreset } from "../../api/types";
import {
  FONT_LABELS,
  PRESETS,
  PRESET_LABELS,
  SECTION_LABELS,
  SPACING_LABELS,
  SWATCHES,
  accentName,
  parseAccent,
  readableOnPaper,
} from "../../lib/design";

export const STYLE_TEXTS = {
  preset: "Estilo",
  adjusted: "Estilo ajustado",
  back: (name: string) => `Voltar ao estilo ${name}`,
  accent: "Cor de destaque",
  otherColor: "Outra cor",
  pickColor: "Escolher a cor",
  colorCode: "Código da cor",
  useColor: "Usar esta cor",
  tooLight: "Esta cor é clara demais para ler no papel. Escolha uma cor mais escura.",
  malformed: "Escreva a cor como #1F6B3A.",
  font: "Fonte",
  section: "Títulos de seção",
  sectionHelp: "Vale para cada Título e o texto até o próximo.",
  noTitle: "O texto ainda não tem Título.",
  spacing: "Espaçamento",
};

const OPTION =
  "outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-not-allowed disabled:opacity-50";

function moveInGroup(event: React.KeyboardEvent<HTMLElement>) {
  const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[event.key];
  const group = event.currentTarget.closest('[role="radiogroup"]');
  if (!step || !group) return;
  const items = [...group.querySelectorAll<HTMLButtonElement>('[role="radio"]:not(:disabled)')];
  const next = items[(items.indexOf(event.currentTarget as HTMLButtonElement) + step + items.length) % items.length];
  event.preventDefault();
  next?.focus();
  next?.click();
}

function PresetDrawing({ style }: { style: DocumentStyle }) {
  const color = { borderColor: style.accent };
  return (
    <span aria-hidden="true" className="flex w-full flex-col gap-1 border bg-paper p-2">
      <span className={cn("flex flex-col gap-1", style.section === "ruled" && "border-b pb-1", style.section === "boxed" && "border p-1")} style={color}>
        <span className="h-1.5 w-2/3" style={{ backgroundColor: style.accent }} />
        {style.section === "ruled" ? null : <span className="h-0.5 w-full bg-paper-foreground/30" />}
      </span>
      <span className="h-0.5 w-full bg-paper-foreground/30" />
      <span className="h-0.5 w-4/5 bg-paper-foreground/30" />
    </span>
  );
}

export function Choices<T extends string>({
  legend,
  value,
  labels,
  disabled,
  path,
  help,
  onChange,
}: {
  legend: string;
  value: T;
  labels: Record<T, string>;
  disabled: boolean;
  path?: string;
  help?: string;
  onChange: (value: T) => void;
}) {
  return (
    <FieldSet>
      <FieldLegend variant="label">{legend}</FieldLegend>
      <ToggleGroup.Root
        type="single"
        value={value}
        disabled={disabled}
        aria-label={legend}
        data-path={path}
        onValueChange={(next) => next && onChange(next as T)}
        className="flex rounded-md border"
      >
        {(Object.keys(labels) as T[]).map((each) => (
          <ToggleGroup.Item
            key={each}
            value={each}
            className={cn(OPTION, "min-h-9 flex-1 px-2 text-sm first:rounded-l-md last:rounded-r-md data-[state=on]:bg-accent data-[state=on]:font-medium max-md:min-h-11")}
          >
            {labels[each]}
          </ToggleGroup.Item>
        ))}
      </ToggleGroup.Root>
      {help ? <FieldDescription>{help}</FieldDescription> : null}
    </FieldSet>
  );
}

function OtherColor({ accent, disabled, onUse }: { accent: string; disabled: boolean; onUse: (accent: string) => void }) {
  const id = useId();
  const [open, setOpen] = useState(false);
  const [code, setCode] = useState(accent);
  const [error, setError] = useState<string | null>(null);
  const use = () => {
    const parsed = parseAccent(code);
    if (!parsed) return setError(STYLE_TEXTS.malformed);
    if (!readableOnPaper(parsed)) return setError(STYLE_TEXTS.tooLight);
    onUse(parsed);
    setOpen(false);
  };
  const change = (next: string) => {
    setCode(next);
    setError(null);
  };
  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        if (next) change(accent);
      }}
    >
      <PopoverTrigger asChild>
        <Button type="button" variant="outline" size="sm" className="self-start max-md:h-11" disabled={disabled}>
          {STYLE_TEXTS.otherColor}
        </Button>
      </PopoverTrigger>
      <PopoverContent className="flex w-72 flex-col gap-3">
        <Field data-invalid={error ? "true" : undefined}>
          <FieldLabel htmlFor={`${id}-code`}>{STYLE_TEXTS.colorCode}</FieldLabel>
          <div className="flex gap-2">
            <input
              type="color"
              aria-label={STYLE_TEXTS.pickColor}
              value={(parseAccent(code) ?? accent).toLowerCase()}
              onChange={(event) => change(event.target.value.toUpperCase())}
              className="h-9 w-12 shrink-0 rounded-md border max-md:h-11"
            />
            <Input
              id={`${id}-code`}
              value={code}
              autoComplete="off"
              spellCheck={false}
              className="max-md:h-11"
              aria-invalid={error ? "true" : undefined}
              aria-describedby={error ? `${id}-error` : undefined}
              onChange={(event) => change(event.target.value)}
              onKeyDown={(event) => {
                if (event.key !== "Enter") return;
                event.preventDefault();
                use();
              }}
            />
          </div>
          {error ? <FieldError id={`${id}-error`}>{error}</FieldError> : null}
        </Field>
        <Button type="button" className="max-md:h-11" onClick={use}>
          {STYLE_TEXTS.useColor}
        </Button>
      </PopoverContent>
    </Popover>
  );
}

export function StylePanel({
  style,
  adjusted,
  hasTitle,
  errors,
  disabled,
  onPreset,
  onChange,
}: {
  style: DocumentStyle;
  adjusted: boolean;
  hasTitle: boolean;
  errors: Record<string, string>;
  disabled: boolean;
  onPreset: (preset: StylePreset) => void;
  onChange: (style: DocumentStyle) => void;
}) {
  const id = useId();
  const accentError = errors["style.accent"];
  return (
    <div className="flex flex-col gap-5">
      <FieldSet>
        <FieldLegend variant="label">{STYLE_TEXTS.preset}</FieldLegend>
        <RadioGroup value={style.preset} onValueChange={(value) => onPreset(value as StylePreset)} disabled={disabled} aria-label={STYLE_TEXTS.preset} className="grid-cols-2">
          {Object.values(PRESETS).map((preset) => (
            <RadioGroupPrimitive.Item
              key={preset.preset}
              value={preset.preset}
              aria-label={`${PRESET_LABELS[preset.preset]}: ${accentName(preset.accent)}, ${FONT_LABELS[preset.font].split(" (")[0]}`}
              onKeyDown={moveInGroup}
              className={cn(OPTION, "flex flex-col items-start gap-2 rounded-md border p-2 text-left text-sm data-[state=checked]:border-primary data-[state=checked]:ring-1 data-[state=checked]:ring-primary")}
            >
              <PresetDrawing style={preset} />
              <span className="flex w-full items-center justify-between">
                {PRESET_LABELS[preset.preset]}
                {preset.preset === style.preset ? <Check aria-hidden="true" className="size-4" /> : null}
              </span>
            </RadioGroupPrimitive.Item>
          ))}
        </RadioGroup>
        {adjusted ? (
          <div className="flex flex-wrap items-center justify-between gap-2 text-sm">
            <span>{STYLE_TEXTS.adjusted}</span>
            <Button type="button" variant="outline" size="sm" className="max-md:h-11" disabled={disabled} onClick={() => onPreset(style.preset)}>
              {STYLE_TEXTS.back(PRESET_LABELS[style.preset])}
            </Button>
          </div>
        ) : null}
      </FieldSet>
      <FieldSet>
        <FieldLegend variant="label">{STYLE_TEXTS.accent}</FieldLegend>
        <RadioGroup
          value={style.accent}
          onValueChange={(accent) => onChange({ ...style, accent })}
          disabled={disabled}
          aria-label={STYLE_TEXTS.accent}
          data-path="style.accent"
          className="flex flex-wrap gap-2 max-md:gap-0"
        >
          {SWATCHES.map((swatch) => (
            <RadioGroupPrimitive.Item
              key={swatch.value}
              value={swatch.value}
              aria-label={swatch.name}
              title={swatch.name}
              onKeyDown={moveInGroup}
              className={cn(OPTION, "flex size-8 items-center justify-center rounded-full max-md:size-11")}
            >
              <span className="flex size-7 items-center justify-center rounded-full border text-paper" style={{ backgroundColor: swatch.value }}>
                {swatch.value === style.accent ? <Check aria-hidden="true" className="size-4" /> : null}
              </span>
            </RadioGroupPrimitive.Item>
          ))}
        </RadioGroup>
        <div className="flex flex-wrap items-center gap-3">
          <OtherColor accent={style.accent} disabled={disabled} onUse={(accent) => onChange({ ...style, accent })} />
          <span className="text-sm text-muted-foreground">{accentName(style.accent)}</span>
        </div>
        {accentError ? <FieldError>{accentError}</FieldError> : null}
      </FieldSet>
      <Field>
        <FieldLabel htmlFor={`${id}-font`}>{STYLE_TEXTS.font}</FieldLabel>
        <Select value={style.font} onValueChange={(font) => onChange({ ...style, font: font as DocumentFont })} disabled={disabled}>
          <SelectTrigger id={`${id}-font`} className="w-full max-md:h-11">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {(Object.keys(FONT_LABELS) as DocumentFont[]).map((font) => (
              <SelectItem key={font} value={font}>
                {FONT_LABELS[font]}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </Field>
      <Choices<SectionLook>
        legend={STYLE_TEXTS.section}
        value={style.section}
        labels={SECTION_LABELS}
        disabled={disabled}
        path="style.section"
        help={hasTitle ? STYLE_TEXTS.sectionHelp : STYLE_TEXTS.noTitle}
        onChange={(section) => onChange({ ...style, section })}
      />
      <Choices<Spacing>
        legend={STYLE_TEXTS.spacing}
        value={style.spacing}
        labels={SPACING_LABELS}
        disabled={disabled}
        path="style.spacing"
        onChange={(spacing) => onChange({ ...style, spacing })}
      />
    </div>
  );
}
