import { useQuery } from "@tanstack/react-query";
import { parseAsString, useQueryState } from "nuqs";
import { useEffect, useEffectEvent, useRef, useState } from "react";
import type { FieldValues, UseFormReturn } from "react-hook-form";

import { errorMessage, isApiError } from "@/lib/api/api-error";
import { plantingQueryOptions, type Planting } from "@/lib/records/plantings";

const WAITING = "waiting";
const NOT_FOUND = "not-found";
const KEPT_STATE = { keepErrors: true, keepTouched: true };

export function usePresetPlanting() {
  const [plantio] = useQueryState("plantio", parseAsString);
  const query = useQuery({ ...plantingQueryOptions(plantio ?? ""), enabled: plantio !== null });
  const planting = query.data ?? null;
  const notFound = isApiError(query.error) && query.error.status === 404;
  const awaited = plantio !== null && planting === null && !notFound;
  return {
    plantio,
    planting,
    notFound,
    absent: planting === null && !awaited,
    loading: awaited && query.isPending,
    firstLoad: awaited && !query.isFetchedAfterMount,
    failure: awaited && query.isError ? errorMessage(query.error) : null,
    retry: () => void query.refetch(),
  };
}

export function useFillFromPlanting<TInput extends FieldValues, TOutput extends FieldValues>(
  form: UseFormReturn<TInput, unknown, TOutput>,
  { planting, notFound }: { planting: Planting | null; notFound: boolean },
  defaultsOf: (planting: Planting) => TInput,
  fill: (typed: TInput, preset: TInput) => TInput,
): string {
  const answer = planting?.id ?? (notFound ? NOT_FOUND : WAITING);
  const [byHand, setByHand] = useState<ReadonlySet<string>>(() => new Set());
  const [seen, setSeen] = useState(answer);
  const [stepsKey, setStepsKey] = useState(answer);
  const filled = useRef(planting?.id ?? null);

  if (answer !== WAITING && answer !== seen) {
    setSeen(answer);
    if (byHand.size === 0) setStepsKey(answer);
  }

  useEffect(
    () =>
      form.subscribe({
        formState: { values: true },
        callback: ({ name, type }) => {
          if (!name || type !== "change") return;
          setByHand((previous) => (previous.has(name) ? previous : new Set([...previous, name])));
        },
      }),
    [form],
  );

  const apply = useEffectEvent((arrived: Planting) => {
    if (byHand.has("harvest") || byHand.has("planting")) return;
    const typed = form.getValues();
    const preset = defaultsOf(arrived);
    form.reset(preset, KEPT_STATE);
    form.reset(fill(typed, preset), { ...KEPT_STATE, keepDefaultValues: true });
  });

  useEffect(() => {
    if (!planting || filled.current === planting.id) return;
    filled.current = planting.id;
    apply(planting);
  }, [planting]);

  return stepsKey;
}
