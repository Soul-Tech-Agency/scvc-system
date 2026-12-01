import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { anIntegrationKey } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { KEY_CATALOG, SCALE_KEY_SECRET } from "../test/integration-key-factories";
import { IntegrationKeyCreatePage } from "./integration-key-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const SECRET_PART = "q8ZkR2w1x9VbN3mP0aYtLcE7uJ5sHdG4iKoQrTfWzA1b";
const CONSOLE_METHODS = ["log", "info", "warn", "error", "debug"] as const;

function serveCreate() {
  server.use(
    http.get("/permissions", ({ response }) => response(200).json({ data: KEY_CATALOG, implied: {}, not_configured: [] })),
    http.post("/integration-keys", ({ response }) =>
      response(201).json({ data: anIntegrationKey(), key: SCALE_KEY_SECRET }),
    ),
  );
}

function spyOnConsole() {
  return CONSOLE_METHODS.map((method) => vi.spyOn(console, method).mockImplementation(() => undefined));
}

function printed(spies: ReturnType<typeof spyOnConsole>): string {
  return JSON.stringify(spies.flatMap((spy) => spy.mock.calls.map((call) => call.map(String))));
}

async function createAndOpenTheKey() {
  userEvent.setup();
  serveCreate();
  const rendered = renderInCompany(<IntegrationKeyCreatePage />);
  await userEvent.type(screen.getByRole("textbox", { name: "Nome da chave" }), "Automação da balança");
  await userEvent.click(await screen.findByRole("checkbox", { name: "Criar Tickets" }));
  await userEvent.click(screen.getByRole("button", { name: "Criar chave" }));
  const dialog = await screen.findByRole("dialog", { name: "Chave criada" });
  return { ...rendered, dialog };
}

function everythingTheAppRemembers(queryClient: ReturnType<typeof renderInCompany>["queryClient"]) {
  return JSON.stringify({
    queries: queryClient.getQueryCache().getAll().map((query) => ({
      key: query.queryKey,
      state: query.state,
      meta: query.meta,
    })),
    mutations: queryClient.getMutationCache().getAll().map((mutation) => ({
      key: mutation.options.mutationKey,
      state: mutation.state,
      meta: mutation.meta,
    })),
    local: { ...window.localStorage },
    session: { ...window.sessionStorage },
    cookie: document.cookie,
    address: window.location.href,
    history: window.history.state,
  });
}

