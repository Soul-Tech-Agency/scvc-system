"use client";

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleAlert, ImageOff, Info } from "lucide-react";
import { useEffect, useId, useRef, useState, type ChangeEvent, type ReactNode } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { chosenFileAnnouncement, fileProblem } from "@/components/shared/file-input";
import { useBlobUrl } from "@/components/shared/media-viewer";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button, buttonVariants } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import { Skeleton } from "@/components/ui/skeleton";
import { companyKeys } from "@/lib/account/keys";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { formatFileSize } from "@/lib/files";
import { formatDate } from "@/lib/formatters";
import { readImageSize, type ImageSize } from "@/lib/image-size";
import { notify } from "@/lib/notify";
import { cn } from "@/lib/utils";

import {
  companyLogoQueryOptions,
  useRemoveCompanyLogo,
  useSetCompanyLogo,
  type CompanyLogo,
} from "../api/company-logo";

export const LOGO_TEXTS = {
  title: "Logotipo da companhia",
  none: "Nenhum logotipo",
  notPrintedYet:
    "O logotipo ainda não sai nos documentos. Ele fica guardado e passa a sair quando os novos modelos de documentos forem ligados.",
  limits: "PNG ou JPG, até 1 MB e 4096 × 4096 pixels.",
  hiddenData: "Os dados escondidos da imagem (como local e data da foto) são removidos ao salvar.",
  send: "Enviar logotipo",
  replace: "Trocar logotipo",
  save: "Salvar logotipo",
  sending: (percent: number) => `Enviando… ${percent}%`,
  sendingNow: "Enviando…",
  saving: "Salvando…",
  progress: "Envio do logotipo",
  remove: "Remover logotipo",
  removing: "Removendo…",
  cancel: "Cancelar",
  notSaved: "Novo logotipo (ainda não salvo)",
  saved: "Logotipo salvo.",
  removed: "Logotipo removido.",
  found: "A resposta do envio se perdeu, mas há um logotipo novo salvo. Confira se é a imagem que você enviou.",
  notShown: "Não foi possível mostrar o logotipo.",
  retry: "Tentar de novo",
  removeTitle: "Remover o logotipo da companhia?",
  removeText: "A imagem é apagada. Para voltar a ter um logotipo, envie a imagem de novo.",
  type: "Envie a imagem em PNG ou JPG.",
  tooLarge: "O logotipo deve ter no máximo 1 MB.",
  tooManyPixels: "A imagem deve ter no máximo 4096 × 4096 pixels.",
  empty: "O arquivo está vazio.",
  unreadable: "Não foi possível ler esta imagem.",
} as const;

export const LOGO_ANCHOR = "logotipo";
const ACCEPT = "image/png,image/jpeg,.png,.jpg,.jpeg";
const MAX_SIDE = 4096;
const FILE_RULES = { accept: ACCEPT, maxBytes: 1024 * 1024, messages: LOGO_TEXTS };
const FULL_WIDTH_ON_PHONES = "max-sm:h-11 max-sm:w-full";

type Chosen = { file: File; url: string; size: ImageSize };

function LogoBox({ children }: { children: ReactNode }) {
  return (
    <div className="flex h-24 w-full max-w-sm shrink-0 items-center justify-center overflow-hidden rounded-md border bg-paper p-2 text-paper-foreground sm:h-32">
      {children}
    </div>
  );
}

function BoxMessage({ children }: { children: ReactNode }) {
  return (
    <span className="flex items-center gap-2 text-sm">
      <ImageOff aria-hidden="true" className="size-5 shrink-0" />
      {children}
    </span>
  );
}

function LogoImage({ url, size, name }: { url: string; size: ImageSize; name: string }) {
  return (
    <img
      src={url}
      alt={`${name}, ${size.width} por ${size.height} pixels`}
      className="max-h-full max-w-full object-contain"
    />
  );
}

function SavedLogo({ companyId, logo }: { companyId: string; logo: CompanyLogo }) {
  const queryClient = useQueryClient();
  const query = useQuery(companyLogoQueryOptions(companyId, logo.updated_at));
  const url = useBlobUrl(query.data);
  const { error } = query;

  useEffect(() => {
    if (!isApiError(error) || error.status !== 404) return;
    void queryClient.invalidateQueries({ queryKey: companyKeys.detail(companyId) });
  }, [error, companyId, queryClient]);

  return (
    <div className="flex flex-col gap-3 sm:flex-row sm:items-center">
      {query.isError ? (
        <LogoBox>
          <BoxMessage>{LOGO_TEXTS.notShown}</BoxMessage>
        </LogoBox>
      ) : url ? (
        <LogoBox>
          <LogoImage url={url} size={{ width: logo.width_px, height: logo.height_px }} name={LOGO_TEXTS.title} />
        </LogoBox>
      ) : (
        <Skeleton className="h-24 w-full max-w-sm shrink-0 sm:h-32" />
      )}
      <div className="flex flex-col items-start gap-2 text-sm text-muted-foreground">
        <p className="tabular-nums">
          {logo.width_px} × {logo.height_px} px · atualizado em {formatDate(logo.updated_at)}
        </p>
        {query.isError ? (
          <Button type="button" variant="outline" onClick={() => void query.refetch()}>
            {LOGO_TEXTS.retry}
          </Button>
        ) : null}
      </div>
    </div>
  );
}

