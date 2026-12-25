"use client";

import { ChevronDown, TriangleAlert } from "lucide-react";
import { useEffect, useId, useRef, useState } from "react";

import { CopyButton } from "@/components/shared/copy-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";

import type { PublishUrls } from "../api/cameras";
import { splitPublishUrl } from "../lib/publish-url";
import { CHECKLIST_TEXTS, LgpdReminders, SetupSteps } from "./setup-checklist";

export const PUBLISH_TEXTS = {
  registered: "Câmera cadastrada",
  rotated: "Nova chave gerada",
  warning: "Esta URL aparece só agora. Copie e guarde em um lugar seguro. Se perder, abra a câmera, vá em Configuração e gere uma nova chave.",
  warningRotated: "A URL antiga já não funciona. Cole esta na câmera para ela voltar a enviar imagens.",
  urlLabel: "URL para colar na câmera",
  urlName: "URL da câmera",
  copyUrlName: "Copiar URL da câmera",
  splitTrigger: "A câmera pede “servidor” e “chave” separados?",
  server: "Servidor",
  streamKey: "Chave de transmissão",
  splitHelp: "Cole cada parte no campo com o mesmo nome no painel da câmera.",
  copyPart: "Copiar",
  pathTrigger: "A câmera não aceitou a URL?",
  pathText: "Alguns modelos não aceitam o endereço acima. Use este outro formato:",
  pathName: "Outro formato da URL",
  copyPathName: "Copiar o outro formato da URL",
  saved: "Guardei a URL em um lugar seguro",
  done: "Concluir",
};

export type PublishedCamera = { id: string; name: string; location: string | null };

export type PublishReveal = { kind: "register" | "rotate"; camera: PublishedCamera; publish: PublishUrls };

function UrlBlock({ value, name }: { value: string; name: string }) {
  return (
    <p
      aria-label={name}
      tabIndex={0}
      className="min-h-14 rounded-md border bg-muted p-3 font-mono text-sm break-all select-all focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none sm:min-h-0"
    >
      {value}
    </p>
  );
}

function Disclosure({ trigger, children }: { trigger: string; children: React.ReactNode }) {
  return (
    <Collapsible className="flex flex-col gap-3">
      <CollapsibleTrigger asChild>
        <Button type="button" variant="ghost" className="group h-auto min-h-11 justify-start px-0 text-left whitespace-normal">
          <ChevronDown aria-hidden="true" className="transition-transform group-data-[state=closed]:-rotate-90" />
          {trigger}
        </Button>
      </CollapsibleTrigger>
      <CollapsibleContent className="flex flex-col gap-3 pl-6">{children}</CollapsibleContent>
    </Collapsible>
  );
}