describe("The full key of an integration key", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("lives only in the dialog: not in the address, the caches, the storage, or the console", async () => {
    const logs = spyOnConsole();
    const { queryClient, dialog } = await createAndOpenTheKey();

    expect(within(dialog).getByRole("textbox", { name: "Chave de integração" })).toHaveValue(
      SCALE_KEY_SECRET,
    );
    expect(everythingTheAppRemembers(queryClient)).not.toContain(SECRET_PART);
    expect(printed(logs)).not.toContain(SECRET_PART);
    expect(router.push).not.toHaveBeenCalled();
    expect(router.replace).not.toHaveBeenCalled();
  });

  it("is gone from the page, the caches, and the console after Concluir", async () => {
    const logs = spyOnConsole();
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const { queryClient, dialog } = await createAndOpenTheKey();

    await userEvent.click(
      within(dialog).getByRole("checkbox", { name: "Guardei a chave em um lugar seguro" }),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Concluir" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(document.documentElement.outerHTML).not.toContain(SECRET_PART);
    expect(document.body.textContent).not.toContain(SECRET_PART);
    expect(screen.queryByDisplayValue(SCALE_KEY_SECRET)).not.toBeInTheDocument();
    expect(everythingTheAppRemembers(queryClient)).not.toContain(SECRET_PART);
    expect(printed(logs)).not.toContain(SECRET_PART);
    expect(JSON.stringify(success.mock.calls)).not.toContain(SECRET_PART);
    expect(router.push).toHaveBeenCalledTimes(1);
    expect(router.push).toHaveBeenCalledWith("/chaves-de-integracao");
  });

  it("makes the browser warn before leaving while it is shown and not afterwards", async () => {
    const { dialog } = await createAndOpenTheKey();

    const whileShown = new Event("beforeunload", { cancelable: true });
    window.dispatchEvent(whileShown);
    expect(whileShown.defaultPrevented).toBe(true);

    await userEvent.click(
      within(dialog).getByRole("checkbox", { name: "Guardei a chave em um lugar seguro" }),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Concluir" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    const afterwards = new Event("beforeunload", { cancelable: true });
    window.dispatchEvent(afterwards);
    expect(afterwards.defaultPrevented).toBe(false);
  });

  it("does not close the dialog with Esc, a click outside, or Enter on the page behind", async () => {
    const { dialog } = await createAndOpenTheKey();

    await userEvent.keyboard("{Escape}");
    fireEvent.pointerDown(document.body);
    await userEvent.keyboard("{Enter}");

    expect(screen.getByRole("dialog", { name: "Chave criada" })).toBe(dialog);
    expect(within(dialog).getByRole("button", { name: "Concluir" })).toBeDisabled();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("lets Concluir depend only on the checkbox, even when the clipboard is blocked", async () => {
    const { dialog } = await createAndOpenTheKey();
    vi.spyOn(navigator.clipboard, "writeText").mockRejectedValue(new Error("blocked"));

    await userEvent.click(within(dialog).getByRole("button", { name: "Copiar chave" }));
    expect(
      await within(dialog).findByText("Não foi possível copiar. Selecione a chave e copie."),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Concluir" })).toBeDisabled();

    await userEvent.click(
      within(dialog).getByRole("checkbox", { name: "Guardei a chave em um lugar seguro" }),
    );

    expect(within(dialog).getByRole("button", { name: "Concluir" })).toBeEnabled();
    expect(within(dialog).getByRole("textbox", { name: "Chave de integração" })).toHaveValue(
      SCALE_KEY_SECRET,
    );
  });

  it("tells the person to copy by hand when the browser has no clipboard at all", async () => {
    const { dialog } = await createAndOpenTheKey();
    const original = Object.getOwnPropertyDescriptor(navigator, "clipboard");
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: undefined });

    try {
      await userEvent.click(within(dialog).getByRole("button", { name: "Copiar chave" }));

      expect(
        await within(dialog).findByText("Não foi possível copiar. Selecione a chave e copie."),
      ).toBeInTheDocument();
      expect(within(dialog).getByRole("textbox", { name: "Chave de integração" })).toHaveValue(
        SCALE_KEY_SECRET,
      );
    } finally {
      if (original) Object.defineProperty(navigator, "clipboard", original);
    }
  });

  it("can be selected whole with the keyboard from the key block", async () => {
    const { dialog } = await createAndOpenTheKey();

    await userEvent.keyboard("{Shift>}{Tab}{/Shift}");
    const block = within(dialog).getByRole("textbox", { name: "Chave de integração" });
    expect(block).toHaveFocus();
    await userEvent.keyboard("{Control>}a{/Control}");

    expect(block).toBeInstanceOf(HTMLTextAreaElement);
    const textarea = block as HTMLTextAreaElement;
    expect(textarea.selectionEnd - textarea.selectionStart).toBe(SCALE_KEY_SECRET.length);
    expect(textarea.readOnly).toBe(true);
  });

  it("sends the focus back to the page heading when Concluir closes the dialog", async () => {
    const { dialog } = await createAndOpenTheKey();

    await userEvent.click(
      within(dialog).getByRole("checkbox", { name: "Guardei a chave em um lugar seguro" }),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Concluir" }));

    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 1, name: "Nova chave" })).toHaveFocus(),
    );
  });

  it("keeps the copy button's name equal to its visible text, and announces the copy politely", async () => {
    const { dialog } = await createAndOpenTheKey();
    const write = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue(undefined);

    const button = within(dialog).getByRole("button", { name: "Copiar chave" });
    expect(button).toHaveTextContent("Copiar chave");
    await userEvent.click(button);

    const copied = await within(dialog).findByRole("button", { name: "Chave copiada" });
    expect(copied).toHaveTextContent("Chave copiada");
    expect(write).toHaveBeenCalledWith(SCALE_KEY_SECRET);
    expect(within(dialog).getByText("Chave copiada para a área de transferência.")).toHaveAttribute(
      "aria-live",
      "polite",
    );
  });
});
