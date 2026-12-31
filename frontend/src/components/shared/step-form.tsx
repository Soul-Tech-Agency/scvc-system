"use client";

import { useQuery } from "@tanstack/react-query";
import { CircleAlert, Info, X } from "lucide-react";
import { parseAsInteger, useQueryState } from "nuqs";
import {
  Fragment,
  useEffect,
  useEffectEvent,
  useId,
  useRef,
  useState,
  type FormEvent,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import {
  FormProvider,
  useFormState,
  useWatch,
  type FieldErrors,
  type FieldValues,
  type Path,
  type UseFormReturn,
} from "react-hook-form";

import { CANCEL_LABEL, ConfirmDialog } from "@/components/shared/confirm-dialog";
import { RegisteringAsNewContext } from "@/components/shared/earlier-record-actions";
import { Form } from "@/components/shared/form";
import { DISCARD_CHANGES, FormActions } from "@/components/shared/form-actions";
import { OPTIONAL_MARK } from "@/components/shared/form-field";
import { useRenewPage } from "@/components/shared/fresh-page";
import { PendingButton } from "@/components/shared/pending-button";
import {
  BACK_TO_REVIEW_LABEL,
  STEP_NEXT_LABEL,
  StepActions,
} from "@/components/shared/step-actions";
import {
  StepProgress,
  stepPositionText,
  type StepProgressState,
} from "@/components/shared/step-progress";
import {
  REVIEW_DESCRIPTION,
  REVIEW_TITLE,
  StepReview,
} from "@/components/shared/step-review";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import { useActiveCompany } from "@/lib/account/active-company-context";
import { meQueryOptions } from "@/lib/account/queries";
import { isApiError } from "@/lib/api/api-error";
import { isEarlierRecordError } from "@/lib/api/register-key";
import { getActiveCompanyId } from "@/lib/active-company";
import { whenAddressSettles } from "@/lib/address-settled";
import {
  draftKey,
  draftSnapshot,
  mergeDraftValues,
  readDraft,
  removeDraft,
  sameEntryAs,
  subscribeDraftClears,
  writeDraft,
} from "@/lib/drafts";
import {
  FORM_ALERT_ERROR,
  applyApiError,
  type ApiErrorOptions,
  type ApiErrorTarget,
} from "@/lib/form-errors";
import { formatDateTimeText } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { isSessionGateClosed } from "@/lib/session-gate";
import { showAboveBar } from "@/lib/show-above-bar";
import { useMediaQuery } from "@/lib/use-media-query";
import { useRegisterOutcome } from "@/lib/use-register-outcome";
import { cn } from "@/lib/utils";

export const OPTIONAL_STEP_LINE = "Estes dados são opcionais. Continue se não tiver agora.";
export const COMPANY_CHANGED_MESSAGE = "Você mudou de companhia. O cadastro não foi salvo. Volte à companhia anterior e cadastre de novo.";
export const DRAFT_RESTORED_TITLE = "Recuperamos o que você digitou.";
export const RESTART_LABEL = "Começar de novo";
export const RESTART_DIALOG = {
  title: "Começar de novo?",
  description: "O que foi recuperado será perdido e o cadastro volta ao início.",
  cancel: "Continuar editando",
  confirm: RESTART_LABEL,
};
export const DRAFT_SAVE_DELAY_MS = 1_000;

type OpenForm = {
  page: () => void;
  key: () => string | null;
  typed: () => unknown;
  changedByHand: ReadonlySet<string>;
  empty: () => void;
};

const openForms = new Set<OpenForm>();

export function draftSavedText(savedAt: string): string {
  return `Guardado em ${formatDateTimeText(savedAt)}.`;
}

export function draftOmittedText(labels: readonly string[]): string {
  return `Por segurança, não guardamos: ${[...new Set(labels)].join(", ")}. Preencha de novo.`;
}

export const DRAFT_OMITTED_FILES = "Por segurança, não guardamos os arquivos. Escolha de novo.";

export function stepFixText(count: number): string {
  return count === 1 ? "Corrija 1 campo para continuar." : `Corrija ${count} campos para continuar.`;
}

export function stepBackText(index: number, name: string, count: number): string {
  const fields = count === 1 ? "o campo marcado" : "os campos marcados";
  return `Voltamos para a etapa ${index + 1}, ${name}: corrija ${fields}.`;
}

export function stepCountText(total: number): string {
  return total === 1 ? "Agora é uma etapa só." : `Agora são ${total} etapas.`;
}

export type SensitiveField<TFieldValues extends FieldValues> = {
  name: Path<TFieldValues>;
  label: string;
  file?: boolean;
};

export type StepRenderContext = {
  goToStep: (stepId: string, options?: { focus?: string }) => void;
  omitted: readonly string[];
};

export type StepDefinition<TFieldValues extends FieldValues> = {
  id: string;
  title: string;
  description?: string;
  optional?: boolean;
  fields: readonly Path<TFieldValues>[];
  sensitive?: readonly SensitiveField<TFieldValues>[];
  appliesWhen?: (values: TFieldValues) => boolean;
  render: (context: StepRenderContext) => ReactNode;
  review?: (values: TFieldValues) => ReactNode;
};

export type StepFormReview<TFieldValues extends FieldValues> = {
  before?: (values: TFieldValues) => ReactNode;
  consequence?: (values: TFieldValues) => ReactNode;
};

export type StepFormAnother = {
  label: string;
  pendingLabel?: string;
  announcement: string | (() => string);
};

export type StepFormRestart = {
  announcement: string | (() => string);
};

export type StepSubmitContext = { another: boolean };

export type StepFormProps<
  TFieldValues extends FieldValues,
  TContext,
  TTransformed extends FieldValues,
> = {
  form: UseFormReturn<TFieldValues, TContext, TTransformed>;
  steps: readonly StepDefinition<TFieldValues>[];
  mode?: "steps" | "page";
  formId: string;
  draftVersion: number;
  submitLabel: string;
  pendingLabel: string;
  onSubmit: (values: TTransformed, context: StepSubmitContext) => unknown;
  onCancel: () => void;
  review?: StepFormReview<TFieldValues>;
  apiErrors?: ApiErrorOptions<TFieldValues>;
  another?: StepFormAnother;
  restartOnSave?: StepFormRestart;
  hasPreset?: boolean;
  filledByForm?: readonly Path<TFieldValues>[];
  submitDisabled?: boolean;
  submitDescribedBy?: string;
  errorSummary?: boolean;
  className?: string;
};

type Page<TFieldValues extends FieldValues> =
  | { kind: "step"; id: string; name: string; step: StepDefinition<TFieldValues> }
  | { kind: "review"; id: string; name: string };

type AfterRender = {
  focus: "step" | "invalid" | "alert" | "restore" | "field";
  scroll: boolean;
  element?: HTMLElement | null;
  field?: string;
};

type RestoredNotice = { savedAt: string; labels: string[]; files: boolean };

type SaveResult<TFieldValues extends FieldValues> = {
  outcome: "saved" | "invalid" | "failed";
  target: ApiErrorTarget<TFieldValues>;
};

const REVIEW_ID = "conferir";

const FORM_CONTROL =
  'input:not([disabled]):not([type="hidden"]), textarea:not([disabled]), select:not([disabled]), [role="checkbox"]:not([disabled]), [role="radio"]:not([disabled]), [role="combobox"]:not([disabled])';

function stepName<TFieldValues extends FieldValues>(step: StepDefinition<TFieldValues>): string {
  return step.optional ? `${step.title} ${OPTIONAL_MARK}` : step.title;
}

function pagesOf<TFieldValues extends FieldValues>(
  steps: readonly StepDefinition<TFieldValues>[],
  values: TFieldValues,
  withReview: boolean,
): Page<TFieldValues>[] {
  const pages: Page<TFieldValues>[] = steps
    .filter((step) => !step.appliesWhen || step.appliesWhen(values))
    .map((step) => ({ kind: "step", id: step.id, name: stepName(step), step }));
  return withReview ? [...pages, { kind: "review", id: REVIEW_ID, name: REVIEW_TITLE }] : pages;
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), max);
}

