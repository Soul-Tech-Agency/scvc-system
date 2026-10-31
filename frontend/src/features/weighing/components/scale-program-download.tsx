"use client";

import { Check, Copy, Download, Info } from "lucide-react";
import { useEffect, useState } from "react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import { cn } from "@/lib/utils";

import { isHandledByTheApp, useScaleProgram } from "../api/scale-program";
import { copyText } from "../lib/clipboard";

export const DOWNLOAD_BUTTON_LABEL = "Baixar programa da balança";
export const DIALOG_TITLE = "Programa da balança";
export const DIALOG_DESCRIPTION = "Instala no computador da balança e envia os tickets dela para o sistema.";
export const SHA256_LABEL = "SHA-256 do instalador";
export const SHA256_COPIED = "SHA-256 copiado.";
export const CHECK_HINT = "Depois de baixar, confira se o SHA-256 do arquivo é este. No PowerShell:";
export const WINDOWS_NOTE =
  "Só para Windows 10 ou mais novo, de 64 bits. Instale no computador onde roda o programa da balança, não neste.";
export const UNSIGNED_NOTE =
  "Como o instalador ainda não é assinado, o Windows pode mostrar o aviso «O Windows protegeu o computador». Escolha «Mais informações» e «Executar assim mesmo» se o SHA-256 conferir.";
export const NOT_PUBLISHED_TITLE = "Ainda não há programa publicado";
export const NOT_PUBLISHED_TEXT = "Peça ao suporte para publicar a primeira versão.";
export const READ_ERROR_TITLE = "Não foi possível ver a versão do programa";
export const READ_ERROR_TEXT = "Confira a internet e tente de novo. Se continuar, avise o suporte.";
export const RETRY_LABEL = "Tentar de novo";
const COPIED_MS = 3_000;

function CopySha256({ sha256 }: { sha256: string }) {
  const [copied, setCopied] = useState(false);
  const [status, setStatus] = useState("");

  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), COPIED_MS);
    return () => window.clearTimeout(timer);
  }, [copied]);

  const copy = async () => {
    setStatus("");
    if (await copyText(sha256)) {
      setCopied(true);
      setStatus(SHA256_COPIED);
    }
  };

  return (
    <>
      <Button
        type="button"
        variant="outline"
        size="sm"
        aria-label={`${copied ? "Copiado" : "Copiar"} o SHA-256 do instalador`}
        onClick={() => void copy()}
        className="max-sm:h-11 max-sm:w-full"
      >
        {copied ? <Check aria-hidden="true" /> : <Copy aria-hidden="true" />}
        {copied ? "Copiado" : "Copiar"}
      </Button>
      <p role="status" className="sr-only">
        {status}
      </p>
    </>
  );
}

function ProgramBody({
  program,
}: {
  program: { version: string; file: string; sha256: string };
}) {
  return (
    <div className="flex flex-col gap-4">
      <p className="font-medium">Versão {program.version}</p>
      <div className="flex flex-col gap-2">
        <p className="text-sm font-medium">{SHA256_LABEL}</p>
        <div className="flex flex-col gap-2 sm:flex-row sm:items-start sm:justify-between">
          <span className="min-w-0 font-mono text-sm break-all select-all">{program.sha256}</span>
          <CopySha256 sha256={program.sha256} />
        </div>
        <p className="text-sm text-muted-foreground">{CHECK_HINT}</p>
        <code className="font-mono text-sm break-all">{`Get-FileHash .\\${program.file}`}</code>
      </div>
      <Alert variant="info">
        <Info aria-hidden="true" />
        <AlertDescription>
          {WINDOWS_NOTE} {UNSIGNED_NOTE}
        </AlertDescription>
      </Alert>
    </div>
  );
}

function ProgramDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
  const program = useScaleProgram();
  const data = program.data;
  const { refetch } = program;

  useEffect(() => {
    if (open) void refetch();
  }, [open, refetch]);

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[calc(100dvh-2rem)] max-w-lg overflow-y-auto">
        <DialogHeader>
          <DialogTitle>{DIALOG_TITLE}</DialogTitle>
          <DialogDescription>{DIALOG_DESCRIPTION}</DialogDescription>
        </DialogHeader>
        {program.isPending ? (
          <div aria-busy="true" className="flex flex-col gap-3">
            <Skeleton className="h-5 w-32" />
            <Skeleton className="h-5 w-full" />
            <Skeleton className="h-5 w-3/4" />
          </div>
        ) : null}
        {data?.status === "available" ? <ProgramBody program={data} /> : null}
        {data?.status === "not_published" ? (
          <Alert variant="info">
            <Info aria-hidden="true" />
            <AlertTitle>{NOT_PUBLISHED_TITLE}</AlertTitle>
            <AlertDescription>{NOT_PUBLISHED_TEXT}</AlertDescription>
          </Alert>
        ) : null}
        {program.isError ? (
          <div className="flex flex-col gap-3">
            <Alert variant="destructive">
              <AlertTitle>{READ_ERROR_TITLE}</AlertTitle>
              <AlertDescription>{READ_ERROR_TEXT}</AlertDescription>
            </Alert>
            <Button
              type="button"
              variant="outline"
              disabled={program.isFetching}
              onClick={() => void program.refetch()}
              className="max-sm:h-11 max-sm:w-full sm:self-start"
            >
              {program.isFetching ? <Spinner aria-hidden="true" /> : null}
              {RETRY_LABEL}
            </Button>
          </div>
        ) : null}
        <DialogFooter className="max-sm:flex-col">
          <Button type="button" variant="outline" onClick={() => onOpenChange(false)} className="max-sm:h-11">
            Fechar
          </Button>
          {program.isPending ? <Skeleton className="h-11 w-24" /> : null}
          {data?.status === "available" ? (
            <Button asChild className="max-sm:h-11">
              <a
                href={data.url}
                download
                rel="noopener"
                aria-label={`Baixar programa da balança, versão ${data.version}, para Windows`}
              >
                <Download aria-hidden="true" data-icon="inline-start" />
                Baixar
              </a>
            </Button>
          ) : null}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function ScaleProgramDownload({ className }: { className?: string }) {
  const program = useScaleProgram();
  const [open, setOpen] = useState(false);

  if (!program.isFetched || program.data?.status === "not_configured" || isHandledByTheApp(program.error)) return null;

  return (
    <>
      <Button
        type="button"
        variant="outline"
        onClick={() => setOpen(true)}
        className={cn("max-sm:h-11 max-sm:w-full", className)}
      >
        <Download aria-hidden="true" data-icon="inline-start" />
        {DOWNLOAD_BUTTON_LABEL}
      </Button>
      <ProgramDialog open={open} onOpenChange={setOpen} />
    </>
  );
}
