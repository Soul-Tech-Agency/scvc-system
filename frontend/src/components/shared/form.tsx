"use client";

import { CircleAlert } from "lucide-react";
import {
  useEffect,
  useRef,
  useState,
  type FormEvent,
  type FormHTMLAttributes,
  type MouseEvent,
  type ReactNode,
} from "react";
import {
  FormProvider,
  useFormState,
  type FieldErrors,
  type FieldValues,
  type Path,
  type UseFormReturn,
} from "react-hook-form";

import { Alert, AlertDescription } from "@/components/ui/alert";
import {
  applyApiError,
  type ApiErrorOptions,
} from "@/lib/form-errors";
import { showAboveBar } from "@/lib/show-above-bar";
import { useKeepTyped } from "@/lib/use-keep-typed";
import { cn } from "@/lib/utils";

export const FORM_ERROR_SUMMARY = "Corrija os campos marcados para continuar.";

export type FormProps<
  TFieldValues extends FieldValues,
  TContext,
  TTransformed extends FieldValues,
> = Omit<FormHTMLAttributes<HTMLFormElement>, "onSubmit" | "children"> & {
  form: UseFormReturn<TFieldValues, TContext, TTransformed>;
  onSubmit: (values: TTransformed) => unknown;
  apiErrors?: ApiErrorOptions<TFieldValues>;
  errorSummary?: boolean;
  warnOnLeave?: boolean;
  children: ReactNode;
};

function hasFieldErrors(errors: FieldErrors): boolean {
  return Object.keys(errors).some((key) => key !== "root");
}

function isFieldPath<TFieldValues extends FieldValues>(
  target: string,
): target is Path<TFieldValues> {
  return target !== "alert" && target !== "toast" && target !== "none";
}

function FormMessages({
  errorSummary,
}: {
  errorSummary: boolean;
}) {
  const { errors, submitCount } = useFormState();
  const apiMessage = errors.root?.api?.message;
  const showSummary = errorSummary && submitCount > 0 && hasFieldErrors(errors);
  if (!apiMessage && !showSummary) return null;
  return (
    <div className="flex flex-col gap-3">
      {apiMessage ? (
        <Alert variant="destructive" role="alert" tabIndex={-1} data-form-alert="">
          <CircleAlert aria-hidden="true" />
          <AlertDescription>{apiMessage}</AlertDescription>
        </Alert>
      ) : null}
      {showSummary ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription>{FORM_ERROR_SUMMARY}</AlertDescription>
        </Alert>
      ) : null}
    </div>
  );
}

type AfterSubmit<TFieldValues extends FieldValues> =
  | { kind: "field"; path: Path<TFieldValues> }
  | { kind: "alert" }
  | { kind: "invalid" }
  | { kind: "restore"; element: HTMLElement | null };

const blobIds = new WeakMap<Blob, number>();
let lastBlobId = 0;

function blobId(blob: Blob): number {
  let id = blobIds.get(blob);
  if (id === undefined) {
    lastBlobId += 1;
    id = lastBlobId;
    blobIds.set(blob, id);
  }
  return id;
}

function snapshotOf(values: unknown): string {
  return JSON.stringify(values, (_key, value: unknown) =>
    value instanceof Blob ? { blob: blobId(value) } : value,
  );
}

const FORM_CONTROL =
  'input:not([disabled]):not([type="hidden"]), textarea:not([disabled]), select:not([disabled]), [role="checkbox"]:not([disabled]), [role="radio"]:not([disabled]), [role="combobox"]:not([disabled])';
const FOCUSABLE = `${FORM_CONTROL}, button:not([disabled]), a[href], [tabindex]:not([tabindex="-1"])`;

function focusFirstInvalid(root: HTMLElement): void {
  const invalid = root.querySelector<HTMLElement>('[aria-invalid="true"], [data-invalid="true"]');
  if (!invalid || invalid.contains(document.activeElement)) return;
  const target = invalid.matches(FOCUSABLE)
    ? invalid
    : (invalid.querySelector<HTMLElement>(FORM_CONTROL) ??
      invalid.querySelector<HTMLElement>(FOCUSABLE));
  target?.focus();
}

