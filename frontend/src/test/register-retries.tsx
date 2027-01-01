import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import type { ReactElement } from "react";
import { describe, expect, it, onTestFinished, vi } from "vitest";

import { ActiveCompanyProvider, type ActiveCompany } from "@/lib/account/active-company-context";
import { accountKeys } from "@/lib/account/keys";
import { setActiveCompanyId } from "@/lib/active-company";
import { KEY_LIFE_MS, OLD_ATTEMPT_MESSAGE } from "@/lib/api/register-key";
import { notify } from "@/lib/notify";

import { aCompany, errorBody } from "./factories";
import { http } from "./msw/http";
import { server } from "./msw/server";
import { router } from "./navigation";
import { renderInCompany, restrictedTo } from "./render";

export const LOST =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";
export const ALREADY_SAVED = "Este registro já tinha sido salvo. Nada foi duplicado.";
export const REUSED = "O registro anterior já foi salvo. Confira na lista antes de registrar outro.";
export const REMOVED = "Este registro já tinha sido salvo e depois foi removido. Para registrar outra vez, toque em Registrar outro.";
const CONFIRM = "Confirme para registrar.";

type Body = Record<string, unknown>;
type Sent = { key: string | null; company: string | null; body: Body };
type RegisterPath =
  | "/purchases"
  | "/employee-payments"
  | "/input-purchases"
  | "/freights"
  | "/fixations"
  | "/movements"
  | "/grain-debts/charge"
  | "/invoices"
  | "/titles/{id}/not-charged"
  | "/titles/{id}/advance-deductions"
  | "/manual-tickets"
  | "/field-applications"
  | "/harvest-records"
  | "/contracts"
  | "/contracts/{id}/advances"
  | "/contracts/{id}/advances/link"
  | "/contracts/{id}/advance-returns"
  | "/partner-contracts"
  | "/service-contracts"
  | "/shareholder-reference-prices"
  | "/partners"
  | "/purchase-requests"
  | "/purchase-requests/{id}/quotes"
  | "/tasks"
  | "/observations"
  | "/routines"
  | "/employees/{id}/time-punches";
type Confirmation = { flag: string; code: string; button: string };

function partsOf(form: FormData): Body {
  return Object.fromEntries(
    [...form.entries()].map(([name, value]) => [name, typeof value === "string" ? value : value.name]),
  );
}

export function serveRegister(path: RegisterPath, data: Body, confirmation?: Confirmation) {
  const world = {
    sent: [] as Sent[],
    saved: new Map<string, string>(),
    answers: true,
    resent: false,
    removed: false,
    needsConfirmation: false,
    replay: {} as Body,
    wait: Promise.resolve(),
  };
  server.use(
    http.post(path, async ({ request, response }) => {
      const key = String(request.headers.get("Idempotency-Key"));
      const multipart = request.headers.get("Content-Type")?.startsWith("multipart/");
      const body = multipart ? partsOf(await request.formData()) : ((await request.json()) as Body);
      const text = JSON.stringify(body);
      world.sent.push({ key, company: request.headers.get("X-Company-Id"), body });
      await world.wait;
      if (world.resent) world.saved.set(key, text);
      const earlier = world.saved.get(key);
      const reply = (status: number, json: unknown) =>
        response.untyped(world.answers ? Response.json(json, { status }) : HttpResponse.error());
      if (earlier !== undefined) {
        if (world.removed) return reply(422, errorBody("idempotency_record_removed", REMOVED));
        if (earlier !== text) return reply(422, errorBody("idempotency_key_reused", REUSED));
        return reply(200, { ...data, ...world.replay });
      }
      if (world.needsConfirmation && confirmation && body[confirmation.flag] !== true) {
        return response.untyped(Response.json(errorBody(confirmation.code, CONFIRM), { status: 422 }));
      }
      world.saved.set(key, text);
      return reply(201, data);
    }),
  );
  return world;
}

