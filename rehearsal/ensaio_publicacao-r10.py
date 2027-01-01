#!/usr/bin/env python3
"""Ensaio 10: a linha depois da versao grande, ida, volta e ida de novo. SO NA NUVEM.

  python3 ensaio_publicacao-r10.py --antiga A --nova N --volta V --pasta PASTA_NOVA
  python3 ensaio_publicacao-r10.py --autoteste

Usa as pecas dos ensaios 1 a 9, e nao as provas deles: a antiga aqui ja e a versao grande. Ver LEIA-r10.md.
"""
import importlib.util
import sys
from pathlib import Path

sys.dont_write_bytecode = True
_spec = importlib.util.spec_from_file_location("r9", Path(__file__).resolve().parent / "ensaio_publicacao-r9.py")
r9 = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(r9)
r7, r1 = r9.r7, r9.r1
Parada, T, MOTIVO, EstadoR1 = r9.Parada, r9.T, r9.MOTIVO, r7.EstadoR1

r7.ANTIGA = "7a3b8378dc92179b29b6c3c9e64aba0183552ce5"
r7.NOVA = "5a5c97553a2581ce4bb4cff3c8ba8b1a39149715"
r7.VOLTA = "77bdc8755ba64668226460370d4e476574348f72"
r7.SO_DA_NOVA = ("input_receipt:create",)
# O primeiro e o indice novo: a copia de uma conta viva tem de bater nele. O retirado e o que a nova tira.
r1.INDICES = ("titles_origin_live_key", "titles_origin_seq_key", "commissions_origin_active_key")
r1.RETIRADO = "titles_origin_active_key"
r1.TOCADAS = tuple(dict.fromkeys((
    *r1.TOCADAS, "finance.purchases", "finance.input_purchases", "finance.input_purchase_items",
    "finance.employee_payments", "finance.purchase_withholdings", "finance.monthly_withholdings",
    "finance.withholding_taxes")))

RECEBE, DADO_ERRADO = "input_receipt:create", "finance.settlement.remove_wrong_data"
DOCUMENTO = "22.333.444/0001-81"
ITENS = (
    "nova: baixa desfeita por dado errado vai ao Histórico com a marca, e com \"nenhum dinheiro saiu\" é recusada",
    "nova: compra de insumo desfeita guarda o motivo",
    "nova: desfazer compra de grão sem motivo é recusado; com motivo, ela sai da guia do mês",
    "nova: contrato de serviço só é reaberto com motivo",
    "nova: membro recebe a permissão de receber insumos",
    "nova: companhia com linhas nas tabelas novas",
    "volta: o que a nova desfez e reabriu é lido igual",
    "volta: outra baixa é desfeita, e as contas somam",
    "volta: outra compra de insumo é desfeita, sem motivo",
    "volta: outra compra de grão é desfeita sem motivo, e a guia do mês continua uma só, com a soma certa",
    "volta: contrato de serviço é fechado, e reaberto sem motivo",
    "volta: compra nova entra na mesma guia do mês",
    "volta: o banco recusa a segunda conta viva da mesma venda e a segunda guia de mesmo número do mês",
    "volta: membro com a permissão que ela não conhece só é editado sem ela",
    "volta: companhia com linhas nas tabelas novas é excluída",
    "ida de novo: o que a nova e a volta desfizeram continua igual, e a guia do mês é uma só, com a soma certa",
)
(N_BAIXA, N_INSUMO, N_GRAO, N_SERVICO, N_MEMBRO, N_TABELAS, V_LE, V_BAIXA, V_INSUMO, V_GRAO, V_SERVICO, V_GUIA,
 V_BANCO, V_MEMBRO, V_EXCLUI, I_TUDO) = ITENS