function restoreFocus(root: HTMLElement, element: HTMLElement | null): void {
  const active = document.activeElement;
  if (active && active !== document.body && active.isConnected) return;
  const target =
    element?.isConnected && !element.matches(":disabled")
      ? element
      : root.querySelector<HTMLElement>('button[type="submit"]:not([disabled])');
  target?.focus();
}

export function Form<
  TFieldValues extends FieldValues,
  TContext,
  TTransformed extends FieldValues,
>({
  form,
  onSubmit,
  apiErrors,
  errorSummary = false,
  warnOnLeave = true,
  className,
  children,
  ...props
}: FormProps<TFieldValues, TContext, TTransformed>) {
  const formElement = useRef<HTMLFormElement>(null);
  const running = useRef(false);
  const savedValues = useRef<string | null>(null);
  const afterSubmit = useRef<AfterSubmit<TFieldValues> | null>(null);
  const [settled, setSettled] = useState(0);
  useKeepTyped(formElement);
  const { isSubmitting, isDirty } = useFormState({ control: form.control });

  useEffect(() => {
    const next = afterSubmit.current;
    const root = formElement.current;
    if (!next || !root || isSubmitting) return;
    afterSubmit.current = null;
    switch (next.kind) {
      case "field":
        form.setFocus(next.path);
        break;
      case "alert":
        root.querySelector<HTMLElement>("[data-form-alert]")?.focus();
        break;
      case "invalid":
        focusFirstInvalid(root);
        break;
      case "restore":
        restoreFocus(root, next.element);
        break;
    }
  }, [settled, isSubmitting, form]);

  const shouldWarn = warnOnLeave && isDirty;
  useEffect(() => {
    if (!shouldWarn) return;
    const warn = (event: BeforeUnloadEvent) => {
      event.preventDefault();
    };
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, [shouldWarn]);

  const handleSubmit = async (event: FormEvent<HTMLFormElement>) => {
    const current = snapshotOf(form.getValues());
    if (running.current || savedValues.current === current) {
      event.preventDefault();
      return;
    }
    savedValues.current = null;
    running.current = true;
    const active = document.activeElement;
    let outcome: AfterSubmit<TFieldValues> = {
      kind: "restore",
      element: active instanceof HTMLElement ? active : null,
    };
    let saved = false;
    const submit = form.handleSubmit(
      async (values) => {
        try {
          await onSubmit(values);
          saved = true;
        } catch (error) {
          const target = applyApiError(form, error, apiErrors);
          if (isFieldPath<TFieldValues>(target)) outcome = { kind: "field", path: target };
          else if (target === "alert") outcome = { kind: "alert" };
          throw error;
        }
      },
      () => {
        outcome = { kind: "invalid" };
      },
    );
    await submit(event).catch(() => undefined);
    const afterSave = snapshotOf(form.getValues());
    savedValues.current = saved && afterSave === current ? afterSave : null;
    if (saved) {
      form.reset(form.getValues(), {
        keepIsSubmitted: true,
        keepIsSubmitSuccessful: true,
        keepSubmitCount: true,
      });
    }
    afterSubmit.current = outcome;
    setSettled((count) => count + 1);
    running.current = false;
  };

  const keepFocusWhileSubmitting = (event: MouseEvent<HTMLFormElement>) => {
    if (event.target instanceof Element && event.target.closest('button[type="submit"]')) {
      event.preventDefault();
    }
  };

  return (
    <FormProvider {...form}>
      <form
        ref={formElement}
        method="dialog"
        noValidate
        onSubmit={handleSubmit}
        onFocus={showAboveBar}
        onMouseDown={keepFocusWhileSubmitting}
        {...props}
      >
        <fieldset
          disabled={isSubmitting}
          className={cn(
            "flex min-w-0 flex-col gap-8 [&_*]:scroll-mt-header max-md:[&_*]:scroll-mb-24",
            className,
          )}
        >
          <FormMessages errorSummary={errorSummary} />
          {children}
        </fieldset>
      </form>
    </FormProvider>
  );
}
