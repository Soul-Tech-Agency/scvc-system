import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { afterEach, describe, expect, it, vi } from "vitest";

import { ApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import {
  harnessKey,
  dirtyAtReview,
  relaxTimeouts,
  renderStepForm,
  storedHarnessDraft,
  type HarnessProps,
} from "@/test/step-form-harness";

relaxTimeouts();

const heading = (name: string) => screen.findByRole("heading", { level: 2, name });
const textbox = (name: string | RegExp) => screen.getByRole("textbox", { name });
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const politeStatus = () =>
  screen
    .getAllByRole("status")
    .find((element) => element.tagName === "P" && element.className.includes("sr-only"));
const stepsNav = () => screen.getByRole("navigation", { name: "Etapas" });

const FILLED = { name: "Pedro", document: "52998224725", amount: "100" };

const originalMatchMedia = window.matchMedia;

function pointerIsCoarse() {
  window.matchMedia = (query: string) => {
    const base = originalMatchMedia(query);
    return { ...base, matches: query.includes("pointer: coarse") ? true : base.matches };
  };
}

afterEach(() => {
  window.matchMedia = originalMatchMedia;
});

function refuseWith(error: unknown): HarnessProps {
  return { defaults: FILLED, onSave: vi.fn().mockRejectedValue(error) };
}

async function save() {
  await heading("Conferir");
  await userEvent.click(button("Cadastrar parceiro"));
}

describe("StepForm, where it opens", () => {
  it("opens on Conferir when every question already has its answer", async () => {
    renderStepForm({ defaults: FILLED });

    await heading("Conferir");
    expect(screen.getByText("Etapa 5 de 5")).toBeInTheDocument();
    const items = within(stepsNav()).getAllByRole("listitem");
    expect(items[0]).toHaveTextContent("O parceiro, etapa 1 de 5, concluída");
    expect(items[3]).toHaveTextContent("Observações (opcional), etapa 4 de 5, concluída");
    expect(items[4]).toHaveTextContent("Conferir, etapa 5 de 5, atual");
  });

  it("opens on the first step with a required question empty, the ones before it done", async () => {
    renderStepForm({ defaults: { name: "Pedro", document: "52998224725" } });

    await heading("O valor");
    const items = within(stepsNav()).getAllByRole("listitem");
    expect(items[0]).toHaveTextContent("O parceiro, etapa 1 de 5, concluída");
    expect(items[1]).toHaveTextContent("A conta, etapa 2 de 5, concluída");
    expect(items[2]).toHaveTextContent("O valor, etapa 3 de 5, atual");
    expect(items[3]).toHaveTextContent("Observações (opcional), etapa 4 de 5, ainda não preenchida");
    expect(textbox("Valor")).not.toHaveAccessibleDescription("Informe o valor.");
  });

  it("shows no error in a step that was not reached", async () => {
    renderStepForm();

    await heading("O parceiro");
    expect(document.querySelector('[aria-invalid="true"]')).toBeNull();
    expect(screen.queryByText("Informe o nome.")).not.toBeInTheDocument();
    expect(screen.queryByText("Informe o valor.")).not.toBeInTheDocument();
  });

  it("opens on the step the draft was on, not on the first one with something empty", async () => {
    window.sessionStorage.setItem(harnessKey(), JSON.stringify(storedHarnessDraft({ step: "conta", furthest: "valor" })));

    renderStepForm();

    await heading("A conta");
    expect(screen.getByText("Etapa 2 de 5")).toBeInTheDocument();
    const items = within(stepsNav()).getAllByRole("listitem");
    expect(items[1]).toHaveTextContent("A conta, etapa 2 de 5, atual");
    expect(items[2]).toHaveTextContent("O valor, etapa 3 de 5, ainda não preenchida");
  });
});

describe("StepForm, the step in the URL and the browser's history", () => {
  it("brings a step beyond the furthest one reached down to it", async () => {
    renderStepForm({}, { searchParams: "?etapa=4" });

    await heading("O parceiro");
    expect(screen.getByText("Etapa 1 de 5")).toBeInTheDocument();
  });

  it("opens the step of the URL, up to the furthest one in the draft", async () => {
    window.sessionStorage.setItem(harnessKey(), JSON.stringify(storedHarnessDraft()));
    const { unmount } = renderStepForm({}, { searchParams: "?etapa=2" });
    await heading("A conta");
    unmount();

    renderStepForm({}, { searchParams: "?etapa=5" });
    await heading("O valor");
    expect(screen.getByText("Etapa 3 de 5")).toBeInTheDocument();
  });

  it("ignores a number that is not a step", async () => {
    renderStepForm({}, { searchParams: "?etapa=0" });
    await heading("O parceiro");
  });

  it("puts every step in the history by its number alone, never by what was typed", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    renderStepForm({}, { onUrlUpdate });
    await heading("O parceiro");
    await userEvent.type(textbox("Nome"), "Pedro");
    await userEvent.type(textbox("CPF ou CNPJ"), "52998224725");

    await userEvent.click(button("Continuar"));
    await heading("A conta");
    await userEvent.click(button("Voltar"));
    await heading("O parceiro");

    await waitFor(() => expect(onUrlUpdate.mock.calls.length).toBeGreaterThanOrEqual(2));
    for (const [update] of onUrlUpdate.mock.calls) {
      expect(update.queryString).toMatch(/^\?etapa=\d+$/);
      expect(update.options.history).toBe("push");
      expect(update.options.scroll).toBe(false);
    }
    expect(onUrlUpdate.mock.calls.map(([update]) => update.queryString)).toEqual(["?etapa=2", "?etapa=1"]);
  });

  it("goes to the previous step on the browser's Back and says so", async () => {
    const { browserTo } = renderStepForm({}, { searchParams: "?origem=lista" });
    await heading("O parceiro");
    await userEvent.type(textbox("Nome"), "Pedro");
    await userEvent.type(textbox("CPF ou CNPJ"), "52998224725");
    await userEvent.click(button("Continuar"));
    await heading("A conta");

    act(() => browserTo("?origem=lista&x=1"));

    await heading("O parceiro");
    expect(politeStatus()).toHaveTextContent("Etapa 1 de 5: O parceiro");
    expect(textbox("Nome")).toHaveValue("Pedro");
  });

  it("never skips ahead when the browser's address names a step that was not reached", async () => {
    const { browserTo } = renderStepForm({}, { searchParams: "" });
    await heading("O parceiro");

    act(() => browserTo("?etapa=4"));

    await waitFor(() => expect(screen.getByText("Etapa 1 de 5")).toBeInTheDocument());
    expect(screen.getByRole("heading", { level: 2 })).toHaveTextContent("O parceiro");
  });

  it("goes forward again with the browser's Forward, to a step already reached", async () => {
    const { browserTo } = renderStepForm({}, { searchParams: "?origem=lista" });
    await heading("O parceiro");
    await userEvent.type(textbox("Nome"), "Pedro");
    await userEvent.type(textbox("CPF ou CNPJ"), "52998224725");
    await userEvent.click(button("Continuar"));
    await heading("A conta");
    act(() => browserTo("?origem=lista&x=1"));
    await heading("O parceiro");

    act(() => browserTo("?origem=lista&x=2&etapa=2"));

    await heading("A conta");
  });
});

