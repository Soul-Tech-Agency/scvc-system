#!/usr/bin/env python3
"""Ensaio da publicacao 2a: r1 -> r2a, volta e ida de novo. SO NA NUVEM.

Na raiz do repositorio, com ensaio_publicacao.py, -r1.py e -r2b.py na mesma pasta deste arquivo:
  python3 ensaio_publicacao-r2a.py --pasta PASTA_NOVA
Reusa os ensaios da r1 e da 2b e troca so o que muda. Ver LEIA-r2a.md.
"""
import importlib.util
import json
import re
import sys
from pathlib import Path

sys.dont_write_bytecode = True
_spec = importlib.util.spec_from_file_location("r2b", Path(__file__).resolve().parent / "ensaio_publicacao-r2b.py")
r2b = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(r2b)
r1, base, Parada = r2b.r1, r2b.base, r2b.Parada
EstadoR1 = r2b.Estado.__base__  # a r2b troca r1.Estado pela dela; aqui precisa ser a original

r1.ANTIGA = "ba787c330e879730fd326d799bb97273f75c1833"
r1.NOVA = "4c3deb7df96e6640ce764a5dd50712c64f375510"
r1.VOLTA = "d07b522a0e8f8a18a8ff09c88a8a241b0beaecd4"
r1.QUANTAS = 2
r1.INDICES = ("titles_origin_active_key", "commissions_origin_active_key")
r1.RETIRADO = "commissions_origin_key"
r1.ESCRITAS = {
    "antiga": [par for par in r1.ESCRITAS["antiga"] if par[1] not in ("/employees", "/sales/{id}/allocations")]
    + [("post", "/settlements"), ("post", "/tickets/{id}/revert"), ("patch", "/contracts/{id}")],
    "nova": [("put", "/sales/{id}/allocations"), ("post", "/tickets/{id}/revert")],
}
APP = ("exec", "-T", "api", "/usr/local/bin/app")
T = 1_000_000  # uma tonelada, em gramas
ITENS = (
    "ida: índice das comissões estornadas existe e vale",
    "nova: link-legacy-money liga o dinheiro antigo sem mudar nenhum total",
    "volta: venda dividida aparece uma vez, com as partes e as contas",
    "volta: preço, cancelamento, fixação e contrato da venda dividida são recusados sem gravar nada",
    "volta: comissão por entrega de contrato com venda dividida não muda nem dobra",
    "volta: ticket estornado de venda não dividida tira a conta dela",
    "volta: comissão estornada e paga em parte não é esquecida na carga seguinte",
    "volta: corretor sai de contrato com comissão estornada e o histórico fica",
    "volta: contrato acima do combinado é lido e aceita outra carga",
    "volta: dinheiro ligado continua igual e o que apagaria um vínculo é recusado",
    "volta: conta de uma parte é recebida",
    "volta: link-legacy-money não existe nesta versão",
    "volta: estorno do ticket da venda dividida para como falho, sem mexer no dinheiro",
    "ida de novo: requeue-failed aplica o estorno que ficou parado",
    "ida de novo: a venda dividida volta a poder ser mudada",
)
(INDICE, LIGA, APARECE, RECUSAS, COMISSAO, INTEIRA, PAGA, CORRETOR, ACIMA, LIGADO, PARTE, COMANDO, ESTORNO,
 REFILA, MUDA) = ITENS
DIVISAO = (APARECE, RECUSAS, COMISSAO, PARTE, ESTORNO, REFILA, MUDA)


