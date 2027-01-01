#!/usr/bin/env python3
"""Ensaio 12: o 9, da producao para a linha de hoje, com uma volta que ja tem quase tudo o que a nova tem. SO NA NUVEM.

  python3 ensaio_publicacao-r12.py --antiga A --nova N --volta V --pasta PASTA_NOVA
  python3 ensaio_publicacao-r12.py --autoteste

Muda so as provas em que a volta do ensaio 9 nao tinha a funcao: aqui ela le, usa e guarda. Ver LEIA-r12.md.
"""
import datetime as dt
import hashlib
import importlib.util
import json
import sys
from pathlib import Path

sys.dont_write_bytecode = True
_spec = importlib.util.spec_from_file_location("r9", Path(__file__).resolve().parent / "ensaio_publicacao-r9.py")
r9 = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(r9)
r8, r7, r1 = r9.r8, r9.r7, r9.r1
Parada, T, MOTIVO, APAGADO, RETIDO = r9.Parada, r9.T, r9.MOTIVO, r9.APAGADO, r9.RETIDO

r7.ANTIGA = "53e2467f23ed5d46010dc91ffa304d75de8517a4"
r7.NOVA = "8906b5926c25c418cf760ac17863d6406f5351c2"
r7.VOLTA = "67e7424ee3fa897b39c2aee5156168c406d39889"
r7.SO_DA_NOVA = ("input_receipt:create",)
# O primeiro e o indice novo: a copia de uma conta viva tem de bater nele.
r1.INDICES = ("titles_origin_live_key", "titles_origin_seq_key", "commissions_origin_active_key")
r1.RETIRADO = "titles_origin_active_key"
ANTIGOS = ("titles_origin_key", "titles_origin_active_key", "commissions_origin_key")
SAIRAM = "ida: os três índices de origem antigos saíram"
MOTIVO_DE_LA = "Motivo inventado na volta."

# O que cada prova diz agora: nome no ensaio 7, 8 ou 9 -> nome aqui.
NOMES = {
    r7.V_PERDAO: "volta: um Não cobrar é feito lá, e o movimento do feito na nova não se estorna",
    r7.V_TICKET: "volta: ticket com descontos no estoque: peso e descontos recusados, placa aceita, descontos iguais",
    r7.V_MEMBRO: "volta: editar o membro mostra e mantém as permissões que a antiga não tinha",
    r7.I_PERDAO: "ida de novo: os dois Não cobrar deixados, o da nova e o da volta, se desfazem",
    r8.V_HORARIO: "volta: o horário é lido igual, a batida entra, e excluir funcionário com horário funciona",
    r8.V_ACIMA: "volta: a compra acima do saldo é recusada sem gravar",
    r8.I_ACIMA: "ida de novo: com o saldo negativo da antiga tudo abre, a compra segue recusada e uma entrada soma",
    r9.FAZENDA[1]: "volta: a fazenda vê essa saída, e também a lançada lá",
    r9.FAZENDA[2]: "ida de novo: a fazenda vê as duas saídas",
    r9.OUTRA_SAFRA[1]: "volta: outra saída só troca de safra com o motivo, e os dois motivos estão no histórico",
    r9.OUTRA_SAFRA[2]: "ida de novo: a trocada na volta está na outra safra, com o motivo, e só sai dela com outro",
    r9.VIA[1]: "volta: o contrato só é removido com o motivo, fica em \"Removidos\", e a via continua no banco",
    r9.VIA[2]: "ida de novo: ele está em \"Removidos\" com o motivo da volta, volta para a lista, e a via abre igual",
    r9.MAQUINA[1]: "volta: a conta mostra a máquina e é corrigida com ela, e a máquina é desativada lá",
    r9.PARTES[1]: "volta: o vídeo abre, um envio começado na nova termina lá, e a limpeza encerra os outros dois",
    r9.PARTES[2]: "ida de novo: a observação tem os três vídeos, e os dois envios continuam encerrados",
    r9.MES[0]: "nova: pagamento em mês fechado é recusado e não se cancela, e em mês aberto é aceito",
    r9.MES[1]: "volta: os dois pagamentos aparecem iguais, e o mês fechado recusa outro e recusa cancelar",
    r9.GUIAS[1]: "volta: o bloco soma igual à guia, também com uma compra digitada lá",
    r9.SEMENTE[1]: "volta: a semente muda de nome e continua com o peso",
    r9.CHAVE[0]: "nova: chave de integração com uma permissão que a antiga não tinha",
    r9.CHAVE[1]: "volta: as permissões da chave mudam, e essa fica",
    r9.RETIRADAS[1]: "volta: lê as retiradas, registra e responde outra, e desfazer e excluir apagam o que devem",
    r9.RETIRADAS[2]: "ida de novo: a desfeita fora do total, a respondida na volta igual, e a que esperava é respondida",
    r9.NAVEGADOR[1]: "volta: a sessão da nova vale, e a pessoa entra de novo com o mesmo navegador",
    r9.LISTA_GUIAS[1]: "volta: a lista de guias soma com a compra de lá, e nenhuma retenção ou estorno de antes muda",
    r9.REMOVIDO[1]: "volta: o contrato removido está em \"Removidos\" com o motivo, e a via assinada no banco",
    r9.DIAS[1]: "volta: rotina de 9 dias atrás, mudada no banco: são criadas a de hoje e as dos 6 dias anteriores",
    r9.DIAS[2]: "ida de novo: as mesmas execuções da volta, e nenhuma a mais",
    r9.ROTINA[1]: "volta: a mesma execução e a mesma observação, e as outras páginas da fazenda iguais",
    **{r9.GRUPOS[chave][1][n]: nome for chave, n, nome in (
        ("COMPANY_NEGATIVE_ACTIVE", 1,
         "volta: lê o estoque abaixo de zero, uma entrada soma, a saída pede confirmação, e uma carga entra"),
        ("COMPANY_NEGATIVE_ACTIVE", 2,
         "ida de novo: mesmo saldo, a carga da volta lançada, e a saída pede confirmação"),
        ("CONTRACTS_BY_VALUE_OPEN", 1,
         "volta: lê o contrato por valor igual, soma outra carga, altera, e cadastra outro"),
        ("CONTRACTS_BY_VALUE_OPEN", 2,
         "ida de novo: o contrato por valor traz a carga da volta e é alterado, e o cadastrado lá está igual"),
        ("REVERSAL_REASON_REQUIRED", 1,
         "volta: lê o motivo da nova, e outro lançamento só é desfeito com motivo"),
        ("REVERSAL_REASON_REQUIRED", 2, "ida de novo: os dois motivos, o da nova e o da volta, continuam lá"),
        ("CUSTOMER_CREDIT_ACTIVE", 1,
         "volta: mostra o que resta de cada crédito; pela baixa e pelo extrato nada se desfaz, e pelo crédito sim"),
        ("CUSTOMER_CREDIT_ACTIVE", 2, "ida de novo: o uso é desfeito, e os dois créditos voltam inteiros"))},
}


