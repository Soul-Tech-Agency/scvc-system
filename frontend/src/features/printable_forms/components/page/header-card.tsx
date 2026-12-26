"use client";

import { useId } from "react";

import { Field, FieldDescription, FieldError, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Switch } from "@/components/ui/switch";
import { Textarea } from "@/components/ui/textarea";

import type { DocumentHeader } from "../../api/types";
import { HEADER_SUBTITLE_MAX, HEADER_TITLE_MAX, limited } from "../../lib/design";
import { scalarLength } from "../../lib/editor/convert";
import { LogoField, type LogoInfo } from "./logo-field";

export const HEADER_TEXTS = {
  heading: "Cabeçalho",
  show: "Mostrar cabeçalho",
  title: "Título",
  titleRequired: "Escreva o título do cabeçalho.",
  subtitle: "Subtítulo (opcional)",
  help: "O título quebra em mais linhas se for grande. Ele nunca cobre o logotipo.",
};

export function counterFrom(text: string, max: number): string | null {
  const count = scalarLength(text);
  return count >= max * 0.8 ? `${count}/${max}` : null;
}

export function HeaderCard({
  header,
  logo,
  errors,
  disabled,
  onShow,
  onChange,
}: {
  header: DocumentHeader | null;
  logo: LogoInfo;
  errors: Record<string, string>;
  disabled: boolean;
  onShow: (show: boolean) => void;
  onChange: (header: DocumentHeader, typing: boolean) => void;
}) {
  const id = useId();
  const titleError = header && header.title.trim() === "" ? HEADER_TEXTS.titleRequired : errors["header.title"];
  const subtitleError = errors["header.subtitle"];
  const titleCounter = header ? counterFrom(header.title, HEADER_TITLE_MAX) : null;
  const subtitleCounter = header ? counterFrom(header.subtitle ?? "", HEADER_SUBTITLE_MAX) : null;
  return (
    <section aria-labelledby={`${id}-heading`} className="flex flex-col gap-4 rounded-md border p-3">
      <h3 id={`${id}-heading`} className="font-semibold">
        {HEADER_TEXTS.heading}
      </h3>
      <Field orientation="horizontal">
        <Switch id={`${id}-show`} checked={header !== null} disabled={disabled} onCheckedChange={onShow} data-card-first="" />
        <FieldLabel htmlFor={`${id}-show`}>{HEADER_TEXTS.show}</FieldLabel>
      </Field>
      {header ? (
        <>
          <LogoField
            logo={header.logo}
            info={logo}
            error={errors["header.logo"] ?? errors["header.logo.logo_id"]}
            disabled={disabled}
            onChange={(next) => onChange({ ...header, logo: next }, false)}
          />
          <Field data-invalid={titleError ? "true" : undefined}>
            <FieldLabel htmlFor={`${id}-title`}>{HEADER_TEXTS.title}</FieldLabel>
            <Input
              id={`${id}-title`}
              data-path="header.title"
              required
              autoComplete="off"
              className="max-md:h-11"
              value={header.title}
              disabled={disabled}
              aria-invalid={titleError ? "true" : undefined}
              aria-describedby={`${id}-title-help`}
              onChange={(event) => onChange({ ...header, title: limited(event.target.value, HEADER_TITLE_MAX) }, true)}
            />
            <div id={`${id}-title-help`} className="flex flex-col gap-1">
              {titleError ? <FieldError>{titleError}</FieldError> : null}
              {titleCounter ? <FieldDescription className="tabular-nums">{titleCounter}</FieldDescription> : null}
              <FieldDescription>{HEADER_TEXTS.help}</FieldDescription>
            </div>
          </Field>
          <Field data-invalid={subtitleError ? "true" : undefined}>
            <FieldLabel htmlFor={`${id}-subtitle`}>{HEADER_TEXTS.subtitle}</FieldLabel>
            <Textarea
              id={`${id}-subtitle`}
              data-path="header.subtitle"
              rows={2}
              value={header.subtitle ?? ""}
              disabled={disabled}
              aria-invalid={subtitleError ? "true" : undefined}
              aria-describedby={`${id}-subtitle-help`}
              onChange={(event) => onChange({ ...header, subtitle: limited(event.target.value, HEADER_SUBTITLE_MAX) || null }, true)}
            />
            <div id={`${id}-subtitle-help`}>
              {subtitleError ? <FieldError>{subtitleError}</FieldError> : null}
              {subtitleCounter ? <FieldDescription className="tabular-nums">{subtitleCounter}</FieldDescription> : null}
            </div>
          </Field>
        </>
      ) : null}
    </section>
  );
}