class Estado(r2b.Estado):
    cria_dados = EstadoR1.cria_dados

    def prepara(self):
        self.recusadas = set()
        EstadoR1.prepara(self)
        for nome in ITENS:
            self.planeja(self.item(nome))
        self.escreve()

    # ---------- pecas ----------

    def corretagem(self, tipo, valor):
        corretor = self.api("POST", "/partners", {"name": f"Corretor Inventado {tipo}", "types": ["broker"],
                                                  "person_kind": "individual"}, empresa=self.empresas[0])["id"]
        return {"broker_id": corretor, "rate": {"kind": tipo, "value": valor}, "due_on": self.prazo}

    def venda_em(self, contrato, placa, **mais):
        """Carga nova de 10 t ja ligada ao contrato."""
        venda = self.venda_nova(placa, 10_000)
        self.api("PATCH", f"/sales/{venda}", {"contract_id": contrato, **mais}, empresa=self.empresas[0])
        return venda

    def divide(self, partes, placa):
        e = self.empresas[0]
        venda = self.venda_nova(placa, 10_000)
        versao = self.api("GET", f"/sales/{venda}", empresa=e)["version"]
        self.api("PUT", f"/sales/{venda}/allocations", {
            "version": versao, "confirm_end_allocations": True,
            "allocations": [{"contract_id": c, "quantity": q} for c, q in partes.items()]}, empresa=e)
        return venda

    def estorna_ticket(self, venda):
        e = self.empresas[0]
        ticket = self.api("GET", f"/sales/{venda}", empresa=e)["ticket_id"]
        self.api("POST", f"/tickets/{ticket}/revert", empresa=e)
        self.espera(90, "o ticket estornado no estoque", lambda: self.api(
            "GET", f"/tickets/{ticket}", empresa=e)["stock_status"] == "reverted")

    def comissoes(self, contrato):
        return self.api("GET", f"/commissions?contract_id={contrato}", empresa=self.empresas[0])

    def linhas(self, *consultas):
        """As linhas inteiras, numa so foto de texto."""
        uniao = " UNION ALL ".join(f"SELECT to_jsonb(t) AS x FROM {c}" for c in consultas)
        return self.sql(f"SELECT coalesce(jsonb_agg(x ORDER BY x::text), '[]')::text FROM ({uniao}) u")[0][0]

    def retrato(self, venda):
        """Tudo que e da venda: ela, itens, partes, contas, parcelas, comissoes e as fixacoes dos contratos dela."""
        partes = f"SELECT id FROM finance.sale_allocations WHERE sale_id = '{venda}'"
        origem = (f"t.origin IN ('sale', 'sale_allocation') AND (t.origin_id = '{venda}' "
                  f"OR t.origin_id IN ({partes}))")
        return self.linhas(
            f"finance.sales t WHERE t.id = '{venda}'", f"finance.sale_items t WHERE t.sale_id = '{venda}'",
            f"finance.sale_allocations t WHERE t.sale_id = '{venda}'", f"finance.titles t WHERE {origem}",
            f"finance.installments t WHERE t.title_id IN (SELECT t.id FROM finance.titles t WHERE {origem})",
            f"finance.commissions t WHERE {origem}",
            "finance.fixations t WHERE t.contract_id IN (SELECT contract_id FROM finance.sale_allocations "
            f"WHERE sale_id = '{venda}')")

    def dinheiro_do_contrato(self, contrato):
        corretagens = f"SELECT id FROM finance.brokerages WHERE contract_id = '{contrato}'"
        return self.linhas(
            f"finance.brokerages t WHERE t.contract_id = '{contrato}'",
            f"finance.commissions t WHERE t.brokerage_id IN ({corretagens})",
            f"finance.titles t WHERE t.origin = 'brokerage' AND t.origin_id IN ({corretagens})")

    def legado(self):
        """Somas do dinheiro antigo (as linhas que o relatorio pode ligar), pelos ids guardados antes de ligar."""
        contas, comissoes = (", ".join(f"'{i}'" for i in ids) for ids in self.legados)
        return self.sql(
            f"SELECT (SELECT count(*) FROM finance.titles WHERE id IN ({contas})), "
            f"(SELECT sum(amount) FROM finance.installments WHERE title_id IN ({contas})), "
            f"(SELECT sum(settled) FROM finance.installments WHERE title_id IN ({contas})), "
            f"(SELECT count(*) FROM finance.commissions WHERE id IN ({comissoes})), "
            f"(SELECT sum(value) FROM finance.commissions WHERE id IN ({comissoes}))")[0]

    def vinculos(self):
        return self.linhas("finance.sale_allocation_legacy_links t")

    # ---------- o que a nova grava ----------

    def grava_na_nova(self):
        self.prazo = self.alvos[self.empresas[0]]["comum"]["delivery_until"]
        self.anota(INDICE, self.sql(
            "SELECT i.indisvalid AND i.indisready FROM pg_index i WHERE i.indexrelid = "
            "to_regclass('finance.commissions_inactive_origin_idx')") == [["t"]], "pg_index")
        # Antes de gravar qualquer outra coisa: o relatorio e o vinculo so enxergam o dinheiro da antiga.
        self.tenta([LIGA, LIGADO], self.liga)
        self.tenta([PARTE, PAGA], self.abre_caixa)
        self.tenta(list(DIVISAO), self.grava_divididas)
        self.tenta([INTEIRA], self.grava_inteira)
        self.tenta([ACIMA], self.grava_acima)
        if PAGA not in self.recusadas:
            self.tenta([PAGA], self.grava_paga)
        self.tenta([CORRETOR], self.grava_estornada_sem_pagamento)

    def liga(self):
        nova = self.versoes["nova"]
        self.legados = [[c for c, in self.sql(f"SELECT id FROM finance.{t} WHERE origin = 'sale'")]
                        for t in ("titles", "commissions")]
        antes = self.legado()
        relatorio = self.compose(nova, *APP, "legacy-links-report", "--output", "/tmp/vinculos.csv",
                                 registro="vinculos-relatorio.txt")
        codigo = re.search(r"code is ([0-9a-f]{64})", relatorio)
        if not codigo or "Será ligada" not in relatorio:
            raise Parada(f"o relatório não tem o que ligar: {relatorio[-600:]}")
        ensaiado = self.compose(nova, *APP, "link-legacy-money", "--list", codigo[1], "--rehearse")
        sem_gravar = self.vinculos() == "[]"
        feito = self.compose(nova, *APP, "link-legacy-money", "--list", codigo[1])
        self.ligados = self.vinculos()
        self.somas = self.legado()
        certo = sem_gravar and self.ligados != "[]" and antes == self.somas and "link(s) written" in feito
        self.anota(LIGA, certo, f"ensaio: {ensaiado.strip().splitlines()[-1]}; sem gravar: {sem_gravar}; "
                   f"{len(json.loads(self.ligados))} vínculo(s); somas antes {antes}, depois {self.somas}")

    def abre_caixa(self):
        self.caixa = self.api("POST", "/accounts", {"name": "Caixa 2a", "kind": "cash", "opening_balance": 1_000_000,
                                                    "opening_on": self.hoje.isoformat()}, empresa=self.empresas[0])["id"]

    def grava_divididas(self):
        """Tres divididas: toda com preco, com parte a fixar e com sobra sem contrato e sem preco."""
        e = self.empresas[0]
        a = self.alvos[e]
        por_saca = self.contrato(brokerage=self.corretagem("per_sack", 100))
        fixa = self.contrato(brokerage=self.corretagem("fixed", 50_000))
        a_fixar = self.api("POST", "/contracts", {
            **a["comum"], "kind": "sale", "partner_id": a["comprador"], "pricing": "to_be_fixed",
            "payment_modality": "on_fixation", "payment_term_days": 0}, empresa=e)["id"]
        self.com_comissao = (por_saca, fixa)
        self.a_fixar = a_fixar
        # venda -> (partes, contas vivas esperadas)
        self.divididas = {}
        # A primeira ja tinha conta inteira: dividir a estorna.
        primeira = {por_saca: 6 * T, self.contrato(): 4 * T}
        venda = self.venda_em(por_saca, "MNO1P23")
        versao = self.api("GET", f"/sales/{venda}", empresa=e)["version"]
        self.api("PUT", f"/sales/{venda}/allocations", {
            "version": versao, "confirm_end_allocations": True,
            "allocations": [{"contract_id": c, "quantity": q} for c, q in primeira.items()]}, empresa=e)
        self.toda = venda
        self.divididas[venda] = (primeira, 2)
        partes = {fixa: 6 * T, a_fixar: 4 * T}
        self.esperando = self.divide(partes, "MNO2P23")
        self.divididas[self.esperando] = (partes, 1)
        partes = {self.contrato(): 6 * T}
        self.sem_preco = self.divide(partes, "MNO3P23")
        self.divididas[self.sem_preco] = (partes, 1)
        for venda, (partes, _) in self.divididas.items():
            self.extras.append(("/sales/{id}", f"/sales/{venda}"))
            for contrato in partes:
                self.extras += [("/contracts/{id}", f"/contracts/{contrato}"),
                                ("/sales?contract_id=", f"/sales?contract_id={contrato}")]

    def grava_inteira(self):
        self.inteira = self.venda_em(self.contrato(), "MNO4P23")
        self.extras.append(("/sales/{id}", f"/sales/{self.inteira}"))

    def grava_acima(self):
        self.acima = self.contrato(quantity=5 * T)
        self.venda_em(self.acima, "MNO5P23", confirm_over_contract=True)
        self.extras.append(("/contracts/{id}", f"/contracts/{self.acima}"))

    def comissionada(self, placa):
        contrato = self.contrato(brokerage=self.corretagem("per_sack", 100))
        venda = self.venda_em(contrato, placa)
        comissao = self.espera(60, "a comissão da venda", lambda: self.comissoes(contrato))[0]
        return contrato, venda, comissao["title_id"]

    def estorna_comissionada(self, contrato, venda):
        conta = self.api("GET", f"/sales/{venda}", empresa=self.empresas[0])["title_id"]
        self.estorna_ticket(venda)
        self.espera(90, "a comissão estornada", lambda: [c["status"] for c in self.comissoes(contrato)] == ["reversed"])
        if conta:
            self.extras.append(("/titles/{id}", f"/titles/{conta}"))

    def grava_paga(self):
        e = self.empresas[0]
        self.pago, venda, self.devida = self.comissionada("MNO6P23")
        self.api("POST", "/settlements", {"account_id": self.caixa, "title_id": self.devida, "installment_number": 1,
                                          "amount": 5_000, "settled_on": self.hoje.isoformat()}, empresa=e)
        self.estorna_comissionada(self.pago, venda)
        conta = self.api("GET", f"/titles/{self.devida}", empresa=e)
        if (conta["amount"], conta["settled_amount"]) != (5_000, 5_000):
            raise Parada(f"a nova deixou a conta do corretor em {conta['amount']}, pago {conta['settled_amount']}")
        self.extras += [("/contracts/{id}", f"/contracts/{self.pago}"), ("/titles/{id}", f"/titles/{self.devida}")]

    def grava_estornada_sem_pagamento(self):
        self.sem_corretor, venda, _ = self.comissionada("MNO7P23")
        self.estorna_comissionada(self.sem_corretor, venda)
        self.extras.append(("/contracts/{id}", f"/contracts/{self.sem_corretor}"))

    # ---------- a volta ----------

    def confere_volta(self):
        # O estorno da dividida vai por ultimo: ele deixa um evento parado.
        for nome, prova in (
                (LIGADO, self.prova_ligado), (APARECE, self.prova_aparece), (RECUSAS, self.prova_recusas),
                (COMISSAO, self.prova_comissao), (INTEIRA, self.prova_inteira), (PAGA, self.prova_paga),
                (CORRETOR, self.prova_corretor), (ACIMA, self.prova_acima), (PARTE, self.prova_parte),
                (COMANDO, self.prova_comando), (ESTORNO, self.prova_estorno)):
            if nome not in self.recusadas:
                self.tenta([nome], prova)

    def duas_vezes(self):
        self.confere_volta()
        self.tenta([r2b.REPETIDO], self.repete)

    def prova_aparece(self):
        e, erros = self.empresas[0], []
        for venda, (partes, vivas) in self.divididas.items():
            veio = self.api("GET", f"/sales/{venda}", empresa=e)
            if {p["contract_id"]: p["quantity"] for p in veio["allocations"]} != partes:
                erros.append(f"{venda}: partes {veio['allocations']}")
            for contrato, quantidade in partes.items():
                entregue = self.api("GET", f"/contracts/{contrato}", empresa=e)["delivered"]
                lista = [v["id"] for v in self.api("GET", f"/sales?contract_id={contrato}", empresa=e)]
                if entregue != quantidade or lista.count(venda) != 1:
                    erros.append(f"contrato de {quantidade}: entregue {entregue}, a venda {lista.count(venda)} vez(es)")
            contas = self.sql(r2b.CONTAS.format(v=venda))[0][0]
            if contas != str(vivas):
                erros.append(f"{venda}: {contas} contas vivas, e não {vivas}")
        self.anota(APARECE, not erros, "; ".join(erros) or f"{len(self.divididas)} vendas divididas")

    def nao_grava(self, foto, nome, codigo_esperado, pedido):
        """O pedido e recusado com esse codigo, e a foto de antes continua igual. Devolve o erro, se houver."""
        antes = foto()
        codigo, corpo = pedido()
        iguais = foto() == antes
        if 400 <= codigo < 500 and codigo_esperado in json.dumps(corpo) and iguais:
            return []
        return [f"{nome}: respondeu {codigo} {json.dumps(corpo)[:160]}; nada mudou: {iguais}"]

    def prova_recusas(self):
        e = self.empresas[0]
        erros = []
        for nome, venda, pedido in (
                ("digitar preço", self.sem_preco, lambda: self.pede(
                    e, "PATCH", f"/sales/{self.sem_preco}", {"price_per_sack": 13_000})),
                ("cancelar", self.sem_preco, lambda: self.pede(e, "POST", f"/sales/{self.sem_preco}/cancel")),
                ("fixar", self.esperando, lambda: self.pede(e, "POST", "/fixations", {
                    "contract_id": self.a_fixar, "quantity": 4 * T, "price_per_sack": 13_500,
                    "fixed_on": self.hoje.isoformat()})),
                ("trocar o contrato", self.toda, lambda: self.pede(
                    e, "PATCH", f"/sales/{self.toda}", {"contract_id": next(iter(self.divididas[self.sem_preco][0]))}))):
            erros += self.nao_grava(lambda: self.retrato(venda), nome, "sale_split_locked", pedido)
        self.anota(RECUSAS, not erros, "; ".join(erros) or "quatro pedidos recusados com sale_split_locked")

    def prova_comissao(self):
        e, erros = self.empresas[0], []
        # O primeiro ja e por saca; o segundo e de valor fixo e passaria a ser por entrega.
        for contrato, valor in zip(self.com_comissao, (200, 100)):
            corretor = self.api("GET", f"/contracts/{contrato}", empresa=e)["brokerage"]["broker_id"]
            erros += self.nao_grava(
                lambda: self.dinheiro_do_contrato(contrato), f"mudar para {valor} por saca", "brokerage_split_locked",
                lambda: self.pede(e, "PATCH", f"/contracts/{contrato}", {"brokerage": {
                    "broker_id": corretor, "rate": {"kind": "per_sack", "value": valor}, "due_on": self.prazo}}))
        self.anota(COMISSAO, not erros, "; ".join(erros) or "por entrega e fixa: recusadas, sem gravar")

    def prova_inteira(self):
        self.estorna_ticket(self.inteira)
        self.espera(90, "a conta da venda inteira sair", lambda: self.sql(
            r2b.CONTAS.format(v=self.inteira)) == [["0"]])
        self.anota(INTEIRA, True, "ticket estornado e nenhuma conta viva")

    def prova_paga(self):
        e = self.empresas[0]
        propostas = "SELECT count(*) FROM finance.broker_debit_proposals"
        antes = self.sql(propostas)
        venda = self.venda_em(self.pago, "MNO8P23")
        novas = self.espera(60, "a comissão nova", lambda: [
            c for c in self.comissoes(self.pago) if venda in (c["origin_id"], c["origin_sale_id"])])
        conta = self.api("GET", f"/titles/{novas[0]['title_id']}", empresa=e)
        estornadas = [c["status"] for c in self.comissoes(self.pago)].count("reversed")
        a_pagar = conta["amount"] - conta["settled_amount"]
        certo = (len(novas) == 1 and a_pagar == novas[0]["value"] and conta["settled_amount"] == 5_000
                 and estornadas == 1 and self.sql(propostas) == antes)
        self.anota(PAGA, certo, f"a pagar {a_pagar}, comissão nova {novas[0]['value']}, pago {conta['settled_amount']}, "
                   f"estornadas {estornadas}, propostas de débito {antes[0][0]} -> {self.sql(propostas)[0][0]}")

    def prova_corretor(self):
        e = self.empresas[0]
        codigo, corpo = self.pede(e, "PATCH", f"/contracts/{self.sem_corretor}", {"brokerage": None})
        ficaram = self.sql("SELECT c.status FROM finance.commissions c JOIN finance.brokerages b "
                           f"ON b.id = c.brokerage_id WHERE b.contract_id = '{self.sem_corretor}'")
        self.anota(CORRETOR, codigo == 200 and ficaram == [["reversed"]],
                   f"respondeu {codigo} {'' if codigo == 200 else json.dumps(corpo)[:200]}; comissões: {ficaram}")

    def prova_acima(self):
        e = self.empresas[0]
        antes = self.api("GET", f"/contracts/{self.acima}", empresa=e)
        self.venda_em(self.acima, "MNO9P23")
        depois = self.api("GET", f"/contracts/{self.acima}", empresa=e)
        certo = antes["delivered"] == 10 * T and depois["delivered"] == 20 * T and antes["quantity"] == 5 * T
        self.anota(ACIMA, certo, f"combinado {antes['quantity']}, entregue {antes['delivered']} -> {depois['delivered']}")

    def prova_ligado(self):
        e = self.empresas[0]
        erros = []
        if (self.legado(), self.vinculos()) != (self.somas, self.ligados):
            erros.append(f"somas {self.somas} -> {self.legado()}")
        contrato = self.alvos[e]["contratos"][0]
        antes = (self.dinheiro_do_contrato(contrato), self.vinculos())
        codigo, corpo = self.pede(e, "PATCH", f"/contracts/{contrato}", {"brokerage": None})
        iguais = (self.dinheiro_do_contrato(contrato), self.vinculos()) == antes
        if codigo < 400 or not iguais:
            erros.append(f"tirar o corretor respondeu {codigo}; nada mudou: {iguais}")
        self.anota(LIGADO, not erros, "; ".join(erros) or
                   f"somas {self.somas}; tirar o corretor respondeu {codigo}: {json.dumps(corpo)[:120]}")

    def prova_parte(self):
        conta = self.sql("SELECT t.id FROM finance.titles t JOIN finance.sale_allocations a ON t.origin = "
                         "'sale_allocation' AND t.origin_id = a.id WHERE t.deleted_at IS NULL "
                         f"AND t.reversed_by_offset_id IS NULL AND a.sale_id = '{self.esperando}'")[0][0]
        self.api("POST", "/settlements", {"account_id": self.caixa, "title_id": conta, "installment_number": 1,
                                          "amount": 1_000, "settled_on": self.hoje.isoformat()},
                 empresa=self.empresas[0])
        self.anota(PARTE, True, "recebimento gravado")

    def prova_comando(self):
        codigo, saida, erro = self.compose(self.versoes["volta"], *APP, "legacy-links-report", "--output",
                                           "/tmp/volta.csv", aceita_erro=True)
        self.anota(COMANDO, codigo != 0 and "unrecognized subcommand" in saida + erro,
                   f"saiu com {codigo}: {(erro or saida).strip()[:200]}")

    def prova_estorno(self):
        antes, parados = self.retrato(self.toda), {i for i, in self.sql("SELECT id FROM outbox.events")}
        self.estorna_ticket(self.toda)
        evento = self.espera(120, "o evento que o financeiro recusa", lambda: [
            linha for linha in self.sql("SELECT id, event_type, replace(coalesce(last_error, ''), chr(10), ' ') "
                                        "FROM outbox.events WHERE attempts > 0") if linha[0] not in parados])
        self.evento_parado, tipo, motivo = evento[0]
        # As dez tentativas levariam mais de uma hora: o ensaio antecipa so o relogio deste evento.
        self.espera(300, "o evento parar de vez", lambda: self.sql(
            f"UPDATE outbox.events SET next_attempt_at = now() WHERE id = '{self.evento_parado}' AND failed_at IS NULL")
            or self.sql(f"SELECT 1 FROM outbox.events WHERE id = '{self.evento_parado}' AND failed_at IS NOT NULL"),
            passo=5)
        iguais = self.retrato(self.toda) == antes
        self.anota(ESTORNO, len(evento) == 1 and iguais and "dividida" in motivo,
                   f"{tipo} parado: {motivo[:200]}; dinheiro e partes iguais: {iguais}")

    def repete(self):
        """O mesmo PATCH oito vezes juntas e mais uma, num contrato com comissao por entrega."""
        e = self.empresas[0]
        contrato = self.contrato(brokerage=self.corretagem("per_sack", 100))
        venda = self.venda_nova("KLM0N12", 10_000)
        largada, codigos = r2b.threading.Barrier(8), []

        def pede():
            largada.wait(timeout=30)
            codigos.append(self.pede(e, "PATCH", f"/sales/{venda}", {"contract_id": contrato})[0])

        preso = r2b.threading.Thread(target=self.sql, args=(
            f"BEGIN; SELECT 1 FROM finance.sales WHERE id = '{venda}' FOR UPDATE; SELECT pg_sleep(5); COMMIT;",))
        preso.start()
        self.espera(30, "a venda presa no banco", lambda: self.sql(
            "SELECT 1 FROM pg_stat_activity WHERE wait_event = 'PgSleep'"), passo=0.2)
        pedidos = [r2b.threading.Thread(target=pede) for _ in range(8)]
        for pedido in pedidos:
            pedido.start()
        for pedido in pedidos:
            pedido.join()
        preso.join()
        juntos = sorted(codigos)
        codigos.append(self.pede(e, "PATCH", f"/sales/{venda}", {"contract_id": contrato})[0])
        contas = self.sql(r2b.CONTAS.format(v=venda))[0][0]
        comissoes = len(self.comissoes(contrato))
        certo = (contas == "1" and comissoes == 1 and len(codigos) == 9 and juntos == [200] + [409] * 7
                 and 400 <= codigos[-1] < 500 and codigos[-1] != 429)
        self.anota(r2b.REPETIDO, certo, f"respostas {sorted(codigos)}, contas {contas}, comissões {comissoes}")

    # ---------- ida de novo ----------

    def refila(self):
        antes = self.sql(r2b.CONTAS.format(v=self.toda))[0][0]
        saida = self.compose(self.versoes["nova"], *APP, "requeue-failed", "--id", self.evento_parado)
        self.espera(120, "o evento parado ser aplicado", lambda: self.sql(
            f"SELECT count(*) FROM outbox.events WHERE id = '{self.evento_parado}'") == [["0"]])
        depois = self.sql(r2b.CONTAS.format(v=self.toda))[0][0]
        self.anota(REFILA, (antes, depois) == ("2", "0"), f"{saida.strip()}; contas vivas {antes} -> {depois}")

    def muda(self):
        e = self.empresas[0]
        contrato = next(iter(self.divididas[self.sem_preco][0]))
        versao = self.api("GET", f"/sales/{self.sem_preco}", empresa=e)["version"]
        self.api("PUT", f"/sales/{self.sem_preco}/allocations", {
            "version": versao, "confirm_end_allocations": True,
            "allocations": [{"contract_id": contrato, "quantity": 7 * T}]}, empresa=e)
        veio = self.api("GET", f"/sales/{self.sem_preco}", empresa=e)["allocations"]
        self.anota(MUDA, [(p["contract_id"], p["quantity"]) for p in veio] == [(contrato, 7 * T)], f"partes {veio}")

    def prova_recusa(self):
        # O ciclo chama isto com a nova no ar outra vez, antes de por a antiga pura.
        for nome, prova in ((REFILA, self.refila), (MUDA, self.muda)):
            if nome in self.recusadas:
                continue
            if nome == REFILA and not hasattr(self, "evento_parado"):
                self.anota(nome, False, "não houve evento parado para repor")
            else:
                self.tenta([nome], prova)
        EstadoR1.prova_recusa(self)


r1.Estado = Estado

if __name__ == "__main__":
    sys.exit(r1.principal())
