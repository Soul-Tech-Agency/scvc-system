import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import {
  ACTIVE_COMPANY_KEY,
  setActiveCompanyId,
  subscribeActiveCompany,
} from "@/lib/active-company";
import { clearAllDrafts, DRAFT_PREFIX } from "@/lib/drafts";
import {
  HARNESS_COMPANY,
  HARNESS_OTHER_COMPANY,
  HARNESS_FILLED,
  dirtyAtReview,
  harnessKey,
  relaxTimeouts,
  renderStepForm,
  storedHarnessDraft,
} from "@/test/step-form-harness";

relaxTimeouts();

const heading = (name: string) => screen.findByRole("heading", { level: 2, name });
const textbox = (name: string | RegExp) => screen.getByRole("textbox", { name });

function draftKeysInTab(): string[] {
  const keys: string[] = [];
  for (let index = 0; index < window.sessionStorage.length; index += 1) {
    const key = window.sessionStorage.key(index);
    if (key?.startsWith(DRAFT_PREFIX)) keys.push(key);
  }
  return keys;
}

async function typeName() {
  await heading("O parceiro");
  await userEvent.type(textbox("Nome"), "Pedro");
}

describe("the draft when the person saves, leaves, or closes the tab", () => {
  it("is cleared by a save with another to follow, and a new one starts at the next change", async () => {
    const onSave = vi.fn();
    renderStepForm({ onSave, withAnother: true, defaults: HARNESS_FILLED });
    await dirtyAtReview();
    window.dispatchEvent(new Event("pagehide"));
    expect(draftKeysInTab()).toEqual([harnessKey()]);

    await userEvent.click(screen.getAllByRole("button", { name: "Salvar e cadastrar outro" })[0]);

    await waitFor(() => expect(onSave).toHaveBeenCalledWith(expect.anything(), { another: true }));
    await heading("O parceiro");
    expect(draftKeysInTab()).toEqual([]);
    await userEvent.type(textbox("Nome"), "Paulo");
    window.dispatchEvent(new Event("pagehide"));
    expect(JSON.parse(window.sessionStorage.getItem(harnessKey()) ?? "{}")).toMatchObject({
      step: "parceiro",
      values: { name: "Paulo" },
    });
  });

  it("is not written again after a save that leaves the page", async () => {
    const onSave = vi.fn();
    const { unmount } = renderStepForm({ onSave, defaults: HARNESS_FILLED });
    await dirtyAtReview();
    window.dispatchEvent(new Event("pagehide"));

    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(draftKeysInTab()).toEqual([]));
    unmount();
    window.dispatchEvent(new Event("pagehide"));

    expect(draftKeysInTab()).toEqual([]);
  });

  it("is kept when the person leaves without discarding, by a link, the breadcrumb, or Back", async () => {
    const { unmount } = renderStepForm();
    await typeName();

    unmount();

    expect(draftKeysInTab()).toEqual([harnessKey()]);
  });

  it("is not written while the request is running", async () => {
    let release: () => void = () => undefined;
    const onSave = vi.fn(
      () =>
        new Promise<void>((resolve) => {
          release = resolve;
        }),
    );
    renderStepForm({ onSave, defaults: HARNESS_FILLED });
    await dirtyAtReview();
    await waitFor(() => expect(draftKeysInTab()).toEqual([harnessKey()]), { timeout: 3_000 });
    window.sessionStorage.clear();

    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    await waitFor(() => expect(onSave).toHaveBeenCalled());
    window.dispatchEvent(new Event("pagehide"));
    await new Promise((resolve) => setTimeout(resolve, 1_200));

    expect(draftKeysInTab()).toEqual([]);
    await act(async () => release());
  });

  it("asks the browser to warn before the tab closes only while something was typed", async () => {
    renderStepForm();
    await heading("O parceiro");
    const clean = new Event("beforeunload", { cancelable: true });
    window.dispatchEvent(clean);
    expect(clean.defaultPrevented).toBe(false);

    await userEvent.type(textbox("Nome"), "Pedro");

    const dirty = new Event("beforeunload", { cancelable: true });
    window.dispatchEvent(dirty);
    expect(dirty.defaultPrevented).toBe(true);
  });

  it("stops asking the browser to warn once the record was saved", async () => {
    const onSave = vi.fn();
    renderStepForm({ onSave, defaults: HARNESS_FILLED });
    await dirtyAtReview();

    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));

    await waitFor(() => {
      const event = new Event("beforeunload", { cancelable: true });
      window.dispatchEvent(event);
      expect(event.defaultPrevented).toBe(false);
    });
  });

  it("clears the draft and leaves at once from Cancelar when the form was never changed", async () => {
    window.sessionStorage.setItem(harnessKey(), "{}");
    const onCancel = vi.fn();
    renderStepForm({ onCancel });
    await heading("O parceiro");

    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));

    expect(onCancel).toHaveBeenCalledTimes(1);
    expect(draftKeysInTab()).toEqual([]);
  });

  it("keeps the draft when the person answers Continuar editando to the discard question", async () => {
    const onCancel = vi.fn();
    renderStepForm({ onCancel });
    await typeName();
    window.dispatchEvent(new Event("pagehide"));

    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Continuar editando" }));

    expect(onCancel).not.toHaveBeenCalled();
    expect(draftKeysInTab()).toEqual([harnessKey()]);
    expect(textbox("Nome")).toHaveValue("Pedro");
  });

  it("keeps the draft when the person answers Continuar editando to Começar de novo", async () => {
    window.sessionStorage.setItem(
      harnessKey(),
      JSON.stringify(storedHarnessDraft({ step: "parceiro", furthest: "parceiro" })),
    );
    renderStepForm();
    await heading("O parceiro");

    await userEvent.click(screen.getByRole("button", { name: "Começar de novo" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Começar de novo?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Continuar editando" }));

    expect(textbox("Nome")).toHaveValue("Pedro");
    expect(draftKeysInTab()).toEqual([harnessKey()]);
    expect(screen.getByText("Recuperamos o que você digitou.")).toBeInTheDocument();
  });
});

describe("the draft when the session or the company ends under an open form", () => {
  it("is not written again when the form unmounts after Sair cleared every draft", async () => {
    const { unmount } = renderStepForm();
    await typeName();
    window.dispatchEvent(new Event("pagehide"));
    expect(draftKeysInTab()).toEqual([harnessKey()]);

    act(() => clearAllDrafts());
    unmount();

    expect(draftKeysInTab()).toEqual([]);
  });

  it("is not written again when the tab goes to the background after Sair cleared every draft", async () => {
    renderStepForm();
    await typeName();
    window.dispatchEvent(new Event("pagehide"));

    act(() => clearAllDrafts());
    window.dispatchEvent(new Event("pagehide"));

    expect(draftKeysInTab()).toEqual([]);
  });

  it("never writes what was typed in one company under the key of the next one", async () => {
    setActiveCompanyId(HARNESS_COMPANY.id);
    const { unmount, switchCompany } = renderStepForm();
    await typeName();
    window.dispatchEvent(new Event("pagehide"));
    expect(draftKeysInTab()).toEqual([harnessKey(HARNESS_COMPANY)]);

    act(() => {
      setActiveCompanyId(HARNESS_OTHER_COMPANY.id);
      switchCompany(HARNESS_OTHER_COMPANY);
    });
    unmount();

    expect(draftKeysInTab()).toEqual([]);
  });

  it("does not write a draft for the next company a second after the company changed", async () => {
    setActiveCompanyId(HARNESS_COMPANY.id);
    const { switchCompany } = renderStepForm();
    await typeName();

    act(() => {
      setActiveCompanyId(HARNESS_OTHER_COMPANY.id);
      switchCompany(HARNESS_OTHER_COMPANY);
    });
    await new Promise((resolve) => setTimeout(resolve, 1_500));

    expect(draftKeysInTab()).toEqual([]);
  });

  it("clears the drafts of the company that was left when another tab changes the company", () => {
    window.sessionStorage.setItem(harnessKey(HARNESS_COMPANY), "{}");
    window.sessionStorage.setItem(harnessKey(HARNESS_OTHER_COMPANY), "{}");
    const unsubscribe = subscribeActiveCompany(() => undefined);

    window.dispatchEvent(
      new StorageEvent("storage", {
        key: ACTIVE_COMPANY_KEY,
        oldValue: HARNESS_COMPANY.id,
        newValue: HARNESS_OTHER_COMPANY.id,
      }),
    );
    unsubscribe();

    expect(draftKeysInTab()).toEqual([harnessKey(HARNESS_OTHER_COMPANY)]);
  });

  it("keeps the drafts when another tab only chooses the same company again", () => {
    window.sessionStorage.setItem(harnessKey(HARNESS_COMPANY), "{}");
    const unsubscribe = subscribeActiveCompany(() => undefined);

    window.dispatchEvent(
      new StorageEvent("storage", {
        key: ACTIVE_COMPANY_KEY,
        oldValue: HARNESS_COMPANY.id,
        newValue: HARNESS_COMPANY.id,
      }),
    );
    unsubscribe();

    expect(draftKeysInTab()).toEqual([harnessKey(HARNESS_COMPANY)]);
  });

  it("keeps the draft of the same company when the same id is chosen again", async () => {
    setActiveCompanyId(HARNESS_COMPANY.id);
    renderStepForm();
    await typeName();
    window.dispatchEvent(new Event("pagehide"));

    act(() => setActiveCompanyId(HARNESS_COMPANY.id));

    expect(draftKeysInTab()).toEqual([harnessKey(HARNESS_COMPANY)]);
  });

  it("clears the draft of the company that was left, and keeps the one of the form still open there", async () => {
    setActiveCompanyId(HARNESS_COMPANY.id);
    renderStepForm();
    await typeName();
    window.dispatchEvent(new Event("pagehide"));
    window.sessionStorage.setItem(harnessKey(HARNESS_OTHER_COMPANY, "outro-formulario"), "{}");

    act(() => setActiveCompanyId(HARNESS_OTHER_COMPANY.id));

    expect(draftKeysInTab()).toEqual([harnessKey(HARNESS_OTHER_COMPANY, "outro-formulario")]);
    await waitFor(() => expect(textbox("Nome")).toHaveValue("Pedro"));
  });
});