function Reveal({ reveal, onDone }: { reveal: PublishReveal; onDone: () => void }) {
  const [saved, setSaved] = useState(false);
  const checkboxId = useId();
  const parts = splitPublishUrl(reveal.publish.url, reveal.camera.id);
  return (
    <>
      <div className="-mx-6 flex min-h-0 flex-1 flex-col gap-5 overflow-y-auto px-6">
        <section className="flex flex-col gap-2">
          <h3 className="text-sm font-medium">{PUBLISH_TEXTS.urlLabel}</h3>
          <UrlBlock value={reveal.publish.url} name={PUBLISH_TEXTS.urlName} />
          <CopyButton value={reveal.publish.url} accessibleName={PUBLISH_TEXTS.copyUrlName} autoFocus />
        </section>
        {parts ? (
          <Disclosure trigger={PUBLISH_TEXTS.splitTrigger}>
            {[
              { label: PUBLISH_TEXTS.server, value: parts.server },
              { label: PUBLISH_TEXTS.streamKey, value: parts.key },
            ].map((part) => (
              <div key={part.label} className="flex flex-col gap-2">
                <span className="text-sm font-medium">{part.label}</span>
                <UrlBlock value={part.value} name={part.label} />
                <CopyButton value={part.value} label={PUBLISH_TEXTS.copyPart} accessibleName={`${PUBLISH_TEXTS.copyPart} ${part.label}`} />
              </div>
            ))}
            <p className="text-sm text-muted-foreground">{PUBLISH_TEXTS.splitHelp}</p>
          </Disclosure>
        ) : null}
        <Disclosure trigger={PUBLISH_TEXTS.pathTrigger}>
          <p className="text-sm">{PUBLISH_TEXTS.pathText}</p>
          <UrlBlock value={reveal.publish.path_form_url} name={PUBLISH_TEXTS.pathName} />
          <CopyButton value={reveal.publish.path_form_url} accessibleName={PUBLISH_TEXTS.copyPathName} />
        </Disclosure>
        <section className="flex flex-col gap-2">
          <h3 className="text-sm font-semibold">{CHECKLIST_TEXTS.heading}</h3>
          <SetupSteps variant="dialog" />
        </section>
        <LgpdReminders headingLevel="h3" />
      </div>
      <DialogFooter className="flex-col gap-3 border-t pt-4 sm:flex-row sm:items-center sm:justify-between">
        <label htmlFor={checkboxId} className="flex min-h-11 cursor-pointer items-center gap-2 text-sm">
          <Checkbox id={checkboxId} checked={saved} onCheckedChange={(checked) => setSaved(checked === true)} />
          {PUBLISH_TEXTS.saved}
        </label>
        <Button
          type="button"
          aria-disabled={!saved || undefined}
          className="max-sm:h-11 max-sm:w-full aria-disabled:opacity-50"
          onClick={() => {
            if (saved) onDone();
          }}
        >
          {PUBLISH_TEXTS.done}
        </Button>
      </DialogFooter>
    </>
  );
}

export function PublishUrlDialog({
  reveal,
  onDone,
  onCloseAutoFocus,
}: {
  reveal: PublishReveal | null;
  onDone: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const content = useRef<HTMLDivElement>(null);
  const warningId = useId();
  const open = reveal !== null;

  useEffect(() => {
    if (!open) return;
    const warn = (event: BeforeUnloadEvent) => event.preventDefault();
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, [open]);

  const camera = reveal?.camera;
  return (
    <Dialog open={open}>
      <DialogContent
        ref={content}
        showCloseButton={false}
        aria-describedby={warningId}
        className="flex max-h-[85dvh] flex-col sm:max-w-2xl max-sm:h-dvh max-sm:max-h-dvh max-sm:max-w-none max-sm:rounded-none"
        onEscapeKeyDown={(event) => event.preventDefault()}
        onPointerDownOutside={(event) => event.preventDefault()}
        onInteractOutside={(event) => event.preventDefault()}
        onOpenAutoFocus={(event) => {
          event.preventDefault();
          content.current?.querySelector<HTMLElement>("[data-autofocus]")?.focus();
        }}
        onCloseAutoFocus={onCloseAutoFocus}
      >
        <DialogHeader>
          <DialogTitle>{reveal?.kind === "rotate" ? PUBLISH_TEXTS.rotated : PUBLISH_TEXTS.registered}</DialogTitle>
          <DialogDescription className="wrap-anywhere">
            {camera ? `${camera.name}${camera.location ? ` · ${camera.location}` : ""}` : null}
          </DialogDescription>
        </DialogHeader>
        <Alert variant="warning" id={warningId}>
          <TriangleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col gap-1">
            <p>{PUBLISH_TEXTS.warning}</p>
            {reveal?.kind === "rotate" ? <p>{PUBLISH_TEXTS.warningRotated}</p> : null}
          </AlertDescription>
        </Alert>
        {reveal ? <Reveal key={reveal.publish.url} reveal={reveal} onDone={onDone} /> : null}
      </DialogContent>
    </Dialog>
  );
}
