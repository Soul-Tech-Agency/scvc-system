import {
  Ban,
  CalendarX2,
  CheckCircle2,
  Clock,
  Hourglass,
  Info,
  Link2Off,
  Lock,
  XCircle,
} from "lucide-react";
import { useState } from "react";

import { AsyncCombobox, type ComboboxOption } from "@/components/shared/async-combobox";
import { CodeInput } from "@/components/shared/code-input";
import { OptionCombobox } from "@/components/shared/option-combobox";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { PermissionsField } from "@/components/shared/permissions-field";
import { StatusBadge } from "@/components/shared/status-badge";
import { TwoStepDialog, type DialogStep } from "@/components/shared/two-step-dialog";
import { Button } from "@/components/ui/button";
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { ApiError } from "@/lib/api/api-error";

import { mount } from "./mount";

const scenario = new URLSearchParams(window.location.search).get("cenario");

const PRODUCTS: ComboboxOption[] = Array.from({ length: 25 }, (_, index) => ({
  value: String(index + 1),
  label: `Produto ${index + 1}`,
  description: "Grãos · Soja · kg",
}));

declare global {
  interface Window {
    confirmed?: string[];
    releaseConfirm?: () => void;
  }
}

const LONG_CONSEQUENCE = Array.from(
  { length: 12 },
  (_, index) =>
    `Parte ${index + 1}: o estoque volta ao que era antes, o movimento original continua no histórico e o financeiro cancela a compra.`,
).join(" ");

function Confirmations() {
  const [simple, setSimple] = useState(false);
  const [strong, setStrong] = useState(false);
  const [long, setLong] = useState(false);

  return (
    <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
      <Button variant="outline" onClick={() => setSimple(true)}>
        Remover João
      </Button>
      <Button variant="outline" onClick={() => setStrong(true)}>
        Apagar companhia
      </Button>
      {scenario === "longo" ? (
        <Button variant="outline" onClick={() => setLong(true)}>
          Estornar compra
        </Button>
      ) : null}
      {scenario === "longo" ? (
        <ConfirmDialog
          open={long}
          onOpenChange={setLong}
          title="Estornar a compra de Soja?"
          description={LONG_CONSEQUENCE}
          confirmLabel="Estornar"
          confirmText="ESTORNAR"
          onConfirm={() => {
            window.confirmed = [...(window.confirmed ?? []), "long"];
          }}
        />
      ) : null}
      <ConfirmDialog
        open={simple}
        onOpenChange={setSimple}
        title="Remover o parceiro João da Silva?"
        description="Ele sai da lista de parceiros. Esta ação não pode ser desfeita."
        confirmLabel="Remover"
        pendingLabel="Removendo…"
        onConfirm={async () => {
          await new Promise<void>((resolve) => {
            if (scenario === "pendente") window.releaseConfirm = resolve;
            else setTimeout(resolve, 400);
          });
          if (scenario === "regra") {
            throw new ApiError({ status: 409, code: "partner_in_use", message: "O parceiro tem movimentos e não pode ser removido." });
          }
          if (scenario === "500") {
            throw new ApiError({ status: 500, code: "internal", message: "Erro interno. Tente novamente." });
          }
          window.confirmed = [...(window.confirmed ?? []), "simple"];
        }}
      />
      <ConfirmDialog
        open={strong}
        onOpenChange={setStrong}
        title="Apagar a companhia Cerealista Boa Safra?"
        description="Todos os dados da companhia serão apagados depois de 24 horas."
        confirmLabel="Apagar companhia"
        confirmText="Cerealista Boa Safra"
        onConfirm={() => {
          window.confirmed = [...(window.confirmed ?? []), "strong"];
        }}
      />
    </div>
  );
}

function ContactChange() {
  const [open, setOpen] = useState(false);
  const [step, setStep] = useState<DialogStep>(1);
  const [email, setEmail] = useState("");
  const [code, setCode] = useState("");

  const close = (next: boolean) => {
    setOpen(next);
    if (!next) {
      setStep(1);
      setCode("");
    }
  };

  return (
    <>
      <Button variant="outline" onClick={() => setOpen(true)}>
        Alterar e-mail
      </Button>
      <TwoStepDialog
        open={open}
        onOpenChange={close}
        step={step}
        title={step === 1 ? "Alterar e-mail" : "Confirme o novo e-mail"}
        description={
          step === 1
            ? "Enviaremos um código para o novo endereço."
            : `Digite o código que enviamos para ${email}.`
        }
        footer={
          step === 1 ? (
            <>
              <Button variant="outline" onClick={() => close(false)}>
                Cancelar
              </Button>
              <Button onClick={() => setStep(2)}>Receber código</Button>
            </>
          ) : (
            <>
              <Button variant="outline" onClick={() => close(false)}>
                Cancelar
              </Button>
              <Button onClick={() => close(false)}>Confirmar</Button>
            </>
          )
        }
      >
        {step === 1 ? (
          <Field>
            <FieldLabel htmlFor="novo-email">Novo e-mail</FieldLabel>
            <Input
              id="novo-email"
              type="email"
              autoComplete="email"
              value={email}
              onChange={(event) => setEmail(event.target.value)}
            />
          </Field>
        ) : (
          <>
            <Field>
              <FieldLabel htmlFor="codigo">Código de 6 dígitos</FieldLabel>
              <CodeInput id="codigo" value={code} onChange={setCode} autoFocus />
              <FieldDescription>Ao digitar o último número, confirmamos sozinhos.</FieldDescription>
            </Field>
            <Button variant="link" className="min-h-11 self-start md:min-h-6" onClick={() => setStep(1)}>
              Corrigir o e-mail
            </Button>
          </>
        )}
      </TwoStepDialog>
    </>
  );
}