def renomeia(valor):
    """O mesmo valor, com cada nome de prova trocado, tambem dentro de tuplas e dicionarios."""
    if type(valor) is str:
        return NOMES.get(valor, valor)
    if type(valor) is tuple:
        return tuple(map(renomeia, valor))
    if type(valor) is dict:
        return {chave: renomeia(v) for chave, v in valor.items()}
    return valor


for modulo in (r7, r8, r9):
    for nome, valor in list(vars(modulo).items()):
        if not nome.startswith("__") and (novo := renomeia(valor)) != valor:
            setattr(modulo, nome, novo)
# O que diz se a parte da via roda: a volta devolve um contrato removido.
r9.POR_TEXTO = tuple(
    (grupo, itens, "VOLTA", '"/contracts/{id}/restore"', "backend/openapi.json") if grupo == "via" else
    (grupo, itens, *resto) for grupo, itens, *resto in r9.POR_TEXTO)


class Estado(r9.Estado):
    de_la = None

    def prepara(self):
        super().prepara()
        self.planeja(self.item(SAIRAM))
        self.escreve()

    def confere_migracao(self, sem_conferir_antes):
        super().confere_migracao(sem_conferir_antes)
        ficaram = self.sql("SELECT relname FROM pg_class WHERE relkind = 'i' "
                           f"AND relname IN ({', '.join(map(repr, ANTIGOS))})")
        self.confere(SAIRAM, [f"ficaram: {ficaram}"] if ficaram else [], ", ".join(ANTIGOS))

    def ticket_lancado(self, empresa, ticket):
        """O ticket digitado espera a aprovacao, na nova e na volta."""
        aprovacao = (self.api("GET", f"/tickets/{ticket}", empresa=empresa).get("manual") or {}).get("approval") or {}
        if aprovacao.get("status") == "waiting":
            self.api("POST", f"/manual-tickets/{ticket}/approve", {"version": aprovacao["version"]}, empresa=empresa)
            return False
        return super().ticket_lancado(empresa, ticket)

    # ---------- ensaio 7 ----------

    def grava_desfeita(self):
        """Como no ensaio 7, com o motivo, que a nova pede antes de olhar a safra."""
        dias = dt.timedelta(days=60)
        safra = self.api("POST", "/harvests", {
            "name": "Trigo a fechar", "crop": "wheat", "starts_on": (self.hoje - dias).isoformat(),
            "ends_on": (self.hoje + dias).isoformat()}, empresa=self.f)["id"]
        produtor = self.pessoa_nova("Produtor Exemplo do Trigo", "producer", self.f)
        self.api("POST", "/board-prices", {"product_id": self.produto(), "price_per_sack": 12_000}, empresa=self.f)
        self.movimento("entry", 2 * T, dono=produtor, safra=safra)
        _, movimento = self.compra(produtor, harvest_id=safra)
        self.fechados["wheat"] = self.api("POST", "/harvest-closings", {
            "harvest_id": safra, "products": [{"product_id": self.produto()}]}, empresa=self.f)["id"]
        caminho = f"/movements/{movimento}/reverse"
        erros = self.recusado("sem motivo", '"field": "reason"', lambda: self.pede(self.f, "POST", caminho, {}))
        erros += self.recusado("com motivo", "harvest_closing_in_force",
                               lambda: self.pede(self.f, "POST", caminho, {"reason": MOTIVO}))
        self.confere(r7.DESFEITA, erros, "sem motivo, 422 em reason; com ele, 422 harvest_closing_in_force; nada mudou")

    def volta_perdao(self):
        antes = self.divida(self.produtor)
        self.perdao_de_la = self.perdoa(T)
        depois = self.divida(self.produtor)
        erros = [] if antes - depois == T else [f"dívida {antes} -> {depois}"]
        erros += self.recusado("estornar o movimento do Não cobrar", "movement_not_reversible", lambda: self.pede(
            self.f, "POST", f"/movements/{self.perdao['movement_id']}/reverse", {}))
        self.confere(r7.V_PERDAO, erros, f"dívida {antes} -> {depois} g; movement_not_reversible, nada gravado")

    def ida_perdao(self):
        dividas = [self.divida(self.produtor)]
        for perdao in (self.perdao, self.perdao_de_la):
            self.pede_ok(self.f, "POST", f"/grain-debts/waivers/{perdao['action_id']}/reverse", {"reason": MOTIVO})
            dividas.append(self.divida(self.produtor))
        certo = [dividas[0], dividas[0] + 2 * T, dividas[0] + 3 * T]
        self.confere(r7.I_PERDAO, [] if dividas == certo else [f"dívida a cada passo {dividas}, e não {certo}"],
                     f"dívida {dividas} g")

    def volta_ticket(self):
        t, caminho = self.ticket(self.com_desconto), f"/tickets/{self.com_desconto}"
        erros = []
        for nome, corpo in (("peso novo", {"gross_weight_kg": t["gross_weight_kg"] + 100}),
                            ("descontos novos", {"manual_discounts": {"moisture": "1.00"}})):
            erros += self.recusado(nome, "ticket_in_stock", lambda: self.pede(
                self.f, "PATCH", caminho, {**corpo, "reason": MOTIVO}))
        codigo = self.pede(self.f, "PATCH", caminho, {"tractor_plate": "EFG1H23", "reason": MOTIVO})[0]
        if codigo != 200:
            erros.append(f"a placa respondeu {codigo}")
        agora = self.ticket(self.com_desconto)
        mudou = [c for c in ("discounts", "gross_weight_kg", "final_weight_kg") if agora[c] != t[c]]
        if mudou or not t["discounts"]:
            erros.append(f"mudaram: {mudou}; descontos lidos: {len(t['discounts'])}")
        self.confere(r7.V_TICKET, erros, "422 ticket_in_stock nos dois; placa 200; descontos e pesos iguais")

    def volta_membro(self):
        visto = self.api("GET", f"/members/{self.membro}", empresa=self.f)["permissions"]
        self.pede_ok(self.f, "PATCH", f"/members/{self.membro}", {"permissions": [*visto, "partner:create"]})
        veio = self.permissoes_do_membro()
        certo = sorted({*self.permissoes, r7.GERENCIA, r7.VINCULADO, "partner:create"})
        self.confere(r7.V_MEMBRO, [] if veio == certo else [f"guardadas {veio}, e não {certo}"], f"guardadas: {veio}")

    # ---------- ensaio 8 ----------

    def volta_horario(self):
        if self.horarios(self.fica) != self.horario:
            raise Parada("o horário lido na volta não é o gravado na nova")
        super().volta_horario()

    def volta_acima(self):
        if r7.ACIMA in self.recusadas:
            raise Parada("a compra acima do saldo da antiga não foi preparada")
        erros = self.recusado("a compra", "purchase_above_balance", lambda: self.pede(
            self.f, "POST", "/purchases", self.compra_acima()))
        if self.saldo_do(self.sem_grao) != -T:
            erros.append(f"saldo {self.saldo_do(self.sem_grao)}, e não {-T}")
        self.confere(r8.V_ACIMA, erros, f"422 purchase_above_balance; saldo {-T} g, o da antiga")

    def ida_acima(self):
        """A do ensaio 8 abre tambem a compra que a volta aceitava; aqui so ha a da antiga."""
        saldo = self.saldo_do(self.sem_grao)
        erros = [] if saldo == -T else [f"saldo {saldo}, e não {-T}"]
        for caminho in ("/purchases", f"/purchases/{self.acima}", f"/stock-balances?owner_id={self.sem_grao}",
                        f"/grain-debts?owner_id={self.sem_grao}"):
            codigo = self.pede(self.f, "GET", caminho)[0]
            if codigo != 200:
                erros.append(f"{caminho.split('?')[0]}: {codigo}")
        erros += self.recusado("outra compra", "purchase_above_balance", lambda: self.pede(
            self.f, "POST", "/purchases", self.compra_acima()))
        self.movimento("entry", T, dono=self.sem_grao)
        if self.saldo_do(self.sem_grao) != saldo + T:
            erros.append("a entrada não somou")
        self.confere(r8.I_ACIMA, erros, f"abre; 422 purchase_above_balance; entrada leva {saldo} a {saldo + T} g")

    # ---------- a fazenda ve o grao dela saindo da cerealista ----------

    def volta_fazenda(self):
        erros = self.confere_saidas(2 * T)
        self.movimento("exit", T, dono=self.da_fazenda)
        self.confere(r9.FAZENDA[1], erros + self.confere_saidas(T, 2 * T), "a de 2 t, e depois também a de 1 t")

    # ---------- pagamento a funcionario: o do mes fechado vem da antiga, que ainda o aceita ----------

    def cria_dados(self):
        mes = super().cria_dados()
        self.tenta(r9.MES, self.prepara_mes)
        return mes

    def prepara_mes(self):
        self.premiado = self.pessoa_nova("Funcionário Exemplo Premiado", "employee", self.empresas[0])
        codigo, corpo = self.premio(self.mes)
        if codigo != 201:
            raise Parada(f"na antiga, o pagamento no mês fechado respondeu {codigo}: {str(corpo)[:300]}")

    def recusas_do_mes(self, *meses):
        """Os pagamentos como estavam, e o mes fechado recusa outro e recusa cancelar o que tem."""
        pagos, erros = self.confere_premios(*meses)
        erros += self.recusado("outro no mês fechado", "period_closed", lambda: self.premio(self.mes))
        erros += self.recusado("cancelar o do mês fechado", "period_closed", lambda: self.pede(
            self.empresas[0], "POST", f"/employee-payments/{pagos[self.mes]}/cancel"))
        return erros + self.confere_premios(*meses)[1]

    def nova_mes(self):
        self.este_mes = f"{self.hoje:%Y-%m}"
        erros = self.recusas_do_mes(self.mes)
        codigo = self.premio(self.este_mes)[0]
        if codigo != 201:
            erros.append(f"mês aberto respondeu {codigo}")
        self.confere(r9.MES[0], erros + self.confere_premios(self.mes, self.este_mes)[1],
                     "422 period_closed nos dois pedidos; no mês aberto, 201")

    def volta_mes(self):
        self.confere(r9.MES[1], self.recusas_do_mes(self.mes, self.este_mes),
                     "os dois; 422 period_closed nos dois pedidos")

    # ---------- a guia do imposto ----------

    def volta_guias(self):
        erros = self.confere_guia(1)
        produtor = self.api("GET", f"/purchases/{self.na_guia}", empresa=self.f)["producer_id"]
        self.compra(produtor, producer_note="note_to_come")
        self.espera(120, "a compra da volta na guia", lambda: self.valor_da_guia() == 2 * RETIDO)
        self.confere(r9.GUIAS[1], erros + self.confere_guia(2), "R$ 30,00 em todos, e R$ 60,00 com a compra de lá")

    def volta_lista_guias(self):
        erros, veio = self.confere_lista_guias(2), self.anotadas()
        mudou = sum(veio.get(linha) != valor for linha, valor in self.na_nova.items())
        if mudou:
            erros.append(f"{mudou} linha(s) mudaram ou sumiram")
        self.confere(r9.LISTA_GUIAS[1], erros, f"uma guia, R$ 60,00 em aberto; {len(self.na_nova)} linhas iguais")

    # ---------- saida da companhia sem venda ----------

    def confere_no_banco(self, **certas):
        """(situacao, motivo) da doada, da que espera e da feita na volta."""
        veio = {ticket: (situacao, motivo) for ticket, situacao, motivo in self.sql(
            "SELECT ticket_id, status, coalesce(reason, '') FROM finance.company_withdrawals "
            f"WHERE company_id = '{self.f}'")}
        certo = {self.doada: certas["doada"], self.sem_resposta: ("waiting", "")}
        if self.de_la:
            certo[self.de_la] = certas["de_la"]
        return [] if veio == certo else [f"retiradas: {sorted(veio.values())}, e não {sorted(certo.values())}"]

    def responde(self, ticket):
        """A lista tem de ter sido lida antes: o pedido leva a versao dela."""
        linha = self.da_lista[ticket]
        self.pede_ok(self.f, "PATCH", f"{r9.SEM_VENDA}/{linha['id']}", {
            "version": linha["version"], "purpose": "own_use", "reason": MOTIVO})

    def volta_retiradas(self):
        doada = self.doada, "answered", "donation", MOTIVO, 4 * T
        espera = self.sem_resposta, "waiting", "", "", 6 * T
        erros = self.confere_sem_venda("", doada, espera) + self.confere_no_banco(doada=("answered", MOTIVO))
        self.de_la = self.sai_sem_venda("MNO9P34", 17_000)
        erros += self.confere_sem_venda("", doada, espera, (self.de_la, "waiting", "", "", 2 * T))
        self.responde(self.de_la)
        respondida = self.de_la, "answered", "own_use", MOTIVO, 2 * T
        erros += self.confere_sem_venda("", doada, espera, respondida)
        self.pede_desfazer(self.doada, "feito")
        self.espera(120, "a retirada desfeita", lambda: not self.confere_no_banco(
            doada=("undone", MOTIVO), de_la=("answered", MOTIVO)))
        for metodo, caminho in (("DELETE", ""), ("POST", "/purge")):
            self.pede_ok(self.f, metodo, f"/partners/{self.recebeu}{caminho}")
        self.espera(120, "o motivo apagado", lambda: not self.confere_no_banco(
            doada=("undone", APAGADO), de_la=("answered", MOTIVO)))
        desfeita = self.doada, "undone", "donation", APAGADO, 4 * T
        erros += self.confere_sem_venda("&status=undone", desfeita)
        erros += self.confere_sem_venda("", desfeita, espera, respondida)
        self.confere(r9.RETIRADAS[1], erros, "as duas lidas; a de 2 t registrada e respondida; a doada desfeita e sem o "
                                             "motivo, fora do total de 8 t")

    def ida_retiradas(self):
        desfeita = self.doada, "undone", "donation", APAGADO, 4 * T
        respondida = self.de_la, "answered", "own_use", MOTIVO, 2 * T
        erros = self.confere_sem_venda("&status=undone", desfeita)
        erros += self.confere_sem_venda("", desfeita, respondida, (self.sem_resposta, "waiting", "", "", 6 * T))
        self.responde(self.sem_resposta)
        erros += self.confere_sem_venda("", desfeita, respondida,
                                        (self.sem_resposta, "answered", "own_use", MOTIVO, 6 * T))
        self.confere(r9.RETIRADAS[2], erros, "as três na lista, total de 8 t; a de 6 t respondida como uso próprio")

    # ---------- entrada com o cookie do navegador ----------

    def volta_navegador(self):
        erros = self.confere_sessao(self.sessao_da_nova, "da nova")
        self.sessao_da_volta, navegador, no_banco = self.entra_de_novo(self.navegador)
        iguais = navegador == self.navegador, no_banco == hashlib.sha256(self.navegador.encode()).hexdigest()
        if iguais != (True, True):
            erros.append(f"(mesmo cookie, mesmo hash): {iguais}")
        self.confere(r9.NAVEGADOR[1], erros + self.confere_sessao(self.sessao_da_volta, "da volta"),
                     "as duas sessões valem; mesmo cookie e mesmo hash")

    # ---------- peso da embalagem da semente ----------

    def volta_semente(self):
        erros = self.confere_semente("Semente inventada", r9.EMBALAGEM)
        self.pede_ok(self.f, "PATCH", f"/products/{self.semente}", {"name": "Semente da volta"})
        self.confere(r9.SEMENTE[1], erros + self.confere_semente("Semente da volta", r9.EMBALAGEM), "nome novo e 20 kg")

    # ---------- contrato removido ----------

    def volta_removido(self):
        erros = self.confere_removido()
        veio = self.pede(self.f, "GET", f"/contracts/{self.engano}")[0], self.sql(
            "SELECT c.removal_reason, count(a.id) FROM finance.contracts c LEFT JOIN finance.contract_attachments a "
            f"ON a.contract_id = c.id AND a.removed_at IS NULL WHERE c.id = '{self.engano}' GROUP BY c.id")
        if veio != (200, [[MOTIVO, "1"]]):
            erros.append(f"(página, motivo e vias no banco): {veio}")
        self.confere(r9.REMOVIDO[1], erros, "fora da lista e em \"Removidos\", com o motivo; a página abre; uma via")

    def volta_via(self):
        caminho = f"/contracts/{self.com_via}"
        erros = self.recusado("sem motivo", "Informe o motivo, com pelo menos 10 caracteres.",
                              lambda: self.pede(self.f, "DELETE", caminho))
        self.pede_ok(self.f, "DELETE", caminho, {"reason": MOTIVO_DE_LA})
        veio = (self.com_via in self.contratos(),
                self.contratos("&status=removed").get(self.com_via, {}).get("removal_reason"), self.conta_linhas(
                    f"finance.contract_attachments WHERE id = '{self.via}' AND removed_at IS NULL"))
        if veio != (False, MOTIVO_DE_LA, 1):
            erros.append(f"(na lista, motivo em \"Removidos\", vias no banco): {veio}")
        self.confere(r9.VIA[1], erros, "422 sem motivo; com ele, em \"Removidos\", com uma via no banco")

    def ida_via(self):
        c = self.contratos("&status=removed")[self.com_via]
        erros = [] if c.get("removal_reason") == MOTIVO_DE_LA else ["o motivo da volta não está em \"Removidos\""]
        self.pede_ok(self.f, "POST", f"/contracts/{self.com_via}/restore", {"version": c["version"]})
        if self.contratos().get(self.com_via, {}).get("signed") is not True:
            erros.append("não está na lista com a via assinada")
        with self.com_arquivos("via-de-novo"):
            erros += self.abre_via()
        self.confere(r9.VIA[2], erros, f"de volta na lista, com a via assinada; {len(r9.PDF)} bytes iguais")

    # ---------- a maquina de uma conta da fazenda ----------

    def volta_maquina(self):
        erros, caminho = self.confere_maquina("Revisão inventada"), f"/titles/{self.do_trator}"
        self.pede_ok(self.fazenda, "PATCH", caminho, {
            "version": self.api("GET", caminho, empresa=self.fazenda)["version"],
            "description": "Revisão corrigida na volta",
            "installments": [{"amount": 45_000, "due_on": (self.hoje + dt.timedelta(days=30)).isoformat()}]})
        erros += self.confere_maquina("Revisão corrigida na volta")
        self.pede_ok(self.fazenda, "PATCH", f"/machines/{self.maquina}", {"active": False})
        self.confere(r9.MAQUINA[1], erros, "a busca pela máquina traz a conta, antes e depois de corrigida; desativada")

    # ---------- o arquivo de uma observacao, enviado em partes ----------

    def nova_partes(self):
        """Mais um envio fica com uma parte de duas: o que a volta termina."""
        super().nova_partes()
        with self.com_arquivos("partes-a-terminar"):
            self.a_terminar = self.api("POST", "/uploads", {
                "purpose": "tasks_observation_attachment",
                "target": {"observation_id": self.observada.rsplit("/", 1)[1]},
                "size_bytes": len(r9.video(4)), "sha256": hashlib.sha256(r9.video(4)).hexdigest()}, empresa=self.f)["id"]
            veio = self.manda_parte(self.a_terminar, r9.video(4), 1)
        if veio != (200, [1]):
            raise Parada(f"a primeira parte do envio a terminar: {veio}")

    def volta_partes(self):
        """Um a pessoa cancela, o outro vence, por SQL, e a limpeza e a de um minuto depois da subida."""
        cancelado, vencido = self.pela_metade
        self.pede_ok(self.f, "DELETE", f"/uploads/{cancelado}", aceita=(204,))
        self.sql("UPDATE upload.sessions SET ended_at = ended_at - interval '3 minutes' "
                 f"WHERE id = '{cancelado}'; UPDATE upload.sessions SET expires_at = now() WHERE id = '{vencido}'")
        with self.com_arquivos("partes-na-volta"):
            erros = self.abre_video(self.em_partes, r9.video(1))
            veio = self.manda_parte(self.a_terminar, r9.video(4), 2)
            if veio != (200, [1, 2]):
                erros.append(f"a parte 2: {veio}")
            self.terminado = self.anexa(None, None, None, upload_id=self.a_terminar)
            erros += self.abre_video(self.terminado, r9.video(4))
            self.de_novo = self.anexa("file", "video/mp4", r9.video(2))
            self.espera(180, "a limpeza dos dois envios", lambda: self.conta_linhas(
                f"upload.sessions WHERE (id = '{cancelado}' AND state = 'canceled' AND cleaned_at IS NOT NULL) "
                f"OR (id = '{vencido}' AND state = 'expired')") == 2, passo=5)
        self.confere(r9.PARTES[1], erros, "os mesmos bytes nos dois em partes; outro inteiro; um envio cancelado, sem as "
                                          "partes, e um vencido")

    def ida_partes(self):
        veio = {anexo["id"] for anexo in self.api("GET", self.observada, empresa=self.f)["attachments"]}
        envios = [self.api("GET", f"/uploads/{envio}", empresa=self.f)["state"] for envio in self.pela_metade]
        erros = [] if veio == {self.em_partes, self.terminado, self.de_novo} else [f"são {len(veio)} vídeos, ou outros"]
        if envios != ["canceled", "expired"]:
            erros.append(f"os envios: {envios}")
        with self.com_arquivos("partes-de-novo"):
            erros += self.abre_video(self.terminado, r9.video(4))
        self.confere(r9.PARTES[2], erros, "os três vídeos, e o terminado na volta abre; um envio cancelado e um vencido")

    # ---------- rotinas ----------

    def dias_criados(self):
        """{execucao: dia} da rotina de antes, e o que nao bate com hoje, os 6 dias anteriores e o de 9 atras."""
        feitas = self.espera(180, "as execuções dos dias que faltavam", lambda: (
            veio if len(veio := self.execucoes(self.fazenda, self.de_antes)) > 1 else None))
        veio = sorted((self.hoje - dt.date.fromisoformat(e["day"])).days for e in feitas)
        return {e["id"]: e["day"] for e in feitas}, [] if veio == [*range(7), 9] else [
            f"há execuções de {veio} dias atrás"]

    def volta_dias(self):
        self.sql("BEGIN; UPDATE tasks.routines SET start_date = start_date - 9, applies_from = applies_from - 9, "
                 f"created_at = created_at - interval '9 days' WHERE id = '{self.de_antes}'; "
                 "UPDATE tasks.routine_runs SET day = day - 9, created_at = created_at - interval '9 days' "
                 f"WHERE routine_id = '{self.de_antes}'; COMMIT;")
        with self.com_arquivos("dias"):  # a api sobe de novo, e o trabalho roda um minuto depois
            self.criadas_la, erros = self.dias_criados()
        self.confere(r9.DIAS[1], erros, "de hoje a 6 dias atrás, e a de 9; de 7 e de 8, nenhuma")

    def ida_dias(self):
        feitas, erros = self.dias_criados()
        if feitas != self.criadas_la:
            erros.append("não são as mesmas execuções da volta")
        self.confere(r9.DIAS[2], erros, f"as mesmas {len(feitas)}")

    def confere_rotina(self):
        erros = [erro for c, antes in self.da_rotina.items() for erro in self.diferencas(
            antes, self.api("GET", c, empresa=self.fazenda), r9.ID.sub("{id}", c))]
        quantas = len(self.execucoes(self.fazenda, self.rotina))
        return erros + ([] if quantas == 1 else [f"{quantas} execuções"]) + self.confere_linhas(
            self.rotina, self.execucao)

    def volta_rotina(self):
        erros = self.confere_rotina() + self.diferencas(self.na_fazenda, self.paginas_da_fazenda(), "fazenda")
        for caminho in ("/routines", f"/routines/{self.rotina}", "/tasks", f"/tasks/summary?month={self.hoje:%Y-%m}",
                        f"/daily-reports/{self.hoje}"):
            codigo = self.pede(self.fazenda, "GET", caminho)[0]
            if codigo != 200:
                erros.append(f"{r9.ID.sub('{id}', caminho)} respondeu {codigo}")
        self.confere(r9.ROTINA[1], erros, "execução, observação, áreas, setores e observações iguais; o resto abre")

    # ---------- saida relancada em outra safra ----------

    def motivos_de_la(self):
        return [motivo for motivo, in self.sql(
            "SELECT after->>'reason' FROM audit.change_records WHERE action = 'weighing.ticket.repost' "
            f"AND entity_id = '{self.trocada_la}' AND after->>'reason' IS NOT NULL")]

    def volta_outra_safra(self):
        erros = self.confere_outra_safra(17 * T)
        self.trocada_la = self.saida_de_sorgo("STU2V23", 19_000, partners={"customer": self.cliente})[0]
        self.pede_desfazer(self.trocada_la, "feito")
        erros += self.recusado("sem motivo", f"Informe o {r9.TROCA}.",
                               lambda: self.relanca_em(self.trocada_la, self.safra_de_antes))
        self.troca_de_safra(self.trocada_la, self.safra_de_antes, reason=MOTIVO_DE_LA)
        self.espera(120, "o motivo no histórico", lambda: self.motivos_de_la() == [MOTIVO_DE_LA])
        self.confere(r9.OUTRA_SAFRA[1], erros + self.confere_outra_safra(13 * T),
                     "422 sem motivo; com ele, mais 4 t saíram da outra safra")

    def ida_outra_safra(self):
        if self.motivos_de_la() != [MOTIVO_DE_LA]:
            raise Parada("o motivo dado na volta não está no histórico")
        super().ida_outra_safra()

    # ---------- estoque da companhia abaixo de zero ----------

    def saida_confirmada(self, antes):
        """Sem confirmar e recusada; confirmada, sai 1 t."""
        erros = self.recusado("saída sem confirmar", "negative_balance_unconfirmed", self.saida_de_cevada)
        codigo = self.saida_de_cevada(confirm_negative_balance=True)[0]
        if codigo not in (200, 201):
            erros.append(f"a saída confirmada respondeu {codigo}")
        return erros + self.confere_casa(antes - T)

    def volta_negativo(self):
        erros = self.confere_casa(-16 * T)
        self.movimento("adjustment", 3 * T, produto=self.produtos["barley"], direction="increase",
                       reason="Contagem inventada de cevada")
        erros += self.confere_casa(-13 * T) + self.saida_confirmada(-13 * T)
        self.carga_de_la = self.balanca_manda("barley", "outbound", 17_000)
        self.espera_estoque(self.carga_de_la, "posted")
        self.confere(r9.GRUPOS["COMPANY_NEGATIVE_ACTIVE"][1][1], erros + self.confere_casa(-16 * T),
                     f"{-16 * T} g; com 3 t de entrada, {-13 * T} g; 422 sem confirmar; com 1 t e a carga, {-16 * T} g")

    def ida_negativo(self):
        erros = self.confere_casa(-16 * T)
        if self.ticket(self.carga_de_la)["stock_status"] != "posted":
            erros.append("a carga da volta não está lançada")
        self.confere(r9.GRUPOS["COMPANY_NEGATIVE_ACTIVE"][1][2], erros + self.saida_confirmada(-16 * T),
                     f"{-16 * T} g; 422 sem confirmar; confirmada, {-17 * T} g")

    # ---------- contrato por valor ----------

    def volta_valor(self):
        erros, caminho = self.confere_valor(200 * r9.SACA_FIXA), f"/contracts/{self.contrato_valor}"
        self.pede_ok(self.f, "PATCH", caminho, {"notes": "Observação inventada"})
        outro = f"/contracts/{self.api('POST', '/contracts', self.por_valor, empresa=self.f)['id']}"
        self.carga_do_contrato("MNO5P34", 21_000, self.contrato_valor)
        self.valor_de_la = outro, self.api("GET", outro, empresa=self.f)
        veio = tuple(self.valor_de_la[1][c] for c in ("quantity", "agreed_value"))
        if veio != (None, r9.VALOR):
            erros.append(f"o cadastrado na volta: (sacas, valor) {veio}")
        if self.api("GET", caminho, empresa=self.f)["notes"] != "Observação inventada":
            erros.append("a observação não ficou")
        self.confere(r9.GRUPOS["CONTRACTS_BY_VALUE_OPEN"][1][1], erros + self.confere_valor(300 * r9.SACA_FIXA),
                     "mesmos números; com mais 6 t, R$ 39.000,00; alterado; outro de R$ 50.000,00 cadastrado")

    def ida_valor(self):
        caminho, na_volta = self.valor_de_la
        if mudou := self.diferencas(na_volta, self.api("GET", caminho, empresa=self.f), "contrato da volta"):
            raise Parada("; ".join(mudou))
        super().ida_valor()

    # ---------- motivo ao desfazer um lancamento ----------

    def motivos_do_extrato(self):
        extrato = self.extrato("&include_reversed=true")
        return [extrato[i].get("reversal_reason") for i in (self.com_motivo, self.sem_motivo)]

    def volta_motivo(self):
        extrato, caminho = self.extrato(), f"/transactions/{self.sem_motivo}"
        vivos = self.sem_motivo in extrato, self.com_motivo in extrato
        erros = [] if vivos == (True, False) else [f"no extrato (o vivo, o desfeito): {vivos}"]
        if self.motivos_do_extrato() != [MOTIVO, None]:
            erros.append("o motivo da nova não é lido")
        erros += self.recusado("desfazer sem motivo", '"field": "reason"', lambda: self.pede(
            self.f, "DELETE", caminho, {}))
        self.pede_ok(self.f, "DELETE", caminho, {"reason": MOTIVO_DE_LA})
        if self.sem_motivo in self.extrato() or self.motivos_do_extrato() != [MOTIVO, MOTIVO_DE_LA]:
            erros.append("o desfeito continua no extrato, ou sem o motivo")
        self.confere(r9.GRUPOS["REVERSAL_REASON_REQUIRED"][1][1], erros,
                     "o motivo da nova; 422 em reason; com motivo, desfeito e guardado")

    def ida_motivo(self):
        certo = self.motivos_do_extrato() == [MOTIVO, MOTIVO_DE_LA]
        self.confere(r9.GRUPOS["REVERSAL_REASON_REQUIRED"][1][2], [] if certo else ["os motivos não são os gravados"],
                     "o da nova e o da volta")

    # ---------- credito do cliente ----------

    def desfaz_no_credito(self, qual):
        """Pelo proprio credito: o uso e o primeiro dos movidos, e a devolucao o segundo."""
        credito, movido = self.movidos[qual]
        self.pede_ok(self.f, "DELETE", f"/partner-credits/{credito}/moves/{movido}", {"reason": MOTIVO})

    def volta_credito(self):
        erros = self.confere_restam("balance")
        na_nova, aqui = (veio[r9.CAPACIDADE]["data"]["capacity"] for veio in (self.paginas, self.paginas_na_volta))
        if na_nova != aqui:
            erros.append(f"quanto ainda posso receber: {na_nova} centavos na nova, {aqui} ao chegar na volta")
        erros += self.recusado("desfazer o uso", "settlement_of_customer_credit", lambda: self.pede(
            self.f, "DELETE", f"/settlements/{self.usos[0]}", {"reason": MOTIVO, "to_correct": False}))
        erros += self.recusado("desfazer a devolução", "transaction_of_customer_credit", lambda: self.pede(
            self.f, "DELETE", f"/transactions/{self.devolucoes[0]}", {"reason": MOTIVO}))
        podia = self.capacidade()
        self.desfaz_no_credito(1)
        self.restam[self.movidos[1][0]] = 60_000
        erros += self.confere_restam("balance") + self.confere_capacidade(podia)
        self.confere(r9.GRUPOS["CUSTOMER_CREDIT_ACTIVE"][1][1], erros,
                     "R$ 500,00 e R$ 350,00; as duas com 422; a devolução desfeita pelo crédito, R$ 600,00")

    def ida_credito(self):
        erros, podia = self.confere_restam("balance"), self.capacidade()
        self.desfaz_no_credito(0)
        inteiros = sorted(self.creditos("balance").values())
        if inteiros != [60_000, 100_000]:
            erros.append(f"depois de desfazer: {inteiros}")
        erros += self.confere_capacidade(podia - 50_000)
        self.confere(r9.GRUPOS["CUSTOMER_CREDIT_ACTIVE"][1][2], erros,
                     "de volta a R$ 1.000,00 e R$ 600,00; quanto ainda posso receber cai R$ 500,00")


