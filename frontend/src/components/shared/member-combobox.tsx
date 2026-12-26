"use client";

import { useQuery } from "@tanstack/react-query";
import { X } from "lucide-react";
import { useEffect, useRef, useState, type Ref } from "react";

import { AsyncCombobox, type ComboboxOption } from "@/components/shared/async-combobox";
import { narrowedTo, useFilterOnPaper } from "@/components/shared/filter-bar";
import { ALL_LABEL, PICKER_PAGE_SIZE, type PickerOption } from "@/components/shared/record-combobox";
import { Button } from "@/components/ui/button";
import { meQueryOptions } from "@/lib/account/queries";
import { formatCount } from "@/lib/formatters";
import { fetchMemberNames, memberNameKeys, type MemberName } from "@/lib/records/member-names";
import { cn } from "@/lib/utils";

export const MEMBER_PLACEHOLDER = "Escolha o responsável";
export const MEMBERS_PLACEHOLDER = "Escolha os responsáveis";
export const MEMBER_SEARCH_LABEL = "Buscar membro";
export const MEMBER_EMPTY_TEXT = "Nenhum membro encontrado.";
export const MEMBER_ME_LABEL = "Eu";
export const FORMER_MEMBER_SUFFIX = "(não é mais membro)";
export const MEMBER_DONE_LABEL = "Concluir";
export const UNKNOWN_MEMBER_NAME = "Pessoa sem nome disponível";

const ALL_VALUE = "__todos__";

export type MemberChoice = { user_id: string; name: string; former?: boolean };

export function memberCountText(count: number): string {
  return count === 1 ? "1 membro" : `${formatCount(count)} membros`;
}

export function memberChipText(member: MemberChoice): string {
  return member.former ? `${member.name} ${FORMER_MEMBER_SUFFIX}` : member.name;
}

type CommonProps = {
  id?: string;
  label?: string;
  placeholder?: string;
  companyId?: string;
  disabled?: boolean;
  className?: string;
  ref?: Ref<HTMLButtonElement>;
  onBlur?: () => void;
  "aria-invalid"?: boolean;
  "aria-describedby"?: string;
  "aria-required"?: boolean;
};

export type SingleMemberComboboxProps = CommonProps & {
  multiple?: false;
  value: string | null;
  onChange: (value: string | null, member: MemberChoice | null) => void;
  selected?: MemberChoice | null;
  variant?: "field" | "filter";
  allLabel?: string;
  leadingOptions?: readonly PickerOption[];
  clearLabel?: string;
};

export type MultipleMemberComboboxProps = CommonProps & {
  multiple: true;
  value: readonly string[];
  onChange: (value: string[], members: MemberChoice[]) => void;
  selected?: readonly MemberChoice[];
  max?: number;
  maxMessage?: string;
};

export type MemberComboboxProps = SingleMemberComboboxProps | MultipleMemberComboboxProps;

function useMemberNames(companyId: string | undefined) {
  const [search, setSearch] = useState("");
  const [opened, setOpened] = useState(false);
  const scope = { companyId };
  const params = { per_page: PICKER_PAGE_SIZE, ...(search ? { search } : {}) };
  const list = useQuery({
    queryKey: memberNameKeys.list(params, scope),
    queryFn: ({ signal }) => fetchMemberNames(params, { ...scope, signal }),
    enabled: opened,
  });
  const members: MemberName[] = list.data?.data ?? [];
  return {
    members,
    list,
    opened,
    setSearch,
    open: () => setOpened(true),
    hasMore: (list.data?.meta.total ?? 0) > members.length,
  };
}

function toOption(member: MemberName, disabled = false): ComboboxOption {
  return { value: member.user_id, label: member.name, disabled };
}

function SingleMemberCombobox({
  value,
  onChange,
  selected,
  variant = "field",
  label,
  allLabel = ALL_LABEL,
  leadingOptions = [],
  placeholder = MEMBER_PLACEHOLDER,
  clearLabel,
  companyId,
  id,
  disabled,
  className,
  ref,
  onBlur,
  "aria-invalid": ariaInvalid,
  "aria-describedby": ariaDescribedBy,
  "aria-required": ariaRequired,
}: SingleMemberComboboxProps) {
  const source = useMemberNames(companyId);
  const isFilter = variant === "filter";
  const me = useQuery({ ...meQueryOptions(), enabled: isFilter });
  const [picked, setPicked] = useState<MemberChoice | null>(null);
  const meOption: ComboboxOption | null =
    isFilter && me.data ? { value: me.data.id, label: MEMBER_ME_LABEL } : null;
  const special: ComboboxOption[] = [
    ...(isFilter ? [{ value: ALL_VALUE, label: allLabel }] : []),
    ...(meOption ? [meOption] : []),
    ...leadingOptions,
  ];

  const name =
    value === null
      ? null
      : (special.find((option) => option.value === value)?.label ??
        (picked?.user_id === value ? picked.name : null) ??
        (selected?.user_id === value ? memberChipText(selected) : null) ??
        source.members.find((member) => member.user_id === value)?.name ??
        null);
  const filterText = (text: string) => `${label ?? ""}: ${text}`;
  useFilterOnPaper(label ?? "", isFilter ? narrowedTo(value === null ? null : (name ?? ""), allLabel) : null);
  const triggerLabel = !isFilter ? name : value === null ? filterText(allLabel) : name && filterText(name);

  const choose = (option: ComboboxOption | null) => {
    if (option === null || option.value === ALL_VALUE) {
      setPicked(null);
      onChange(null, null);
      return;
    }
    const member = { user_id: option.value, name: option.label };
    setPicked(member);
    onChange(option.value, member);
  };

  return (
    <AsyncCombobox
      id={id}
      ref={ref}
      disabled={disabled}
      fit={isFilter}
      active={isFilter && value !== null}
      className={className}
      onBlur={onBlur}
      aria-invalid={ariaInvalid}
      aria-describedby={ariaDescribedBy}
      aria-required={ariaRequired}
      value={value ?? (isFilter ? ALL_VALUE : null)}
      selectedLabel={triggerLabel}
      onChange={choose}
      options={source.members.map((member) => toOption(member))}
      leadingOptions={special}
      onSearchChange={source.setSearch}
      onOpenChange={(open) => {
        if (open) source.open();
      }}
      isLoading={source.list.isPending && source.opened}
      isError={source.list.isError}
      onRetry={() => void source.list.refetch()}
      hasMore={source.hasMore}
      placeholder={isFilter ? filterText(allLabel) : placeholder}
      searchLabel={MEMBER_SEARCH_LABEL}
      sheetTitle={label}
      emptyText={MEMBER_EMPTY_TEXT}
      countText={memberCountText}
      clearLabel={isFilter ? undefined : clearLabel}
      aria-label={isFilter ? (triggerLabel ?? label) : undefined}
    />
  );
}

