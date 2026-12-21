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
