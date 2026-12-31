"use client";

import { useId, useImperativeHandle, useRef, type ReactNode, type Ref } from "react";

import { FieldErrorMessage } from "@/components/shared/form-field";
import { ExtraPermissionField, NotConfiguredBadge } from "@/components/shared/extra-permission-field";
import { SHARED_ACCOUNT_USE_OWNER_ONLY } from "@/components/shared/shared-account-use-field";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Separator } from "@/components/ui/separator";
import { FieldDescription, FieldLegend, FieldSet } from "@/components/ui/field";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import {
  FISCAL_OWNER_GRANTED,
  NOT_CONFIGURED_HELP,
  PERMISSION_ACTIONS,
  RESOURCE_LABELS,
  ROWLESS_RESOURCES,
  actionLabel,
  extraPermission,
  impliedLockText,
  isOwnerGrantedPermission,
  lockedCodes,
  parsePermission,
  permissionCode,
  resourceHint,
  resourceLabel,
  type ExtraPermission,
  type ImpliedPermissions,
  type PermissionAction,
} from "@/lib/permissions";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

export const PERMISSIONS_LEGEND = "Permissões";
export const MARK_ALL_LABEL = "Marcar tudo";
export const CLEAR_ALL_LABEL = "Limpar";
export const MARK_ROW_LABEL = "Marcar linha";
export const MARK_COLUMN_LABEL = "Marcar coluna";
export const NOT_GRANTABLE_HELP = "Você só pode liberar permissões que você mesmo tem.";
export const FISCAL_OWNER_ONLY_HELP =
  "Só um dono pode dar Ver em Perfil fiscal e as mudanças em Regras fiscais, Perfis fiscais de cliente, Perfis fiscais dos parceiros, Dados fiscais dos produtos e Impostos retidos.";
export const MISSING_CELL_TEXT = "não existe";

const COLUMN_HEADERS: Record<PermissionAction, string> = {
  read: "Ver",
  create: "Criar",
  update: "Editar",
  delete: "Remover",
};

const KNOWN_ORDER = Object.keys(RESOURCE_LABELS);

type ResourceRow = {
  resource: string;
  label: string;
  hint: string | null;
  actions: ReadonlySet<PermissionAction>;
};

export function permissionRows(
  catalog: readonly string[],
  excludeResources: readonly string[] = [],
): ResourceRow[] {
  const byResource = new Map<string, Set<PermissionAction>>();
  for (const code of catalog) {
    const parsed = parsePermission(code);
    if (!parsed || isOwnerGrantedPermission(code) || excludeResources.includes(parsed.resource)) continue;
    if (ROWLESS_RESOURCES.has(parsed.resource)) continue;
    const actions = byResource.get(parsed.resource) ?? new Set<PermissionAction>();
    actions.add(parsed.action);
    byResource.set(parsed.resource, actions);
  }
  const resources = [...byResource.keys()];
  const known = KNOWN_ORDER.filter((resource) => byResource.has(resource));
  const unknown = resources.filter((resource) => !KNOWN_ORDER.includes(resource));
  return [...known, ...unknown].map((resource) => ({
    resource,
    label: resourceLabel(resource),
    hint: resourceHint(resource),
    actions: byResource.get(resource) ?? new Set(),
  }));
}

export type PermissionsFieldProps = {
  catalog: readonly string[];
  value: readonly string[];
  onChange: (value: string[]) => void;
  grantable?: readonly string[] | "all";
  notGrantableReasons?: Readonly<Partial<Record<string, string>>>;
  implied?: ImpliedPermissions;
  notConfigured?: readonly string[];
  excludeResources?: readonly string[];
  disabled?: boolean;
  error?: string;
  legend?: string;
  description?: ReactNode;
  footer?: ReactNode;
  ref?: Ref<PermissionsFieldHandle>;
};

export type PermissionsFieldHandle = { focus: () => void };

const FOCUSABLE_CHOICE = '[role="checkbox"]:not([disabled])';

