import { z } from "zod";

import { decimalInputText, parseDecimalText } from "@/lib/number-text";

import type { Reading, ReadingBody, UpdateReadingBody } from "../api/shifts";

export const READING_MESSAGES = {
  time: "Escolha a hora.",
  moisture: "Informe a umidade entre 0 e 100, com até uma casa decimal.",
  temperature: "Informe a temperatura em °C, com até uma casa decimal.",
  group: "Informe ao menos um valor da leitura.",
};

export const VALUE_FIELDS = ["moisture_in", "moisture_out", "t0", "t1", "t2"] as const;
export type ValueField = (typeof VALUE_FIELDS)[number];

function tenths(value: string): number {
  const [whole, fraction = ""] = value.replace("-", "").split(".");
  const amount = Number(whole) * 10 + Number(fraction.padEnd(1, "0"));
  return value.startsWith("-") ? -amount : amount;
}

export function decimalValue(text: string, { min, max, negative }: { min: number; max: number; negative: boolean }): string | null | undefined {
  const result = parseDecimalText(text, 1, { allowNegative: negative });
  if (result.status === "empty") return null;
  if (result.status !== "ok") return undefined;
  const amount = tenths(result.value);
  return amount < min * 10 || amount > max * 10 ? undefined : result.value;
}

const MOISTURE = { min: 0, max: 100, negative: false };
const TEMPERATURE = { min: -50, max: 300, negative: true };

const moisture = z.string().refine((text) => decimalValue(text, MOISTURE) !== undefined, READING_MESSAGES.moisture);
const temperature = z.string().refine((text) => decimalValue(text, TEMPERATURE) !== undefined, READING_MESSAGES.temperature);

export const readingSchema = z
  .object({
    time: z.string().min(1, READING_MESSAGES.time),
    moisture_in: moisture,
    moisture_out: moisture,
    t0: temperature,
    t1: temperature,
    t2: temperature,
    silo_id: z.string().nullable(),
    group: z.string(),
  })
  .superRefine((values, context) => {
    if (VALUE_FIELDS.every((field) => values[field].trim() === "")) {
      context.addIssue({ code: "custom", path: ["group"], message: READING_MESSAGES.group });
    }
  });

export type ReadingInput = z.input<typeof readingSchema>;

export function emptyReading(time: string, siloId: string | null): ReadingInput {
  return { time, moisture_in: "", moisture_out: "", t0: "", t1: "", t2: "", silo_id: siloId, group: "" };
}

export function readingInputOf(reading: Reading, time: string): ReadingInput {
  return {
    time,
    moisture_in: decimalInputText(reading.moisture_in),
    moisture_out: decimalInputText(reading.moisture_out),
    t0: decimalInputText(reading.temperatures[0]),
    t1: decimalInputText(reading.temperatures[1]),
    t2: decimalInputText(reading.temperatures[2]),
    silo_id: reading.silo_id,
    group: "",
  };
}

function values(input: ReadingInput) {
  return {
    moisture_in: decimalValue(input.moisture_in, MOISTURE) ?? null,
    moisture_out: decimalValue(input.moisture_out, MOISTURE) ?? null,
    temperatures: [input.t0, input.t1, input.t2].map((text) => decimalValue(text, TEMPERATURE) ?? null),
  };
}

export function addBodyOf(input: ReadingInput, readAt: string): ReadingBody {
  const { moisture_in, moisture_out, temperatures } = values(input);
  return {
    read_at: readAt,
    ...(moisture_in !== null ? { moisture_in } : {}),
    ...(moisture_out !== null ? { moisture_out } : {}),
    ...(temperatures.some((value) => value !== null) ? { temperatures } : {}),
    ...(input.silo_id ? { silo_id: input.silo_id } : {}),
  };
}

export function updateBodyOf(input: ReadingInput, initial: ReadingInput, readAt: string | null): UpdateReadingBody {
  const next = values(input);
  const before = values(initial);
  const body: UpdateReadingBody = {};
  if (readAt !== null && input.time !== initial.time) body.read_at = readAt;
  if (next.moisture_in !== before.moisture_in) body.moisture_in = next.moisture_in;
  if (next.moisture_out !== before.moisture_out) body.moisture_out = next.moisture_out;
  if (next.temperatures.some((value, index) => value !== before.temperatures[index])) body.temperatures = next.temperatures;
  if (input.silo_id !== initial.silo_id) body.silo_id = input.silo_id;
  return body;
}
