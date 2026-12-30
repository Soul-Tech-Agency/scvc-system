#!/usr/bin/env python3
"""Ensaio da publicacao 3: r2b -> r3, volta e ida de novo. SO NA NUVEM.

Na raiz do repositorio, com ensaio_publicacao.py, -r1.py e -r2b.py na mesma pasta deste arquivo:
  python3 ensaio_publicacao-r3.py --pasta PASTA_NOVA
Reusa os ensaios da r1 e da 2b e troca so o que muda. Ver LEIA-r3.md.
"""
import datetime as dt
import importlib.util
import json
import sys
from pathlib import Path

sys.dont_write_bytecode = True
_spec = importlib.util.spec_from_file_location("r2b", Path(__file__).resolve().parent / "ensaio_publicacao-r2b.py")
r2b = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(r2b)
r1, base, Parada = r2b.r1, r2b.base, r2b.Parada
EstadoR1 = r2b.Estado.__base__  # a r2b troca r1.Estado pela dela; aqui precisa ser a original

r1.ANTIGA = "45d17c58356c5c79a694e949a4ab463b868482f2"
r1.NOVA = "832fdfae243a7bde885e4627ef5ae999f860baf7"
r1.VOLTA = "b8385230978e81e8bdd5e3a5b0d6ea60dcbbab43"
r1.QUANTAS = 6
r1.INDICES = ("titles_origin_active_key", "commissions_origin_active_key")
r1.RETIRADO = "commissions_origin_key"
r1.ESCRITAS = {
    "antiga": [par for par in r1.ESCRITAS["antiga"] if par[1] != "/sales/{id}/allocations"]
    + [("post", "/settlements"), ("delete", "/settlements/{id}"), ("post", "/invoice-imports"),
       ("post", "/intercompany-settlements/both-sides/{id}/reverse"), ("patch", "/contracts/{id}")],
    "nova": [("post", "/intercompany-settlements/both-sides"), ("post", "/period-closes/months/{month}/reopen"),
             ("put", "/employees/{id}/salary-launches/{launch_id}/amount")],
}
T = 1_000_000  # uma tonelada, em gramas
MOTIVO = "Motivo inventado do ensaio."
ITENS = (
    "nova: o mês fechado recusa no servidor e não grava nada",
    "nova: o dono reabre com motivo, e desfazer o que foi pago exige motivo e mês aberto",
    "nova: baixa nas duas companhias ligada",
    "volta: comissão tomada pelo Não cobrar não é ganha de novo",
    "volta: importação com nota de mês fechado abre",
    "volta: baixa nas duas companhias só se desfaz inteira, e não se faz outra",
    "volta: o que continua recusado no mês fechado",
    "volta: PERDIDO, o mês fechado volta a aceitar lançamentos",
    "volta: PERDIDO, as telas e ações da r3 não existem",
    "ida de novo: o mês segue fechado, o gravado na volta continua e a r3 volta a recusar",
    "segunda volta: retirada de salário presa é pedida de novo e aplicada",
    "segunda volta: salário novo preso é pedido de novo e aplicado",
    "segunda volta: o expurgo da companhia apaga as inutilizações só dela",
)
(RECUSA_MES, REABRE, DOIS_LIGADA, NAO_COBRADA, IMPORTACAO, DOIS_VOLTA, CONTINUA, PERDIDO_MES, PERDIDO_TELAS,
 IDA_MES, RETIRADA, VALOR, EXPURGO) = ITENS