describe("StepForm, focus and statuses when the step changes", () => {
  it("puts focus on the step's title on a touch screen, so the keyboard does not cover it", async () => {
    pointerIsCoarse();
    renderStepForm();

    const first = await heading("O parceiro");
    await waitFor(() => expect(first).toHaveFocus());
    expect(first).toHaveAttribute("tabindex", "-1");
    await userEvent.type(textbox("Nome"), "Pedro");
    await userEvent.type(textbox("CPF ou CNPJ"), "52998224725");
    await userEvent.click(button("Continuar"));

    const second = await heading("A conta");
    await waitFor(() => expect(second).toHaveFocus());
    expect(textbox("Chave PIX")).not.toHaveFocus();
    expect(politeStatus()).toHaveTextContent("Etapa 2 de 5: A conta");
  });

  it("puts focus on the first control of the step with a mouse or a keyboard", async () => {
    renderStepForm();
    await heading("O parceiro");
    await userEvent.type(textbox("Nome"), "Pedro");
    await userEvent.type(textbox("CPF ou CNPJ"), "52998224725");

    await userEvent.click(button("Continuar"));

    await heading("A conta");
    await waitFor(() => expect(textbox("Chave PIX")).toHaveFocus());
  });

  it("gives the step a section named by its title, and the page one h2 per step", async () => {
    renderStepForm();

    await heading("O parceiro");
    expect(screen.getByRole("region", { name: "O parceiro" })).toBeInTheDocument();
    expect(screen.getAllByRole("heading", { level: 2 })).toHaveLength(1);
  });

  it("keeps the bar to two buttons and Cancelar apart, on every step", async () => {
    renderStepForm({ defaults: { name: "Pedro", document: "52998224725" } });

    await heading("O valor");
    const bar = document.querySelector('[data-slot="step-actions"]') as HTMLElement;
    expect(within(bar).getAllByRole("button").map((item) => item.textContent)).toEqual(["Voltar", "Continuar"]);
    expect(within(bar).queryByRole("button", { name: "Cancelar" })).not.toBeInTheDocument();
  });

  it("says Enter will finish with enterkeyhint done on the last step and next before it", async () => {
    renderStepForm({ withReview: false, defaults: FILLED });

    await heading("Observações (opcional)");
    expect(textbox("Observações (opcional)")).toHaveAttribute("enterkeyhint", "done");
    await userEvent.click(button("Voltar"));
    await heading("O valor");
    expect(textbox("Valor")).toHaveAttribute("enterkeyhint", "next");
  });
});

