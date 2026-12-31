import { describe, expect, it } from "vitest";

import { EMPTY_ADDRESS } from "@/lib/form-schemas";

import type { PartnerDraft } from "../api/note-partner";
import type { PartnerInput } from "../schemas/partner-schema";
import { prefillOf } from "./note-prefill";

const empty: PartnerInput = {
  name: "",
  document: "",
  person_kind: null,
  phones: [],
  types: [],
  state_registration: "",
  exempt: false,
  address: EMPTY_ADDRESS,
};

const nothing: PartnerDraft = {
  name: null,
  document: "11222333000181",
  types: [],
  state_registration: null,
  phone: null,
  address: null,
};

const address = {
  street: "Rua das Flores",
  number: "100",
  complement: "Fundos",
  district: "Centro",
  city: "Marília",
  city_code: "3529005",
  state: "SP",
  zip: "17500000",
};

const prefill = (draft: Partial<PartnerDraft>) => prefillOf({ ...nothing, ...draft }, empty);

describe("prefillOf", () => {
  it("fills only what the note has", () => {
    const { values, marks } = prefill({});

    expect(values).toEqual({ ...empty, document: "11222333000181" });
    expect(Object.keys(marks)).toEqual(["document"]);
  });

  it.each([
    ["1433334444", "+551433334444", "(14) 3333-4444"],
    ["14999992222", "+5514999992222", "(14) 99999-2222"],
    ["+5514999992222", "+5514999992222", "(14) 99999-2222"],
    ["551433334444", "+551433334444", "(14) 3333-4444"],
  ])("takes the phone %s as the main one", (phone, value, text) => {
    const { values, marks } = prefill({ phone });

    expect(values.phones).toEqual([{ phone: value, label: null, is_main: true }]);
    expect(marks.phones?.text).toBe(text);
  });

  it.each(["33334444", "01433334444", "149999922223", "ramal 12"])("refuses the phone %s", (phone) => {
    const { values, marks } = prefill({ phone });

    expect(values.phones).toEqual([]);
    expect(marks.phones).toEqual({ text: phone, value: null });
  });

  it("marks who is exempt, and refuses an inscrição with letters", () => {
    const exempt = prefill({ state_registration: "ISENTO" });
    expect(exempt.values).toMatchObject({ state_registration: "ISENTO", exempt: true });
    expect(exempt.marks.state_registration?.text).toBe("Isento");

    const refused = prefill({ state_registration: "PR1234" });
    expect(refused.values).toMatchObject({ state_registration: "", exempt: false });
    expect(refused.marks.state_registration).toEqual({ text: "PR1234", value: null });
  });

  it("takes the address whole", () => {
    const { values, marks } = prefill({ address });

    expect(values.address).toEqual(address);
    expect(marks.address?.text).toBe("Rua das Flores, 100, Fundos, Centro, Marília/SP, CEP 17500-000");
  });

  it.each([{ number: null }, { zip: "1750" }, { state: "EX" }, { city_code: null }])(
    "leaves the address empty when a part of it is missing or refused: %j",
    (part) => {
      const { values, marks } = prefill({ address: { ...address, ...part } });

      expect(values.address).toEqual(EMPTY_ADDRESS);
      expect(marks.address?.value).toBeNull();
    },
  );

  it("ignores an address with nothing in it and a type the form doesn't know", () => {
    const blank = { street: null, number: null, complement: null, district: null, city: null, city_code: null, state: null, zip: null };
    const { values, marks } = prefill({ address: blank, types: ["supplier", "unknown"] });

    expect(marks.address).toBeUndefined();
    expect(values.types).toEqual(["supplier"]);
  });
});