class Estado(r2b.Estado):
    cria_dados = EstadoR1.cria_dados

    def prepara(self):
        self.recusadas = set()
        EstadoR1.prepara(self)
        for passo, _, _ in self.passos:
            self.planeja(self.item(f"{passo}: totais de dinheiro e estoque iguais antes e depois da troca"))
        for nome in ITENS:
            self.planeja(self.item(nome))
        self.escreve()

    # ---------- totais em cada troca ----------

    def totais(self):
        parcelas, baixado, transacoes, movimentos, saldo = self.sql(
            "SELECT (SELECT sum(amount) FROM finance.installments), (SELECT sum(settled) FROM finance.installments), "
            "(SELECT sum(amount) FROM finance.transactions WHERE deleted_at IS NULL), "
            "(SELECT sum(quantity) FROM inventory.movement_lines), "
            "(SELECT sum(quantity) FROM inventory.stock_balances)")[0]
        # Sem as contagens que a propria troca grava (grava_mais do ensaio comum).
        contagens = sum(quantidade for *_, quantidade in self.gravados)
        return [parcelas, baixado, transacoes, int(movimentos) - contagens, int(saldo) - contagens]

    def troca(self, estado, passo, de, para):
        self.foto_quieta()
        antes = self.totais()
        super().troca(estado, passo, de, para)
        self.foto_quieta()
        depois = self.totais()
        self.anota(f"{passo}: totais de dinheiro e estoque iguais antes e depois da troca", antes == depois,
                   f"parcelas, baixado, transações, movimentos, saldo de estoque: {antes} -> {depois}")

    # ---------- o que muda de uma versao para a outra sem ser dado ----------

    def sem_o_explicado(self, rota, corpo):
        """A resposta da nova como a volta a deve dar: so estes campos mudam de proposito (LEIA-r3.md)."""
        if not isinstance(corpo, dict) or not isinstance(corpo.get("data"), dict):
            return corpo
        corpo = json.loads(json.dumps(corpo))
        data = corpo["data"]
        if rota == "/permissions":
            # A permissao nasce na r3; na volta o perfil fiscal e so do dono (profile/get.rs:42).
            corpo["data"] = [p for p in data if p != "fiscal_profile:read"]
        elif rota == "/titles/{id}":
            if data.get("can_settle_both_sides"):
                data["can_settle_both_sides"] = False
            # A volta nao deixa Nao cobrar conta de venda com comissao viva; a r3 deixa (decidindo a comissao).
            if data.get("can_not_charge") and data.get("id") in self.contas_com_comissao():
                data["can_not_charge"] = False
        elif rota == "/period-closes/months/{month}" and data.get("locks"):
            data["locks"]["stock"] = False
        return corpo

    def contas_com_comissao(self):
        return {conta for conta, in self.sql(
            "SELECT t.id FROM finance.titles t JOIN finance.commissions c ON c.status IN ('pending', 'earned') "
            "AND (c.origin_id = t.origin_id "
            "OR c.origin_id IN (SELECT id FROM finance.sale_allocations WHERE sale_id = t.origin_id) "
            "OR c.origin_id IN (SELECT sale_id FROM finance.sale_allocations WHERE id = t.origin_id)) "
            "WHERE t.origin IN ('sale', 'sale_allocation')")}

    def respostas(self):
        respostas = super().respostas()
        for (_, caminho), dado in respostas.items():
            if caminho.startswith("/period-closes/months/") and dado.get("locks"):
                dado["locks"]["stock"] = None
        return respostas

    # ---------- pecas ----------

    def meio_dia(self):
        return f"{self.mes}-15"

    def conta_de(self, empresa, nome):
        return self.sql(f"SELECT id FROM finance.accounts WHERE company_id = '{empresa}' AND name = '{nome}'")[0][0]

    def pessoa_nova(self, nome, tipo, empresa):
        return self.api("POST", "/partners", {"name": nome, "types": [tipo], "person_kind": "individual"},
                        empresa=empresa)["id"]

    def recusado(self, nome, codigo_esperado, pedido):
        """Recusado com esse codigo, sem mudar total nenhum nem criar conta ou preco. Devolve o erro, se houver."""
        def foto():
            return (self.totais(), self.sql("SELECT (SELECT count(*) FROM finance.titles), "
                                            "(SELECT count(*) FROM finance.board_prices), "
                                            "(SELECT count(*) FROM finance.purchases), "
                                            "(SELECT count(*) FROM finance.fixations), "
                                            "(SELECT count(*) FROM finance.settlements), "
                                            "(SELECT count(*) FROM finance.contracts)"))
        antes = foto()
        codigo, corpo = pedido()
        iguais = foto() == antes
        if 400 <= codigo < 500 and codigo_esperado in json.dumps(corpo) and iguais:
            return []
        return [f"{nome}: respondeu {codigo} {json.dumps(corpo)[:180]}; nada gravado: {iguais}"]

    def lancamentos_no_mes(self):
        """Um pedido de cada tipo que volta-r3.md diz que a volta aceita no mes fechado."""
        e = self.empresas[0]
        a, (produto, safra) = self.alvos[e], self.produto2[e]
        dia = self.meio_dia()
        produtor = self.sql(f"SELECT partner_id FROM finance.contracts WHERE id = '{a['compra_c']}'")[0][0]
        self.vez += 1  # a lousa de cada rodada tem hora propria: repetida, seria recusada por outro motivo
        return (
            ("movimento de estoque", lambda: self.pede(e, "POST", "/movements", {
                "kind": "adjustment", "direction": "increase", "reason": "Acerto inventado do ensaio",
                "occurred_at": f"{dia}T12:00:00Z",
                "lines": [{"product_id": produto, "harvest_id": safra, "quantity": 1_000}]})),
            ("lousa", lambda: self.pede(e, "POST", "/board-prices", {
                "product_id": produto, "price_per_sack": 12_000, "effective_at": f"{dia}T12:{self.vez:02}:00Z"})),
            ("fixação", lambda: self.pede(e, "POST", "/fixations", {
                "contract_id": a["a_fixar"], "quantity": T, "price_per_sack": 13_500, "fixed_on": dia})),
            ("compra", lambda: self.pede(e, "POST", "/purchases", {
                "producer_id": produtor, "product_id": produto, "harvest_id": safra, "quantity": 600_000,
                "purchased_on": dia, "confirm_negative_balance": True, "contract": {"contract_id": a["compra_c"]}})),
            ("conta digitada", lambda: self.pede(e, "POST", "/titles", {
                "kind": "payable", "partner_id": a["comprador"], "category_id": a["despesa"],
                "description": "Conta inventada no mês fechado",
                "installments": [{"amount": 1_111, "due_on": dia}], "confirm_duplicate": True})),
            ("contrato com corretagem vencendo no mês", lambda: self.pede(e, "POST", "/contracts", {
                **a["comum"], "kind": "sale", "partner_id": a["comprador"], "pricing": "fixed",
                "price_per_sack": 13_000, "payment_modality": "term", "payment_term_days": 30,
                "brokerage": {"broker_id": self.corretor, "rate": {"kind": "fixed", "value": 10_000},
                              "due_on": dia}})),
        )

    def baixa_no_mes(self):
        """Conta digitada hoje, paga com data no mes pela conta fechada: recusada nas duas versoes."""
        e = self.empresas[0]
        conta = self.conta_de(e, "Caixa Ensaio")
        return self.recusado("baixa na conta fechada", "period_closed", lambda: self.pede(e, "POST", "/settlements", {
            "title_id": self.alvos[e]["titulo"], "installment_number": 1, "account_id": conta, "amount": 100,
            "settled_on": self.meio_dia()}))

    # ---------- o que a nova grava ----------

    def grava_na_nova(self):
        self.vez = 0
        self.prazo = self.alvos[self.empresas[0]]["comum"]["delivery_until"]
        self.corretor = self.pessoa_nova("Corretor Inventado R3", "broker", self.empresas[0])
        self.tenta([RECUSA_MES], self.recusa_no_mes)
        self.tenta([NAO_COBRADA], self.grava_nao_cobrada)
        self.tenta([IMPORTACAO], self.grava_importacao)
        self.tenta([DOIS_LIGADA, DOIS_VOLTA], self.grava_dois_lados)
        self.tenta([REABRE], self.reabre)

    def recusa_no_mes(self):
        erros = []
        for nome, pedido in self.lancamentos_no_mes():
            erros += self.recusado(nome, "period_closed", pedido)
        erros += self.baixa_no_mes()
        self.anota(RECUSA_MES, not erros, "; ".join(erros) or "sete lançamentos recusados com period_closed")

    def grava_nao_cobrada(self):
        e = self.empresas[0]
        self.comissionado = self.contrato(brokerage={"broker_id": self.corretor,
                                                     "rate": {"kind": "per_sack", "value": 100}, "due_on": self.prazo})
        self.venda_cobrada = self.venda_nova("PQR1S23", 10_000)
        self.api("PATCH", f"/sales/{self.venda_cobrada}", {"contract_id": self.comissionado}, empresa=e)
        self.venda_cobravel = self.venda_nova("PQR2S23", 10_000)
        self.api("PATCH", f"/sales/{self.venda_cobravel}", {"contract_id": self.comissionado}, empresa=e)
        conta = self.api("GET", f"/sales/{self.venda_cobrada}", empresa=e)["title_id"]
        aberto = self.api("GET", f"/titles/{conta}", empresa=e)["open_amount"]
        self.nao_cobra(e, f"/titles/{conta}/not-charged", {
            "amount": aberto, "settled_on": self.hoje.isoformat(), "reason": MOTIVO, "reverse_commission": True}, conta)
        motivos = self.sql("SELECT r.reason_code FROM finance.commission_reversals r JOIN finance.commissions c ON "
                           "c.id = r.commission_id JOIN finance.brokerages b ON b.id = c.brokerage_id "
                           f"WHERE b.contract_id = '{self.comissionado}'")
        if motivos != [["not_charged"]]:
            raise Parada(f"o Não cobrar não tomou a comissão de volta: {motivos}")
        self.extras += [("/contracts/{id}", f"/contracts/{self.comissionado}"), ("/titles/{id}", f"/titles/{conta}")]

    def grava_importacao(self):
        """O lote nasce pela API; a linha recusada por mes fechado, por SQL (um XML de nota inventado nao passa)."""
        e = self.empresas[0]
        self.lote = self.api("POST", "/invoice-imports", empresa=e)["id"]
        self.sql("INSERT INTO fiscal.invoice_import_files (id, company_id, import_id, media, size_bytes, sha256, "
                 "original_name, status, result_code, created_at) VALUES (gen_random_uuid(), "
                 f"'{e}', '{self.lote}', 'xml', 10, repeat('a', 64), 'nota-inventada.xml', 'skipped', "
                 "'month_closed', now())")
        self.extras.append(("/invoice-imports/{id}", f"/invoice-imports/{self.lote}"))

    def baixas(self):
        return {linha[0]: linha[1] for linha in self.sql(
            "SELECT id, company_id FROM finance.settlements WHERE deleted_at IS NULL")}

    def grava_dois_lados(self):
        e, outra = self.empresas
        conta, la = self.conta_de(e, "Caixa Ensaio"), self.conta_de(outra, "Banco D")
        antes = self.baixas()
        versao = self.api("GET", f"/titles/{self.deve}", empresa=e)["version"]
        codigo, corpo = self.pede(e, "POST", "/intercompany-settlements/both-sides", {
            "title_id": self.deve, "version": versao, "account_id": conta, "other_account_id": la, "amount": 1_000,
            "settled_on": self.hoje.isoformat()})
        self.lados = {i: c for i, c in self.baixas().items() if i not in antes}
        certo = codigo in (200, 201) and sorted(self.lados.values()) == sorted(self.empresas)
        self.anota(DOIS_LIGADA, certo, f"respondeu {codigo}; {len(self.lados)} baixa(s), uma por companhia: {certo}")
        if not certo:
            raise Parada(f"sem par para a volta: {codigo} {json.dumps(corpo)[:200]}")
        self.par = corpo["data"]["id"]
        self.extras.append(("/titles/{id}", f"/titles/{self.deve}"))

    def reabre(self):
        """Na segunda companhia, para a primeira continuar fechada para a volta."""
        e, erros = self.empresas[1], []
        conta = self.conta_de(e, "Caixa Ensaio")
        baixa = self.sql(f"SELECT id FROM finance.settlements WHERE company_id = '{e}' "
                         f"AND settled_on = '{self.meio_dia()}' AND deleted_at IS NULL")[0][0]

        def desfaz(motivo):
            return lambda: self.pede(e, "DELETE", f"/settlements/{baixa}", {"reason": motivo})

        def reabre_mes(motivo):
            return lambda: self.pede(e, "POST", f"/period-closes/months/{self.mes}/reopen", {"reason": motivo})

        erros += self.recusado("desfazer a baixa com o mês fechado", "period_closed", desfaz(MOTIVO))
        erros += self.recusado("reabrir o mês sem motivo", "", reabre_mes(""))
        if (codigo := reabre_mes(MOTIVO)()[0]) != 200:
            erros.append(f"reabrir o mês respondeu {codigo}")
        erros += self.recusado("desfazer com o mês reaberto e a conta fechada", "period_closed", desfaz(MOTIVO))
        codigo, corpo = self.pede(e, "POST", f"/accounts/{conta}/period-closes/{self.mes}/reopen", {"reason": MOTIVO})
        if codigo != 200:
            erros.append(f"reabrir a conta respondeu {codigo} {json.dumps(corpo)[:160]}")
        erros += self.recusado("desfazer sem motivo", "", desfaz(""))
        movimento = self.sql("SELECT id FROM finance.transactions WHERE origin = 'settlement' "
                             f"AND origin_id = '{baixa}' AND deleted_at IS NULL")[0][0]
        codigo, corpo = desfaz(MOTIVO)()
        if not 200 <= codigo < 300:
            erros.append(f"desfazer com motivo respondeu {codigo} {json.dumps(corpo)[:160]}")
        if self.sql(f"SELECT deleted_at IS NOT NULL FROM finance.transactions WHERE id = '{movimento}'") != [["t"]]:
            erros.append("o movimento da conta não saiu com a baixa")
        self.nota(f"baixa {baixa} e o movimento de conta {movimento} desfeitos pelo próprio ensaio")
        # Os dois deixaram de existir: saem do que o ensaio relê.
        self.caminhos = [c for c in self.caminhos if c[1] != f"/settlements/{baixa}"]
        for ids in self.ids.values():
            ids[:] = [i for i in ids if i not in (baixa, movimento)]
        for chave in [c for c in self.na_antiga if baixa in c[1] or movimento in c[1]]:
            del self.na_antiga[chave]
        self.anota(REABRE, not erros, "; ".join(erros) or "o dono reabriu; motivo exigido para reabrir e para desfazer (quem não é dono não foi medido)")

    # ---------- a volta ----------

    def confere_volta(self):
        for nome, prova in ((NAO_COBRADA, self.prova_nao_cobrada), (IMPORTACAO, self.prova_importacao),
                            (PERDIDO_TELAS, self.prova_telas), (CONTINUA, self.prova_continua),
                            (DOIS_VOLTA, self.prova_dois_lados), (PERDIDO_MES, self.prova_perdido)):
            if nome not in self.recusadas:
                self.tenta([nome], prova)

    def prova_nao_cobrada(self):
        e, erros = self.empresas[0], []
        for tipo, valor in (("fixed", 50_000), ("per_sack", 100)):
            codigo, corpo = self.pede(e, "PATCH", f"/contracts/{self.comissionado}", {"brokerage": {
                "broker_id": self.corretor, "rate": {"kind": tipo, "value": valor}, "due_on": self.prazo}})
            if codigo != 200:
                erros.append(f"mudar para {tipo} respondeu {codigo} {json.dumps(corpo)[:160]}")
        comissoes = self.api("GET", f"/commissions?contract_id={self.comissionado}", empresa=e)
        def vivas(venda):
            return [c["status"] for c in comissoes if venda in (c["origin_id"], c["origin_sale_id"])
                    and c["status"] not in ("reversed", "canceled")]

        de_novo = vivas(self.venda_cobrada)
        if len(vivas(self.venda_cobravel)) != 1:  # controle: a venda cobrada normalmente tem a comissao dela
            erros.append(f"a outra venda ficou com {vivas(self.venda_cobravel)}")
        if de_novo:
            erros.append(f"a venda não cobrada ganhou comissão de novo: {de_novo}")
        self.anota(NAO_COBRADA, not erros, "; ".join(erros) or
                   f"fixa e de volta por saca: {[c['status'] for c in comissoes]}")

    def prova_importacao(self):
        codigo, corpo = self.pede(self.empresas[0], "GET", f"/invoice-imports/{self.lote}")
        self.anota(IMPORTACAO, codigo == 200 and "month_closed" in json.dumps(corpo),
                   f"abrir o lote respondeu {codigo}")

    def prova_telas(self):
        e, ticket = self.empresas[0], self.alvos[self.empresas[0]]["tickets"][0]
        codigos = {
            "inutilizações": self.pede(e, "GET", "/number-voidings")[0],
            "o que mudou depois de fechado": self.pede(e, "GET", "/period-closes/changed")[0],
            "vínculos do ticket": self.pede(e, "GET", f"/tickets/{ticket}/links")[0],
        }
        self.anota(PERDIDO_TELAS, all(c in (404, 405) for c in codigos.values()), f"{codigos}")

    def prova_continua(self):
        e = self.empresas[0]
        estado = self.api("GET", f"/period-closes/months/{self.mes}", empresa=e)["state"]
        erros = [] if estado == "closed" else [f"o mês aparece como {estado}"]
        erros += self.baixa_no_mes()
        self.anota(CONTINUA, not erros, "; ".join(erros) or
                   "o mês aparece fechado e a conta fechada recusa a baixa; Não cobrar, pago por outro e acerto entre "
                   "companhias não foram medidos")

    def prova_dois_lados(self):
        e, erros = self.empresas[0], []
        for baixa, empresa in self.lados.items():
            erros += self.recusado("desfazer um lado só", "settlement_on_both_sides", lambda: self.pede(
                empresa, "DELETE", f"/settlements/{baixa}", {"reason": MOTIVO}))
        erros += self.recusado("desfazer o pagamento entre companhias", "title_has_settlements", lambda: self.pede(
            e, "DELETE", f"/intercompany-payments/{self.pagamento}", {"reason": MOTIVO}))
        conta, la = self.conta_de(e, "Caixa Ensaio"), self.conta_de(self.empresas[1], "Banco D")
        versao = self.api("GET", f"/titles/{self.deve}", empresa=e)["version"]
        erros += self.recusado("par novo", "both_sides_payment_off", lambda: self.pede(
            e, "POST", "/intercompany-settlements/both-sides", {
                "title_id": self.deve, "version": versao, "account_id": conta, "other_account_id": la,
                "amount": 1_000, "settled_on": self.hoje.isoformat()}))
        codigo, corpo = self.pede(e, "POST", f"/intercompany-settlements/both-sides/{self.par}/reverse", {
            "reason": MOTIVO, "version": versao})
        sobram = [i for i in self.lados if i in self.baixas()]
        if codigo != 200 or sobram:
            erros.append(f"desfazer o par respondeu {codigo} {json.dumps(corpo)[:160]}; sobram {len(sobram)}")
        self.anota(DOIS_VOLTA, not erros, "; ".join(erros) or
                   "um lado só e o pagamento recusados; par novo desligado; o par inteiro se desfez")

    def prova_perdido(self):
        aceitos, erros = [], []
        for nome, pedido in self.lancamentos_no_mes():
            codigo, corpo = pedido()
            (aceitos if codigo in (200, 201) else erros).append(
                nome if codigo in (200, 201) else f"{nome}: {codigo} {json.dumps(corpo)[:160]}")
        self.anota(PERDIDO_MES, not erros, f"ACEITOS na volta, com o mês fechado: {', '.join(aceitos) or 'nenhum'}"
                   + (f"; não como o documento diz: {'; '.join(erros)}" if erros else ""))

    # ---------- ida de novo e segunda volta ----------

    def ida_no_mes(self):
        e, erros = self.empresas[0], []
        estado = self.api("GET", f"/period-closes/months/{self.mes}", empresa=e)["state"]
        if estado != "closed":
            erros.append(f"o mês aparece como {estado}")
        gravadas = self.sql("SELECT count(*) FROM finance.titles WHERE description = "
                            "'Conta inventada no mês fechado' AND deleted_at IS NULL")[0][0]
        if gravadas != "1":
            erros.append(f"{gravadas} conta(s) gravada(s) pela volta, e não 1")
        for nome, pedido in self.lancamentos_no_mes():
            erros += self.recusado(nome, "period_closed", pedido)
        codigo, corpo = self.pede(e, "GET", "/period-closes/changed")
        self.nota(f"mudado depois de fechado, depois da volta (para ler): {codigo} {json.dumps(corpo)[:600]}")
        self.anota(IDA_MES, not erros, "; ".join(erros) or "fechado, com o que a volta gravou, e recusando outra vez")

    def funcionario_do_mes(self, nome):
        e = self.empresas[1]
        parceiro = self.pessoa_nova(nome, "employee", e)
        return self.api("POST", "/employees", {
            "partner_id": parceiro, "kind": "registered", "job_title": "Ajudante", "salary": 200_000,
            "salary_category_id": self.alvos[e]["despesa"], "admitted_on": f"{self.mes}-01",
            "previous_month_paid": False}, empresa=e)["id"]

    def lancamento(self, funcionario):
        return self.sql(
            "SELECT id, status, coalesce(rejection_code, ''), coalesce(pending_amount::text, ''), amount::text "
            f"FROM staff.salary_launches WHERE employee_id = '{funcionario}' AND reference_month = '{self.mes}-01'")

    def prende_salarios(self):
        """Dois salarios do mes lancados com ele aberto; fechado, a retirada de um e o valor do outro ficam presos."""
        e = self.empresas[1]
        self.sai, self.muda_de_valor = (self.funcionario_do_mes(f"Funcionário Inventado R3 {n}") for n in "AB")
        for quem in (self.sai, self.muda_de_valor):
            self.espera(120, "o salário do mês lançado", lambda: [
                linha for linha in self.lancamento(quem) if linha[1] == "launched"])
        conta = self.conta_de(e, "Caixa Ensaio")
        self.api("POST", f"/accounts/{conta}/period-closes", {"month": self.mes, "counted_balance_cents": 1_000_000},
                 empresa=e)
        if self.api("GET", f"/period-closes/months/{self.mes}", empresa=e)["state"] != "closed":
            self.api("POST", f"/period-closes/months/{self.mes}/close", empresa=e)
        lanc = self.lancamento(self.muda_de_valor)[0][0]
        self.api("PUT", f"/employees/{self.muda_de_valor}/salary-launches/{lanc}/amount",
                 {"amount": 250_000, "reason": MOTIVO}, empresa=e)
        self.api("DELETE", f"/employees/{self.sai}", empresa=e)
        self.espera(120, "as duas respostas period_closed", lambda: all(
            linha and linha[0][2] == "period_closed"
            for linha in (self.lancamento(self.sai), self.lancamento(self.muda_de_valor))))
        # A retirada so e pedida de novo depois de 12 horas: o ensaio envelhece o relogio dela.
        self.sql("UPDATE staff.salary_launches SET last_requested_at = last_requested_at - interval '2 days', "
                 "withdrawal_requested_at = withdrawal_requested_at - interval '2 days' "
                 f"WHERE employee_id = '{self.sai}' AND status = 'withdrawing'")

    def prepara_expurgo(self):
        self.terceira = self.sql(
            "SELECT company_id FROM party.company_purge_requests WHERE status = 'scheduled'")[0][0]
        # Inutilizar exige o perfil fiscal (number_voiding/check.rs:75): a companhia expurgada tem um.
        self.sql("INSERT INTO fiscal.profiles (company_id, legal_name, state_registration, tax_regime, street, "
                 "number, district, city, city_code, state, zip, updated_at) VALUES "
                 f"('{self.terceira}', 'Cerealista Inventada Ltda', '123456789', 'normal', 'Rua Inventada', '1', "
                 "'Centro', 'Cidade Inventada', '3550308', 'SP', '01001000', now())")
        for empresa in (self.terceira, self.empresas[0]):
            self.sql("INSERT INTO fiscal.number_voidings (id, company_id, environment, series, first_number, "
                     "last_number, year, reason, status, sent_at, code, message) VALUES (gen_random_uuid(), "
                     f"'{empresa}', 'homologation', 1, 1, 2, {self.hoje.year}, 'Faixa inventada do ensaio', "
                     "'rejected', now(), '999', 'Rejeicao inventada')")

    def sobe_api(self, versao):
        self.compose(self.versoes[versao], "up", "-d", "--no-build", "--no-deps", "api", prazo=300,
                     registro=f"segunda-volta-{versao}.txt")
        conteiner = self.conteiner("api")
        self.espera(180, f"a api da {versao} saudável", lambda: self.docker(
            "inspect", "-f", "{{.State.Health.Status}}", conteiner).strip() == "healthy")

    def inutilizacoes(self, empresa):
        return self.sql(f"SELECT count(*) FROM fiscal.number_voidings WHERE company_id = '{empresa}'")[0][0]

    def prova_retirada(self):
        self.espera(300, "a retirada presa ser aplicada", lambda: [
            linha for linha in self.lancamento(self.sai) if linha[1] == "withdrawn"])
        self.anota(RETIRADA, True, f"{self.lancamento(self.sai)[0][1:]}")

    def prova_valor(self):
        self.espera(300, "o valor preso ser aplicado", lambda: [
            linha for linha in self.lancamento(self.muda_de_valor) if linha[3:] == ["", "250000"]])
        self.anota(VALOR, True, "o valor novo entrou no mês fechado, sozinho")

    def prova_expurgo(self):
        self.sql("UPDATE party.company_purge_requests SET purge_at = now() - interval '1 minute' "
                 f"WHERE company_id = '{self.terceira}' AND status = 'scheduled'")
        def onde_parou():
            return self.sql(
                f"SELECT (SELECT count(*) FROM party.companies WHERE id = '{self.terceira}'), "
                f"(SELECT string_agg(status, ',') FROM party.company_purge_requests WHERE company_id = '{self.terceira}'), "
                f"(SELECT string_agg(status, ',') FROM data_export.company_exports WHERE company_id = '{self.terceira}'), "
                f"(SELECT count(*) FROM fiscal.profiles WHERE company_id = '{self.terceira}'), "
                f"(SELECT count(*) FROM fiscal.number_voidings WHERE company_id = '{self.terceira}')")[0]

        try:
            self.espera(420, "a companhia e as inutilizações dela apagadas",
                        lambda: onde_parou()[0] == "0" and onde_parou()[3:] == ["0", "0"])
        except Parada as erro:
            self.docker("logs", self.conteiner("api"), aceita_erro=True, registro="expurgo-api.txt")
            raise Parada(f"{erro}; companhia, pedido, arquivo, perfil, inutilizações: {onde_parou()} "
                         "(logs/expurgo-api.txt)")
        ficam = self.inutilizacoes(self.empresas[0])
        self.anota(EXPURGO, ficam == "1", f"apagadas as da companhia expurgada; da outra ficam {ficam}")

    def segunda_volta(self):
        """Fora das trocas medidas: so a api volta, para os trabalhos dela rodarem sobre o que a r3 deixou preso."""
        self.tenta([RETIRADA, VALOR], self.prende_salarios)
        self.tenta([EXPURGO], self.prepara_expurgo)
        self.sobe_api("volta")
        for nome, prova in ((RETIRADA, self.prova_retirada), (VALOR, self.prova_valor),
                            (EXPURGO, self.prova_expurgo)):
            if nome not in self.recusadas:
                self.tenta([nome], prova)
        self.sobe_api("nova")

    def prova_recusa(self):
        # O ciclo chama isto com a nova no ar outra vez, antes de por a antiga pura.
        self.tenta([IDA_MES], self.ida_no_mes)
        self.tenta([RETIRADA, VALOR, EXPURGO], self.segunda_volta)
        EstadoR1.prova_recusa(self)


r1.Estado = Estado

if __name__ == "__main__":
    sys.exit(r1.principal())