describe("StepForm, the polite status", () => {
  it("exists before the form is ready and stays the same element, so its first message is announced", async () => {
    window.sessionStorage.setItem(harnessKey(), JSON.stringify(storedHarnessDraft()));
    renderStepForm();
    const before = politeStatus();
    expect(before).toBeDefined();
    expect(before).toHaveTextContent("");

    await heading("O valor");

    expect(politeStatus()).toBe(before);
    expect(before).toHaveTextContent("Recuperamos o que você digitou. Etapa 3 de 5: O valor.");
  });
});

describe("StepForm, the review", () => {
  it("leaves out of the review a step that was dropped by an answer", async () => {
    renderStepForm();
    await heading("O parceiro");
    await userEvent.type(textbox("Nome"), "Pedro");
    await userEvent.type(textbox("CPF ou CNPJ"), "52998224725");
    await userEvent.click(screen.getByRole("checkbox", { name: "Definir depois" }));
    await userEvent.click(button("Continuar"));
    await heading("A conta");
    await userEvent.click(button("Continuar"));
    await heading("Observações (opcional)");
    expect(screen.getByText("Etapa 3 de 4")).toBeInTheDocument();
    await userEvent.click(button("Continuar"));
    await heading("Conferir");

    expect(screen.getAllByRole("heading", { level: 3 }).map((item) => item.textContent)).toEqual([
      "O parceiro",
      "A conta",
      "Observações (opcional)",
    ]);
    expect(screen.getByText("Etapa 4 de 4")).toBeInTheDocument();
  });

  it("shows an empty optional answer as a dash that a screen reader reads as not informed", async () => {
    renderStepForm({ defaults: FILLED });
    await heading("Conferir");

    const notes = screen.getByText("Observações", { selector: "dt" }).nextElementSibling;
    expect(notes).toHaveTextContent("não informado");
    expect(notes?.querySelector('[aria-hidden="true"]')).toHaveTextContent("—");
  });

  it("does not return to the review from an edited step that has an error, and says how many to fix", async () => {
    renderStepForm({ defaults: FILLED });
    await heading("Conferir");
    await userEvent.click(button("Editar etapa O parceiro"));
    await heading("O parceiro");

    await userEvent.clear(textbox("Nome"));
    await userEvent.click(button("Voltar à conferência"));

    await waitFor(() => expect(textbox("Nome")).toHaveAccessibleDescription("Informe o nome."));
    expect(screen.getByRole("heading", { level: 2 })).toHaveTextContent("O parceiro");
    expect(politeStatus()).toHaveTextContent("Corrija 1 campo para continuar.");
    expect(textbox("Nome")).toHaveFocus();
  });

  it("says the new number of steps when an edit drops one, and returns to a review that follows", async () => {
    renderStepForm({ defaults: FILLED });
    await heading("Conferir");
    await userEvent.click(button("Editar etapa O parceiro"));
    await heading("O parceiro");

    await userEvent.click(screen.getByRole("checkbox", { name: "Definir depois" }));
    await waitFor(() => expect(politeStatus()).toHaveTextContent("Agora são 4 etapas."));
    await userEvent.click(button("Voltar à conferência"));

    await heading("Conferir");
    expect(screen.getByText("Etapa 4 de 4")).toBeInTheDocument();
    expect(screen.queryByRole("heading", { level: 3, name: "O valor" })).not.toBeInTheDocument();
  });

  it("takes the person to the first step that became invalid by an answer given before, when the review opens", async () => {
    renderStepForm({ defaults: { name: "Pedro", document: "52998224725", later: true } });
    await heading("Conferir");
    await userEvent.click(button("Editar etapa O parceiro"));
    await heading("O parceiro");

    await userEvent.click(screen.getByRole("checkbox", { name: "Definir depois" }));
    await userEvent.click(button("Voltar à conferência"));

    await heading("O valor");
    expect(politeStatus()).toHaveTextContent("Voltamos para a etapa 3, O valor: corrija o campo marcado.");
    expect(textbox("Valor")).toHaveAccessibleDescription("Informe o valor.");
    await waitFor(() => expect(textbox("Valor")).toHaveFocus());
  });
});

