import { z } from "zod";

import { reasonLength } from "./reason-schema";

export const NOTE_MIN_LENGTH = 10;
export const NOTE_MAX_LENGTH = 500;

export const SCALE_REMOVAL_REASON_MESSAGES = {
  required: "Informe o motivo da exclusão para continuar.",
  noteTooShort: "Descreva o motivo com pelo menos 10 caracteres.",
  noteTooLong: "Use no máximo 500 caracteres.",
};

const REASON_VALUES = [
  "duplicate",
  "wrong_producer",
  "wrong_product",
  "wrong_weight_redone",
  "truck_cancelled",
  "test",
  "other",
] as const;

export const scaleRemovalReasonSchema = z
  .object({ reason: z.string(), note: z.string(), redo_ticket_id: z.string().optional() })
  .transform((values, context) => {
    const reason = REASON_VALUES.find((value) => value === values.reason);
    if (!reason) {
      context.addIssue({ code: "custom", path: ["reason"], message: SCALE_REMOVAL_REASON_MESSAGES.required });
      return z.NEVER;
    }
    if (reason === "wrong_weight_redone" && values.redo_ticket_id) {
      return { reason, redo_ticket_id: values.redo_ticket_id };
    }
    if (reason !== "other") return { reason };
    const note = values.note.trim();
    const length = reasonLength(note);
    if (length < NOTE_MIN_LENGTH || length > NOTE_MAX_LENGTH) {
      context.addIssue({
        code: "custom",
        path: ["note"],
        message:
          length < NOTE_MIN_LENGTH
            ? SCALE_REMOVAL_REASON_MESSAGES.noteTooShort
            : SCALE_REMOVAL_REASON_MESSAGES.noteTooLong,
      });
      return z.NEVER;
    }
    return { reason, note };
  });

export type ScaleRemovalReasonFormInput = z.input<typeof scaleRemovalReasonSchema>;
export type ScaleRemovalReasonFormValues = z.output<typeof scaleRemovalReasonSchema>;
