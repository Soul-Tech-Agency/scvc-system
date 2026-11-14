import "./process-shim";

import { zodResolver } from "@hookform/resolvers/zod";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { Info, TriangleAlert, XCircle } from "lucide-react";
import { useState } from "react";
import { useForm } from "react-hook-form";
import { z } from "zod";

import { AccessKey } from "@/components/shared/access-key";
import { AttentionButton, AttentionStrip } from "@/components/shared/attention-strip";
import { FileInput } from "@/components/shared/file-input";
import { AccessKeyInput, NcmInput } from "@/components/shared/fiscal-inputs";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { FileSize, Money, Ncm, Quantity } from "@/components/shared/formatted-values";
import { HomologationBadge, InvoiceStatusBadge } from "@/components/shared/invoice-badges";
import { IssueInvoiceDialog } from "@/components/shared/issue-invoice-dialog";
import { MoneyInput } from "@/components/shared/money-input";
import { OptionCombobox } from "@/components/shared/option-combobox";
import { PeriodFilter } from "@/components/shared/period-filter";
import { SettledTitleNotice } from "@/components/shared/settled-title-notice";
import { BANNER_ACTION_CLASSES, ShellBanner } from "@/components/shared/shell-banner";
import { StillWaitingNotice } from "@/components/shared/still-waiting-notice";
import { SubmitButton } from "@/components/shared/submit-button";
import { UncomputedTotal } from "@/components/shared/too-large-value";
import { Button } from "@/components/ui/button";
import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import {
  accessKeySchema,
  fileSchema,
  moneySchema,
  ncmSchema,
} from "@/lib/form-schemas";
import type { PeriodValue } from "@/lib/period";
import { aCompany } from "@/test/factories";

import { mount } from "./mount";

type FiscalValues = { certificate: string; ncm: string; accessKey: string; amount: number };

declare global {
  interface Window {
    fiscalSubmitted?: FiscalValues;
  }
}

const schema = z.object({
  certificate: fileSchema({ requiredMessage: "Escolha o arquivo do certificado (.pfx)." }),
  ncm: ncmSchema(),
  accessKey: accessKeySchema(),
  amount: moneySchema(),
});

function FiscalForm() {
  const form = useForm<z.input<typeof schema>, unknown, z.output<typeof schema>>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: { certificate: null, ncm: "", accessKey: "", amount: null },
  });
  return (
    <Form
      form={form}
      onSubmit={(values) => {
        window.fiscalSubmitted = {
          certificate: values.certificate.name,
          ncm: values.ncm,
          accessKey: values.accessKey,
          amount: values.amount,
        };
      }}
      className="flex flex-col gap-4"
    >
      <FormField
        control={form.control}
        name="certificate"
        label="Arquivo do certificado"
        render={({ field, controlProps }) => (
          <FileInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={(value) => {
              field.onChange(value);
              void form.trigger("certificate");
            }}
            onBlur={field.onBlur}
            accept=".pfx,.p12"
            maxBytes={65_536}
            messages={{
              type: "Use o arquivo do certificado, com final .pfx ou .p12.",
              tooLarge: "O arquivo passa de 64 KB: não parece um certificado A1 (.pfx).",
              empty: "O arquivo está vazio.",
            }}
          />
        )}
      />
      <FormField
        control={form.control}
        name="ncm"
        label="NCM"
        render={({ field, controlProps }) => (
          <NcmInput {...controlProps} {...field} />
        )}
      />
      <FormField
        control={form.control}
        name="accessKey"
        label="Chave de acesso"
        render={({ field, controlProps }) => (
          <AccessKeyInput {...controlProps} {...field} />
        )}
      />
      <FormField
        control={form.control}
        name="amount"
        label="Valor"
        render={({ field, controlProps }) => (
          <MoneyInput {...controlProps} {...field} />
        )}
      />
      <SubmitButton pendingLabel="Salvando…" className="self-start">
        Salvar
      </SubmitButton>
    </Form>
  );
}

function IssueDialogDemo() {
  const [open, setOpen] = useState(false);
  return (
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <ActiveCompanyProvider
        value={{
          company: aCompany(),
          membership: { member_id: "m2", role: "restricted", permissions: ["invoice:create"] },
        }}
      >
        <Button onClick={() => setOpen(true)}>Emitir nota fiscal</Button>
        <IssueInvoiceDialog
          open={open}
          onOpenChange={setOpen}
          sale={{
            id: "s1",
            buyerId: "b1",
            buyerName: "Empresa B",
            ticketId: null,
            productName: "Milho",
            quantityText: "450,00 sc",
            fromTicket: true,
          }}
          onIssued={() => undefined}
          onCheckNotes={() => setOpen(false)}
          onSaleOutdated={() => undefined}
        />
      </ActiveCompanyProvider>
    </QueryClientProvider>
  );
}

