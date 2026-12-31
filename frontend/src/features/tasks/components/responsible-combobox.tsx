"use client";

import { X } from "lucide-react";
import { useEffect, useRef, useState, type Ref } from "react";

import { AsyncCombobox, type ComboboxOption } from "@/components/shared/async-combobox";
import { Button } from "@/components/ui/button";
import { CHIP_NAME_LOADING } from "@/lib/chip-name";
import { formatCount } from "@/lib/formatters";
import { cn } from "@/lib/utils";

import {
  PEOPLE_PICKER_LIMIT,
  refKey,
  refOf,
  sameRef,
  useTaskPeople,
  type PersonRef,
  type PickerPerson,
  type Responsible,
} from "../api/people";
import { NAME_NOT_FOUND, NO_ACCESS_MARK, personLabel, REMOVED_EMPLOYEE } from "../lib/person-label";

export const RESPONSIBLES_PLACEHOLDER = "Escolha os responsáveis";
export const RESPONSIBLE_SEARCH_LABEL = "Buscar pessoa";
export const RESPONSIBLE_EMPTY_TEXT = "Nenhuma pessoa encontrada.";
export const RESPONSIBLE_EMPTY_HINT = "Funcionários desligados ou com admissão futura não aparecem.";
export const RESPONSIBLE_DONE_LABEL = "Concluir";

export function peopleCountText(count: number): string {
  return count === 1 ? "1 pessoa" : `${formatCount(count)} pessoas`;
}

export function removeLabel(person: Pick<Responsible, "kind" | "name">): string {
  return `Remover ${person.name ?? (person.kind === "employee" ? REMOVED_EMPLOYEE : "pessoa removida")} dos responsáveis`;
}

export function responsibleOf(person: PickerPerson): Responsible {
  return {
    kind: person.kind,
    id: person.id,
    user_id: null,
    name: person.name,
    member: person.kind === "member",
    access: person.access,
    status: "active",
  };
}

function unknownResponsible(ref: PersonRef): Responsible {
  return { ...ref, user_id: null, name: null, member: false, access: false, status: "removed" };
}

type Props = {
  id?: string;
  label?: string;
  companyId?: string;
  disabled?: boolean;
  className?: string;
  ref?: Ref<HTMLButtonElement>;
  value: readonly PersonRef[];
  selected?: readonly Responsible[];
  max?: number;
  maxMessage?: string;
  onChange: (value: PersonRef[], people: Responsible[]) => void;
  onBlur?: () => void;
  "aria-invalid"?: boolean;
  "aria-describedby"?: string;
  "aria-required"?: boolean;
};

