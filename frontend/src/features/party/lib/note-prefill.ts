import { maskCep, maskDocument, maskPhone, toApiPhone } from "@/lib/masks";
import { isBrazilianState } from "@/lib/states";
import { checkPhone } from "@/lib/validators";

import type { PartnerDraft } from "../api/note-partner";
import {
  STATE_REGISTRATION_EXEMPT,
  isPartnerType,
  partnerSchema,
  type PartnerInput,
} from "../schemas/partner-schema";

export type NoteField = "name" | "document" | "phones" | "state_registration" | "address";

export type NoteMark = { text: string; value: string | null };

export type NotePrefill = {
  values: PartnerInput;
  marks: Partial<Record<NoteField, NoteMark>>;
};

const fields = partnerSchema.shape;

function addressOf(draft: PartnerDraft["address"]): PartnerInput["address"] {
  return {
    zip: draft?.zip ?? "",
    street: draft?.street ?? "",
    number: draft?.number ?? "",
    complement: draft?.complement ?? "",
    district: draft?.district ?? "",
    state: draft?.state ?? "",
    city: draft?.city ?? "",
    city_code: draft?.city_code ?? "",
  };
}

function addressText(address: PartnerInput["address"]): string {
  return [
    address.street,
    address.number,
    address.complement,
    address.district,
    [address.city, address.state].filter(Boolean).join("/"),
    address.zip && `CEP ${maskCep(address.zip)}`,
  ]
    .filter(Boolean)
    .join(", ");
}

export function prefillOf(draft: PartnerDraft, empty: PartnerInput): NotePrefill {
  const values: PartnerInput = { ...empty, types: draft.types.filter(isPartnerType) };
  const marks: NotePrefill["marks"] = {};

  const fill = (field: NoteField, accepted: Partial<PartnerInput> | null, text: string) => {
    Object.assign(values, accepted);
    marks[field] = { text, value: accepted ? JSON.stringify(values[field]) : null };
  };

  if (draft.name) {
    const name = fields.name.safeParse(draft.name).data;
    fill("name", name ? { name } : null, draft.name);
  }
  if (draft.document) {
    const document = fields.document.safeParse(draft.document).data;
    fill("document", document ? { document } : null, document ? maskDocument(document) : draft.document);
  }
  if (draft.phone) {
    const valid = checkPhone(draft.phone) === "valid";
    const phones = [{ phone: toApiPhone(draft.phone), label: null, is_main: true }];
    fill("phones", valid ? { phones } : null, valid ? maskPhone(draft.phone) : draft.phone);
  }
  if (draft.state_registration) {
    const registration = fields.state_registration.safeParse(draft.state_registration).data;
    const exempt = registration === STATE_REGISTRATION_EXEMPT;
    fill(
      "state_registration",
      registration ? { state_registration: registration, exempt } : null,
      exempt ? "Isento" : draft.state_registration,
    );
  }
  const address = addressOf(draft.address);
  const written = addressText(address);
  if (written) {
    const whole = isBrazilianState(address.state) && fields.address.safeParse(address).success;
    fill("address", whole ? { address } : null, written);
  }
  return { values, marks };
}