describe("StepForm, saving", () => {
  it("disables every control while it saves, sends once, and shows the pending label", async () => {
    let release: () => void = () => undefined;
    const onSave = vi.fn(
      () =>
        new Promise<void>((resolve) => {
          release = resolve;
        }),
    );
    renderStepForm({ defaults: FILLED, onSave });
    await save();

    const pending = await screen.findByRole("button", { name: "Cadastrando…" });
    expect(pending).toBeDisabled();
    expect(button("Voltar")).toBeDisabled();
    expect(button("Cancelar")).toBeDisabled();
    for (const item of within(stepsNav()).getAllByRole("button")) expect(item).toBeDisabled();
    await userEvent.keyboard("{Enter}");
    expect(onSave).toHaveBeenCalledTimes(1);

    await act(async () => release());
    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));
  });

  it("sends the values as the form holds them, typed on every step", async () => {
    const onSave = vi.fn();
    renderStepForm({ onSave });
    await heading("O parceiro");
    await userEvent.type(textbox("Nome"), "Pedro");
    await userEvent.type(textbox("CPF ou CNPJ"), "52998224725");
    await userEvent.click(button("Continuar"));
    await heading("A conta");
    await userEvent.type(textbox("Chave PIX"), "pedro@fazenda.com.br");
    await userEvent.type(textbox("Agência"), "1234");
    await userEvent.click(button("Continuar"));
    await heading("O valor");
    await userEvent.type(textbox("Valor"), "100");
    await userEvent.click(button("Continuar"));
    await heading("Observações (opcional)");
    await userEvent.click(button("Continuar"));
    await heading("Conferir");

    await userEvent.click(button("Cadastrar parceiro"));

    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));
    expect(onSave.mock.calls[0][0]).toMatchObject({
      name: "Pedro",
      document: "52998224725",
      pix_key: "pedro@fazenda.com.br",
      bank: { branch: "1234", number: "" },
      amount: "100",
    });
  });
});

