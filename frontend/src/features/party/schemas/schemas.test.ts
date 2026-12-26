import { describe, expect, it } from "vitest";

import { EMPTY_ADDRESS } from "@/lib/form-schemas";

import { purgeChannelSchema, purgeCodeSchema } from "./company-purge-schema";
import {
  SAME_CONTACT_MESSAGE,
  contactConfirmSchema,
  contactRequestSchema,
} from "./contact-change-schema";
import { MEMBER_CONTACT_REQUIRED, memberAddSchema, memberEditSchema } from "./member-schema";
import { partnerSchema, typedStateRegistration } from "./partner-schema";

function messages(result: { success: boolean; error?: { issues: { message: string }[] } }) {
  return result.error?.issues.map((issue) => issue.message) ?? [];
}

describe("memberAddSchema", () => {
  const valid = { contact: "", role: "restricted" as const, permissions: [] };

  it("asks for the person's contact and says what is wrong with it", () => {
    expect(messages(memberAddSchema.safeParse(valid))).toEqual([MEMBER_CONTACT_REQUIRED]);
    expect(messages(memberAddSchema.safeParse({ ...valid, contact: "ana@" }))).toEqual([
      "Confira o e-mail. Exemplo: nome@empresa.com.br.",
    ]);
    expect(messages(memberAddSchema.safeParse({ ...valid, contact: "(14) 9999" }))).toEqual([
      "Informe o celular com DDD. Exemplo: (14) 99999-9999.",
    ]);
    expect(messages(memberAddSchema.safeParse({ ...valid, contact: "+55" }))).toEqual([
      "Informe o celular com DDD. Exemplo: (14) 99999-9999.",
    ]);
    expect(messages(memberAddSchema.safeParse({ ...valid, contact: "(04) 99999-9999" }))).toEqual([
      "Confira o celular. Exemplo: (14) 99999-9999.",
    ]);
    expect(messages(memberAddSchema.safeParse({ ...valid, contact: "ana" }))).toEqual([
      "Confira o celular. Exemplo: (14) 99999-9999.",
    ]);
  });

  it("sends the e-mail in lowercase and the phone with +55", () => {
    expect(memberAddSchema.parse({ ...valid, contact: " Ana@Example.com " }).contact).toBe(
      "ana@example.com",
    );
    expect(memberAddSchema.parse({ ...valid, contact: "(14) 99999-9999" }).contact).toBe(
      "+5514999999999",
    );
  });

  it("keeps the role and the permissions; editing needs no contact", () => {
    expect(
      memberEditSchema.parse({ contact: "", role: "owner", permissions: ["partner:read"] }),
    ).toEqual({ contact: "", role: "owner", permissions: ["partner:read"] });
  });
});

describe("partnerSchema", () => {
  const filled = {
    name: " João da Silva ",
    document: "529.982.247-25",
    person_kind: null,
    phones: [{ phone: "(14) 99999-2222", label: null, is_main: true }],
    types: ["producer" as const],
    state_registration: "",
    exempt: false,
    address: EMPTY_ADDRESS,
  };

  it("asks for the name, the person type, the phone, and at least one type", () => {
    const result = partnerSchema.safeParse({
      ...filled,
      name: "",
      document: "",
      phones: [{ phone: "", label: null, is_main: true }],
      types: [],
    });

    expect(messages(result)).toEqual([
      "Informe o nome.",
      "Informe o telefone com DDD.",
      "Escolha pelo menos um tipo.",
      "Informe se é pessoa física ou jurídica.",
    ]);
  });

  it("normalizes what it sends and leaves out an empty inscrição and address", () => {
    expect(partnerSchema.parse(filled)).toEqual({
      name: "João da Silva",
      document: "52998224725",
      person_kind: null,
      phones: [{ phone: "+5514999992222", label: null, is_main: true }],
      types: ["producer"],
      state_registration: null,
      exempt: false,
      address: null,
    });
  });

  it("makes the document optional and requires the person type only without it", () => {
    const without = { ...filled, document: " " };
    expect(partnerSchema.parse({ ...without, person_kind: "company" }).document).toBeNull();
    expect(messages(partnerSchema.safeParse(without))).toEqual([
      "Informe se é pessoa física ou jurídica.",
    ]);
    expect(partnerSchema.safeParse(filled).success).toBe(true);
    expect(messages(partnerSchema.safeParse({ ...filled, document: "123" }))).toEqual([
      "Documento incompleto. Um CPF tem 11 caracteres e um CNPJ tem 14.",
    ]);
  });

  it("takes an inscrição estadual of digits or ISENTO", () => {
    expect(partnerSchema.parse({ ...filled, state_registration: "123456789" }).state_registration).toBe(
      "123456789",
    );
    expect(partnerSchema.parse({ ...filled, state_registration: "isento" }).state_registration).toBe(
      "ISENTO",
    );
    expect(messages(partnerSchema.safeParse({ ...filled, state_registration: "ISEN" }))).toEqual([
      "Use só números ou escreva ISENTO.",
    ]);
  });

  it("keeps only digits, or the word ISENTO, while typing", () => {
    expect(typedStateRegistration("12.345-6a")).toBe("123456");
    expect(typedStateRegistration("ise")).toBe("ISE");
    expect(typedStateRegistration("isento")).toBe("ISENTO");
    expect(typedStateRegistration("x")).toBe("");
    expect(typedStateRegistration("1234567890123456")).toBe("12345678901234");
  });

  it("asks for the whole address once any of its fields is filled", () => {
    const result = partnerSchema.safeParse({ ...filled, address: { ...EMPTY_ADDRESS, street: "Rua A" } });

    expect(result.success).toBe(false);
    expect(result.error?.issues.map((issue) => issue.path.join("."))).toContain("address.zip");
  });
});

