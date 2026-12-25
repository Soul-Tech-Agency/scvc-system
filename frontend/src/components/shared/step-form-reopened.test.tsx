import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { useRegisterKey } from "@/lib/api/register-key";
import {
  HARNESS_COMPANY,
  HARNESS_FILLED,
  HARNESS_OTHER_COMPANY,
  StepFormHarness,
  dirtyAtReview,
  harnessKey,
  relaxTimeouts,
  renderStepForm,
  type HarnessValues,
} from "@/test/step-form-harness";

import { FreshPage } from "./fresh-page";
import { DRAFT_RESTORED_TITLE } from "./step-form";

relaxTimeouts();

const navigation = vi.hoisted(() => ({ bfcacheId: "_b_1_" }));

vi.mock("next/navigation", () => ({
  useRouter: () => ({ bfcacheId: navigation.bfcacheId }),
  usePathname: () => "/parceiros/novo",
  useSearchParams: () => new URLSearchParams(),
}));

type Request = (key: string, values: HarnessValues) => Promise<void>;

function KeyedForm({ request, notes }: { request: Request; notes?: string }) {
  const registerKey = useRegisterKey("/partners");
  return (
    <StepFormHarness
      defaults={HARNESS_FILLED}
      filledNotes={notes}
      onSave={(values) => registerKey.send((key) => request(key, values))}
    />
  );
}

const submit = () => userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));

async function sendLeaveAndReopen(company = HARNESS_COMPANY, notes?: string) {
  let filled = notes;
  const answers: (() => void)[] = [];
  const request = vi.fn<Request>(() => new Promise((resolve) => answers.push(resolve)));
  const view = renderStepForm(
    {},
    {
      page: () => (
        <FreshPage>
          <KeyedForm request={request} notes={filled} />
        </FreshPage>
      ),
    },
  );
  await dirtyAtReview();
  await submit();
  await waitFor(() => expect(request).toHaveBeenCalledTimes(1));

  navigation.bfcacheId = "_b_2_";
  view.switchCompany(company);
  if (company === HARNESS_COMPANY) {
    await screen.findByText(DRAFT_RESTORED_TITLE);
    expect(await screen.findByText("Pedro Silva")).toBeVisible();
  } else {
    expect(await screen.findByText("Pedro")).toBeVisible();
  }
  const fill = (next: string) => {
    filled = next;
    view.browserTo("");
  };
  return { request, fill, answer: (position: number) => act(async () => answers[position]?.()) };
}

describe("a form opened again before the answer of its first save", () => {
  beforeEach(() => {
    window.sessionStorage.clear();
    navigation.bfcacheId = "_b_1_";
  });

  it("is emptied, with its draft, while it still holds what was sent", async () => {
    const { answer } = await sendLeaveAndReopen();

    await answer(0);

    await waitFor(() => expect(screen.queryByText("Pedro Silva")).not.toBeInTheDocument());
    expect(await screen.findByText("Pedro")).toBeVisible();
    expect(window.sessionStorage.getItem(harnessKey())).toBeNull();
  });

  it("keeps what was changed in it, and sends it with a key of its own", async () => {
    const { request, answer } = await sendLeaveAndReopen();
    await dirtyAtReview();
    expect(screen.getByText("Pedro Silva Silva")).toBeVisible();

    await answer(0);

    expect(screen.getByText("Pedro Silva Silva")).toBeVisible();
    expect(window.sessionStorage.getItem(harnessKey())).not.toBeNull();
    await submit();
    await waitFor(() => expect(request).toHaveBeenCalledTimes(2));
    expect(request.mock.calls[1]?.[1].name).toBe("Pedro Silva Silva");
    expect(request.mock.calls[1]?.[0]).not.toBe(request.mock.calls[0]?.[0]);
    await answer(1);
  });

  it("is emptied when only the form itself rewrote one of its fields", async () => {
    const { answer, fill } = await sendLeaveAndReopen(HARNESS_COMPANY, "004");
    fill("005");
    expect(await screen.findByText("005")).toBeVisible();

    await answer(0);

    await waitFor(() => expect(screen.queryByText("Pedro Silva")).not.toBeInTheDocument());
    expect(window.sessionStorage.getItem(harnessKey())).toBeNull();
  });

  it("keeps a field that the form fills once the member changed it by hand", async () => {
    const { answer } = await sendLeaveAndReopen(HARNESS_COMPANY, "004");
    await userEvent.click(screen.getByRole("button", { name: /^Editar etapa Observações/ }));
    const notes = await screen.findByRole("textbox", { name: /Observações/ });
    await userEvent.clear(notes);
    await userEvent.type(notes, "Outra");

    await answer(0);

    expect(notes).toBeVisible();
    expect(notes).toHaveValue("Outra");
  });

  it("keeps what was typed in it in another company", async () => {
    const { answer } = await sendLeaveAndReopen(HARNESS_OTHER_COMPANY);
    await dirtyAtReview();
    expect(screen.getByText("Pedro Silva")).toBeVisible();

    await answer(0);

    expect(screen.getByText("Pedro Silva")).toBeVisible();
    expect(window.sessionStorage.getItem(harnessKey())).toBeNull();
  });
});
