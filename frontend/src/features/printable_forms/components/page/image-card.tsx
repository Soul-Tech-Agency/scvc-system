"use client";

import { useId, useState } from "react";

import { Button } from "@/components/ui/button";
import { Field, FieldDescription, FieldError, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";

import type { DesignedLimits, ImageAlign } from "../../api/types";
import type { ImageAt } from "../../lib/editor/fixed-blocks";
import { IMAGE_TEXTS } from "../editor/prose-editor";
import { CardActions, TABLE_TEXTS, type CardAction } from "./table-card";
import { Choices } from "./style-panel";

type Range = NonNullable<DesignedLimits["image_width_mm"]>;

export const IMAGE_CARD_TEXTS = {
  width: "Largura (mm)",
  widthError: ({ min, max }: Range) => `A largura da imagem deve ficar entre ${min} e ${max} mm.`,
  sizes: ({ max }: Range) =>
    [
      ["Pequena", 40],
      ["Média", 80],
      ["Largura toda", max],
    ] as const,
  align: "Alinhamento",
  help: "A proporção não muda. Se não couber no resto da página, a imagem vai inteira para a próxima.",
};

const ALIGNS: Record<ImageAlign, string> = { left: TABLE_TEXTS.aligns.left, center: TABLE_TEXTS.aligns.center, right: TABLE_TEXTS.aligns.right };

function WidthField({ width, range, disabled, onChange }: { width: number; range: Range; disabled: boolean; onChange: (width: number, typing?: boolean) => void }) {
  const id = useId();
  const [typed, setTyped] = useState<string | null>(null);
  const valid = (text: string) => /^\d+$/.test(text) && Number(text) >= range.min && Number(text) <= range.max;
  const error = !valid(typed ?? String(width));
  return (
    <Field data-invalid={error ? "true" : undefined}>
      <FieldLabel htmlFor={id}>{IMAGE_CARD_TEXTS.width}</FieldLabel>
      <Input
        id={id}
        data-path="image.width_mm"
        data-card-first=""
        inputMode="numeric"
        autoComplete="off"
        className="w-24 max-md:h-11"
        value={typed ?? String(width)}
        disabled={disabled}
        aria-invalid={error ? "true" : undefined}
        aria-describedby={error ? `${id}-error` : undefined}
        onChange={(event) => {
          const text = event.target.value.trim();
          setTyped(text);
          if (valid(text)) onChange(Number(text), true);
        }}
        onBlur={() => !error && setTyped(null)}
      />
      {error ? <FieldError id={`${id}-error`}>{IMAGE_CARD_TEXTS.widthError(range)}</FieldError> : null}
      <div className="flex flex-wrap gap-2">
        {IMAGE_CARD_TEXTS.sizes(range).map(([label, size]) => (
          <Button
            key={size}
            type="button"
            variant="outline"
            size="sm"
            className="aria-pressed:bg-accent max-md:h-11"
            aria-pressed={width === size}
            disabled={disabled}
            onClick={() => {
              setTyped(null);
              onChange(size);
            }}
          >
            {label}
          </Button>
        ))}
      </div>
    </Field>
  );
}

export function ImageCard({
  image,
  range,
  name,
  message,
  actions,
  disabled,
  onChange,
}: {
  image: ImageAt;
  range: Range;
  name: string | null;
  message: string | null;
  actions: readonly CardAction[];
  disabled: boolean;
  onChange: (change: { width_mm?: number; align?: ImageAlign }, typing?: boolean) => void;
}) {
  const id = useId();
  return (
    <section aria-labelledby={`${id}-heading`} className="flex flex-col gap-4 rounded-md border p-3">
      <div>
        <h3 id={`${id}-heading`} className="font-semibold">
          {IMAGE_TEXTS.heading}
        </h3>
        {name ? <p className="text-sm break-words text-muted-foreground">{name}</p> : null}
      </div>
      {message ? <FieldError>{message}</FieldError> : null}
      <WidthField key={image.pos} width={image.width_mm} range={range} disabled={disabled} onChange={(width_mm, typing) => onChange({ width_mm }, typing)} />
      <Choices<ImageAlign> legend={IMAGE_CARD_TEXTS.align} value={image.align} labels={ALIGNS} disabled={disabled} onChange={(align) => onChange({ align })} />
      <CardActions actions={actions} disabled={disabled} />
      <FieldDescription>{IMAGE_CARD_TEXTS.help}</FieldDescription>
    </section>
  );
}