describe("StepForm, errors from the API", () => {
  it("takes the person to the step of a field the API refused, focusing it and marking the step", async () => {
    renderStepForm(
      refuseWith(
        new ApiError({ status: 422, code: "invalid", message: "Agência inválida.", field: "bank.branch" }),
      ),
    );
    await save();

    await heading("A conta");
    await waitFor(() => expect(textbox("Agência")).toHaveFocus());
    expect(textbox("Agência")).toHaveAccessibleDescription("Agência inválida.");
    expect(politeStatus()).toHaveTextContent("Voltamos para a etapa 2, A conta: corrija o campo marcado.");
    expect(textbox("Chave PIX")).toHaveValue("");
    expect(button("Continuar")).toBeEnabled();
  });

  it("takes the person to the step of a field the API names differently, by the spec's map", async () => {
    renderStepForm({
      ...refuseWith(
        new ApiError({ status: 422, code: "invalid", message: "CPF inválido.", field: "titular.documento" }),
      ),
      apiErrors: { fields: { "titular.documento": "document" } },
    });
    await save();

    await heading("O parceiro");
    await waitFor(() => expect(textbox("CPF ou CNPJ")).toHaveFocus());
    expect(textbox("CPF ou CNPJ")).toHaveAccessibleDescription("CPF inválido.");
  });

  it("takes the person to the step of a business code that has a field", async () => {
    renderStepForm({
      ...refuseWith(
        new ApiError({ status: 409, code: "amount_not_allowed", message: "Valor acima do permitido." }),
      ),
      apiErrors: { codes: { amount_not_allowed: "amount" } },
    });
    await save();

    await heading("O valor");
    await waitFor(() => expect(textbox("Valor")).toHaveFocus());
    expect(textbox("Valor")).toHaveAccessibleDescription("Valor acima do permitido.");
    expect(politeStatus()).toHaveTextContent("Voltamos para a etapa 3, O valor: corrija o campo marcado.");
  });

  it("marks the other steps that still have errors", async () => {
    renderStepForm({
      defaults: FILLED,
      onSave: vi.fn().mockRejectedValue(
        new ApiError({ status: 422, code: "invalid", message: "Nome já usado.", field: "name" }),
      ),
    });
    await save();

    await heading("O parceiro");
    expect(textbox("Nome")).toHaveAccessibleDescription("Nome já usado.");
    expect(within(stepsNav()).getAllByRole("listitem")[0]).toHaveTextContent("O parceiro, etapa 1 de 5, atual");
  });

  it("shows a field the form has no step for as an alert at the top, keeping what was typed", async () => {
    renderStepForm(
      refuseWith(new ApiError({ status: 422, code: "invalid", message: "Dado recusado.", field: "campo_fantasma" })),
    );
    await save();

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Dado recusado.");
    await waitFor(() => expect(alert).toHaveFocus());
    expect(screen.getByRole("heading", { level: 2 })).toHaveTextContent("Conferir");
    expect(button("Cadastrar parceiro")).toBeEnabled();
  });

  it("shows a 422 with no field as an alert at the top", async () => {
    renderStepForm(
      refuseWith(new ApiError({ status: 422, code: "invalid", message: "Os dados não fecham.", field: null })),
    );
    await save();

    expect(await screen.findByRole("alert")).toHaveTextContent("Os dados não fecham.");
    expect(screen.getByRole("heading", { level: 2 })).toHaveTextContent("Conferir");
  });

  it.each([
    ["a server failure", new ApiError({ status: 500, code: "internal", message: "Erro interno. Tente novamente." }), "Erro interno. Tente novamente."],
    ["a missing permission", new ApiError({ status: 403, code: "forbidden", message: "Você não tem permissão para esta ação." }), "Você não tem permissão para esta ação."],
    ["a conflict without a field", new ApiError({ status: 409, code: "conflict", message: "Já existe um parceiro com este documento." }), "Já existe um parceiro com este documento."],
    ["a record that is gone", new ApiError({ status: 404, code: "not_found", message: "Registro não encontrado." }), "Registro não encontrado."],
    ["the network failing", new TypeError("Failed to fetch"), null],
  ])("shows %s in a toast and stays on the last step with everything typed", async (_name, error, message) => {
    const toast = vi.spyOn(notify, "error").mockReturnValue(1);
    renderStepForm(refuseWith(error));
    await save();

    await waitFor(() => expect(toast).toHaveBeenCalledTimes(1));
    if (message) expect(toast).toHaveBeenCalledWith(message);
    expect(screen.getByRole("heading", { level: 2 })).toHaveTextContent("Conferir");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(button("Cadastrar parceiro")).toBeEnabled();
    await userEvent.click(button("Editar etapa O parceiro"));
    await heading("O parceiro");
    expect(textbox("Nome")).toHaveValue("Pedro");
    expect(textbox("CPF ou CNPJ")).toHaveValue("52998224725");
  });

  it("leaves a 401 to the shell: no toast, no alert, and the person stays with the draft", async () => {
    const toast = vi.spyOn(notify, "error").mockReturnValue(1);
    renderStepForm({
      defaults: FILLED,
      onSave: vi.fn().mockRejectedValue(
        new ApiError({ status: 401, code: "unauthenticated", message: "Sua sessão terminou." }),
      ),
    });
    await dirtyAtReview();
    await userEvent.click(button("Cadastrar parceiro"));

    await waitFor(() => expect(button("Cadastrar parceiro")).toBeEnabled());
    expect(toast).not.toHaveBeenCalled();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2 })).toHaveTextContent("Conferir");
    window.dispatchEvent(new Event("pagehide"));
    expect(JSON.parse(window.sessionStorage.getItem(harnessKey()) ?? "{}")).toMatchObject({
      values: { name: "Pedro Silva", amount: "100" },
    });
  });

  it("keeps the draft after an error, so a reload does not lose the answers", async () => {
    const toast = vi.spyOn(notify, "error").mockReturnValue(1);
    const { unmount } = renderStepForm({
      defaults: FILLED,
      onSave: vi.fn().mockRejectedValue(new TypeError("Failed to fetch")),
    });
    await dirtyAtReview();
    await userEvent.click(button("Cadastrar parceiro"));
    await waitFor(() => expect(toast).toHaveBeenCalled());

    unmount();

    expect(JSON.parse(window.sessionStorage.getItem(harnessKey()) ?? "{}")).toMatchObject({
      values: { name: "Pedro Silva", amount: "100" },
    });
  });
});