function ProductPicker() {
  const [search, setSearch] = useState("");
  const [chosen, setChosen] = useState<ComboboxOption | null>(null);
  const [failed, setFailed] = useState(scenario === "erro-lista");
  const needle = search.trim().toLowerCase();
  const matches = PRODUCTS.filter((product) => product.label.toLowerCase().includes(needle));
  const options = scenario === "vazio" ? [] : matches.slice(0, 20);

  return (
    <Field>
      <FieldLabel htmlFor="produto">Produto</FieldLabel>
      <AsyncCombobox
        id="produto"
        value={chosen?.value ?? null}
        selectedLabel={chosen?.label ?? null}
        onChange={setChosen}
        options={options}
        onSearchChange={setSearch}
        isLoading={scenario === "carregando"}
        isError={failed}
        onRetry={() => setFailed(false)}
        hasMore={matches.length > 20}
        placeholder="Escolha o produto"
        searchLabel="Buscar produto"
        sheetTitle="Produto"
        emptyText="Nenhum produto encontrado."
        emptyAction={<Button variant="link">Cadastrar produto</Button>}
        countText={(count) => (count === 1 ? "1 produto" : `${count} produtos`)}
        clearLabel="Limpar produto"
      />
    </Field>
  );
}

const CROPS = [
  { value: "soy", label: "Soja" },
  { value: "corn", label: "Milho" },
  { value: "coffee", label: "Café" },
  { value: "wheat", label: "Trigo" },
];

function CropFilter() {
  const [value, setValue] = useState<string | null>(null);
  return (
    <OptionCombobox
      variant="filter"
      label="Cultura"
      allLabel="Todas"
      allOptionLabel="Todas as culturas"
      searchLabel="Buscar cultura"
      emptyText="Nenhuma cultura encontrada."
      countText={(count) => (count === 1 ? "1 cultura" : `${count} culturas`)}
      options={CROPS}
      value={value}
      onChange={setValue}
    />
  );
}

function Badges() {
  return (
    <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
      <StatusBadge variant="outline" icon={Info} label="Cliente" />
      <StatusBadge variant="secondary" icon={Lock} label="Restringido" />
      <StatusBadge variant="default" icon={CheckCircle2} label="Dono" />
      <StatusBadge variant="success" icon={CheckCircle2} label="No estoque" />
      <StatusBadge variant="warning" icon={Clock} label="Aguardando vínculo" />
      <StatusBadge variant="destructive" icon={XCircle} label="Recusado pelo estoque" />
      <StatusBadge variant="info" icon={Hourglass} label="Aguardando o estoque" />
      <StatusBadge variant="warning" icon={Link2Off} label="Sem NCM" />
      <StatusBadge variant="destructive" icon={CalendarX2} label="Vencida" />
      <StatusBadge variant="outline" icon={Ban} label="Cancelada" title="Cancelada depois de autorizada" />
    </div>
  );
}

const CATALOG = [
  "partner:read",
  "partner:create",
  "partner:update",
  "partner:delete",
  "member:read",
  "member:create",
  "integration_key:read",
  "integration_key:delete",
  "finance_report:read",
  "invoice:read",
  "tax_rule:read",
];

function LimitedPermissions() {
  const [value, setValue] = useState<string[]>(["partner:delete", "member:read"]);
  return (
    <PermissionsField
      catalog={CATALOG}
      value={value}
      onChange={setValue}
      grantable={["partner:read", "partner:create", "member:read"]}
    />
  );
}

function Fixture() {
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 32 }}>
      <h1 className="text-xl font-semibold">Componentes</h1>
      <Confirmations />
      <ContactChange />
      <ProductPicker />
      <CropFilter />
      <Badges />
      <div data-fixture="permissions">
        <LimitedPermissions />
      </div>
    </div>
  );
}

mount(<Fixture />);