function LogoControls({ companyId, logo }: { companyId: string; logo: CompanyLogo | null }) {
  const id = useId();
  const input = useRef<HTMLInputElement>(null);
  const saveButton = useRef<HTMLButtonElement>(null);
  const removeButton = useRef<HTMLButtonElement>(null);
  const backToInput = useRef(false);
  const [chosen, setChosen] = useState<Chosen | null>(null);
  const [announcement, setAnnouncement] = useState("");
  const [fieldError, setFieldError] = useState<string | null>(null);
  const [failure, setFailure] = useState<{ message: string } | null>(null);
  const [found, setFound] = useState(false);
  const [percent, setPercent] = useState(0);
  const [removing, setRemoving] = useState(false);
  const set = useSetCompanyLogo(companyId, logo);
  const remove = useRemoveCompanyLogo(companyId);

  useEffect(() => {
    if (chosen) return () => URL.revokeObjectURL(chosen.url);
    if (!backToInput.current) return;
    backToInput.current = false;
    input.current?.focus();
  }, [chosen]);

  useEffect(() => {
    if (failure) saveButton.current?.focus();
  }, [failure]);

  const clearMessages = () => {
    setFieldError(null);
    setFailure(null);
    setFound(false);
    setAnnouncement("");
  };

  const drop = () => {
    clearMessages();
    backToInput.current = true;
    setChosen(null);
  };

  const choose = async (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    event.target.value = "";
    if (!file) return;
    clearMessages();
    const problem = fileProblem(file, FILE_RULES);
    if (problem) {
      setFieldError(problem);
      return;
    }
    const url = URL.createObjectURL(file);
    const size = await readImageSize(url).catch(() => null);
    if (!size || Math.max(size.width, size.height) > MAX_SIDE) {
      URL.revokeObjectURL(url);
      setFieldError(size ? LOGO_TEXTS.tooManyPixels : LOGO_TEXTS.unreadable);
      return;
    }
    setAnnouncement(chosenFileAnnouncement(file));
    setChosen({ file, url, size });
  };

  const save = async () => {
    if (!chosen) return;
    clearMessages();
    setPercent(0);
    setAnnouncement(LOGO_TEXTS.sendingNow);
    try {
      const outcome = await set.mutateAsync({
        file: chosen.file,
        onProgress: ({ loaded, total }) => {
          setPercent(total > 0 ? Math.floor((loaded / total) * 100) : 0);
          if (total > 0 && loaded >= total) setAnnouncement(LOGO_TEXTS.saving);
        },
      });
      drop();
      if (outcome === "found") setFound(true);
      else notify.success(LOGO_TEXTS.saved);
    } catch (error) {
      setAnnouncement("");
      if (isHandledByTheShell(error)) return;
      const status = isApiError(error) ? error.status : null;
      if (status === 403) {
        drop();
        notify.error(errorMessage(error));
      } else if (status === 413 || status === 422) {
        drop();
        setFieldError(status === 413 ? LOGO_TEXTS.tooLarge : errorMessage(error));
      } else {
        setFailure({ message: errorMessage(error) });
      }
    }
  };

  return (
    <>
      {chosen ? (
        <>
          <div className="flex flex-col gap-3 sm:flex-row sm:items-center">
            <LogoBox>
              <LogoImage url={chosen.url} size={chosen.size} name={LOGO_TEXTS.notSaved} />
            </LogoBox>
            <div className="flex min-w-0 flex-col gap-1 text-sm">
              <p className="font-medium">{LOGO_TEXTS.notSaved}</p>
              <p className="break-words text-muted-foreground tabular-nums">
                {chosen.file.name} · {formatFileSize(chosen.file.size)} · {chosen.size.width} × {chosen.size.height} px
              </p>
            </div>
          </div>
          {failure ? (
            <Alert variant="destructive" role="alert">
              <CircleAlert aria-hidden="true" />
              <AlertDescription>{failure.message}</AlertDescription>
            </Alert>
          ) : null}
          <div className="flex flex-col gap-2 sm:flex-row">
            <PendingButton
              ref={saveButton}
              type="button"
              autoFocus
              className={FULL_WIDTH_ON_PHONES}
              pending={set.isPending}
              pendingLabel={percent < 100 ? LOGO_TEXTS.sending(percent) : LOGO_TEXTS.saving}
              onClick={() => void save()}
            >
              {LOGO_TEXTS.save}
            </PendingButton>
            <Button
              type="button"
              variant="outline"
              className={FULL_WIDTH_ON_PHONES}
              disabled={set.isPending}
              onClick={drop}
            >
              {LOGO_TEXTS.cancel}
            </Button>
          </div>
          {set.isPending ? (
            <Progress value={percent} aria-label={LOGO_TEXTS.progress} className="max-w-sm" />
          ) : null}
        </>
      ) : (
        <>
          <PresentLogo companyId={companyId} logo={logo} />
          <div className="flex flex-col gap-2 sm:flex-row">
            <input
              ref={input}
              id={id}
              type="file"
              accept={ACCEPT}
              aria-invalid={fieldError ? true : undefined}
              aria-describedby={fieldError ? `${id}-error ${id}-help` : `${id}-help`}
              onChange={(event) => void choose(event)}
              className="peer sr-only"
            />
            <label
              htmlFor={id}
              className={cn(
                buttonVariants({ variant: "outline" }),
                "cursor-pointer peer-focus-visible:ring-2 peer-focus-visible:ring-ring peer-focus-visible:ring-offset-2 peer-focus-visible:ring-offset-background",
                FULL_WIDTH_ON_PHONES,
                fieldError && "border-destructive",
              )}
            >
              {logo ? LOGO_TEXTS.replace : LOGO_TEXTS.send}
            </label>
            {logo ? (
              <Button
                ref={removeButton}
                type="button"
                variant="outline"
                className={FULL_WIDTH_ON_PHONES}
                onClick={() => {
                  clearMessages();
                  setRemoving(true);
                }}
              >
                {LOGO_TEXTS.remove}
              </Button>
            ) : null}
          </div>
        </>
      )}
      {fieldError ? (
        <p id={`${id}-error`} role="alert" className="text-sm text-destructive">
          {fieldError}
        </p>
      ) : null}
      {found ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>{LOGO_TEXTS.found}</AlertDescription>
        </Alert>
      ) : null}
      <p id={`${id}-help`} className="text-sm text-muted-foreground">
        {LOGO_TEXTS.limits} {LOGO_TEXTS.hiddenData}
      </p>
      <p role="status" className="sr-only">
        {announcement}
      </p>
      <ConfirmDialog
        open={removing}
        onOpenChange={setRemoving}
        title={LOGO_TEXTS.removeTitle}
        description={LOGO_TEXTS.removeText}
        confirmLabel={LOGO_TEXTS.remove}
        pendingLabel={LOGO_TEXTS.removing}
        onCloseAutoFocus={(event) => {
          if (removeButton.current) return;
          event.preventDefault();
          input.current?.focus();
        }}
        onConfirm={async () => {
          await remove.mutateAsync();
          notify.success(LOGO_TEXTS.removed);
        }}
      />
    </>
  );
}

function PresentLogo({ companyId, logo }: { companyId: string; logo: CompanyLogo | null }) {
  if (logo) return <SavedLogo companyId={companyId} logo={logo} />;
  return (
    <LogoBox>
      <BoxMessage>{LOGO_TEXTS.none}</BoxMessage>
    </LogoBox>
  );
}

export function CompanyLogoSection({
  companyId,
  logo,
  canChange,
}: {
  companyId: string;
  logo: CompanyLogo | null;
  canChange: boolean;
}) {
  const heading = useRef<HTMLHeadingElement>(null);

  useEffect(() => {
    if (window.location.hash === `#${LOGO_ANCHOR}`) heading.current?.focus();
  }, []);

  return (
    <section aria-labelledby={LOGO_ANCHOR} className="flex flex-col gap-4">
      <h2 ref={heading} id={LOGO_ANCHOR} tabIndex={-1} className="scroll-mt-24 text-lg font-semibold outline-none">
        {LOGO_TEXTS.title}
      </h2>
      <p className="text-sm">{LOGO_TEXTS.notPrintedYet}</p>
      {canChange ? (
        <LogoControls companyId={companyId} logo={logo} />
      ) : (
        <PresentLogo companyId={companyId} logo={logo} />
      )}
    </section>
  );
}
