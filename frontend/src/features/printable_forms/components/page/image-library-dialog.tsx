"use client";

import { CircleAlert, ImageOff } from "lucide-react";
import { useQuery } from "@tanstack/react-query";
import { useEffect, useId, useRef, useState, type FormEvent } from "react";

import { ActionsMenu } from "@/components/shared/actions-menu";
import { CANCEL_LABEL, ConfirmDialog } from "@/components/shared/confirm-dialog";
import { EmptyState } from "@/components/shared/empty-state";
import { chosenFileAnnouncement } from "@/components/shared/file-input";
import { ImageFileField, PaperBox, type ChosenImage } from "@/components/shared/image-file-field";
import { useBlobUrl } from "@/components/shared/media-viewer";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Field, FieldDescription, FieldError, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Progress } from "@/components/ui/progress";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Skeleton } from "@/components/ui/skeleton";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { fileExtension, formatFileSize } from "@/lib/files";
import { formatDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { thumbnailQueryOptions, useDeleteImage, useImages, useSendImage, type ImagePurpose, type TemplateImage } from "../../api/images";
import { limited } from "../../lib/design";

const NAME_MAX = 60;
const MEGABYTE = 1024 * 1024;

const COMMON = {
  file: "Arquivo",
  choose: "Escolher arquivo",
  change: "Trocar arquivo",
  help: "O Claude pode ler o nome, não a imagem.",
  sending: (percent: number) => `Enviando… ${percent}%`,
  saving: "Salvando…",
  retry: "Tentar de novo",
  moreActions: (name: string) => `Mais ações de ${name}`,
  inUse: "Esta imagem está em um modelo e não pode ser excluída.",
  deleteText: "Excluir esta imagem para sempre? Nenhum modelo usa esta imagem. As cópias de segurança guardam o arquivo até vencerem.",
  deleteConfirm: "Excluir",
  deleting: "Excluindo…",
  loadFailed: "Não foi possível carregar as imagens.",
  type: "Envie uma imagem PNG ou JPEG.",
  tooManyPixels: "A imagem deve ter no máximo 4096 × 4096 pixels.",
  empty: "O arquivo está vazio.",
  unreadable: "Não foi possível ler esta imagem.",
};

export const LIBRARY_TEXTS = {
  image: {
    ...COMMON,
    title: "Inserir imagem",
    replaceTitle: "Trocar imagem",
    replaceSubmit: "Enviar e usar",
    description: "Envie uma imagem ou escolha uma das que a companhia já enviou.",
    sendTab: "Enviar imagem",
    libraryTab: "Imagens já enviadas",
    name: "Nome da imagem",
    nameError: "Escreva o nome da imagem.",
    seen: "Quem edita os modelos desta companhia poderá ver esta imagem.",
    submit: "Enviar e inserir",
    progress: "Envio da imagem",
    sent: "Imagem enviada.",
    search: "Buscar imagem",
    use: "Usar esta imagem",
    emptyTitle: "Nenhuma imagem enviada",
    emptyText: "As imagens que você enviar para os modelos aparecem aqui.",
    notFound: "Nenhuma imagem com esse nome.",
    remove: "Excluir imagem",
    removeTitle: (name: string) => `Excluir imagem ${name}?`,
    removed: "Imagem excluída.",
    tooLarge: "A imagem deve ter no máximo 5 MB.",
    limits: "PNG ou JPG, até 5 MB e 4096 × 4096 pixels.",
    maxBytes: 5 * MEGABYTE,
  },
  logo: {
    ...COMMON,
    title: "Escolher logotipo",
    replaceTitle: "Trocar logotipo",
    replaceSubmit: "Enviar e usar",
    description: "Envie um logotipo ou escolha um dos que a companhia já enviou para os modelos.",
    sendTab: "Enviar logotipo",
    libraryTab: "Logotipos já enviados",
    name: "Nome do logotipo",
    nameError: "Escreva o nome do logotipo.",
    seen: "Quem edita os modelos desta companhia poderá ver este logotipo.",
    submit: "Enviar e usar",
    progress: "Envio do logotipo",
    sent: "Logotipo enviado.",
    search: "Buscar logotipo",
    use: "Usar este logotipo",
    emptyTitle: "Nenhum logotipo enviado",
    emptyText: "Os logotipos que você enviar para os modelos aparecem aqui.",
    notFound: "Nenhum logotipo com esse nome.",
    remove: "Excluir logotipo",
    removeTitle: (name: string) => `Excluir logotipo ${name}?`,
    removed: "Logotipo excluído.",
    tooLarge: "A imagem deve ter no máximo 1 MB.",
    limits: "PNG ou JPG, até 1 MB e 4096 × 4096 pixels.",
    maxBytes: MEGABYTE,
  },
};

type Texts = (typeof LIBRARY_TEXTS)[ImagePurpose];
export type LibraryTab = "send" | "library";

const isFull = (message: string) => message.startsWith("A companhia já tem o máximo");

function nameOf(file: File): string {
  const extension = fileExtension(file.name);
  return limited(extension ? file.name.slice(0, -extension.length) : file.name, NAME_MAX).trim();
}

export function SendForm({
  purpose,
  companyId,
  texts,
  replacing = false,
  full,
  onFull,
  onSent,
  onSending,
  onCancel,
}: {
  purpose: ImagePurpose;
  companyId?: string;
  texts: Texts;
  replacing?: boolean;
  full: string | null;
  onFull: (message: string) => void;
  onSent: (image: TemplateImage) => void;
  onSending?: (sending: boolean) => void;
  onCancel?: () => void;
}) {
  const id = useId();
  const send = useSendImage(purpose, companyId);
  const input = useRef<HTMLInputElement>(null);
  const nameInput = useRef<HTMLInputElement>(null);
  const request = useRef<AbortController | null>(null);
  const [chosen, setChosen] = useState<ChosenImage | null>(null);
  const [name, setName] = useState("");
  const [fileError, setFileError] = useState<string | null>(null);
  const [nameError, setNameError] = useState<string | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [percent, setPercent] = useState(0);
  const [announcement, setAnnouncement] = useState("");

  useEffect(() => () => request.current?.abort(), []);

  useEffect(() => onSending?.(send.isPending), [onSending, send.isPending]);

  useEffect(() => {
    if (chosen) return () => URL.revokeObjectURL(chosen.url);
  }, [chosen]);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    event.stopPropagation();
    if (send.isPending || full) return;
    setFailure(null);
    const text = name.trim();
    setNameError(chosen && text === "" ? texts.nameError : null);
    if (!chosen) {
      setFileError(texts.type);
      input.current?.focus();
      return;
    }
    if (text === "") {
      nameInput.current?.focus();
      return;
    }
    setPercent(0);
    const controller = new AbortController();
    request.current = controller;
    try {
      const image = await send.mutateAsync({
        file: chosen.file,
        name: text,
        signal: controller.signal,
        onProgress: ({ loaded, total }) => setPercent(total > 0 ? Math.floor((loaded / total) * 100) : 0),
      });
      if (controller.signal.aborted) return;
      onSent(image);
    } catch (error) {
      if (controller.signal.aborted || isHandledByTheShell(error)) return;
      const message = errorMessage(error);
      const field = isApiError(error) && error.status === 422 ? error.field : null;
      if (isFull(message)) onFull(message);
      else if (field === "name") {
        setNameError(message);
        nameInput.current?.focus();
      } else if (field === "file" || (isApiError(error) && error.status === 413)) {
        setChosen(null);
        setAnnouncement("");
        setFileError(field === "file" ? message : texts.tooLarge);
        input.current?.focus();
      } else setFailure(message);
    }
  };

  const problem = full ?? failure;
  return (
    <form noValidate onSubmit={(event) => void submit(event)} className="flex flex-col gap-4">
      <Field data-invalid={fileError ? "true" : undefined}>
        <span className="text-sm font-medium">{texts.file}</span>
        {chosen ? (
          <PaperBox className="h-32 w-full">
            <img src={chosen.url} alt="" className="max-h-full max-w-full object-contain" />
          </PaperBox>
        ) : null}
        <div className="flex">
          <ImageFileField
            ref={input}
            id={`${id}-file`}
            label={chosen ? texts.change : texts.choose}
            maxBytes={texts.maxBytes}
            messages={texts}
            invalid={fileError !== null}
            describedBy={fileError ? `${id}-file-error ${id}-file-help` : `${id}-file-help`}
            disabled={send.isPending || full !== null}
            className="max-sm:h-11 max-sm:w-full"
            onStart={() => {
              setFileError(null);
              setFailure(null);
              setAnnouncement("");
            }}
            onChoose={(image) => {
              setAnnouncement(chosenFileAnnouncement(image.file));
              setChosen(image);
              setNameError(null);
              if (name.trim() === "" || (chosen && name === nameOf(chosen.file))) setName(nameOf(image.file));
            }}
            onProblem={setFileError}
          />
        </div>
        {chosen ? (
          <p className="text-sm break-words text-muted-foreground tabular-nums">
            {chosen.file.name} · {formatFileSize(chosen.file.size)} · {chosen.size.width} × {chosen.size.height} px
          </p>
        ) : null}
        {fileError ? <FieldError id={`${id}-file-error`}>{fileError}</FieldError> : null}
        <FieldDescription id={`${id}-file-help`}>{texts.limits}</FieldDescription>
      </Field>
      <Field data-invalid={nameError ? "true" : undefined}>
        <FieldLabel htmlFor={`${id}-name`}>{texts.name}</FieldLabel>
        <Input
          ref={nameInput}
          id={`${id}-name`}
          required
          autoComplete="off"
          className="max-md:h-11"
          value={name}
          disabled={send.isPending}
          aria-invalid={nameError ? "true" : undefined}
          aria-describedby={nameError ? `${id}-name-error ${id}-name-help` : `${id}-name-help`}
          onChange={(event) => {
            setName(limited(event.target.value, NAME_MAX));
            setNameError(null);
          }}
        />
        {nameError ? <FieldError id={`${id}-name-error`}>{nameError}</FieldError> : null}
        <FieldDescription id={`${id}-name-help`}>
          {texts.seen} {texts.help}
        </FieldDescription>
      </Field>
      {problem ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription>{problem}</AlertDescription>
        </Alert>
      ) : null}
      {send.isPending ? <Progress value={percent} aria-label={texts.progress} /> : null}
      <p role="status" className="sr-only">
        {announcement}
      </p>
      <DialogFooter>
        {onCancel ? (
          <Button type="button" variant="outline" onClick={onCancel}>
            {CANCEL_LABEL}
          </Button>
        ) : null}
        <PendingButton type="submit" className={onCancel ? undefined : "w-full max-md:h-11"} pending={send.isPending} pendingLabel={percent < 100 ? texts.sending(percent) : texts.saving} disabled={full !== null}>
          {failure ? texts.retry : replacing ? texts.replaceSubmit : texts.submit}
        </PendingButton>
      </DialogFooter>
    </form>
  );
}