export function formAlert(): HTMLElement {
  const alert = screen.getAllByRole("alert").find((each) => each.hasAttribute("data-form-alert"));
  if (!alert) throw new Error("No alert of the form");
  return alert;
}

export type World = ReturnType<typeof serveRegister>;

export async function choose(field: string, option: string) {
  await userEvent.click(await screen.findByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

export const type = async (field: string, text: string) => {
  const box = screen.getByRole("textbox", { name: field });
  await userEvent.clear(box);
  await userEvent.type(box, text);
};

export const press = async (name: string) => userEvent.click((await screen.findAllByRole("button", { name }))[0]);

export type RegisterCase = {
  path: RegisterPath;
  data: Body;
  page: ReactElement;
  submit: string;
  done: string;
  link: { name: string; href: string } | null;
  withoutList?: readonly string[];
  trail?: string;
  detail: string | null;
  repeated?: string;
  cached?: readonly unknown[];
  list: string | null;
  another: string | null;
  cleared?: string;
  steps?: boolean;
  confirmation?: Confirmation;
  refreshed: readonly (readonly unknown[])[];
  serve: () => void;
  fill: () => Promise<void>;
  edit: () => Promise<void>;
};

const cleared = (form: RegisterCase) => form.cleared ?? "Formulário limpo.";

function expectLink({ link }: RegisterCase) {
  if (link) expect(screen.getByRole("link", { name: link.name })).toHaveAttribute("href", link.href);
}

export function open(ui: ReactElement, membership?: ActiveCompany["membership"]) {
  return renderInCompany(<NuqsTestingAdapter hasMemory>{ui}</NuqsTestingAdapter>, {
    company: aCompany({ id: "c1", kind: "grain_merchant" }),
    userId: "u1",
    ...(membership ? { membership } : {}),
  });
}

export function expectTrailWithoutLink(label: string) {
  const trail = within(screen.getByRole("navigation", { name: "Trilha de navegação" }));
  expect(trail.getByText(label)).toBeInTheDocument();
  expect(screen.queryByRole("link", { name: label })).not.toBeInTheDocument();
}

export async function lose(world: World, submit: string) {
  world.answers = false;
  await press(submit);
  await waitFor(() => expect(formAlert()).toHaveTextContent(LOST));
  world.answers = true;
}

export async function finished(form: RegisterCase, path = form.detail) {
  if (path) await waitFor(() => expect(router.push).toHaveBeenCalledWith(path));
  else await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
}

export function hold(world: World) {
  let release: () => void = () => undefined;
  world.wait = new Promise<void>((resolve) => (release = resolve));
  return () => release();
}

export function describeRegisterRetries(cases: readonly RegisterCase[]) {
  const each = cases.map((form) => [form.path, form] as const);
  const withAnother = cases.filter((form) => form.another).map((form) => [form.path, form] as const);
  const withPage = cases.filter((form) => form.list).map((form) => [form.path, form] as const);

  describe.each(each)("sending %s again", (_path, form) => {
    function start() {
      form.serve();
      return serveRegister(form.path, form.data);
    }

    it("says the answer was lost, reads the lists again, and the same form saves one record", async () => {
      const world = start();
      const info = vi.spyOn(notify, "info");
      const { queryClient } = open(form.page);
      await form.fill();
      const invalidate = vi.spyOn(queryClient, "invalidateQueries");
      await lose(world, form.submit);

      await waitFor(() => expect(formAlert()).toHaveFocus());
      for (const queryKey of form.refreshed) expect(invalidate).toHaveBeenCalledWith({ queryKey });
      expect(screen.queryByRole("button", { name: "Registrar outro" })).not.toBeInTheDocument();
      expect(world.sent[0].company).toBe("c1");

      await press(form.submit);
      await finished(form, form.repeated ?? form.detail);
      if (form.cached) expect(queryClient.getQueryData(form.cached)).toBeUndefined();
      expect(info).toHaveBeenCalledWith(ALREADY_SAVED);
      expect(world.sent[1]).toEqual(world.sent[0]);
      expect(world.saved.size).toBe(1);
      expect(Object.keys(window.sessionStorage).filter((name) => name.startsWith("chave_envio:"))).toEqual([]);
    });

    it("asks in a form opened again, and registers another only when asked", async () => {
      const world = start();
      const success = vi.spyOn(notify, "success");
      const first = open(form.page);
      await form.fill();
      await lose(world, form.submit);
      first.unmount();

      const { queryClient } = open(form.page);
      await form.fill();
      const invalidate = vi.spyOn(queryClient, "invalidateQueries");
      await press(form.submit);
      await waitFor(() => expect(formAlert()).toHaveTextContent(ALREADY_SAVED));
      await waitFor(() => expect(formAlert()).toHaveFocus());
      for (const queryKey of form.refreshed) expect(invalidate).toHaveBeenCalledWith({ queryKey });
      expect(router.push).not.toHaveBeenCalled();
      expectLink(form);
      await press(form.submit);
      await waitFor(() => expect(world.sent).toHaveLength(3));
      await waitFor(() => expect(formAlert()).toHaveTextContent(ALREADY_SAVED));
      expect(world.saved.size).toBe(1);

      await press("Registrar outro");
      await finished(form);
      expect(success).toHaveBeenCalledWith(form.done);
      expect(world.saved.size).toBe(2);
    });

    it("asks when the earlier try was saved with other data, and doesn't take the new one for it", async () => {
      const world = start();
      open(form.page);
      await form.fill();
      await lose(world, form.submit);
      await form.edit();
      await press(form.submit);
      await waitFor(() => expect(formAlert()).toHaveTextContent(REUSED));
      expect(world.sent[1].key).toBe(world.sent[0].key);

      world.resent = true;
      await press("Registrar outro");
      await waitFor(() => expect(formAlert()).toHaveTextContent(ALREADY_SAVED));
      expect(world.sent[2].key).not.toBe(world.sent[0].key);
      expect(router.push).not.toHaveBeenCalled();
    });

    it("asks instead of sending a pending key older than 6 days", async () => {
      const world = start();
      open(form.page);
      await form.fill();
      await lose(world, form.submit);
      vi.useFakeTimers({ toFake: ["Date"], now: Date.now() + KEY_LIFE_MS + 60_000 });
      onTestFinished(() => void vi.useRealTimers());
      await press(form.submit);
      await waitFor(() => expect(formAlert()).toHaveTextContent(OLD_ATTEMPT_MESSAGE));
      await waitFor(() => expect(formAlert()).toHaveFocus());
      expect(world.sent).toHaveLength(1);
      expectLink(form);

      await press("Registrar outro");
      await waitFor(() => expect(world.sent).toHaveLength(2));
      expect(world.sent[1].key).not.toBe(world.sent[0].key);
    });

    it("tells when the earlier record was removed", async () => {
      const world = start();
      open(form.page);
      await form.fill();
      await lose(world, form.submit);
      world.removed = true;
      await press(form.submit);
      await waitFor(() => expect(formAlert()).toHaveTextContent(REMOVED));
      expect(screen.getByRole("button", { name: "Registrar outro" })).toBeInTheDocument();
    });

    it.runIf(form.withoutList)("offers no list to who can't open it", async () => {
      const world = start();
      open(form.page, restrictedTo(...(form.withoutList ?? [])));
      await form.fill();
      world.resent = true;
      await press(form.submit);
      await waitFor(() => expect(formAlert()).toHaveTextContent(ALREADY_SAVED));
      expect(screen.getByRole("button", { name: "Registrar outro" })).toBeInTheDocument();
      expect(screen.queryByRole("link", { name: form.link?.name })).not.toBeInTheDocument();
    });

    it("tells the outcome in a toast when the form was left", async () => {
      const world = start();
      const error = vi.spyOn(notify, "error");
      const success = vi.spyOn(notify, "success");
      let release = hold(world);
      world.answers = false;
      const first = open(form.page);
      await form.fill();
      await press(form.submit);
      await waitFor(() => expect(world.sent).toHaveLength(1));
      first.unmount();
      release();
      await waitFor(() => expect(error).toHaveBeenCalledWith(LOST));
      expect(error).toHaveBeenCalledTimes(1);

      window.sessionStorage.clear();
      world.answers = true;
      release = hold(world);
      const second = open(form.page);
      await form.fill();
      await press(form.submit);
      await waitFor(() => expect(world.sent).toHaveLength(2));
      second.unmount();
      release();
      await waitFor(() => expect(success).toHaveBeenCalledWith(form.done));
      expect(router.push).not.toHaveBeenCalled();
    });
  });

  const withoutList = cases.filter((form) => form.withoutList).map((form) => [form.path, form] as const);

  describe.each(withoutList)("%s for who can't read the list", (_path, form) => {
    const start = () => {
      form.serve();
      const world = serveRegister(form.path, form.data);
      open(form.page, restrictedTo(...(form.withoutList ?? [])));
      return world;
    };

    it.each([
      ["after a success", "c1"],
      ["after a success when another tab changed the company", "c2"],
    ])("goes to the start page %s", async (_, company) => {
      const world = start();
      const success = vi.spyOn(notify, "success");
      await form.fill();
      act(() => setActiveCompanyId(company));
      await press(form.submit);
      await waitFor(() => expect(router.push).toHaveBeenCalledWith("/"));
      expect(router.push).toHaveBeenCalledTimes(1);
      expect(success).toHaveBeenCalledWith(form.done);
      expect(world.saved.size).toBe(1);
    });

    it("goes to the start page from Cancelar", async () => {
      start();
      await press("Cancelar");
      const discard = screen.queryByRole("button", { name: "Descartar" });
      if (discard) await userEvent.click(discard);
      await waitFor(() => expect(router.push).toHaveBeenCalledWith("/"));
      if (form.trail) expectTrailWithoutLink(form.trail);
    });
  });

  describe.each(withAnother)("sending %s again and starting another", (_path, form) => {
    it("clears the form after the repeated one, and the next is a new record", async () => {
      form.serve();
      const world = serveRegister(form.path, form.data);
      open(form.page);
      await form.fill();
      await lose(world, form.another ?? "");
      await press(form.another ?? "");
      expect((await screen.findAllByText(new RegExp(`^${ALREADY_SAVED} ${cleared(form)}`))).length).toBeGreaterThan(0);
      expect(world.saved.size).toBe(1);

      world.resent = true;
      await form.fill();
      await press(form.submit);
      await waitFor(() => expect(formAlert()).toHaveTextContent(ALREADY_SAVED));
      expect(world.sent[2].key).not.toBe(world.sent[0].key);
      expect(router.push).not.toHaveBeenCalled();
    });

    it("keeps the choice of another in Registrar outro", async () => {
      form.serve();
      const world = serveRegister(form.path, form.data);
      open(form.page);
      await form.fill();
      await lose(world, form.submit);
      await form.edit();
      await press(form.another ?? "");
      await waitFor(() => expect(formAlert()).toHaveTextContent(REUSED));
      await press("Registrar outro");
      expect((await screen.findAllByText(new RegExp(`^${form.done} ${cleared(form)}`))).length).toBeGreaterThan(0);
      expect(router.push).not.toHaveBeenCalled();
      expect(world.saved.size).toBe(2);

      await form.fill();
      await press(form.submit);
      await finished(form);
      expect(world.saved.size).toBe(3);
    });

    it("leaves with the main button after Registrar outro got no answer", async () => {
      form.serve();
      const world = serveRegister(form.path, form.data);
      open(form.page);
      await form.fill();
      await lose(world, form.another ?? "");
      await form.edit();
      await press(form.another ?? "");
      await waitFor(() => expect(formAlert()).toHaveTextContent(REUSED));
      await lose(world, "Registrar outro");

      await press(form.submit);
      await finished(form, form.repeated ?? form.detail);
      expect(world.saved.size).toBe(2);
    });
  });

  describe.each(withPage)("%s and another company", (_path, form) => {
    function inCompany(id: string) {
      return (
        <NuqsTestingAdapter hasMemory>
          <ActiveCompanyProvider
            value={{
              company: aCompany({ id, kind: "grain_merchant" }),
              membership: { member_id: "m1", role: "owner", permissions: [] },
              userId: "u1",
            }}
          >
            {form.page}
          </ActiveCompanyProvider>
        </NuqsTestingAdapter>
      );
    }

    it("goes to the list when another tab changed the company", async () => {
      form.serve();
      const world = serveRegister(form.path, form.data);
      const release = hold(world);
      open(form.page);
      await form.fill();
      await press(form.another ?? form.submit);
      await waitFor(() => expect(world.sent).toHaveLength(1));
      act(() => setActiveCompanyId("c2"));
      release();
      await waitFor(() => expect(router.push).toHaveBeenCalledWith(form.list));
      expect(router.push).toHaveBeenCalledTimes(1);
      expect(world.sent[0].company).toBe("c1");
    });

    it("sends for the company the form shows, also when another tab changed it before", async () => {
      form.serve();
      const world = serveRegister(form.path, form.data);
      open(form.page);
      await form.fill();
      act(() => setActiveCompanyId("c2"));
      await press(form.submit);
      await waitFor(() => expect(router.push).toHaveBeenCalledWith(form.list));
      expect(world.sent[0].company).toBe("c1");
    });

    it("starts clean in the other company, with its own key", async () => {
      form.serve();
      const world = serveRegister(form.path, form.data);
      const { rerender } = open(inCompany("c1"));
      await form.fill();
      await lose(world, form.submit);
      act(() => setActiveCompanyId("c2"));
      rerender(<NuqsTestingAdapter hasMemory>{inCompany("c2")}</NuqsTestingAdapter>);
      await waitFor(() => expect(document.querySelector("[data-form-alert]")).not.toBeInTheDocument());
      await form.fill();
      await press(form.submit);
      await waitFor(() => expect(world.sent).toHaveLength(2));
      expect(world.sent[1].company).toBe("c2");
      expect(world.sent[1].key).not.toBe(world.sent[0].key);
    });
  });

  const inSteps = cases.filter((form) => form.steps).map((form) => [form.path, form] as const);

  describe.each(inSteps)("the draft of %s", (_path, form) => {
    it("stays when the form is left and the answer is lost", async () => {
      form.serve();
      const world = serveRegister(form.path, form.data);
      const error = vi.spyOn(notify, "error");
      const release = hold(world);
      const view = open(<button type="button">Início</button>);
      view.queryClient.setQueryData(accountKeys.me(), { id: "u1" });
      view.rerender(<NuqsTestingAdapter hasMemory>{form.page}</NuqsTestingAdapter>);
      await form.fill();
      const drafts = () =>
        Object.keys(window.sessionStorage).filter(
          (name) => !name.startsWith("chave_envio:") && name !== "active_company_id",
        );
      await waitFor(() => expect(drafts()).toHaveLength(1));
      world.answers = false;
      await press(form.submit);
      await waitFor(() => expect(world.sent).toHaveLength(1));
      view.unmount();
      release();
      await waitFor(() => expect(error).toHaveBeenCalledWith(LOST));
      expect(drafts()).toHaveLength(1);
    });
  });
}

export function describeConfirmedRetries(form: RegisterCase) {
  const flag = form.confirmation?.flag ?? "";

  describe(`${form.path} sent after a confirmation`, () => {
    async function confirm() {
      const dialog = await screen.findByRole("alertdialog");
      await userEvent.click(within(dialog).getByRole("button", { name: form.confirmation?.button }));
    }

    it("sends the confirmed one again, without asking twice, and asks for the next one", async () => {
      form.serve();
      const world = serveRegister(form.path, form.data, form.confirmation);
      world.needsConfirmation = true;
      world.answers = false;
      open(form.page);
      await form.fill();
      await press(form.submit);
      await confirm();
      await waitFor(() => expect(formAlert()).toHaveTextContent(LOST));
      await waitFor(() => expect(formAlert()).toHaveFocus());
      world.answers = true;

      await press(form.another ?? "");
      await waitFor(() => expect(world.sent).toHaveLength(3));
      expect(world.sent[2]).toEqual(world.sent[1]);
      expect((await screen.findAllByText(new RegExp(`^${ALREADY_SAVED} ${cleared(form)}`))).length).toBeGreaterThan(0);
      expect(world.saved.size).toBe(1);

      await form.fill();
      await press(form.submit);
      expect(await screen.findByRole("alertdialog")).toBeInTheDocument();
      expect(world.sent[3].body).not.toHaveProperty(flag, true);
    });

    async function loseConfirmed() {
      form.serve();
      const world = serveRegister(form.path, form.data, form.confirmation);
      world.needsConfirmation = true;
      world.answers = false;
      const view = open(form.page);
      await form.fill();
      await press(form.submit);
      await confirm();
      await waitFor(() => expect(formAlert()).toHaveTextContent(LOST));
      world.answers = true;
      return { world, view };
    }

    it("doesn't take the confirmation for one that was changed", async () => {
      const { world } = await loseConfirmed();
      await form.edit();
      await press(form.submit);
      await waitFor(() => expect(formAlert()).toHaveTextContent(REUSED));
      expect(world.sent[2].body).not.toHaveProperty(flag, true);
      expect(world.sent[2].key).toBe(world.sent[1].key);
      expect(world.saved.size).toBe(1);
    });

    it("finds the saved one in a form opened again, and asks before another", async () => {
      const { world, view } = await loseConfirmed();
      view.unmount();
      open(form.page);
      await form.fill();
      await press(form.submit);
      await waitFor(() => expect(formAlert()).toHaveTextContent(REUSED));
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
      expect(world.sent[2].key).toBe(world.sent[1].key);
      expect(world.saved.size).toBe(1);

      await press("Registrar outro");
      await confirm();
      await finished(form);
      expect(world.saved.size).toBe(2);
    });

    it("asks again in a form opened again when the confirmed one was not saved", async () => {
      const { world, view } = await loseConfirmed();
      world.saved.clear();
      view.unmount();
      open(form.page);
      await form.fill();
      await press(form.submit);
      await confirm();
      await finished(form);
      expect(world.sent[3].key).toBe(world.sent[1].key);
      expect(world.saved.size).toBe(1);
    });

    it("asks again when Registrar outro sends it", async () => {
      form.serve();
      const world = serveRegister(form.path, form.data, form.confirmation);
      world.needsConfirmation = true;
      world.answers = false;
      open(form.page);
      await form.fill();
      await press(form.submit);
      await confirm();
      await waitFor(() => expect(formAlert()).toHaveTextContent(LOST));
      world.answers = true;
      world.removed = true;
      await press(form.submit);
      await waitFor(() => expect(formAlert()).toHaveTextContent(REMOVED));
      await press("Registrar outro");
      expect(await screen.findByRole("alertdialog")).toBeInTheDocument();
      expect(world.saved.size).toBe(1);
    });

    it("tells the refusal in a toast when the form was left before the confirmation was asked", async () => {
      form.serve();
      const world = serveRegister(form.path, form.data, form.confirmation);
      world.needsConfirmation = true;
      const error = vi.spyOn(notify, "error");
      const release = hold(world);
      const view = open(form.page);
      await form.fill();
      await press(form.submit);
      await waitFor(() => expect(world.sent).toHaveLength(1));
      view.unmount();
      release();
      await waitFor(() => expect(error).toHaveBeenCalledWith(CONFIRM));
      expect(world.saved.size).toBe(0);
      expect(router.push).not.toHaveBeenCalled();
    });
  });
}
