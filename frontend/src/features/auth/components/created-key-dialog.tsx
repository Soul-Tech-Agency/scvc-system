"use client";

import { Check, CircleAlert, Copy } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";

import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Textarea } from "@/components/ui/textarea";

export const CREATED_TITLE = "Chave criada";
export const CREATED_DESCRIPTION =
  "Copie a chave agora. Por segurança, ela não será mostrada de novo. Se perder, revogue esta chave e crie outra.";
export const KEY_BLOCK_LABEL = "Chave de integração";
export const COPY_LABEL = "Copiar chave";
export const COPIED_LABEL = "Chave copiada";
export const COPIED_STATUS = "Chave copiada para a área de transferência.";
export const COPY_FAILED_TEXT = "Não foi possível copiar. Selecione a chave e copie.";
export const SAVED_LABEL = "Guardei a chave em um lugar seguro";
export const DONE_LABEL = "Concluir";
export const COPIED_DURATION = 3_000;

export type CreatedKey = { name: string; key: string };

function fitToContent(element: HTMLTextAreaElement): void {
  element.style.height = "auto";
  if (element.scrollHeight === 0) {
    element.style.height = "";
    return;
  }
  const borders = element.offsetHeight - element.clientHeight;
  element.style.height = `${element.scrollHeight + borders}px`;
}

function useKeyBlock(value: string) {
  const block = useRef<HTMLTextAreaElement>(null);

  useLayoutEffect(() => {
    const element = block.current;
    if (!element) return;
    element.value = value;
    let width: number | null = null;
    const fit = () => {
      if (width === element.clientWidth) return;
      width = element.clientWidth;
      fitToContent(element);
    };
    fit();
    const observer = new ResizeObserver(fit);
    observer.observe(element);
    return () => {
      observer.disconnect();
      element.value = "";
    };
  }, [value]);

  return block;
}

function KeyReveal({ created, onDone }: { created: CreatedKey; onDone: () => void }) {
  const [copied, setCopied] = useState(false);
  const [failed, setFailed] = useState(false);
  const [status, setStatus] = useState("");
  const [saved, setSaved] = useState(false);
  const block = useKeyBlock(created.key);

  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), COPIED_DURATION);
    return () => window.clearTimeout(timer);
  }, [copied]);

  const copy = async () => {
    setStatus("");
    try {
      await navigator.clipboard.writeText(created.key);
    } catch {
      setCopied(false);
      setFailed(true);
      return;
    }
    setFailed(false);
    setCopied(true);
    setStatus(COPIED_STATUS);
  };

  return (
    <>
      <div className="flex min-w-0 flex-col gap-3">
        <p className="font-medium wrap-anywhere">{created.name}</p>
        <Textarea
          ref={block}
          readOnly
          aria-label={KEY_BLOCK_LABEL}
          rows={2}
          spellCheck={false}
          autoComplete="off"
          autoCorrect="off"
          autoCapitalize="off"
          className="min-h-14 resize-none overflow-hidden font-mono break-all"
        />
        <Button
          type="button"
          variant="outline"
          data-autofocus=""
          className="max-sm:h-11 max-sm:w-full sm:self-start"
          onClick={() => void copy()}
        >
          {copied ? (
            <>
              <Check aria-hidden="true" data-icon="inline-start" />
              {COPIED_LABEL}
            </>
          ) : (
            <>
              <Copy aria-hidden="true" data-icon="inline-start" />
              {COPY_LABEL}
            </>
          )}
        </Button>
        <p aria-live="polite" className="sr-only">
          {status}
        </p>
        {failed ? (
          <p role="alert" className="flex items-start gap-1.5 text-sm text-destructive">
            <CircleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
            <span>{COPY_FAILED_TEXT}</span>
          </p>
        ) : null}
        <label className="flex min-h-11 cursor-pointer items-center gap-2 text-sm">
          <Checkbox checked={saved} onCheckedChange={(checked) => setSaved(checked === true)} />
          {SAVED_LABEL}
        </label>
      </div>
      <DialogFooter>
        <Button type="button" disabled={!saved} className="max-sm:h-11 max-sm:w-full" onClick={onDone}>
          {DONE_LABEL}
        </Button>
      </DialogFooter>
    </>
  );
}

export function CreatedKeyDialog({
  created,
  onDone,
  onCloseAutoFocus,
}: {
  created: CreatedKey | null;
  onDone: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const content = useRef<HTMLDivElement>(null);
  const open = created !== null;

  useEffect(() => {
    if (!open) return;
    const warn = (event: BeforeUnloadEvent) => {
      event.preventDefault();
    };
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, [open]);

  return (
    <Dialog open={open}>
      <DialogContent
        ref={content}
        showCloseButton={false}
        className="sm:max-w-lg"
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
          <DialogTitle>{CREATED_TITLE}</DialogTitle>
          <DialogDescription className="max-w-prose">{CREATED_DESCRIPTION}</DialogDescription>
        </DialogHeader>
        {created ? <KeyReveal created={created} onDone={onDone} /> : null}
      </DialogContent>
    </Dialog>
  );
}
