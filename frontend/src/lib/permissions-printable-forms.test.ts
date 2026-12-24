import { describe, expect, it } from "vitest";

import { permissionLabel, resourceHint, resourceLabel } from "./permissions";

describe("printable forms permissions", () => {
  it("names the resources and the actions of the forms, with the M-26 hint under Formulários", () => {
    expect(resourceLabel("printable_form")).toBe("Formulários");
    expect(resourceLabel("printable_form_template")).toBe("Modelos de formulário");
    expect(permissionLabel("printable_form:read")).toBe("Ver Formulários");
    expect(permissionLabel("printable_form:issue")).toBe("Preencher e emitir");
    expect(permissionLabel("printable_form_template:manage")).toBe("Montar e publicar");
    expect(resourceHint("printable_form")).toBe(
      "Ver modelos e formulários emitidos, inclusive os dados de parceiros e os valores de contratos impressos neles. Ver: todos os formulários emitidos. Preencher e emitir: só os que você emitiu.",
    );
  });
});

describe("printable forms extras", () => {
  it("explains both extras, and Preencher e emitir does not lock Ver", async () => {
    const { extraPermission } = await import("./permissions");
    expect(extraPermission("printable_form:issue")?.description).toBe("Emitir fichas e documentos e ver só os que você emitiu");
    expect(extraPermission("printable_form:issue")?.lockHelp).toBeUndefined();
    expect(extraPermission("printable_form_template:manage")?.description).toBe("Cria, edita, publica, copia e arquiva os modelos de documento.");
    expect(extraPermission("printable_form_template:manage")?.lockHelp).toBeUndefined();
  });
});