PASSOS = {
    "nova": ((N_BAIXA, "nova_baixa"), (N_INSUMO, "nova_insumo"), (N_GRAO, "nova_grao"), (N_SERVICO, "nova_servico"),
             (N_MEMBRO, "nova_membro"), (N_TABELAS, "nova_tabelas")),
    "volta": ((V_LE, "volta_le"), (V_BAIXA, "volta_baixa"), (V_INSUMO, "volta_insumo"), (V_GRAO, "volta_grao"),
              (V_SERVICO, "volta_servico"), (V_GUIA, "volta_guia"), (V_BANCO, "volta_banco"),
              (V_MEMBRO, "volta_membro"), (V_EXCLUI, "volta_exclui")),
    "ida": ((I_TUDO, "ida_tudo"),),
}

SALDO_DA_PREVIA = ("balance_now", "balance_after", "preview_token")

class Estado(r9.Estado):
    def prepara(self):
        self.recusadas, self.sem_data, self.presos, self.lidos, self.ultimas = set(), set(), {}, [], []
        EstadoR1.prepara(self)
        for passo, _, _ in self.passos:
            self.planeja(self.item(f"{passo}: totais de dinheiro e estoque iguais antes e depois da troca"))
        for nome in (r9.r8.ANTES_DA_VOLTA, *ITENS):
            self.planeja(self.item(nome))
        self.escreve()

    def passa(self, fase):
        for nome, passo in PASSOS[fase]:
            self.tenta([nome], getattr(self, passo))

    def grava_na_nova(self):
        self.passa("nova")
        self.no_fim_da_nova = self.retrato()

    def confere_volta(self):
        self.passa("volta")
        self.no_fim_da_volta = self.retrato()

    def prova_recusa(self):
        self.passa("ida")
        EstadoR1.prova_recusa(self)

    # ---------- o que a versao grande pede a mais dos pedidos do ensaio 1 ----------

    def api(self, metodo, caminho, corpo=None, empresa=None, aceita=(200, 201), inteiro=False):
        """Ninguem compra acima do saldo do produtor: o grao entra antes de cada compra, e ela diz se tem nota."""
        if (metodo, caminho) == ("POST", "/purchases"):
            linha = {"product_id": corpo["product_id"], "harvest_id": corpo["harvest_id"],
                     "quantity": corpo["quantity"], "owner_id": corpo["producer_id"]}
            super().api("POST", "/movements", {"kind": "entry", "lines": [linha]}, empresa=empresa)
            corpo = {"producer_note": "with_note", **corpo}
        return super().api(metodo, caminho, corpo, empresa, aceita, inteiro)

    def ticket_lancado(self, empresa, ticket):
        """O ticket digitado espera a aprovacao."""
        aprovacao = (self.api("GET", f"/tickets/{ticket}", empresa=empresa).get("manual") or {}).get("approval") or {}
        if aprovacao.get("status") == "waiting":
            self.api("POST", f"/manual-tickets/{ticket}/approve", {"version": aprovacao["version"]}, empresa=empresa)
            return False
        return super().ticket_lancado(empresa, ticket)

    def abre_tudo(self):
        """Sem o que nao tem pagina, pelo banco, quando a resposta e 404: a baixa desfeita, o lancamento dela e a
        previa do que nao e entrada de ticket. Da previa, sem o saldo, que as contagens do ensaio mudam."""
        vieram = super().abre_tudo()
        sem_pagina = {linha[0] for linha in self.sql(
            "SELECT '/settlements/' || id FROM finance.settlements WHERE deleted_at IS NOT NULL UNION ALL "
            "SELECT '/transactions/' || id FROM finance.transactions WHERE deleted_at IS NOT NULL UNION ALL "
            "SELECT '/movements/' || id || '/reversal-preview' FROM inventory.movements "
            "WHERE NOT (kind = 'entry' AND origin = 'ticket')")}
        ficam = {}
        for (n, endereco), (codigo, corpo) in vieram.items():
            if codigo == 404 and endereco.split("?")[0] in sem_pagina:
                continue
            if codigo == 200 and self.modelos[endereco] == "/movements/{id}/reversal-preview":
                corpo = {**corpo, "data": {c: v for c, v in corpo["data"].items() if c not in SALDO_DA_PREVIA}}
            ficam[n, endereco] = codigo, corpo
        return ficam

    # ---------- na antiga ----------

    def cria_dados(self):
        mes = EstadoR1.cria_dados(self)
        e = self.f = self.empresas[0]
        self.insumo, self.despesa = self.prepara_insumo(e)
        self.titulo = self.alvos[e]["titulo"]
        self.baixas = [self.baixa(valor) for valor in (20_000, 10_000)]
        self.insumos = [self.compra_insumo(e, self.insumo, self.despesa) for _ in range(2)]
        fisco = self.pessoa_nova("Fisco Exemplo", "customer", e)
        self.api("POST", "/withholding-taxes", {
            "name": "Retenção inventada", "rate": "1.5", "payee_id": fisco, "due_day": 20, "active": True,
            "withheld_by_default": True}, empresa=e)
        self.produtor = self.pessoa_nova("Produtor Exemplo da Guia", "producer", e)
        self.graos = [self.compra_grao() for _ in range(3)]
        if erros := self.confere_guia():
            raise Parada(f"a guia do mês na antiga: {erros[0]}")
        funcionario = self.funcionario_com_salario(e, "Funcionário Exemplo")
        parceiro = self.sql(f"SELECT partner_id FROM staff.employees WHERE id = '{funcionario}'")[0][0]
        self.api("POST", "/employee-payments", {
            "employee_id": parceiro, "kind": "advance", "reference_month": self.hoje.strftime("%Y-%m"),
            "amount": 50_000, "category_id": self.alvos[e]["despesa"], "due_on": self.hoje.isoformat()}, empresa=e)
        self.servico = self.contrato_de_servico()
        self.membro = self.api("POST", "/members", {
            "contact": self.segunda_pessoa(), "role": "restricted", "permissions": ["partner:read"]}, empresa=e)["id"]
        self.dona = self.sql(f"SELECT user_id FROM party.members WHERE id = '{self.membro}'")[0][0]
        return mes

    def prepara_insumo(self, empresa):
        def cria(caminho, corpo):
            return self.api("POST", caminho, corpo, empresa=empresa)["id"]
        return (cria("/products", {"name": "Semente inventada", "category": "seed", "subcategory": "wheat",
                                   "unit": "kilogram"}),
                cria("/categories", {"name": "Insumos inventados", "kind": "expense"}))

    def compra_insumo(self, empresa, insumo, despesa):
        """(compra, o movimento da entrada dela)."""
        hoje = self.hoje.isoformat()
        compra = self.api("POST", "/input-purchases", {
            "supplier_id": self.pessoa_nova("Fornecedor Exemplo", "supplier", empresa), "category_id": despesa,
            "purchased_on": hoje, "items": [{"product_id": insumo, "quantity": T, "cost": 100_000}],
            "installments": [{"due_on": hoje, "amount": 100_000}]}, empresa=empresa)["id"]
        return compra, self.espera(120, "a entrada do insumo no estoque", lambda: self.sql(
            f"SELECT id FROM inventory.movements WHERE origin = 'input_purchase' AND origin_id = '{compra}'"))[0][0]

    def baixa(self, valor):
        versao = self.api("GET", f"/titles/{self.titulo}", empresa=self.f)["version"]
        return self.api("POST", "/settlements", {
            "title_id": self.titulo, "version": versao, "installment_number": 1,
            "account_id": self.conta_de(self.f, "Caixa Ensaio"), "amount": valor,
            "settled_on": self.hoje.isoformat()}, empresa=self.f)["id"]

    def compra_grao(self):
        """(compra, o movimento dela)."""
        produto, safra = self.produto2[self.f]
        compra = self.api("POST", "/purchases", {
            "producer_id": self.produtor, "product_id": produto, "harvest_id": safra, "quantity": T,
            "purchased_on": self.hoje.isoformat(), "spot_price": {}}, empresa=self.f)["id"]
        return compra, self.espera(120, "a compra no estoque", lambda: self.api(
            "GET", f"/purchases/{compra}", empresa=self.f)["stock_movement_id"])

    def contrato_de_servico(self):
        produto, safra = self.produto2[self.f]
        contrato = self.api("POST", "/service-contracts", {
            "partner_id": self.produtor, "product_id": produto, "harvest_id": safra, "payment_modality": "term",
            "payment_term_days": 30, "delivery_from": self.hoje.isoformat(),
            "delivery_until": self.alvos[self.f]["comum"]["delivery_until"],
            "lines": [{"service_type": "cleaning", "pricing": "per_sack", "price": 150}]}, empresa=self.f)["id"]
        self.pede_ok(self.f, "POST", f"/service-contracts/{contrato}/close")
        return contrato

    # ---------- o que se confere ----------

    def situacao(self, tabela, compra):
        return self.sql(f"SELECT status FROM finance.{tabela} WHERE id = '{compra}'")[0][0]

    def baixado(self):
        return int(self.sql(f"SELECT sum(settled) FROM finance.installments WHERE title_id = '{self.titulo}'")[0][0])

    def fechado_em(self):
        return self.api("GET", f"/service-contracts/{self.servico}", empresa=self.f)["closed_at"]

    def guia(self):
        """(guias vivas do mes, valor delas, imposto retido das compras que valem)."""
        return tuple(int(n) for n in self.sql(
            "SELECT count(DISTINCT t.id), coalesce(sum(i.amount), 0), (SELECT coalesce(sum(w.amount), 0) "
            "FROM finance.purchase_withholdings w JOIN finance.purchases p ON p.id = w.purchase_id "
            f"WHERE p.company_id = '{self.f}' AND w.status = 'withheld') "
            "FROM finance.titles t JOIN finance.installments i ON i.title_id = t.id "
            f"WHERE t.company_id = '{self.f}' AND t.origin = 'monthly_withholding' AND t.deleted_at IS NULL "
            "AND t.reversed_by_offset_id IS NULL")[0])

    def confere_guia(self):
        self.foto_quieta()
        guias, valor, retido = self.guia()
        return [] if guias == 1 and valor == retido > 0 else [f"{guias} guias, de {valor}, para {retido} retidos"]

    def retrato(self):
        return {"insumos": [self.situacao("input_purchases", compra) for compra, _ in self.insumos],
                "grãos": [self.situacao("purchases", compra) for compra, _ in self.graos],
                "baixado": self.baixado(), "contrato fechado em": self.fechado_em(), "guia": self.guia()}

    def desfaz(self, tabela, compra, movimento, corpo):
        """A compra cancelada, e o que ela tinha no estoque fora dele."""
        self.pede_ok(self.f, "POST", f"/movements/{movimento}/reverse", corpo)
        self.espera(120, "a compra cancelada", lambda: self.situacao(tabela, compra) != "registered")
        veio = self.situacao(tabela, compra), self.conta_linhas(
            f"inventory.movements WHERE kind = 'reversal' AND origin_id = '{movimento}'")
        return [] if veio == ("canceled", 1) else [f"(situação, estornos): {veio}"]

    def reabre(self, **mais):
        versao = self.api("GET", f"/service-contracts/{self.servico}", empresa=self.f)["version"]
        return self.pede(self.f, "POST", f"/service-contracts/{self.servico}/reopen", {"version": versao, **mais})

    # ---------- na nova ----------

    def nova_baixa(self):
        caminho, corpo = f"/settlements/{self.baixas[0]}", {"reason": MOTIVO, "wrong_data": True}
        erros = self.recusado("as duas marcas", '"field": "wrong_data"', lambda: self.pede(
            self.f, "DELETE", caminho, {**corpo, "no_money_moved": True}))
        self.pede_ok(self.f, "DELETE", caminho, corpo, aceita=(200, 204))
        self.espera(60, "a ação no Histórico", lambda: self.api(
            "GET", f"/change-records?action={DADO_ERRADO}&entity_id={self.baixas[0]}", empresa=self.f))
        if self.baixado() != 10_000:
            erros.append(f"baixado: {self.baixado()}")
        self.confere(N_BAIXA, erros, "422 em wrong_data; desfeita, no Histórico; R$ 100,00 baixados")

    def nova_insumo(self):
        erros = self.desfaz("input_purchases", *self.insumos[0], {"reason": MOTIVO})
        veio = self.sql("SELECT undone_at IS NOT NULL, undone_by, undo_reason, awaits_delivery "
                        f"FROM finance.input_purchases WHERE id = '{self.insumos[0][0]}'")[0]
        if veio != ["t", self.pessoa, MOTIVO, "f"]:
            erros.append(f"(desfeita, quem, motivo, a chegar): {veio}")
        self.confere(N_INSUMO, erros, "cancelada, com quem e o motivo")

    def nova_grao(self):
        compra, movimento = self.graos[0]
        erros = self.recusado("sem motivo", '"field": "reason"', lambda: self.pede(
            self.f, "POST", f"/movements/{movimento}/reverse", {}))
        erros += self.desfaz("purchases", compra, movimento, {"reason": MOTIVO}) + self.confere_guia()
        self.confere(N_GRAO, erros, f"422 em reason; desfeita com motivo; guia {self.guia()}")

    def nova_servico(self):
        erros = self.recusado("sem motivo", '"field": "reason"', self.reabre)
        codigo, _ = self.reabre(reason=MOTIVO)
        if codigo != 200 or self.fechado_em():
            erros.append(f"com motivo respondeu {codigo}; fechado em {self.fechado_em()}")
        self.confere(N_SERVICO, erros, "422 em reason; reaberto com motivo")

    def nova_membro(self):
        self.pede_ok(self.f, "PATCH", f"/members/{self.membro}", {"permissions": ["partner:read", RECEBE]})
        veio = self.permissoes_do_membro()
        self.confere(N_MEMBRO, [] if RECEBE in veio else [f"guardadas: {veio}"], f"guardadas: {veio}")

    def nova_tabelas(self):
        """O recebimento e a quantia que nao vem entram por SQL: a chave deles vai desligada."""
        def monta():
            e = self.api("POST", "/companies", {"name": "Cerealista Descartável", "kind": "grain_merchant",
                                                "document": DOCUMENTO})["id"]
            return e, self.compra_insumo(e, *self.prepara_insumo(e))[0]

        self.descartavel, compra = self.como_membro(monta)
        self.sql(f"""
            WITH r AS (INSERT INTO finance.input_receipts
                (id, company_id, input_purchase_id, received_on, received_by, created_at)
              VALUES (gen_random_uuid(), '{self.descartavel}', '{compra}', '{self.hoje}', '{self.dona}', now())
              RETURNING id)
            INSERT INTO finance.input_receipt_items (input_receipt_id, input_purchase_id, line, quantity, excess, cost)
              SELECT r.id, i.input_purchase_id, i.line, 1, 0, 1
              FROM r, finance.input_purchase_items i WHERE i.input_purchase_id = '{compra}'""")
        self.sql(f"""
            INSERT INTO finance.input_purchase_closings
              (id, company_id, input_purchase_id, line, quantity, cost, reason, closed_by, closed_at)
            SELECT gen_random_uuid(), '{self.descartavel}', i.input_purchase_id, i.line, 1, 1, '{MOTIVO}',
                   '{self.dona}', now()
            FROM finance.input_purchase_items i WHERE i.input_purchase_id = '{compra}'""")
        self.confere(N_TABELAS, [] if self.linhas_dela() == [1, 1] else [f"linhas: {self.linhas_dela()}"],
                     "um recebimento e um encerramento")

    def linhas_dela(self):
        return [self.conta_linhas(f"finance.{tabela} WHERE company_id = '{self.descartavel}'")
                for tabela in ("input_receipts", "input_purchase_closings")]

    # ---------- na volta ----------

    def volta_le(self):
        veio, erros = self.retrato(), []
        if veio != self.no_fim_da_nova:
            erros.append(f"{self.no_fim_da_nova} -> {veio}")
        codigos = [self.pede(self.f, "GET", c)[0] for c in (
            f"/input-purchases/{self.insumos[0][0]}", f"/purchases/{self.graos[0][0]}", f"/titles/{self.titulo}",
            f"/service-contracts/{self.servico}", f"/members/{self.membro}",
            f"/change-records?action={DADO_ERRADO}&entity_id={self.baixas[0]}")]
        if codigos != [200] * 6:
            erros.append(f"as páginas responderam {codigos}")
        self.confere(V_LE, erros, f"{veio}; seis páginas 200")

    def volta_baixa(self):
        self.pede_ok(self.f, "DELETE", f"/settlements/{self.baixas[1]}", {"reason": MOTIVO}, aceita=(200, 204))
        self.confere(V_BAIXA, [] if self.baixado() == 0 else [f"baixado: {self.baixado()}"], "nada baixado")

    def volta_insumo(self):
        self.confere(V_INSUMO, self.desfaz("input_purchases", *self.insumos[1], {}), "cancelada, um estorno")

    def volta_grao(self):
        erros = self.desfaz("purchases", *self.graos[1], {}) + self.confere_guia()
        self.confere(V_GRAO, erros, f"desfeita sem motivo; guia {self.guia()}")

    def volta_servico(self):
        self.pede_ok(self.f, "POST", f"/service-contracts/{self.servico}/close")
        fechou = bool(self.fechado_em())
        codigo, _ = self.reabre()
        veio = fechou, codigo, self.fechado_em()
        self.confere(V_SERVICO, [] if veio == (True, 200, None) else [f"(fechou, reabrir, fechado em): {veio}"],
                     "fechado; reaberto sem motivo")

    def volta_guia(self):
        antes = self.guia()[1]
        self.graos.append(self.compra_grao())
        erros = self.confere_guia()
        if self.guia()[1] <= antes:
            erros.append(f"a guia não cresceu: {antes} -> {self.guia()[1]}")
        self.confere(V_GUIA, erros, f"{antes} -> {self.guia()[1]}, numa guia só")

    def volta_banco(self):
        erros = []
        for origem, numero, indice in (("sale", 2, r1.INDICES[0]), ("monthly_withholding", 1, r1.INDICES[1])):
            try:
                self.sql("BEGIN; INSERT INTO finance.titles SELECT (jsonb_populate_record(t, jsonb_build_object("
                         f"'id', gen_random_uuid(), 'origin_seq', {numero}))).* FROM finance.titles t "
                         f"WHERE t.origin = '{origem}' AND t.origin_seq = 1 AND t.deleted_at IS NULL "
                         "AND t.reversed_by_offset_id IS NULL LIMIT 1; ROLLBACK;")
                erros.append(f"{origem}: o banco aceitou a segunda")
            except Parada as erro:
                if indice not in str(erro):
                    erros.append(f"{origem}: recusada por outro motivo: {str(erro)[-200:]}")
        self.confere(V_BANCO, erros, f"recusadas por {r1.INDICES[0]} e {r1.INDICES[1]}")

    def volta_membro(self):
        caminho = f"/members/{self.membro}"
        antes = self.permissoes_do_membro()
        codigo, _ = self.pede(self.f, "PATCH", caminho, {"permissions": ["partner:read", RECEBE, "partner:create"]})
        erros = [] if codigo == 422 and self.permissoes_do_membro() == antes else [f"com ela respondeu {codigo}"]
        self.pede_ok(self.f, "PATCH", caminho, {"permissions": ["partner:read", "partner:create"]})
        veio = self.permissoes_do_membro()
        if veio != ["partner:create", "partner:read"]:
            erros.append(f"guardadas: {veio}")
        self.confere(V_MEMBRO, erros, "422 com a permissão desconhecida na lista; 200 sem ela")

    def volta_exclui(self):
        """Como no ensaio 9: o codigo e o arquivo de sempre, e so a espera ate a data e pulada."""
        e = self.descartavel
        with self.com_arquivos("exclusao"):
            self.sql("UPDATE auth.login_codes SET created_at = created_at - interval '2 hours' "
                     f"WHERE user_id = '{self.dona}'")
            pedido = self.como_membro(lambda: self.api(
                "POST", "/company/purge", {"channel": "email"}, empresa=e, aceita=(202,)))["id"]
            codigo = self.codigo_guardado(f"purge_request_id = '{pedido}'")
            self.como_membro(lambda: self.api("POST", "/auth/company-purge-confirmations", {
                "purge_request_id": pedido, "code": codigo}))
            self.espera(60, "a exclusão marcada", lambda: self.sql(
                "UPDATE party.company_purge_requests SET purge_at = now() "
                f"WHERE id = '{pedido}' AND status = 'scheduled' RETURNING 1"))
            self.espera(300, "a companhia excluída", lambda: not self.conta_linhas(
                f"party.companies WHERE id = '{e}'"), passo=5)
            self.espera(120, "os outros módulos sem ela", lambda: not self.conta_linhas(
                "outbox.events WHERE event_type = 'CompanyPurged'"))
        self.confere(V_EXCLUI, [] if self.linhas_dela() == [0, 0] else [f"sobraram: {self.linhas_dela()}"],
                     "excluída; nenhuma linha nas tabelas novas")

    # ---------- ida de novo ----------

    def ida_tudo(self):
        veio, erros = self.retrato(), self.confere_guia()
        if veio != self.no_fim_da_volta:
            erros.append(f"{self.no_fim_da_volta} -> {veio}")
        self.confere(I_TUDO, erros, str(veio))


