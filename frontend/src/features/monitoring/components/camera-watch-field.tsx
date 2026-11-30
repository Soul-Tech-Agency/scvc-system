"use client";

import { VideoOff } from "lucide-react";
import { useId } from "react";

import { StatusBadge } from "@/components/shared/status-badge";
import { Checkbox } from "@/components/ui/checkbox";
import { Field, FieldContent, FieldDescription, FieldLabel } from "@/components/ui/field";

export const CAMERA_PERMISSION_TEXTS = {
  resource: "Câmeras",
  hint: "Editar também gera uma nova chave para a câmera.",
  watch: "Assistir às câmeras ao vivo",
  watchDescription: "Abre o vídeo ao vivo das câmeras. Já inclui Ver em Câmeras.",
  lockTooltip: "Incluído em «Assistir às câmeras ao vivo».",
  lockHelp: "Com Assistir marcado, Ver em Câmeras fica marcado e não pode ser desmarcado.",
  notConnected: "Ainda não ligadas",
  notConnectedLine:
    "O servidor de vídeo ainda não foi configurado. Você já pode dar estas permissões; as telas de câmeras avisam até elas serem ligadas.",
  notGrantable: "Você só pode liberar permissões que você mesmo tem.",
};

export function NotConnectedBadge() {
  return <StatusBadge variant="info" icon={VideoOff} label={CAMERA_PERMISSION_TEXTS.notConnected} />;
}

export function CameraWatchField({
  checked,
  onChange,
  canGrant,
  notConfigured,
  disabled = false,
}: {
  checked: boolean;
  onChange: (checked: boolean) => void;
  canGrant: boolean;
  notConfigured: boolean;
  disabled?: boolean;
}) {
  const id = useId();
  const helpId = `${id}-help`;
  const unavailable = disabled || !canGrant;
  return (
    <Field orientation="horizontal" className="min-h-11">
      <Checkbox
        id={id}
        checked={checked}
        aria-disabled={unavailable || undefined}
        aria-describedby={helpId}
        className={unavailable ? "opacity-50" : undefined}
        onCheckedChange={(next) => {
          if (!unavailable) onChange(next === true);
        }}
      />
      <FieldContent>
        <span className="flex flex-wrap items-center gap-2">
          <FieldLabel htmlFor={id} className="wrap-anywhere">
            {CAMERA_PERMISSION_TEXTS.watch}
          </FieldLabel>
          {notConfigured ? <NotConnectedBadge /> : null}
        </span>
        <FieldDescription id={helpId} className="wrap-anywhere">
          {CAMERA_PERMISSION_TEXTS.watchDescription}
          {checked ? <span className="mt-1 block">{CAMERA_PERMISSION_TEXTS.lockHelp}</span> : null}
          {!canGrant ? <span className="mt-1 block">{CAMERA_PERMISSION_TEXTS.notGrantable}</span> : null}
          {notConfigured ? <span className="mt-1 block">{CAMERA_PERMISSION_TEXTS.notConnectedLine}</span> : null}
        </FieldDescription>
      </FieldContent>
    </Field>
  );
}
