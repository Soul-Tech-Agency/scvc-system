"use client";

import { useQuery } from "@tanstack/react-query";
import { useState } from "react";

import { AsyncCombobox, type ComboboxOption } from "@/components/shared/async-combobox";
import { useFilterOnPaper } from "@/components/shared/filter-bar";
import { meQueryOptions } from "@/lib/account/queries";

import { PEOPLE_PICKER_LIMIT, useTaskPeople, type PickerPerson } from "../api/people";
import { NON_CURRENT_EMPLOYEE, NO_ACCESS_MARK } from "../lib/person-label";
import { peopleCountText, RESPONSIBLE_EMPTY_TEXT, RESPONSIBLE_SEARCH_LABEL } from "./responsible-combobox";

export const FORMER_FILTER_VALUE = "ex";
export const EMPLOYEE_FILTER_PREFIX = "f.";
const ALL_VALUE = "__todos__";
const ME_LABEL = "Eu";
const FORMER_LABEL = "Quem saiu da companhia";

export type ResponsibleFilterParams =
  | { former_responsible: true }
  | { responsible_id: string; responsible_kind?: "employee" }
  | Record<string, never>;

export function filterValueOf(person: Pick<PickerPerson, "kind" | "id">): string {
  return person.kind === "employee" ? `${EMPLOYEE_FILTER_PREFIX}${person.id}` : person.id;
}

export function responsibleParamsOf(value: string | null): ResponsibleFilterParams {
  if (value === null || value === "") return {};
  if (value === FORMER_FILTER_VALUE) return { former_responsible: true };
  if (value.startsWith(EMPLOYEE_FILTER_PREFIX)) {
    return { responsible_kind: "employee", responsible_id: value.slice(EMPLOYEE_FILTER_PREFIX.length) };
  }
  return { responsible_id: value };
}

export function currentResponsibleParamsOf(
  value: string | null,
): Exclude<ResponsibleFilterParams, { former_responsible: true }> {
  const params = responsibleParamsOf(value);
  return "responsible_id" in params ? params : {};
}

export function useResponsibleFilterName(value: string | null): string | null {
  const wanted = value !== null && value !== FORMER_FILTER_VALUE;
  const me = useQuery({ ...meQueryOptions(), enabled: wanted });
  const people = useTaskPeople("", wanted);
  if (!wanted) return null;
  if (me.data?.id === value) return ME_LABEL;
  const found = people.data?.data.find((person) => filterValueOf(person) === value);
  if (found) return found.name;
  return people.isSuccess && value.startsWith(EMPLOYEE_FILTER_PREFIX) ? NON_CURRENT_EMPLOYEE : null;
}

type Props = {
  value: string | null;
  onChange: (value: string | null) => void;
  label?: string;
  allLabel?: string;
  offersFormer?: boolean;
};

export function ResponsibleFilter({ value, onChange, label = "Responsável", allLabel = "Todos", offersFormer = true }: Props) {
  const [search, setSearch] = useState("");
  const [opened, setOpened] = useState(false);
  const list = useTaskPeople(search, opened);
  const me = useQuery(meQueryOptions());
  const people = list.data?.data ?? [];
  const knownQuery = useTaskPeople("", value !== null && value !== FORMER_FILTER_VALUE);
  const known = knownQuery.data?.data ?? [];

  const special: ComboboxOption[] = [
    { value: ALL_VALUE, label: allLabel },
    ...(me.data ? [{ value: me.data.id, label: ME_LABEL }] : []),
    ...(offersFormer ? [{ value: FORMER_FILTER_VALUE, label: FORMER_LABEL }] : []),
  ];
  const options: ComboboxOption[] = people.slice(0, PEOPLE_PICKER_LIMIT).map((person) => ({
    value: filterValueOf(person),
    label: person.name,
    description: person.access ? undefined : (
      <>
        <span className="sr-only">, </span>
        {NO_ACCESS_MARK}
      </>
    ),
  }));

  const name =
    value === null
      ? null
      : (special.find((option) => option.value === value)?.label ??
        [...people, ...known].find((person) => filterValueOf(person) === value)?.name ??
        (knownQuery.isSuccess && value.startsWith(EMPLOYEE_FILTER_PREFIX) ? NON_CURRENT_EMPLOYEE : null));
  const text = (shown: string) => `${label}: ${shown}`;
  useFilterOnPaper(label, value === null ? null : (name ?? ""));
  const triggerLabel = value === null ? text(allLabel) : name && text(name);

  return (
    <AsyncCombobox
      fit
      value={value ?? ALL_VALUE}
      active={value !== null}
      selectedLabel={triggerLabel}
      onChange={(option) => onChange(option === null || option.value === ALL_VALUE ? null : option.value)}
      options={options}
      leadingOptions={special}
      onSearchChange={setSearch}
      onOpenChange={(open) => {
        if (open) setOpened(true);
      }}
      isLoading={list.isPending && opened}
      isError={list.isError}
      onRetry={() => void list.refetch()}
      hasMore={people.length > PEOPLE_PICKER_LIMIT}
      placeholder={text(allLabel)}
      searchLabel={RESPONSIBLE_SEARCH_LABEL}
      sheetTitle={label}
      emptyText={RESPONSIBLE_EMPTY_TEXT}
      countText={peopleCountText}
      aria-label={triggerLabel ?? label}
    />
  );
}