function holds(field: string, path: string): boolean {
  return path === field || path.startsWith(`${field}.`) || field.startsWith(`${path}.`);
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function countErrors(node: unknown): number {
  if (!isRecord(node)) return 0;
  if (typeof node.type === "string" || typeof node.message === "string") return 1;
  return Object.values(node).reduce<number>((sum, child) => sum + countErrors(child), 0);
}

const RADIO = '[role="radio"], input[type="radio"]';

function submitOnRadioEnter(event: KeyboardEvent<HTMLFormElement>): void {
  if (event.key !== "Enter" || event.nativeEvent.isComposing) return;
  if (!(event.target instanceof HTMLElement) || !event.target.matches(RADIO)) return;
  event.preventDefault();
  event.currentTarget.requestSubmit();
}

function restoreFocus(root: HTMLElement, element: HTMLElement | null | undefined): void {
  const active = document.activeElement;
  if (active && active !== document.body && active.isConnected) return;
  const target =
    element?.isConnected && !element.matches(":disabled")
      ? element
      : root.querySelector<HTMLElement>('button[type="submit"]:not([disabled])');
  target?.focus();
}

function errorAt(errors: FieldErrors, path: string): unknown {
  let current: unknown = errors;
  for (const key of path.split(".")) {
    if (!isRecord(current)) return undefined;
    current = current[key];
  }
  return current;
}

export function StepForm<
  TFieldValues extends FieldValues,
  TContext,
  TTransformed extends FieldValues,
>(props: StepFormProps<TFieldValues, TContext, TTransformed>) {
  if (props.mode === "page") return <StepFormPage {...props} />;
  return <StepFormSteps {...props} />;
}

function StepFormPage<
  TFieldValues extends FieldValues,
  TContext,
  TTransformed extends FieldValues,
>({
  form,
  steps,
  submitLabel,
  pendingLabel,
  onSubmit,
  onCancel,
  apiErrors,
  submitDisabled,
  submitDescribedBy,
  errorSummary = false,
  className,
}: StepFormProps<TFieldValues, TContext, TTransformed>) {
  const id = useId();
  useWatch({ control: form.control });
  const pages = pagesOf(steps, form.getValues(), false);
  const goToStep: StepRenderContext["goToStep"] = (stepId, options = {}) => {
    if (!options.focus) return;
    const section = document.getElementById(`${id}-${stepId}`)?.closest("section");
    section?.querySelector<HTMLElement>(`[name="${CSS.escape(options.focus)}"]`)?.focus();
  };

  return (
    <Form
      form={form}
      onSubmit={(values) => onSubmit(values, { another: false })}
      apiErrors={apiErrors}
      errorSummary={errorSummary}
      className={className}
      onKeyDown={submitOnRadioEnter}
    >
      {pages.map((page, index) =>
        page.kind === "step" ? (
          <Fragment key={page.id}>
            {index > 0 ? <Separator /> : null}
            <section aria-labelledby={`${id}-${page.id}`} className="flex flex-col gap-4">
              <div className="flex flex-col gap-1">
                <h2 id={`${id}-${page.id}`} className="text-lg font-semibold">
                  {page.name}
                </h2>
                {page.step.description ? (
                  <p className="text-sm text-muted-foreground">{page.step.description}</p>
                ) : null}
              </div>
              {page.step.render({ goToStep, omitted: [] })}
            </section>
          </Fragment>
        ) : null,
      )}
      <FormActions
        submitLabel={submitLabel}
        pendingLabel={pendingLabel}
        onCancel={onCancel}
        submitDisabled={submitDisabled}
        submitDescribedBy={submitDescribedBy}
      />
    </Form>
  );
}

function StepFormSteps<
  TFieldValues extends FieldValues,
  TContext,
  TTransformed extends FieldValues,
>({
  form,
  steps,
  formId,
  draftVersion,
  submitLabel,
  pendingLabel,
  onSubmit,
  onCancel,
  review,
  apiErrors,
  another,
  restartOnSave,
  hasPreset = false,
  filledByForm = [],
  submitDisabled,
  submitDescribedBy,
  className,
}: StepFormProps<TFieldValues, TContext, TTransformed>) {
  const id = useId();
  const formRef = useRef<HTMLFormElement>(null);
  const sectionRef = useRef<HTMLElement>(null);
  const headerRef = useRef<HTMLDivElement>(null);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const busy = useRef(false);
  const closed = useRef(false);
  const finished = useRef(false);
  const renewPage = useRenewPage();
  const written = useRef(false);
  const lastChange = useRef(0);
  const restoring = useRef(false);
  const [changedByHand] = useState(() => new Set<string>());
  const coarse = useMediaQuery("(pointer: coarse)");
  const me = useQuery({ ...meQueryOptions(), enabled: false });
  const companyId = useActiveCompany()?.company.id ?? null;
  const userId = me.data?.id ?? null;
  const currentKey = userId && companyId ? draftKey(userId, companyId, formId) : null;

  const [etapa, setEtapa] = useQueryState(
    "etapa",
    parseAsInteger.withOptions({ history: "push", scroll: false }),
  );
  const [ready, setReady] = useState(false);
  const [current, setCurrent] = useState(0);
  const [opening, setOpening] = useState(0);
  const [furthest, setFurthest] = useState(0);
  const [seenEtapa, setSeenEtapa] = useState(etapa);
  const [visited, setVisited] = useState<ReadonlySet<string>>(() => new Set());
  const [editing, setEditing] = useState<string | null>(null);
  const [notice, setNotice] = useState<RestoredNotice | null>(null);
  const [leftOut, setLeftOut] = useState<readonly string[]>([]);
  const [status, setStatus] = useState("");
  const [after, setAfter] = useState<AfterRender | null>(null);
  const [confirming, setConfirming] = useState<"discard" | "restart" | null>(null);
  const [saving, setSaving] = useState<"main" | "another" | null>(null);
  const { hasLeft, refusedAfterLeaving } = useRegisterOutcome();
  const [saved, setSaved] = useState(false);
  const askedForAnother = useRef(false);
  const asNew = useRef(false);
  const [key, setKey] = useState<string | null>(null);
  const [incomplete, setIncomplete] = useState<ReadonlySet<string>>(() => new Set());

  const watched = useWatch({ control: form.control });
  const { isDirty, isSubmitting, errors } = useFormState({ control: form.control });
  const values = form.getValues();
  const pages = pagesOf(steps, values, Boolean(review));
  const total = pages.length;
  const [seenTotal, setSeenTotal] = useState(total);
  const index = clamp(current, 0, total - 1);
  const page = pages[index];

  const announce = (text: string) =>
    setStatus((previous) => (previous === text ? `${text}\u00a0` : text));

  if (ready && total !== seenTotal) {
    setSeenTotal(total);
    announce(stepCountText(total));
  }

  if (ready && etapa !== seenEtapa) {
    setSeenEtapa(etapa);
    const target = clamp(etapa === null ? opening : etapa - 1, 0, Math.min(furthest, total - 1));
    if (target !== index) {
      setCurrent(target);
      setNotice(null);
      if (editing !== pages[target]?.id) setEditing(null);
      announce(`${stepPositionText(target, total)}: ${pages[target]?.name ?? ""}`);
      setAfter({ focus: "step", scroll: true });
    }
  }

  const allSensitive = steps.flatMap((step) => step.sensitive ?? []);

  const writeNow = useEffectEvent(() => {
    if (!key || closed.current || !ready) return;
    const snapshot = draftSnapshot(
      form.getValues(),
      allSensitive.map((field) => field.name),
    );
    writeDraft(key, {
      version: draftVersion,
      savedAt: new Date(lastChange.current).toISOString(),
      step: page?.id ?? "",
      furthest: pages[clamp(furthest, 0, total - 1)]?.id ?? "",
      values: snapshot.values,
      omitted: snapshot.omitted,
    });
    written.current = true;
  });

  const flush = useEffectEvent((leaving = false) => {
    if (!key || closed.current || !ready || !isDirty) return;
    if (isSubmitting && !leaving && !isSessionGateClosed()) return;
    writeNow();
  });

  const firstIncomplete = async (list: Page<TFieldValues>[]): Promise<number> => {
    let found = list.length - 1;
    for (const [position, item] of list.entries()) {
      if (item.kind !== "step" || item.step.fields.length === 0) continue;
      if (!(await form.trigger(item.step.fields))) {
        found = position;
        break;
      }
    }
    form.clearErrors();
    return Math.max(found, 0);
  };

  const initialize = useEffectEvent(async () => {
    const draft = currentKey && !hasPreset ? readDraft(currentKey, draftVersion) : null;
    if (draft) {
      const restored = mergeDraftValues(form.formState.defaultValues ?? {}, draft.values);
      restoring.current = true;
      changedByHand.clear();
      lastChange.current = Date.parse(draft.savedAt);
      form.reset(restored as TFieldValues, { keepDefaultValues: true });
    }
    const list = pagesOf(steps, form.getValues(), Boolean(review));
    let openAt: number;
    let reached: number;
    const unchecked: string[] = [];
    if (draft) {
      const at = list.findIndex((item) => item.id === draft.step);
      const far = list.findIndex((item) => item.id === draft.furthest);
      openAt = Math.max(at, 0);
      reached = Math.max(openAt, far);
      written.current = true;
      for (const item of list.slice(0, openAt)) {
        if (item.kind !== "step" || item.step.fields.length === 0) continue;
        if (!(await form.trigger(item.step.fields))) unchecked.push(item.id);
      }
      form.clearErrors();
    } else {
      openAt = await firstIncomplete(list);
      reached = openAt;
    }
    const start = etapa === null ? openAt : clamp(etapa - 1, 0, reached);
    setKey(currentKey);
    setIncomplete(new Set(unchecked));
    setOpening(openAt);
    setFurthest(reached);
    setCurrent(start);
    setSeenEtapa(etapa);
    setSeenTotal(list.length);
    setVisited(new Set(list.slice(0, start).map((item) => item.id)));
    if (draft) {
      const omitted = allSensitive.filter((field) => draft.omitted.includes(field.name));
      setLeftOut(omitted.map((field) => field.name));
      setNotice({
        savedAt: draft.savedAt,
        labels: omitted.filter((field) => !field.file).map((field) => field.label),
        files: omitted.some((field) => field.file),
      });
      announce(
        `${DRAFT_RESTORED_TITLE} ${stepPositionText(start, list.length)}: ${list[start]?.name ?? ""}.`,
      );
    }
    setAfter({ focus: "step", scroll: false });
    setReady(true);
  });

  useEffect(() => {
    const timer = window.setTimeout(() => void initialize(), 0);
    return () => window.clearTimeout(timer);
  }, []);

  useEffect(() => {
    if (restoring.current) {
      restoring.current = false;
      return;
    }
    lastChange.current = Date.now();
  }, [watched]);

  const onDraftsCleared = useEffectEvent((matches: (stored: string) => boolean) => {
    if (!key || !matches(key)) return;
    closed.current = true;
    written.current = false;
  });

  useEffect(() => subscribeDraftClears((matches) => onDraftsCleared(matches)), []);

  useEffect(
    () =>
      form.subscribe({
        formState: { values: true },
        callback: ({ name, type }) => {
          if (!name || type !== "change") return;
          changedByHand.add(name);
          const field = name as Path<TFieldValues>;
          const state = form.getFieldState(field);
          if (state.error && !state.isTouched) void form.trigger(field);
        },
      }),
    [form, changedByHand],
  );

  useEffect(() => {
    if (!key || !ready || closed.current || isSubmitting) return;
    if (!isDirty) {
      if (written.current) {
        removeDraft(key);
        written.current = false;
      }
      return;
    }
    const timer = window.setTimeout(() => writeNow(), DRAFT_SAVE_DELAY_MS);
    return () => window.clearTimeout(timer);
  }, [key, ready, isDirty, isSubmitting, watched, index]);

  useEffect(() => {
    const onVisibility = () => {
      if (document.visibilityState === "hidden") flush();
    };
    const onPageHide = () => flush();
    document.addEventListener("visibilitychange", onVisibility);
    window.addEventListener("pagehide", onPageHide);
    return () => {
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("pagehide", onPageHide);
      flush(true);
    };
  }, []);

  const openKey = useEffectEvent(() => key);
  const typed = useEffectEvent(() => (isDirty ? form.getValues() : null));
  const empty = useEffectEvent(() => {
    closed.current = true;
    renewPage();
  });

  useEffect(() => {
    const open: OpenForm = {
      page: renewPage,
      key: () => openKey(),
      typed: () => typed(),
      changedByHand,
      empty: () => empty(),
    };
    openForms.add(open);
    return () => {
      openForms.delete(open);
    };
  }, [renewPage, changedByHand]);

  useEffect(
    () => () => {
      if (finished.current) renewPage();
    },
    [renewPage],
  );

  const shouldWarn = isDirty && !saved;
  useEffect(() => {
    if (!shouldWarn) return;
    const warn = (event: BeforeUnloadEvent) => {
      event.preventDefault();
    };
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, [shouldWarn]);

  const enterHint = index === total - 1 && editing !== page?.id ? "done" : "next";
  useEffect(() => {
    sectionRef.current?.querySelectorAll<HTMLInputElement>("input").forEach((input) => {
      input.setAttribute("enterkeyhint", input.dataset.enterHint ?? enterHint);
    });
  });

  const runAfter = useEffectEvent((request: AfterRender) => {
    const section = sectionRef.current;
    if (request.scroll) headerRef.current?.scrollIntoView?.({ block: "start" });
    if (request.focus === "restore") {
      const alert = section?.querySelector<HTMLElement>("[data-form-alert]");
      const invalid = section?.querySelector<HTMLElement>(`[aria-invalid="true"]:is(${FORM_CONTROL})`);
      const target = alert ?? invalid;
      if (target) {
        target.focus();
        return;
      }
      if (formRef.current) restoreFocus(formRef.current, request.element);
      return;
    }
    if (!section) return;
    if (request.focus === "alert") {
      section.querySelector<HTMLElement>("[data-form-alert]")?.focus();
      return;
    }
    if (request.focus === "field" && request.field) {
      const field = section.querySelector<HTMLElement>(`[name="${CSS.escape(request.field)}"]`);
      if (field) {
        field.focus();
        return;
      }
    }
    if (request.focus === "invalid") {
      const invalid = section.querySelector<HTMLElement>('[aria-invalid="true"], [data-invalid="true"]');
      const target = invalid?.matches(FORM_CONTROL)
        ? invalid
        : (invalid?.querySelector<HTMLElement>(FORM_CONTROL) ?? invalid);
      if (target) {
        target.focus();
        return;
      }
    }
    const first = coarse ? null : section.querySelector<HTMLElement>(FORM_CONTROL);
    (first ?? headingRef.current)?.focus();
  });

  useEffect(() => {
    if (after) runAfter(after);
  }, [after]);

  const goTo = (
    target: number,
    list: Page<TFieldValues>[] = pages,
    options: { status?: string; focus?: AfterRender["focus"]; field?: string; editing?: string | null } = {},
  ) => {
    if (hasLeft()) return;
    const next = clamp(target, 0, list.length - 1);
    setCurrent(next);
    void setEtapa(next + 1);
    setSeenTotal(list.length);
    setFurthest((value) => Math.max(value, next));
    setEditing(options.editing ?? null);
    if (next !== index) setNotice(null);
    form.clearErrors("root");
    announce(options.status ?? `${stepPositionText(next, list.length)}: ${list[next]?.name ?? ""}`);
    setAfter({ focus: options.focus ?? "step", scroll: true, field: options.field });
  };

  const goToStep = (stepId: string, options: { focus?: string } = {}) => {
    const position = pages.findIndex((item) => item.id === stepId);
    if (position < 0) return;
    goTo(position, pages, options.focus ? { focus: "field", field: options.focus } : {});
  };

  const markVisited = (ids: readonly string[]) =>
    setVisited((previous) => new Set([...previous, ...ids]));

  const errorCount = (fields: readonly Path<TFieldValues>[]) =>
    fields.reduce((sum, field) => sum + countErrors(form.getFieldState(field).error), 0);

  const firstWithErrors = (list: Page<TFieldValues>[]): number => {
    const found = list.findIndex(
      (item) => item.kind === "step" && errorCount(item.step.fields) > 0,
    );
    return found;
  };

  const backTo = (target: number, list: Page<TFieldValues>[]) => {
    const item = list[target];
    const count = item?.kind === "step" ? Math.max(errorCount(item.step.fields), 1) : 1;
    goTo(target, list, {
      status: stepBackText(target, item?.name ?? "", count),
      focus: "invalid",
    });
  };

  const advance = async () => {
    if (!page || page.kind !== "step") return;
    busy.current = true;
    const fields = page.step.fields;
    const valid = fields.length === 0 || (await form.trigger(fields));
    busy.current = false;
    markVisited([page.id]);
    if (!valid) {
      announce(stepFixText(Math.max(errorCount(fields), 1)));
      setAfter({ focus: "invalid", scroll: false });
      return;
    }
    setIncomplete((previous) => new Set([...previous].filter((stepId) => stepId !== page.id)));
    const list = pagesOf(steps, form.getValues(), Boolean(review));
    const here = list.findIndex((item) => item.id === page.id);
    const target = editing === page.id ? list.length - 1 : here + 1;
    if (list[target]?.kind === "review") {
      busy.current = true;
      let invalidAt = -1;
      for (const [position, item] of list.entries()) {
        if (item.kind !== "step" || item.step.fields.length === 0) continue;
        if (!(await form.trigger(item.step.fields)) && invalidAt < 0) invalidAt = position;
      }
      busy.current = false;
      markVisited(list.map((item) => item.id));
      if (invalidAt < 0) setIncomplete(new Set());
      if (invalidAt >= 0) {
        backTo(invalidAt, list);
        return;
      }
    }
    goTo(target, list);
  };

  const emptyAfterLeaving = (isWhatWasSent: ReturnType<typeof sameEntryAs>) => {
    closed.current = true;
    const reopened = [...openForms].find(
      (open) => open.page === renewPage || (key !== null && open.key() === key),
    );
    const reopenedKey = reopened?.key() ?? key;
    const typedHere = reopenedKey === key ? reopened?.typed() : null;
    const held = typedHere ?? (key ? readDraft(key, draftVersion)?.values : null);
    if (held && !isWhatWasSent(held, reopened?.changedByHand)) return;
    if (key) removeDraft(key);
    if (reopenedKey !== key) return;
    reopened?.empty();
    renewPage();
  };

  const save = async (withAnother: boolean) => {
    const active = document.activeElement;
    const element = active instanceof HTMLElement ? active : null;
    busy.current = true;
    setSaving(withAnother ? "another" : "main");
    const result: SaveResult<TFieldValues> = { outcome: "failed", target: "none" };
    let isWhatWasSent: ReturnType<typeof sameEntryAs> = () => true;
    await form
      .handleSubmit(
        async (submitted) => {
          const companyAtClick = getActiveCompanyId();
          await new Promise<void>(whenAddressSettles);
          const company = getActiveCompanyId();
          if (company !== companyAtClick) {
            if (company) notify.error(COMPANY_CHANGED_MESSAGE);
            return;
          }
          isWhatWasSent = sameEntryAs(
            form.formState.defaultValues ?? {},
            form.getValues(),
            { sensitive: allSensitive.map((field) => field.name), filledByForm },
          );
          try {
            await onSubmit(submitted, { another: withAnother });
            result.outcome = "saved";
          } catch (error) {
            if (isApiError(error) && isEarlierRecordError(error.code)) askedForAnother.current = withAnother;
            if (!hasLeft()) result.target = applyApiError(form, error, apiErrors);
            else if (getActiveCompanyId() === company) refusedAfterLeaving(error);
            throw error;
          }
        },
        () => {
          result.outcome = "invalid";
        },
      )()
      .catch(() => undefined);
    const { outcome, target } = result;
    busy.current = false;
    setSaving(null);
    const list = pagesOf(steps, form.getValues(), Boolean(review));
    if (outcome === "saved") {
      if (hasLeft()) {
        emptyAfterLeaving(isWhatWasSent);
        return;
      }
      if (key) removeDraft(key);
      written.current = false;
      const again = withAnother ? (another ?? null) : (restartOnSave ?? null);
      if (!again) {
        closed.current = true;
        finished.current = true;
        setSaved(true);
        return;
      }
      setVisited(new Set());
      setIncomplete(new Set());
      setLeftOut([]);
      setFurthest(0);
      const openAt = await firstIncomplete(list);
      setFurthest(openAt);
      setOpening(openAt);
      goTo(openAt, list, {
        status: `${typeof again.announcement === "function" ? again.announcement() : again.announcement} ${stepPositionText(openAt, list.length)}.`,
      });
      return;
    }
    if (outcome === "invalid") {
      const first = firstWithErrors(list);
      markVisited(list.map((item) => item.id));
      if (first < 0) return;
      if (first === index) {
        const item = list[first];
        announce(stepFixText(item?.kind === "step" ? Math.max(errorCount(item.step.fields), 1) : 1));
        setAfter({ focus: "invalid", scroll: false });
        return;
      }
      backTo(first, list);
      return;
    }
    if (target === "alert") {
      setAfter({ focus: "alert", scroll: false });
      return;
    }
    if (target === "toast" || target === "none") {
      setAfter({ focus: "restore", scroll: false, element });
      return;
    }
    const path: string = target;
    const holder = list.findIndex(
      (item) => item.kind === "step" && item.step.fields.some((field) => holds(field, path)),
    );
    if (holder < 0) {
      const message = form.getFieldState(target).error?.message;
      form.clearErrors(target);
      form.setError(FORM_ALERT_ERROR, { type: "api", message });
      setAfter({ focus: "alert", scroll: false });
      return;
    }
    markVisited([list[holder]?.id ?? ""]);
    if (holder === index) {
      setAfter({ focus: "invalid", scroll: false });
      return;
    }
    backTo(holder, list);
  };

  const markAsNew = () => {
    asNew.current = true;
  };

  const handleSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const withAnother = Boolean(another) && asNew.current && askedForAnother.current;
    asNew.current = false;
    if (busy.current || !page || submitDisabled) return;
    const savingPage = index === total - 1 && editing !== page.id;
    void (savingPage ? save(withAnother) : advance());
  };

  const discard = () => {
    if (key) removeDraft(key);
    written.current = false;
    closed.current = true;
    onCancel();
  };

  const cancel = () => {
    if (isDirty) {
      setConfirming("discard");
      return;
    }
    discard();
  };

  const restart = async () => {
    if (key) removeDraft(key);
    written.current = false;
    setNotice(null);
    form.reset();
    setVisited(new Set());
    setIncomplete(new Set());
    setLeftOut([]);
    setFurthest(0);
    const list = pagesOf(steps, form.getValues(), Boolean(review));
    const openAt = await firstIncomplete(list);
    setOpening(openAt);
    setFurthest(openAt);
    goTo(openAt, list);
  };

  const live = (
    <p role="status" aria-live="polite" className="sr-only">
      {status}
    </p>
  );

  if (!ready || !page) {
    return (
      <>
        <div aria-busy="true" className={cn("min-h-40", className)} />
        {live}
      </>
    );
  }

  const states: StepProgressState[] = pages.map((item, position) => {
    if (position === index) return "current";
    const hasErrors =
      item.kind === "step" &&
      visited.has(item.id) &&
      item.step.fields.some((field) => countErrors(errorAt(errors, field)) > 0);
    if (hasErrors) return "error";
    if (incomplete.has(item.id)) return "todo";
    return position < Math.max(furthest, index) ? "done" : "todo";
  });

  const isEditing = editing === page.id;
  const savingPage = index === total - 1 && !isEditing;
  const primaryLabel = isEditing ? BACK_TO_REVIEW_LABEL : savingPage ? submitLabel : STEP_NEXT_LABEL;
  const headingId = `${id}-heading`;
  const description =
    page.kind === "review"
      ? REVIEW_DESCRIPTION
      : (page.step.description ?? (page.step.optional ? OPTIONAL_STEP_LINE : null));
  const apiAlert = errors.root?.api?.message;
  const showAnother = Boolean(another) && savingPage;

  const anotherButton = (variant: "secondary" | "outline", extra?: string) =>
    another ? (
      <PendingButton
        type="button"
        variant={variant}
        pending={saving === "another"}
        pendingLabel={another.pendingLabel ?? pendingLabel}
        disabled={submitDisabled}
        aria-describedby={submitDescribedBy}
        className={extra}
        onClick={() => {
          if (!busy.current && !submitDisabled) void save(true);
        }}
      >
        {another.label}
      </PendingButton>
    ) : null;

  return (
    <>
      <RegisteringAsNewContext value={markAsNew}>
      <FormProvider {...form}>
        <form
        ref={formRef}
        noValidate
        onSubmit={handleSubmit}
        onFocus={showAboveBar}
        onKeyDown={submitOnRadioEnter}
        className={className}
      >
          <fieldset
            disabled={isSubmitting}
            className="flex min-w-0 flex-col gap-6 [&_*]:scroll-mt-header max-md:[&_*]:scroll-mb-24"
          >
            {notice ? (
              <Alert variant="info" role="status">
                <Info aria-hidden="true" />
                <AlertTitle>{DRAFT_RESTORED_TITLE}</AlertTitle>
                <AlertDescription className="flex flex-col items-start gap-2">
                  <p>{draftSavedText(notice.savedAt)}</p>
                  {notice.labels.length > 0 ? <p>{draftOmittedText(notice.labels)}</p> : null}
                  {notice.files ? <p>{DRAFT_OMITTED_FILES}</p> : null}
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    className="max-md:h-11"
                    onClick={() => setConfirming("restart")}
                  >
                    {RESTART_LABEL}
                  </Button>
                </AlertDescription>
              </Alert>
            ) : null}
            <div ref={headerRef}>
              <StepProgress
                items={pages.map((item, position) => ({
                  id: item.id,
                  name: item.name,
                  state: states[position] ?? "todo",
                }))}
                current={index}
                onSelect={(target) => goTo(target)}
                action={
                  <Button type="button" variant="ghost" onClick={cancel}>
                    <X aria-hidden="true" data-icon="inline-start" />
                    {CANCEL_LABEL}
                  </Button>
                }
              />
            </div>
            <section
              ref={sectionRef}
              aria-labelledby={headingId}
              className="flex flex-col gap-4"
            >
              <div className="flex flex-col gap-1">
                <h2 ref={headingRef} id={headingId} tabIndex={-1} className="text-lg font-semibold outline-none">
                  {page.name}
                </h2>
                {description ? <p className="text-sm text-muted-foreground">{description}</p> : null}
              </div>
              {apiAlert ? (
                <Alert variant="destructive" role="alert" tabIndex={-1} data-form-alert="">
                  <CircleAlert aria-hidden="true" />
                  <AlertDescription>{apiAlert}</AlertDescription>
                </Alert>
              ) : null}
              {page.kind === "step" ? (
                page.step.render({ goToStep, omitted: leftOut })
              ) : (
                <>
                  {review?.before?.(values)}
                  <StepReview
                    groups={pages.flatMap((item, position) =>
                      item.kind === "step" && item.step.review
                        ? [
                            {
                              id: item.id,
                              name: item.name,
                              content: item.step.review(values),
                              onEdit: () => goTo(position, pages, { editing: item.id }),
                            },
                          ]
                        : [],
                    )}
                    consequence={review?.consequence?.(values)}
                  />
                </>
              )}
              {showAnother ? anotherButton("outline", "w-full md:hidden") : null}
            </section>
            <StepActions
              submitLabel={primaryLabel}
              pendingLabel={pendingLabel}
              pending={saving === "main"}
              submitDisabled={submitDisabled}
              submitDescribedBy={submitDescribedBy}
              onBack={index > 0 && !isEditing ? () => goTo(index - 1) : undefined}
              secondary={showAnother ? anotherButton("secondary") : undefined}
            />
          </fieldset>
        </form>
        <ConfirmDialog
          open={confirming === "discard"}
          onOpenChange={(open) => setConfirming(open ? "discard" : null)}
          title={DISCARD_CHANGES.title}
          description={DISCARD_CHANGES.description}
          confirmLabel={DISCARD_CHANGES.confirm}
          cancelLabel={DISCARD_CHANGES.cancel}
          onConfirm={discard}
        />
        <ConfirmDialog
          open={confirming === "restart"}
          onOpenChange={(open) => setConfirming(open ? "restart" : null)}
          title={RESTART_DIALOG.title}
          description={RESTART_DIALOG.description}
          confirmLabel={RESTART_DIALOG.confirm}
          cancelLabel={RESTART_DIALOG.cancel}
          variant="default"
          onConfirm={() => void restart()}
        />
      </FormProvider>
      </RegisteringAsNewContext>
      {live}
    </>
  );
}