describe("StepForm, fixing a field after Continuar refused", () => {
  it("clears the message of a field while the correct value is typed", async () => {
    renderStepForm();
    await heading("O parceiro");
    await userEvent.click(button("Continuar"));
    await waitFor(() => expect(textbox("Nome")).toHaveAccessibleDescription("Informe o nome."));

    await userEvent.type(textbox("Nome"), "Pedro");

    await waitFor(() => expect(textbox("Nome")).not.toHaveAccessibleDescription("Informe o nome."));
  });

  it("clears the message of the field the review sent the person back to, while the value is typed", async () => {
    window.sessionStorage.setItem(
      harnessKey(),
      JSON.stringify(storedHarnessDraft({ step: "notas", furthest: "notas" })),
    );
    renderStepForm();
    await heading("Observações (opcional)");
    await userEvent.click(button("Continuar"));
    await heading("O parceiro");
    await waitFor(() => expect(textbox("CPF ou CNPJ")).toHaveFocus());
    expect(textbox("CPF ou CNPJ")).toHaveAccessibleDescription("Informe um CPF ou CNPJ.");

    await userEvent.keyboard("52998224725");

    await waitFor(() => expect(textbox("CPF ou CNPJ")).not.toHaveAccessibleDescription("Informe um CPF ou CNPJ."));
  });
});

