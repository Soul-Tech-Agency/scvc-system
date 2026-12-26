"use client";

import { Info } from "lucide-react";
import { useId } from "react";

import { OPEN_CLAUDE_TEXTS, OpenClaudeButton } from "@/components/shared/open-claude-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTitle, PopoverTrigger } from "@/components/ui/popover";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "@/components/ui/sheet";
import { useActiveCompany, useIsOwner } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

export const CLAUDE_TEXTS = {
  ask: "Pedir ao Claude",
  how: "Peça a mudança na conversa. O Claude mostra o que muda e só salva depois do seu “sim”. Só o rascunho muda.",
  examples: "Por exemplo:",
  requests: ["coloque o logotipo no cabeçalho.", "inclua o quadro resumo.", "coloque esta imagem no final."],
  sentence: (name: string, request: string) => `No modelo ${name}, ${request}`,
  copy: "Copiar",
  copied: "Pedido copiado.",
  copyFailed: "Não foi possível copiar. Selecione o texto e copie.",
  reads: "O Claude pode ler os textos dos modelos e os nomes das imagens.",
  saveFirst: "Salve o rascunho antes de pedir a mudança.",
  changed: "O Claude mudou este rascunho.",
  marked: "Este rascunho tem mudanças feitas pelo Claude. Confira as páginas antes de publicar.",
};

export async function copyText(text: string, copied: string) {
  try {
    await navigator.clipboard.writeText(text);
    notify.success(copied);
  } catch {
    notify.error(CLAUDE_TEXTS.copyFailed);
  }
}

export type DraftSaving = "saved" | "saving" | "failed";

function AskClaudeBody({ templateName, saving }: { templateName: string; saving: DraftSaving }) {
  const id = useId();
  const company = useActiveCompany()?.company;
  const isOwner = useIsOwner();
  return (
    <>
      <p>{CLAUDE_TEXTS.how}</p>
      <div className="flex flex-col gap-1">
        <p id={`${id}-examples`}>{CLAUDE_TEXTS.examples}</p>
        <ul aria-labelledby={`${id}-examples`} className="flex flex-col gap-1">
          {CLAUDE_TEXTS.requests.map((request) => {
            const sentence = CLAUDE_TEXTS.sentence(templateName, request);
            return (
              <li key={request} className="flex items-center justify-between gap-2">
                <span className="min-w-0">
                  “No modelo{" "}
                  <span title={templateName} className="inline-block max-w-40 truncate align-bottom">
                    {templateName}
                  </span>
                  , {request}”
                </span>
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  className="shrink-0 max-md:h-11"
                  aria-label={`${CLAUDE_TEXTS.copy}: ${sentence}`}
                  onClick={() => void copyText(sentence, CLAUDE_TEXTS.copied)}
                >
                  {CLAUDE_TEXTS.copy}
                </Button>
              </li>
            );
          })}
        </ul>
      </div>
      <p className="text-muted-foreground">{CLAUDE_TEXTS.reads}</p>
      <p id={`${id}-save-first`} role="status" className="empty:hidden">
        {saving === "failed" ? CLAUDE_TEXTS.saveFirst : null}
      </p>
      <div className="flex justify-end [&_[title]]:w-auto [&_[title]]:px-3 [&_[title]>span:first-of-type]:not-sr-only">
        {saving === "saved" && company ? (
          <OpenClaudeButton company={company} isOwner={isOwner} />
        ) : (
          <Button type="button" variant="ghost" className="max-md:h-11" disabled aria-describedby={`${id}-save-first`}>
            {OPEN_CLAUDE_TEXTS.label}
          </Button>
        )}
      </div>
    </>
  );
}

export function AskClaudePopover({
  open,
  onOpenChange,
  phone,
  ...body
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  phone: boolean;
  templateName: string;
  saving: DraftSaving;
}) {
  const id = useId();
  const returnFocus = useReturnFocus();
  if (phone) {
    return (
      <Sheet open={open} onOpenChange={onOpenChange}>
        <SheetContent {...returnFocus} side="bottom" className="max-h-[85dvh] overflow-y-auto">
          <SheetHeader>
            <SheetTitle>{CLAUDE_TEXTS.ask}</SheetTitle>
            <SheetDescription className="sr-only">{CLAUDE_TEXTS.how}</SheetDescription>
          </SheetHeader>
          <div className="flex flex-col gap-4 px-4 pb-4 text-sm">
            <AskClaudeBody {...body} />
          </div>
        </SheetContent>
      </Sheet>
    );
  }
  return (
    <Popover open={open} onOpenChange={onOpenChange}>
      <PopoverTrigger asChild>
        <Button type="button" variant="outline">
          {CLAUDE_TEXTS.ask}
        </Button>
      </PopoverTrigger>
      <PopoverContent align="end" aria-labelledby={`${id}-title`} className="max-h-(--radix-popover-content-available-height) w-96 max-w-[calc(100vw-2rem)] overflow-y-auto">
        <PopoverTitle id={`${id}-title`}>{CLAUDE_TEXTS.ask}</PopoverTitle>
        <AskClaudeBody {...body} />
      </PopoverContent>
    </Popover>
  );
}

export function AssistantMarkAlert({ action }: { action?: { label: string; onClick: () => void } }) {
  return (
    <Alert variant="info">
      <Info aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-2">
        {CLAUDE_TEXTS.marked}
        {action ? (
          <Button type="button" variant="outline" size="sm" className="max-md:h-11" onClick={action.onClick}>
            {action.label}
          </Button>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}