describe("contact change schemas", () => {
  it("asks for a new e-mail different from the current one", () => {
    const schema = contactRequestSchema("email", "lauro@fazenda.com.br");

    expect(messages(schema.safeParse({ contact: "" }))).toEqual(["Informe o novo e-mail."]);
    expect(messages(schema.safeParse({ contact: "lauro@" }))).toEqual([
      "Confira o e-mail. Exemplo: nome@empresa.com.br.",
    ]);
    expect(messages(schema.safeParse({ contact: " LAURO@fazenda.com.br" }))).toEqual([
      SAME_CONTACT_MESSAGE,
    ]);
    expect(schema.parse({ contact: "Nova@Fazenda.com.br" })).toEqual({
      contact: "nova@fazenda.com.br",
    });
  });

  it("asks for a new celular different from the current one", () => {
    const schema = contactRequestSchema("phone", "+5514999991111");

    expect(messages(schema.safeParse({ contact: "" }))).toEqual(["Informe o celular com DDD."]);
    expect(messages(schema.safeParse({ contact: "+5510999991111" }))).toEqual([
      "Confira o telefone. Exemplo: (14) 99999-9999.",
    ]);
    expect(messages(schema.safeParse({ contact: "+5514999991111" }))).toEqual([SAME_CONTACT_MESSAGE]);
    expect(schema.parse({ contact: "+5514977776666" })).toEqual({ contact: "+5514977776666" });
  });

  it("asks for the six digits of the code, and the contact only when the person has a code", () => {
    expect(
      messages(contactConfirmSchema("email", "lauro@fazenda.com.br", false).safeParse({ contact: "", code: "123" })),
    ).toEqual(["Digite os 6 números do código."]);
    expect(
      messages(contactConfirmSchema("email", "lauro@fazenda.com.br", true).safeParse({ contact: "", code: "123456" })),
    ).toEqual(["Informe o novo e-mail."]);
  });
});

describe("company purge schemas", () => {
  it("takes only WhatsApp or e-mail as the code's channel", () => {
    expect(purgeChannelSchema.parse({ channel: "whatsapp" })).toEqual({ channel: "whatsapp" });
    expect(purgeChannelSchema.parse({ channel: "email" })).toEqual({ channel: "email" });
    expect(purgeChannelSchema.safeParse({ channel: "sms" }).success).toBe(false);
  });

  it("asks for the six digits of the code, keeping leading zeros", () => {
    expect(messages(purgeCodeSchema.safeParse({ code: "0123" }))).toEqual(["Digite os 6 números do código."]);
    expect(messages(purgeCodeSchema.safeParse({ code: "01234a" }))).toEqual(["Digite os 6 números do código."]);
    expect(purgeCodeSchema.parse({ code: "012345" })).toEqual({ code: "012345" });
  });
});