describe("StepForm, the notice of a restored draft", () => {
  it("gives the time the draft was kept in Brasília time, as dd/MM/yyyy at HH:mm", async () => {
    window.sessionStorage.setItem(
      harnessKey(),
      JSON.stringify(storedHarnessDraft({ savedAt: "2026-10-17T17:32:00.000Z" })),
    );

    vi.useFakeTimers({ shouldAdvanceTime: true, now: new Date("2026-10-17T18:00:00Z"), toFake: ["Date"] });
    try {
      renderStepForm();
      await heading("O valor");

      expect(screen.getByText("Guardado em 17/10/2026 às 14:32.")).toBeInTheDocument();
    } finally {
      vi.useRealTimers();
    }
  });

  it("is a status for a screen reader that names no value, only the step", async () => {
    window.sessionStorage.setItem(harnessKey(), JSON.stringify(storedHarnessDraft({ step: "conta", furthest: "conta" })));
    renderStepForm();
    await heading("A conta");

    expect(politeStatus()).toHaveTextContent("Recuperamos o que você digitou. Etapa 2 de 5: A conta.");
    expect(politeStatus()).not.toHaveTextContent("Pedro");
    const notice = screen.getByText("Recuperamos o que você digitou.").closest("[role=status]");
    expect(notice).toHaveTextContent("Começar de novo");
  });

  it("stays above the step it opened on and leaves with the next step", async () => {
    window.sessionStorage.setItem(harnessKey(), JSON.stringify(storedHarnessDraft({ step: "conta", furthest: "conta" })));
    renderStepForm();
    await heading("A conta");
    const notice = screen.getByText("Recuperamos o que você digitou.");
    const title = screen.getByRole("heading", { level: 2, name: "A conta" });
    expect(notice.compareDocumentPosition(title) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();

    await userEvent.click(button("Continuar"));

    await heading("O valor");
    expect(screen.queryByText("Recuperamos o que você digitou.")).not.toBeInTheDocument();
  });
});

describe("StepForm, a restored draft that needs a field typed again", () => {
  it("names the step that has the missing field when Continuar reaches the review", async () => {
    window.sessionStorage.setItem(
      harnessKey(),
      JSON.stringify(
        storedHarnessDraft({
          step: "notas",
          furthest: "notas",
          values: { name: "Pedro", later: false, amount: "", notes: "" },
        }),
      ),
    );
    renderStepForm();
    await heading("Observações (opcional)");

    await userEvent.click(button("Continuar"));

    await heading("O parceiro");
    expect(politeStatus()).toHaveTextContent("Voltamos para a etapa 1, O parceiro: corrija o campo marcado.");
    expect(textbox("CPF ou CNPJ")).toHaveAccessibleDescription("Informe um CPF ou CNPJ.");
    const items = within(stepsNav()).getAllByRole("listitem");
    expect(items[2]).toHaveTextContent("O valor, etapa 3 de 5, com erro");
    expect(within(items[2]).getByRole("button")).toBeInTheDocument();
  });

  it("catches the missing field when the draft was on the review and the person saves from there", async () => {
    window.sessionStorage.setItem(
      harnessKey(),
      JSON.stringify(storedHarnessDraft({ step: "conferir", furthest: "conferir" })),
    );
    const onSave = vi.fn();
    renderStepForm({ onSave });
    await heading("Conferir");
    expect(screen.getByText("Documento", { selector: "dt" }).nextElementSibling).toHaveTextContent("não informado");

    await userEvent.click(button("Cadastrar parceiro"));

    await heading("O parceiro");
    expect(onSave).not.toHaveBeenCalled();
    expect(politeStatus()).toHaveTextContent("Voltamos para a etapa 1, O parceiro: corrija o campo marcado.");
    await waitFor(() => expect(textbox("CPF ou CNPJ")).toHaveFocus());
    expect(textbox("CPF ou CNPJ")).toHaveAccessibleDescription("Informe um CPF ou CNPJ.");
  });

  it.each([
    ["Voltar", async () => {
      await userEvent.tab();
      await userEvent.click(button("Voltar"));
    }],
    ["the list of steps", async () => {
      await userEvent.tab();
      await userEvent.click(button("O parceiro, etapa 1 de 5, com erro"));
    }],
  ])("loses the mark of a step as soon as its fields are valid again, leaving by %s", async (_name, leave) => {
    window.sessionStorage.setItem(
      harnessKey(),
      JSON.stringify(
        storedHarnessDraft({
          step: "notas",
          furthest: "notas",
          values: { name: "Pedro", later: false, amount: "", notes: "" },
        }),
      ),
    );
    renderStepForm();
    await heading("Observações (opcional)");
    await userEvent.click(button("Continuar"));
    await heading("O parceiro");

    await userEvent.click(button("O valor, etapa 3 de 5, com erro"));
    await heading("O valor");
    await userEvent.type(textbox("Valor"), "100");
    await leave();

    await waitFor(() =>
      expect(within(stepsNav()).getAllByRole("listitem")[2]).not.toHaveTextContent("com erro"),
    );
  });

  it("shows a step as done only when what it holds is valid, even after its sensitive field was dropped", async () => {
    window.sessionStorage.setItem(
      harnessKey(),
      JSON.stringify(storedHarnessDraft({ step: "valor", furthest: "valor" })),
    );
    renderStepForm();
    await heading("O valor");

    const items = within(stepsNav()).getAllByRole("listitem");

    expect(items[0]).not.toHaveTextContent("O parceiro, etapa 1 de 5, concluída");
  });
});

describe("StepForm as the edit page", () => {
  it("drops a section that does not apply, and keeps no draft", async () => {
    renderStepForm({ mode: "page" });
    expect(screen.getAllByRole("heading", { level: 2 }).map((item) => item.textContent)).toContain("O valor");

    await userEvent.type(textbox("Nome"), "Pedro");
    await userEvent.click(screen.getByRole("checkbox", { name: "Definir depois" }));

    await waitFor(() =>
      expect(screen.getAllByRole("heading", { level: 2 }).map((item) => item.textContent)).not.toContain("O valor"),
    );
    window.dispatchEvent(new Event("pagehide"));
    expect(window.sessionStorage.length).toBe(0);
    expect(screen.queryByRole("navigation", { name: "Etapas" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Continuar" })).not.toBeInTheDocument();
  });

  it("says nothing about a draft, even when one is stored", async () => {
    window.sessionStorage.setItem(harnessKey(), JSON.stringify(storedHarnessDraft()));

    renderStepForm({ mode: "page" });

    expect(await screen.findByRole("button", { name: "Salvar" })).toBeInTheDocument();
    expect(screen.queryByText("Recuperamos o que você digitou.")).not.toBeInTheDocument();
    expect(textbox("Nome")).toHaveValue("");
  });
});
