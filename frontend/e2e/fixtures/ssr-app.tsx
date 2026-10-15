import { zodResolver } from "@hookform/resolvers/zod";
import { Users } from "lucide-react";
import { useState } from "react";
import { useForm } from "react-hook-form";
import { z } from "zod";

import { AsyncCombobox } from "@/components/shared/async-combobox";
import { CepInput } from "@/components/shared/cep-input";
import { CodeInput } from "@/components/shared/code-input";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { DateInput } from "@/components/shared/date-input";
import { DocumentInput } from "@/components/shared/document-input";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterSelect } from "@/components/shared/filter-select";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { PeriodFilter } from "@/components/shared/period-filter";
import { PermissionsField } from "@/components/shared/permissions-field";
import { PhoneInput } from "@/components/shared/phone-input";
import { QuantityInput } from "@/components/shared/quantity-input";
import { SearchInput } from "@/components/shared/search-input";
import { StatusBadge } from "@/components/shared/status-badge";
import { TwoStepDialog } from "@/components/shared/two-step-dialog";
import { Input } from "@/components/ui/input";
import {
  dateSchema,
  documentSchema,
  moneySchema,
  phoneSchema,
  quantitySchema,
} from "@/lib/form-schemas";
import { usePaginationParams } from "@/lib/list-params";
import { usePeriodParams } from "@/lib/period";

type Row = { id: string; name: string };

const ROWS: Row[] = Array.from({ length: 30 }, (_, index) => ({
  id: String(index + 1),
  name: `Parceiro ${index + 1}`,
}));

const helper = createDataTableColumnHelper<Row>();
const columns = helper.columns([
  helper.accessor("name", { header: "Nome", cell: (info) => <a href={`#${info.row.id}`}>{info.getValue()}</a> }),
]);

const schema = z.object({
  name: z.string().min(1),
  document: documentSchema(),
  phone: phoneSchema(),
  due: dateSchema(),
  price: moneySchema(),
  weight: quantitySchema(),
  code: z.string(),
});

type Input = z.input<typeof schema>;
type Output = z.output<typeof schema>;

export function SsrApp() {
  const pagination = usePaginationParams();
  const period = usePeriodParams({ defaultPreset: "30d" });
  const [search, setSearch] = useState("");
  const [tipo, setTipo] = useState<string | null>(null);
  const [product, setProduct] = useState<string | null>(null);
  const [permissions, setPermissions] = useState<string[]>(["partner:read"]);
  const form = useForm<Input, unknown, Output>({
    resolver: zodResolver(schema),
    defaultValues: {
      name: "",
      document: "52998224725",
      phone: "+5514999999999",
      due: "2026-10-14",
      price: 12_345,
      weight: 12_500,
      code: "",
    },
  });

  return (
    <>
      <h1 className="text-xl font-semibold">Parceiros</h1>
      <FilterBar
        search={
          <SearchInput value={search} onSearch={setSearch} label="Buscar parceiros" placeholder="Buscar por nome" />
        }
        values={{ tipo }}
        onChange={(next) => setTipo(next.tipo)}
        filterCount={3}
        activeCount={tipo ? 1 : 0}
        isFiltered={Boolean(tipo)}
        onClear={() => setTipo(null)}
        renderFilters={(values, change) => (
          <>
            <FilterSelect
              label="Tipo"
              value={values.tipo}
              onChange={(next) => change({ tipo: next })}
              options={[{ value: "customer", label: "Cliente" }]}
            />
            <PeriodFilter value={period.value} onChange={period.setValue} />
          </>
        )}
      />
      <DataTable<Row>
        caption="Lista de parceiros"
        columns={columns}
        data={ROWS.slice(0, 20)}
        total={ROWS.length}
        getRowId={(row) => row.id}
        isPending={false}
        empty={<EmptyState icon={Users} title="Nenhum parceiro" description="Nada por aqui." />}
        mobileRow={(row) => <a href={`#${row.id}`}>{row.name}</a>}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
      />
      <Form form={form} onSubmit={() => undefined}>
        <FormField
          control={form.control}
          name="name"
          label="Nome"
          render={({ field, controlProps }) => <Input {...field} {...controlProps} />}
        />
        <FormField
          control={form.control}
          name="document"
          label="CPF ou CNPJ"
          render={({ field, controlProps }) => <DocumentInput {...field} {...controlProps} />}
        />
        <FormField
          control={form.control}
          name="phone"
          label="Telefone"
          render={({ field, controlProps }) => <PhoneInput {...field} {...controlProps} />}
        />
        <FormField
          control={form.control}
          name="due"
          label="Vencimento"
          render={({ field, controlProps }) => <DateInput {...field} {...controlProps} />}
        />
        <FormField
          control={form.control}
          name="price"
          label="Preço"
          render={({ field, controlProps }) => <MoneyInput {...field} {...controlProps} suffix="por saca" />}
        />
        <FormField
          control={form.control}
          name="weight"
          label="Quantidade"
          render={({ field, controlProps }) => (
            <QuantityInput {...field} {...controlProps} unit="sc" units={["sc", "kg"]} />
          )}
        />
        <FormField
          control={form.control}
          name="code"
          label="Código de 6 dígitos"
          render={({ field, controlProps }) => <CodeInput {...field} {...controlProps} />}
        />
        <label>
          CEP
          <CepInput value="17500000" onChange={() => undefined} />
        </label>
        <PermissionsField
          catalog={["partner:read", "partner:create", "member:read"]}
          value={permissions}
          onChange={setPermissions}
          grantable={["partner:read"]}
        />
        <div>
          <label htmlFor="produto">Produto</label>
          <AsyncCombobox
            id="produto"
            value={product}
            selectedLabel={product ? "Soja" : null}
            onChange={(option) => setProduct(option?.value ?? null)}
            options={[{ value: "1", label: "Soja" }]}
            onSearchChange={() => undefined}
            placeholder="Escolha o produto"
            searchLabel="Buscar produto"
            emptyText="Nenhum produto encontrado."
            countText={(count) => `${count} produtos`}
            clearLabel="Limpar produto"
          />
        </div>
        <StatusBadge variant="success" icon={Users} label="Ativo" />
        <FormActions submitLabel="Salvar" pendingLabel="Salvando…" onCancel={() => undefined} />
      </Form>
      <ConfirmDialog
        open={false}
        onOpenChange={() => undefined}
        title="Remover?"
        description="Isto remove."
        confirmLabel="Remover"
        onConfirm={() => undefined}
      />
      <TwoStepDialog
        open={false}
        onOpenChange={() => undefined}
        step={1}
        title="Alterar"
        description="Passo."
        footer={null}
      >
        <p>Conteúdo</p>
      </TwoStepDialog>
    </>
  );
}
