import { z } from "zod";

import { DATE_MESSAGES, nameSchema } from "@/lib/form-schemas";
import { isCalendarDate } from "@/lib/validators";

export const HARVEST_MESSAGES = {
  crop: "Escolha a cultura.",
  startsOn: "Informe a data de início.",
  endsOn: "Informe a data final.",
  invalidDate: DATE_MESSAGES.invalid,
  endBeforeStart: "A data final não pode ser antes da inicial.",
  name: "Informe o nome.",
};

const harvestName = nameSchema({ requiredMessage: HARVEST_MESSAGES.name });

type Issue = [string, string];

function periodIssues(startsOn: string, endsOn: string): Issue[] {
  const issues: Issue[] = [];
  const start = startsOn.trim();
  const end = endsOn.trim();
  if (start === "") issues.push(["starts_on", HARVEST_MESSAGES.startsOn]);
  else if (!isCalendarDate(start)) issues.push(["starts_on", HARVEST_MESSAGES.invalidDate]);
  if (end === "") issues.push(["ends_on", HARVEST_MESSAGES.endsOn]);
  else if (!isCalendarDate(end)) issues.push(["ends_on", HARVEST_MESSAGES.invalidDate]);
  else if (isCalendarDate(start) && end < start) {
    issues.push(["ends_on", HARVEST_MESSAGES.endBeforeStart]);
  }
  return issues;
}

function nameIssues(name: string): Issue[] {
  const result = harvestName.safeParse(name);
  return result.success
    ? []
    : [["name", result.error.issues[0]?.message ?? HARVEST_MESSAGES.name]];
}

function report(context: z.RefinementCtx, issues: Issue[], input: unknown): boolean {
  for (const [path, message] of issues) {
    context.addIssue({ code: "custom", message, path: [path], input });
  }
  return issues.length > 0;
}

export const NO_SEASON = "none";

export type HarvestSeason = "first" | "second" | "third";

type PeriodAndName = {
  name: string;
  starts_on: string;
  ends_on: string;
};

export type HarvestUpdateValues = PeriodAndName & { season: HarvestSeason | null };

export type HarvestCreateValues = PeriodAndName & { crop: string; season?: HarvestSeason };

const periodAndName = {
  season: z.enum([NO_SEASON, "first", "second", "third"]).optional(),
  starts_on: z.string(),
  ends_on: z.string(),
  name: z.string(),
};

function seasonOf(value: string | null | undefined): HarvestSeason | null {
  return value === "first" || value === "second" || value === "third" ? value : null;
}

export function seasonInput(season: string | null): HarvestSeason | typeof NO_SEASON {
  return seasonOf(season) ?? NO_SEASON;
}

export const harvestUpdateSchema = z
  .object(periodAndName)
  .transform((values, context): HarvestUpdateValues => {
    const issues = [...periodIssues(values.starts_on, values.ends_on), ...nameIssues(values.name)];
    if (report(context, issues, values)) return z.NEVER;
    return {
      name: values.name.trim(),
      season: seasonOf(values.season),
      starts_on: values.starts_on.trim(),
      ends_on: values.ends_on.trim(),
    };
  });

export const harvestCreateSchema = z
  .object({ crop: z.string().nullable(), ...periodAndName })
  .transform((values, context): HarvestCreateValues => {
    const issues: Issue[] = [
      ...(values.crop === null ? ([["crop", HARVEST_MESSAGES.crop]] as Issue[]) : []),
      ...periodIssues(values.starts_on, values.ends_on),
      ...nameIssues(values.name),
    ];
    if (report(context, issues, values) || values.crop === null) return z.NEVER;
    const season = seasonOf(values.season);
    return {
      crop: values.crop,
      ...(season ? { season } : {}),
      name: values.name.trim(),
      starts_on: values.starts_on.trim(),
      ends_on: values.ends_on.trim(),
    };
  });

export type HarvestCreateInput = z.input<typeof harvestCreateSchema>;
export type HarvestUpdateInput = z.input<typeof harvestUpdateSchema>;