export function PermissionsField({
  catalog,
  value,
  onChange,
  grantable = "all",
  notGrantableReasons = {},
  implied: impliedMap = {},
  notConfigured = [],
  excludeResources = [],
  disabled = false,
  error,
  legend = PERMISSIONS_LEGEND,
  description,
  footer,
  ref,
}: PermissionsFieldProps) {
  const id = useId();
  const container = useRef<HTMLFieldSetElement>(null);

  useImperativeHandle(
    ref,
    () => ({
      focus: () => {
        const target =
          container.current?.querySelector<HTMLElement>(FOCUSABLE_CHOICE) ??
          container.current?.querySelector<HTMLElement>("button:not([disabled])");
        target?.focus();
      },
    }),
    [],
  );
  const helpId = `${id}-help`;
  const titleId = `${id}-title`;
  const errorId = `${id}-error`;
  const descriptionId = `${id}-description`;
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const rows = permissionRows(catalog, excludeResources);
  const selected = new Set(value);
  const locks = lockedCodes(impliedMap, value);
  const shown = (code: string) => selected.has(code) || locks.has(code);
  const extras = catalog
    .map(extraPermission)
    .filter((extra): extra is ExtraPermission => extra !== null && !excludeResources.includes(extra.resource));

  const canGrant = (code: string) =>
    !disabled && (grantable === "all" || grantable.includes(code));
  const notGrantable =
    grantable === "all"
      ? []
      : rows
          .flatMap((row) => [...row.actions].map((action) => permissionCode(row.resource, action)))
          .filter((code) => !grantable.includes(code));
  const limits = [
    notGrantable.some((code) => !FISCAL_OWNER_GRANTED.includes(code) && !notGrantableReasons[code])
      ? NOT_GRANTABLE_HELP
      : null,
    notGrantable.some((code) => FISCAL_OWNER_GRANTED.includes(code)) ? FISCAL_OWNER_ONLY_HELP : null,
    ...notGrantable.map((code) => notGrantableReasons[code] ?? null),
  ].filter((text) => text !== null);

  const extraCodes = (resource?: string) =>
    extras
      .filter((extra) => resource === undefined || extra.resource === resource)
      .map((extra) => extra.code)
      .filter(canGrant);

  const enabledCodes = (filter: (row: ResourceRow, action: PermissionAction) => boolean) =>
    rows.flatMap((row) =>
      PERMISSION_ACTIONS.filter((action) => row.actions.has(action) && filter(row, action))
        .map((action) => permissionCode(row.resource, action))
        .filter(canGrant),
    );

  const rowNotConfigured = (row: ResourceRow) =>
    PERMISSION_ACTIONS.some(
      (action) => row.actions.has(action) && notConfigured.includes(permissionCode(row.resource, action)),
    );

  const commit = (next: Set<string>) => {
    const ordered = catalog.filter((code) => next.has(code));
    const extra = value.filter((code) => !catalog.includes(code) && next.has(code));
    onChange([...ordered, ...extra]);
  };

  const setCodes = (codes: readonly string[], checked: boolean) => {
    const next = new Set(selected);
    for (const code of codes) {
      if (checked) next.add(code);
      else next.delete(code);
    }
    if (checked) {
      const included = lockedCodes(impliedMap, [...next]);
      for (const code of codes) {
        if (included.has(code) && !selected.has(code)) next.delete(code);
      }
    }
    commit(next);
  };

  const toggleGroup = (codes: readonly string[]) => {
    setCodes(codes, !codes.every(shown));
  };

  const groupState = (codes: readonly string[]): boolean | "indeterminate" => {
    const checked = codes.filter(shown).length;
    if (checked === 0) return false;
    return checked === codes.length ? true : "indeterminate";
  };

  const hintId = (row: ResourceRow) =>
    row.hint || rowNotConfigured(row) ? `${id}-${row.resource}-hint` : undefined;

  const hintLine = (row: ResourceRow) =>
    row.hint || rowNotConfigured(row) ? (
      <FieldDescription id={hintId(row)} className="text-sm font-normal text-muted-foreground">
        {row.hint}
        {rowNotConfigured(row) ? (
          <span className={cn(row.hint && "mt-1 block")}>{NOT_CONFIGURED_HELP}</span>
        ) : null}
      </FieldDescription>
    ) : null;

  const rowLabel = (row: ResourceRow) =>
    rowNotConfigured(row) ? (
      <span className="flex flex-wrap items-center gap-2">
        {row.label}
        <NotConfiguredBadge />
      </span>
    ) : (
      row.label
    );

  const cell = (row: ResourceRow, action: PermissionAction): ReactNode => {
    const code = permissionCode(row.resource, action);
    const name = `${actionLabel(row.resource, action)} ${row.label}`;
    const enabled = canGrant(code);
    const lockedBy = locks.get(code);
    if (lockedBy !== undefined) {
      return (
        <Tooltip>
          <TooltipTrigger asChild>
            <Checkbox
              aria-label={name}
              aria-describedby={isDesktop ? hintId(row) : undefined}
              aria-disabled="true"
              checked
              className="opacity-50"
              onCheckedChange={() => undefined}
            />
          </TooltipTrigger>
          <TooltipContent>{impliedLockText(lockedBy)}</TooltipContent>
        </Tooltip>
      );
    }
    const checkbox = (
      <Checkbox
        aria-label={name}
        aria-describedby={isDesktop ? hintId(row) : undefined}
        checked={selected.has(code)}
        disabled={!enabled}
        onCheckedChange={(checked) => setCodes([code], checked === true)}
      />
    );
    if (enabled || disabled) return checkbox;
    return (
      <Tooltip>
        <TooltipTrigger asChild>
          <span className="inline-flex">{checkbox}</span>
        </TooltipTrigger>
        <TooltipContent>
          {notGrantableReasons[code] ??
            (FISCAL_OWNER_GRANTED.includes(code) ? SHARED_ACCOUNT_USE_OWNER_ONLY : NOT_GRANTABLE_HELP)}
        </TooltipContent>
      </Tooltip>
    );
  };

  const describedBy = [
    error ? errorId : null,
    description ? descriptionId : null,
    limits.length > 0 ? helpId : null,
  ]
    .filter(Boolean)
    .join(" ");

  return (
    <FieldSet
      ref={container}
      data-invalid={error ? true : undefined}
      aria-labelledby={titleId}
      aria-describedby={describedBy || undefined}
      disabled={disabled}
      className="gap-3"
    >
      <FieldLegend className="mb-0 w-full">
        <span className="flex flex-wrap items-center justify-between gap-2">
          <span id={titleId}>{legend}</span>
          <span className="flex gap-1">
            <Button
              type="button"
              variant="ghost"
              size="sm"
              className="max-md:h-11"
              onClick={() => setCodes([...enabledCodes(() => true), ...extraCodes()], true)}
            >
              {MARK_ALL_LABEL}
            </Button>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              className="max-md:h-11"
              onClick={() => setCodes([...enabledCodes(() => true), ...extraCodes()], false)}
            >
              {CLEAR_ALL_LABEL}
            </Button>
          </span>
        </span>
      </FieldLegend>
      {isDesktop ? (
        <table className="w-full text-sm">
          <thead>
            <tr className="border-b">
              <td />
              {PERMISSION_ACTIONS.map((action) => (
                <th key={action} scope="col" className="px-2 py-1 text-center font-medium">
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    aria-label={`${MARK_COLUMN_LABEL} ${COLUMN_HEADERS[action]}`}
                    onClick={() => toggleGroup(enabledCodes((_, each) => each === action))}
                  >
                    {COLUMN_HEADERS[action]}
                  </Button>
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => {
              const rowCodes = [
                ...enabledCodes((each) => each.resource === row.resource),
                ...extraCodes(row.resource),
              ];
              return (
                <tr key={row.resource} className="border-b last:border-0">
                  <th scope="row" className="py-2 pr-3 text-left font-normal">
                    <span className="flex items-center gap-3">
                      <Checkbox
                        aria-label={`${MARK_ROW_LABEL} ${row.label}`}
                        aria-describedby={hintId(row)}
                        checked={groupState(rowCodes)}
                        disabled={rowCodes.length === 0}
                        onCheckedChange={() => toggleGroup(rowCodes)}
                      />
                      {rowLabel(row)}
                    </span>
                    {hintId(row) ? <div className="mt-1 pl-7">{hintLine(row)}</div> : null}
                  </th>
                  {PERMISSION_ACTIONS.map((action) => (
                    <td key={action} className="px-2 py-2 text-center">
                      <span className="inline-flex justify-center">
                        {row.actions.has(action) ? (
                          cell(row, action)
                        ) : (
                          <>
                            <span aria-hidden="true" className="text-muted-foreground">
                              —
                            </span>
                            <span className="sr-only">{MISSING_CELL_TEXT}</span>
                          </>
                        )}
                      </span>
                    </td>
                  ))}
                </tr>
              );
            })}
          </tbody>
        </table>
      ) : (
        <div className="flex flex-col">
          {rows.map((row) => {
            const labelId = `${id}-${row.resource}`;
            return (
              <div
                key={row.resource}
                role="group"
                aria-labelledby={labelId}
                aria-describedby={hintId(row)}
                className="flex flex-col gap-1 border-b py-3 last:border-0"
              >
                <span id={labelId} className="text-sm font-medium">
                  {rowLabel(row)}
                </span>
                {hintLine(row)}
                <div className="flex flex-wrap gap-x-4">
                  {PERMISSION_ACTIONS.filter((action) => row.actions.has(action)).map(
                    (action) => (
                      <label
                        key={action}
                        className={cn(
                          "flex min-h-11 items-center gap-2 text-sm",
                          !canGrant(permissionCode(row.resource, action)) && "opacity-50",
                        )}
                      >
                        {cell(row, action)}
                        {actionLabel(row.resource, action)}
                      </label>
                    ),
                  )}
                </div>
              </div>
            );
          })}
        </div>
      )}
      {description ? (
        <FieldDescription id={descriptionId}>{description}</FieldDescription>
      ) : null}
      {error ? <FieldErrorMessage id={errorId} message={error} /> : null}
      {limits.length > 0 ? (
        <FieldDescription id={helpId}>
          {limits.map((text) => (
            <span key={text} className="block">
              {text}
            </span>
          ))}
        </FieldDescription>
      ) : null}
      {extras.length > 0 || footer ? <Separator /> : null}
      {extras.map((extra) => (
        <ExtraPermissionField
          key={extra.code}
          permission={extra}
          checked={selected.has(extra.code)}
          canGrant={grantable === "all" || grantable.includes(extra.code)}
          notConfigured={notConfigured.includes(extra.code)}
          onChange={(checked) => setCodes([extra.code], checked)}
        />
      ))}
      {footer}
    </FieldSet>
  );
}