r7.ESCRITAS = {
    "antiga": r7.rotas(
        "post", "/users", "/auth/sessions", "/companies", "/partners", "/products", "/harvests", "/movements",
        "/contracts", "/fixations", "/board-prices", "/purchases", "/categories", "/titles",
        "/titles/{id}/not-charged/preview", "/titles/{id}/not-charged", "/manual-tickets",
        "/manual-tickets/{id}/approve", "/accounts", "/settlements", "/sharing-links", "/sharing-links/{id}/offers",
        "/intercompany-payments", "/input-purchases", "/withholding-taxes", "/employees", "/employee-payments",
        "/service-contracts", "/service-contracts/{id}/close", "/members", "/accounts/{id}/period-closes")
    + r7.rotas("patch", "/sales/{id}", "/accounts/{id}/close-settings"),
    "nova": r7.rotas("post", "/movements/{id}/reverse", "/service-contracts/{id}/reopen", "/companies",
                     "/partners", "/products", "/categories", "/input-purchases")
    + r7.rotas("delete", "/settlements/{id}") + r7.rotas("patch", "/members/{id}"),
    "volta": r7.rotas("post", "/movements/{id}/reverse", "/service-contracts/{id}/close",
                      "/service-contracts/{id}/reopen", "/purchases", "/company/purge",
                      "/auth/company-purge-confirmations", "/contracts", "/manual-tickets",
                      "/manual-tickets/{id}/approve", "/movements")
    + r7.rotas("delete", "/settlements/{id}") + r7.rotas("patch", "/members/{id}", "/sales/{id}"),
}


def autoteste():
    r9.autoteste_da_rede()
    r9.autoteste_da_comparacao()
    nomes = [nome for passos in PASSOS.values() for nome, _ in passos]
    assert nomes == list(ITENS) and len(set(nomes)) == len(nomes) == 16
    assert all(callable(getattr(Estado, passo)) for passos in PASSOS.values() for _, passo in passos)
    assert r1.RETIRADO not in r1.INDICES
    print("autoteste 10: certo")


if __name__ == "__main__":
    if "--autoteste" in sys.argv:
        autoteste()
        sys.exit(0)
    r1.Comum.roda = r9.insiste(r1.Comum.roda)
    r7.Estado = Estado
    sys.exit(r7.principal())