function Thumbnail({ image }: { image: TemplateImage }) {
  const holder = useRef<HTMLDivElement>(null);
  const [visible, setVisible] = useState(typeof IntersectionObserver === "undefined");
  useEffect(() => {
    const element = holder.current;
    if (visible || !element) return;
    const observer = new IntersectionObserver((entries) => {
      if (entries.some((entry) => entry.isIntersecting)) setVisible(true);
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, [visible]);
  const thumbnail = useQuery({ ...thumbnailQueryOptions(image.id), enabled: visible });
  const url = useBlobUrl(thumbnail.data);
  return (
    <div ref={holder}>
      <PaperBox className="h-24 w-full">
        {url ? <img src={url} alt="" className="max-h-full max-w-full object-contain" /> : thumbnail.isError ? <ImageOff aria-hidden="true" className="size-6" /> : null}
      </PaperBox>
    </div>
  );
}

function Library({
  purpose,
  texts,
  current,
  used,
  onUse,
  onSendTab,
  onDeleted,
  onCancel,
}: {
  purpose: ImagePurpose;
  texts: Texts;
  current: string | null;
  used: readonly string[];
  onUse: (image: TemplateImage) => void;
  onSendTab: () => void;
  onDeleted: () => void;
  onCancel: () => void;
}) {
  const id = useId();
  const images = useImages(purpose);
  const remove = useDeleteImage();
  const search = useRef<HTMLInputElement>(null);
  const [typed, setTyped] = useState("");
  const [picked, setPicked] = useState<string | null>(current);
  const [removing, setRemoving] = useState<TemplateImage | null>(null);
  const [removeOpen, setRemoveOpen] = useState(false);
  const plain = (text: string) => text.toLocaleLowerCase("pt-BR").normalize("NFD").replace(/\p{Diacritic}/gu, "");
  const all = images.data ?? [];
  const shown = all.filter((image) => plain(image.name).includes(plain(typed.trim())));
  const chosen = shown.find((image) => image.id === picked);

  return (
    <div className="flex flex-col gap-4">
      {images.isPending ? (
        <div className="grid grid-cols-2 gap-3 sm:grid-cols-3" aria-busy="true">
          {Array.from({ length: 8 }, (_, index) => (
            <Skeleton key={index} className="h-36" />
          ))}
        </div>
      ) : images.isError ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-2">
            {texts.loadFailed}
            <Button type="button" variant="outline" size="sm" className="max-md:h-11" onClick={() => void images.refetch()}>
              {texts.retry}
            </Button>
          </AlertDescription>
        </Alert>
      ) : all.length === 0 ? (
        <EmptyState
          icon={ImageOff}
          headingLevel={3}
          title={texts.emptyTitle}
          description={texts.emptyText}
          action={
            <Button type="button" variant="outline" onClick={onSendTab}>
              {texts.sendTab}
            </Button>
          }
        />
      ) : (
        <>
          <Field>
            <FieldLabel htmlFor={`${id}-search`}>{texts.search}</FieldLabel>
            <Input ref={search} id={`${id}-search`} type="search" autoComplete="off" className="max-md:h-11" value={typed} onChange={(event) => setTyped(event.target.value)} />
          </Field>
          <p role="status" className="text-sm text-muted-foreground empty:sr-only">
            {shown.length === 0 ? texts.notFound : null}
          </p>
          <RadioGroup value={chosen?.id ?? ""} onValueChange={setPicked} aria-label={texts.libraryTab} className="max-h-[45dvh] grid-cols-2 overflow-y-auto p-1 sm:grid-cols-3">
            {shown.map((image) => (
              <div key={image.id} className="flex min-w-0 flex-col gap-1 rounded-md border p-2 has-data-checked:border-primary has-data-checked:ring-1 has-data-checked:ring-primary">
                <label htmlFor={`${id}-${image.id}`} className="flex min-w-0 flex-1 cursor-pointer flex-col gap-2 text-sm">
                  <Thumbnail image={image} />
                  <span className="flex min-w-0 items-start gap-2">
                    <RadioGroupItem id={`${id}-${image.id}`} value={image.id} aria-describedby={`${id}-${image.id}-about`} className="mt-0.5" />
                    <span title={image.name} className="line-clamp-2 min-w-0 break-words">
                      {image.name}
                    </span>
                  </span>
                </label>
                <div className="flex items-center justify-between gap-1">
                  <span id={`${id}-${image.id}-about`} className="text-xs text-muted-foreground tabular-nums">
                    {image.width_px} × {image.height_px} px · {formatDate(image.uploaded_at)}
                  </span>
                  <ActionsMenu
                    label={texts.moreActions(image.name)}
                    entries={[
                      {
                        kind: "destructive",
                        label: texts.remove,
                        disabledReason: used.includes(image.id) ? texts.inUse : null,
                        onSelect: () => {
                          setRemoving(image);
                          setRemoveOpen(true);
                        },
                      },
                    ]}
                  />
                </div>
              </div>
            ))}
          </RadioGroup>
        </>
      )}
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel}>
          {CANCEL_LABEL}
        </Button>
        <Button type="button" disabled={!chosen || chosen.id === current} onClick={() => chosen && onUse(chosen)}>
          {texts.use}
        </Button>
      </DialogFooter>
      <ConfirmDialog
        open={removeOpen}
        onOpenChange={setRemoveOpen}
        title={texts.removeTitle(removing?.name ?? "")}
        description={texts.deleteText}
        confirmLabel={texts.deleteConfirm}
        pendingLabel={texts.deleting}
        blockingCodes={{ image_in_use: null }}
        onCloseAutoFocus={(event) => {
          if (all.some((image) => image.id === removing?.id) || !search.current) return;
          event.preventDefault();
          search.current.focus();
        }}
        onConfirm={async () => {
          if (!removing) return;
          try {
            await remove.mutateAsync(removing.id);
          } catch (error) {
            if (isApiError(error) && error.status === 404) return;
            throw error;
          }
          onDeleted();
          notify.success(texts.removed);
        }}
      />
    </div>
  );
}

export function ImageLibraryDialog({
  open,
  purpose,
  tab: firstTab,
  current,
  used,
  onOpenChange,
  onChoose,
  onCloseAutoFocus,
}: {
  open: boolean;
  purpose: ImagePurpose;
  tab: LibraryTab;
  current: string | null;
  used: readonly string[];
  onOpenChange: (open: boolean) => void;
  onChoose: (image: TemplateImage) => void;
  onCloseAutoFocus: (event: Event) => void;
}) {
  const texts = LIBRARY_TEXTS[purpose];
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const [tab, setTab] = useState<LibraryTab>(firstTab);
  const [full, setFull] = useState<string | null>(null);
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setTab(firstTab);
      setFull(null);
    }
  }
  const cancel = () => onOpenChange(false);
  const sent = (image: TemplateImage) => {
    notify.success(texts.sent);
    onChoose(image);
  };
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent {...returnFocus} className="sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{current === null ? texts.title : texts.replaceTitle}</DialogTitle>
          <DialogDescription>{texts.description}</DialogDescription>
        </DialogHeader>
        <Tabs value={tab} onValueChange={(value) => setTab(value as LibraryTab)} className="min-w-0">
          <TabsList className="w-full max-md:h-auto">
            <TabsTrigger value="send" className="whitespace-normal max-md:min-h-11">
              {texts.sendTab}
            </TabsTrigger>
            <TabsTrigger value="library" className="whitespace-normal max-md:min-h-11">
              {texts.libraryTab}
            </TabsTrigger>
          </TabsList>
          <TabsContent value="send" forceMount className="pt-2 data-[state=inactive]:hidden">
            <SendForm purpose={purpose} texts={texts} replacing={current !== null} full={full} onFull={setFull} onSent={sent} onCancel={cancel} />
          </TabsContent>
          <TabsContent value="library" className="pt-2">
            <Library
              purpose={purpose}
              texts={texts}
              current={current}
              used={used}
              onUse={onChoose}
              onSendTab={() => setTab("send")}
              onDeleted={() => setFull(null)}
              onCancel={cancel}
            />
          </TabsContent>
        </Tabs>
      </DialogContent>
    </Dialog>
  );
}