const LONG_CROP = "Soja transgênica de ciclo precoce para a segunda safra da região do Vale do Rio Grande";

function NarrowPicker() {
  const [value, setValue] = useState<string | null>("long");
  return (
    <div className="flex max-w-xs flex-col gap-2">
      <label htmlFor="cultura-estreita" className="text-sm font-medium">
        Cultura
      </label>
      <div className="flex items-center gap-2">
        <OptionCombobox
          id="cultura-estreita"
          value={value}
          onChange={setValue}
          options={[
            { value: "long", label: LONG_CROP },
            { value: "corn", label: "Milho" },
          ]}
          searchLabel="Buscar cultura"
          emptyText="Nenhuma cultura encontrada."
          countText={(count) => (count === 1 ? "1 cultura" : `${count} culturas`)}
          footer="Mostrando as 50 mais recentes. Digite para filtrar."
          className="flex-1"
        />
        <Button variant="outline">Remover</Button>
      </div>
    </div>
  );
}

function PeriodDemo() {
  const [value, setValue] = useState<PeriodValue>({ preset: "7d", from: null, to: null });
  return <PeriodFilter value={value} onChange={setValue} />;
}

function SharedBlocks() {
  return (
    <div className="flex flex-col gap-8">
      <h1 className="text-2xl font-semibold">Blocos compartilhados</h1>
      <section className="flex flex-col gap-3">
        <h2 className="text-lg font-semibold">Avisos da companhia</h2>
        <ShellBanner
          variant="warning"
          icon={TriangleAlert}
          action={
            <Button variant="outline" size="sm" className={BANNER_ACTION_CLASSES}>
              Cancelar o pedido
            </Button>
          }
        >
          Esta companhia será apagada em 15/10/2026 às 14:30.
        </ShellBanner>
        <ShellBanner
          variant="info"
          icon={Info}
          action={
            <Button asChild variant="outline" size="sm" className={BANNER_ACTION_CLASSES}>
              <a href="/fiscal/perfil?certificado=enviar">Enviar novo certificado</a>
            </Button>
          }
        >
          O certificado digital vence em 30 dias (13/11/2026).
        </ShellBanner>
        <ShellBanner variant="destructive" icon={XCircle}>
          O certificado digital venceu em 14/10/2026 e a companhia não pode emitir notas fiscais.
        </ShellBanner>
      </section>
      <section className="flex flex-col gap-3">
        <h2 className="text-lg font-semibold">Valores</h2>
        <p>
          Total: <Money value={Number("9223372036854775807")} />
        </p>
        <p>
          Peso: <Quantity value={Number("9223372036854775807")} unit="kg" />
        </p>
        <p>
          Margem total: <UncomputedTotal />
        </p>
        <p>
          NCM: <Ncm value="12019000" /> · Tamanho: <FileSize bytes={317_440} />
        </p>
        <AccessKey value="35261011222333000181550010000000121000000120" />
        <p className="flex flex-wrap gap-2">
          <InvoiceStatusBadge status="processing" />
          <InvoiceStatusBadge status="authorized" />
          <InvoiceStatusBadge status="rejected" />
          <InvoiceStatusBadge status="denied" />
          <InvoiceStatusBadge status="canceled" />
          <HomologationBadge />
        </p>
      </section>
      <AttentionStrip
        title="Tickets que precisam de você"
        lines={[
          {
            id: "awaiting",
            text: "12 tickets aguardam vínculo e ainda não entraram no estoque.",
            actions: (
              <>
                <AttentionButton>Ver tickets</AttentionButton>
                <AttentionButton>Vincular códigos</AttentionButton>
              </>
            ),
          },
        ]}
      />
      <StillWaitingNotice who="A SEFAZ" onRefresh={() => undefined} />
      <SettledTitleNotice record="purchase" amount={1_098_000} titleId="t1" />
      <section className="flex flex-col gap-3">
        <h2 className="text-lg font-semibold">Formulário fiscal</h2>
        <FiscalForm />
      </section>
      <section className="flex flex-col gap-3">
        <h2 className="text-lg font-semibold">Nota da venda</h2>
        <IssueDialogDemo />
      </section>
      <section className="flex flex-col gap-3">
        <h2 className="text-lg font-semibold">Seletor numa coluna estreita</h2>
        <NarrowPicker />
      </section>
      <section className="flex flex-col gap-3">
        <h2 className="text-lg font-semibold">Período</h2>
        <PeriodDemo />
      </section>
    </div>
  );
}

mount(<SharedBlocks />);