function MultipleMemberCombobox({
  value,
  onChange,
  selected = [],
  max,
  maxMessage,
  label,
  placeholder = MEMBERS_PLACEHOLDER,
  companyId,
  disabled,
  className,
  id,
  ref,
  onBlur,
  "aria-invalid": ariaInvalid,
  "aria-describedby": ariaDescribedBy,
  "aria-required": ariaRequired,
}: MultipleMemberComboboxProps) {
  const source = useMemberNames(companyId);
  const [picked, setPicked] = useState<readonly MemberChoice[]>([]);
  const known = new Map<string, MemberChoice>();
  for (const member of selected) known.set(member.user_id, member);
  for (const member of source.members) known.set(member.user_id, { user_id: member.user_id, name: member.name });
  for (const member of picked) known.set(member.user_id, member);
  const chosen = value.map((userId) => known.get(userId) ?? { user_id: userId, name: UNKNOWN_MEMBER_NAME });
  const atLimit = max !== undefined && value.length >= max;
  const container = useRef<HTMLDivElement>(null);
  const [focusAfterRemoval, setFocusAfterRemoval] = useState<{ next: string | null } | null>(null);

  useEffect(() => {
    if (!focusAfterRemoval) return;
    const root = container.current;
    const target =
      (focusAfterRemoval.next
        ? root?.querySelector<HTMLElement>(`[data-chip-user="${focusAfterRemoval.next}"]`)
        : null) ?? root?.querySelector<HTMLElement>('[role="combobox"]');
    target?.focus();
  }, [focusAfterRemoval]);

  const remove = (userId: string) => {
    const index = chosen.findIndex((member) => member.user_id === userId);
    const rest = chosen.filter((member) => member.user_id !== userId);
    setFocusAfterRemoval({ next: rest[index]?.user_id ?? null });
    commit(rest);
  };

  const commit = (members: MemberChoice[]) => {
    onChange(
      members.map((member) => member.user_id),
      members,
    );
  };

  const toggle = (option: ComboboxOption | null) => {
    if (option === null) return;
    if (value.includes(option.value)) {
      commit(chosen.filter((member) => member.user_id !== option.value));
      return;
    }
    if (atLimit) return;
    const member = { user_id: option.value, name: option.label };
    setPicked((current) => [...current.filter((each) => each.user_id !== member.user_id), member]);
    commit([...chosen, member]);
  };

  return (
    <div ref={container} className={cn("flex flex-col gap-2", className)}>
      {chosen.length > 0 ? (
        <ul className="flex flex-wrap gap-2">
          {chosen.map((member) => {
            const text = memberChipText(member);
            return (
              <li
                key={member.user_id}
                className="inline-flex items-center gap-1 rounded-md border bg-secondary py-0.5 pr-0.5 pl-2 text-sm text-secondary-foreground"
              >
                <span>{text}</span>
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-sm"
                  aria-label={`Remover ${member.name}`}
                  data-chip-user={member.user_id}
                  disabled={disabled}
                  className="max-md:size-11"
                  onClick={() => remove(member.user_id)}
                >
                  <X aria-hidden="true" />
                </Button>
              </li>
            );
          })}
        </ul>
      ) : null}
      <AsyncCombobox
        id={id}
        ref={ref}
        onBlur={onBlur}
        aria-invalid={ariaInvalid}
        aria-describedby={ariaDescribedBy}
        aria-required={ariaRequired}
        disabled={disabled}
        value={null}
        selectedLabel={null}
        onChange={toggle}
        isSelected={(userId) => value.includes(userId)}
        closeOnSelect={false}
        doneLabel={MEMBER_DONE_LABEL}
        options={source.members.map((member) =>
          toOption(member, atLimit && !value.includes(member.user_id)),
        )}
        onSearchChange={source.setSearch}
        onOpenChange={(open) => {
          if (open) source.open();
        }}
        isLoading={source.list.isPending && source.opened}
        isError={source.list.isError}
        onRetry={() => void source.list.refetch()}
        hasMore={source.hasMore}
        placeholder={placeholder}
        searchLabel={MEMBER_SEARCH_LABEL}
        sheetTitle={label}
        emptyText={MEMBER_EMPTY_TEXT}
        countText={memberCountText}
        footer={atLimit && maxMessage ? maxMessage : undefined}
      />
      {atLimit && maxMessage ? <p className="text-sm text-muted-foreground">{maxMessage}</p> : null}
    </div>
  );
}

export function MemberCombobox(props: MemberComboboxProps) {
  if (props.multiple) return <MultipleMemberCombobox {...props} />;
  return <SingleMemberCombobox {...props} />;
}
