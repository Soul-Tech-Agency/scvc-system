"use client";

import { ImageOff, Info } from "lucide-react";
import Link from "next/link";
import { useId } from "react";

import { PaperBox } from "@/components/shared/image-file-field";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { FieldDescription, FieldError, FieldLabel, FieldLegend, FieldSet } from "@/components/ui/field";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";

import type { HeaderLogo } from "../../api/types";
import { BlobImage } from "./blob-image";

export const LOGO_FIELD_TEXTS = {
  legend: "Logotipo",
  sources: { company: "Logotipo da companhia", template: "Logotipo do modelo", none: "Sem logotipo" } as Record<HeaderLogo["source"], string>,
  noCompanyLogo: "A companhia não tem logotipo.",
  openCompany: "Abrir os dados da companhia",
  askOwner: "Peça a um dono da companhia.",
  required: "Escolha ou envie o logotipo do modelo.",
  send: "Enviar logotipo",
  replace: "Trocar logotipo",
  library: "Escolher entre os já enviados",
  size: "O logotipo sai com no máximo 45 × 18 mm, sem perder a proporção.",
};

export type LogoInfo = {
  company: { exists: boolean; blob: Blob | undefined; canChange: boolean };
  template: { name: string | null; blob: Blob | undefined };
  onPick: (tab: "send" | "library") => void;
};

function Thumbnail({ blob }: { blob: Blob | undefined }) {
  return (
    <PaperBox className="h-14 w-24">
      <BlobImage blob={blob} alt="" className="max-h-full max-w-full object-contain" />
    </PaperBox>
  );
}

export function LogoField({
  logo,
  info,
  error,
  disabled,
  onChange,
}: {
  logo: HeaderLogo;
  info: LogoInfo;
  error: string | undefined;
  disabled: boolean;
  onChange: (logo: HeaderLogo) => void;
}) {
  const id = useId();
  const message = logo.source === "template" && logo.logo_id === null ? LOGO_FIELD_TEXTS.required : error;
  return (
    <FieldSet data-invalid={message ? "true" : undefined} data-path="header.logo">
      <FieldLegend variant="label" id={`${id}-legend`}>
        {LOGO_FIELD_TEXTS.legend}
      </FieldLegend>
      <RadioGroup
        value={logo.source}
        disabled={disabled}
        aria-labelledby={`${id}-legend`}
        aria-describedby={message ? `${id}-error ${id}-size` : `${id}-size`}
        onValueChange={(source) => source !== logo.source && onChange(source === "template" ? { source, logo_id: null } : { source: source as "company" | "none" })}
        className="gap-0"
      >
        {(Object.keys(LOGO_FIELD_TEXTS.sources) as HeaderLogo["source"][]).map((source) => (
          <FieldLabel key={source} htmlFor={`${id}-${source}`} className="flex min-h-9 items-center gap-2 font-normal max-md:min-h-11">
            <RadioGroupItem id={`${id}-${source}`} value={source} />
            {LOGO_FIELD_TEXTS.sources[source]}
          </FieldLabel>
        ))}
      </RadioGroup>
      <FieldDescription id={`${id}-size`}>{LOGO_FIELD_TEXTS.size}</FieldDescription>
      {message ? <FieldError id={`${id}-error`}>{message}</FieldError> : null}
      {logo.source === "company" ? (
        info.company.exists ? (
          <Thumbnail blob={info.company.blob} />
        ) : (
          <Alert variant="info" role="status">
            <Info aria-hidden="true" />
            <AlertDescription>
              <p>{LOGO_FIELD_TEXTS.noCompanyLogo}</p>
              {info.company.canChange ? (
                <Link href="/companhia#logotipo" className="underline underline-offset-3">
                  {LOGO_FIELD_TEXTS.openCompany}
                </Link>
              ) : (
                <p>{LOGO_FIELD_TEXTS.askOwner}</p>
              )}
            </AlertDescription>
          </Alert>
        )
      ) : null}
      {logo.source === "template" ? (
        <div className="flex flex-col items-start gap-2">
          {logo.logo_id === null ? null : info.template.blob ? (
            <Thumbnail blob={info.template.blob} />
          ) : (
            <PaperBox className="h-14 w-24">
              <ImageOff aria-hidden="true" className="size-5" />
            </PaperBox>
          )}
          {info.template.name ? <FieldDescription className="break-words">{info.template.name}</FieldDescription> : null}
          <div className="flex flex-wrap gap-2">
            <Button type="button" variant="outline" size="sm" className="max-md:h-11" disabled={disabled} onClick={() => info.onPick("send")}>
              {logo.logo_id === null ? LOGO_FIELD_TEXTS.send : LOGO_FIELD_TEXTS.replace}
            </Button>
            <Button type="button" variant="outline" size="sm" className="h-auto min-h-8 whitespace-normal max-md:min-h-11" disabled={disabled} onClick={() => info.onPick("library")}>
              {LOGO_FIELD_TEXTS.library}
            </Button>
          </div>
        </div>
      ) : null}
    </FieldSet>
  );
}