export function ResponsibleCombobox({
  value,
  onChange,
  selected = [],
  max,
  maxMessage,
  label,
  companyId,
  disabled,
  className,
  id,
  ref,
  onBlur,
  "aria-invalid": ariaInvalid,
  "aria-describedby": ariaDescribedBy,
  "aria-required": ariaRequired,
}: Props) {
  const [search, setSearch] = useState("");
  const [opened, setOpened] = useState(false);
  const list = useTaskPeople(search, opened, { companyId });
  const people: PickerPerson[] = list.data?.data ?? [];
  const listed = people.slice(0, PEOPLE_PICKER_LIMIT);

  const [picked, setPicked] = useState<readonly Responsible[]>([]);
  const nameless = value.some((ref) => ![...selected, ...picked].some((person) => sameRef(person, ref)));
  const everyone = useTaskPeople("", nameless, { companyId });
  const unknown = (ref: PersonRef): Responsible =>
    everyone.isSuccess
      ? unknownResponsible(ref)
      : {
          ...unknownResponsible(ref),
          name: everyone.isError ? NAME_NOT_FOUND : CHIP_NAME_LOADING,
          access: true,
          status: "active",
        };
  const known = new Map<string, Responsible>();
  for (const person of everyone.data?.data ?? []) known.set(refKey(person), responsibleOf(person));
  for (const person of selected) known.set(refKey(person), person);
  for (const person of people) known.set(refKey(person), responsibleOf(person));
  for (const person of picked) known.set(refKey(person), person);
  const chosen = value.map((ref) => known.get(refKey(ref)) ?? unknown(ref));
  const chosenKeys = new Set(value.map(refKey));
  const atLimit = max !== undefined && value.length >= max;

  const container = useRef<HTMLDivElement>(null);
  const [focusAfterRemoval, setFocusAfterRemoval] = useState<{ next: string | null } | null>(null);

  useEffect(() => {
    if (!focusAfterRemoval) return;
    const root = container.current;
    const target =
      (focusAfterRemoval.next
        ? root?.querySelector<HTMLElement>(`[data-chip-person="${focusAfterRemoval.next}"]`)
        : null) ?? root?.querySelector<HTMLElement>('[role="combobox"]');
    target?.focus();
  }, [focusAfterRemoval]);

  const commit = (next: Responsible[]) =>
    onChange(
      next.map(refOf),
      next.filter((person) => everyone.isSuccess || known.has(refKey(person))),
    );

  const remove = (person: Responsible) => {
    const index = chosen.findIndex((each) => refKey(each) === refKey(person));
    const rest = chosen.filter((each) => refKey(each) !== refKey(person));
    const following = rest[index];
    setFocusAfterRemoval({ next: following ? refKey(following) : null });
    commit(rest);
  };

  const toggle = (option: ComboboxOption | null) => {
    if (option === null) return;
    if (chosenKeys.has(option.value)) {
      commit(chosen.filter((each) => refKey(each) !== option.value));
      return;
    }
    if (atLimit) return;
    const person = people.find((each) => refKey(each) === option.value);
    if (!person) return;
    const next = responsibleOf(person);
    setPicked((current) => [...current.filter((each) => refKey(each) !== option.value), next]);
    commit([...chosen, next]);
  };

  const options: ComboboxOption[] = listed.map((person) => ({
    value: refKey(person),
    label: person.name,
    disabled: atLimit && !chosenKeys.has(refKey(person)),
    description: person.access ? undefined : (
      <>
        <span className="sr-only">, </span>
        {NO_ACCESS_MARK}
      </>
    ),
  }));

  return (
    <div ref={container} className={cn("flex flex-col gap-2", className)}>
      {chosen.length > 0 ? (
        <ul className="flex flex-wrap gap-2">
          {chosen.map((person) => (
            <li
              key={refKey(person)}
              className="inline-flex items-center gap-1 rounded-md border bg-secondary py-0.5 pr-0.5 pl-2 text-sm text-secondary-foreground"
            >
              <span>{personLabel(person)}</span>
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                aria-label={removeLabel(person)}
                data-chip-person={refKey(person)}
                disabled={disabled}
                className="max-md:size-11"
                onClick={() => remove(person)}
              >
                <X aria-hidden="true" />
              </Button>
            </li>
          ))}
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
        isSelected={(key) => chosenKeys.has(key)}
        closeOnSelect={false}
        doneLabel={RESPONSIBLE_DONE_LABEL}
        options={options}
        onSearchChange={setSearch}
        onOpenChange={(open) => {
          if (open) setOpened(true);
        }}
        isLoading={list.isPending && opened}
        isError={list.isError}
        onRetry={() => void list.refetch()}
        hasMore={people.length > PEOPLE_PICKER_LIMIT}
        placeholder={RESPONSIBLES_PLACEHOLDER}
        searchLabel={RESPONSIBLE_SEARCH_LABEL}
        sheetTitle={label}
        emptyText={RESPONSIBLE_EMPTY_TEXT}
        emptyAction={<p className="text-muted-foreground">{RESPONSIBLE_EMPTY_HINT}</p>}
        countText={peopleCountText}
        footer={atLimit && maxMessage ? maxMessage : undefined}
      />
      {atLimit && maxMessage ? <p className="text-sm text-muted-foreground">{maxMessage}</p> : null}
    </div>
  );
}
