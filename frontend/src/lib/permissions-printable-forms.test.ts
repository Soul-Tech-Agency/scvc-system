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
      "Ver modelos e formulários emitidos, inclusive os dados de parceiros e os valores de contratos impressos neles.",
    );
  });
});

describe("printable forms extras", () => {
  it("explains both extras and locks Ver under Preencher e emitir like the cameras", async () => {
    const { extraPermission } = await import("./permissions");
    expect(extraPermission("printable_form:issue")).toMatchObject({
      description: "Emite documentos e fichas a partir dos modelos publicados. Já inclui Ver em Formulários.",
      lockHelp: "Com Preencher e emitir marcado, Ver em Formulários fica marcado e não pode ser desmarcado.",
    });
    expect(extraPermission("printable_form_template:manage")?.description).toBe("Cria, edita, publica, copia e arquiva os modelos de documento.");
    expect(extraPermission("printable_form_template:manage")?.lockHelp).toBeUndefined();
  });
});