def mais_escritas():
    rotas = r7.rotas
    r7.ESCRITAS["antiga"] += rotas("post", "/employee-payments")
    r7.ESCRITAS["volta"] += (
        rotas("post", "/grain-debts/waive", "/employee-payments/{id}/cancel", "/manual-tickets/{id}/approve",
              "/tickets/{id}/revert")
        + rotas("patch", "/company-withdrawals/{id}") + rotas("delete", "/partner-credits/{id}/moves/{move_id}"))


def autoteste():
    r9.autoteste()
    de_antes = json.dumps([r7.NOVOS, r8.ITENS, r9.POR_TEXTO, r9.POR_LINHA, r9.GRUPOS], ensure_ascii=False)
    texto = json.loads(de_antes)

    def nomes(valor):
        if isinstance(valor, str):
            return {valor}
        return {n for v in (valor.values() if isinstance(valor, dict) else valor) for n in nomes(v)}

    todos = nomes(texto)
    assert not todos & set(NOMES), todos & set(NOMES)
    assert len(NOMES) == len(set(NOMES.values())) == 38, len(NOMES)
    assert set(NOMES.values()) <= todos, set(NOMES.values()) - todos
    assert r7.V_PERDAO in r7.NOVOS and r8.V_ACIMA in r8.ITENS
    itens = {grupo: itens for grupo, itens, *_ in r9.POR_TEXTO}
    assert itens["via"] is not None and itens["via"] == r9.VIA and itens["fazenda"] == r9.FAZENDA
    for nome, metodo in vars(Estado).items():
        if callable(metodo) and nome.split("_")[0] in r9.FASES:
            assert hasattr(r9.Estado, nome), nome
    mais_escritas()
    assert ("patch", "/company-withdrawals/{id}") in r7.ESCRITAS["volta"]

    e = Estado.__new__(Estado)
    e.f, e.doada, e.sem_resposta = "f", "d", "s"
    e.sql = lambda texto: [["d", "undone", "x"], ["s", "waiting", ""]] + ([["l", "answered", "y"]] if e.de_la else [])
    assert not e.confere_no_banco(doada=("undone", "x")) and e.confere_no_banco(doada=("answered", "x"))
    e.de_la = "l"
    assert not e.confere_no_banco(doada=("undone", "x"), de_la=("answered", "y"))
    assert e.confere_no_banco(doada=("undone", "x"), de_la=("waiting", ""))
    e.hoje, e.fazenda, e.de_antes = dt.date(2027, 1, 5), "f", "r"
    e.espera = lambda prazo, que, pergunta: pergunta()
    for dias, certo in (([*range(7), 9], True), ([*range(8), 9], False), ([*range(6), 9], False)):
        e.execucoes = lambda empresa, rotina: [
            {"id": d, "day": (e.hoje - dt.timedelta(days=d)).isoformat()} for d in dias]
        assert (e.dias_criados()[1] == []) is certo, dias
    print("autoteste 12: certo")


if __name__ == "__main__":
    if "--autoteste" in sys.argv:
        autoteste()
        sys.exit(0)
    r8.mais_escritas()
    r9.mais_escritas()
    mais_escritas()
    r9.instala_chaves()
    r1.Comum.roda = r9.insiste(r1.Comum.roda)
    r7.Estado = Estado
    sys.exit(r7.principal())
