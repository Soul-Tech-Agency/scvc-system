#!/usr/bin/env python3
"""Ensaio 9: o 8 mais o que as chaves ligadas na versao grande gravam, a fixacao usada excluida, a pagina da
fazenda, o que entrou na 46c, na 47k, na 47t, na 48d, na 51e, na 51i, na 53e, na 55d, na 56y e na 58f, e o que a
volta-r16 trouxe. A imagem que nao baixou tenta de novo.
SO NA NUVEM.

  python3 ensaio_publicacao-r9.py --antiga A --nova N --volta V --pasta PASTA_NOVA
  python3 ensaio_publicacao-r9.py --autoteste

Cada grupo de chave so roda se ela estiver ligada na nova. Ver LEIA-r9.md.
"""
import contextlib
import datetime as dt
import email
import hashlib
import hmac
import importlib.util
import io
import json
import re
import sys
import uuid
import xml.etree.ElementTree as arvore
from pathlib import Path

sys.dont_write_bytecode = True
_spec = importlib.util.spec_from_file_location("r8", Path(__file__).resolve().parent / "ensaio_publicacao-r8.py")
r8 = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(r8)
r7, r1 = r8.r7, r8.r7.r1
Parada, T, MOTIVO = r8.Parada, r8.T, r8.MOTIVO
APAGADO = "Removido a pedido do titular"

r7.NOVA = "50bae4e9ff35550a0d76818e5ae50a7a6b9d6ad5"
r7.VOLTA = "5e4a31e420736de71321e0efeed6ac0179fd108a"

FASES = ("nova", "volta", "ida")
GRUPOS = {
    "COMPANY_NEGATIVE_ACTIVE": ("negativo", (
        "nova: cargas da companhia recusadas antes são relançadas, e o estoque dela fica abaixo de zero",
        "volta: lê o estoque da companhia abaixo de zero, uma entrada soma, e saída e carga novas são recusadas",
        "ida de novo: mesmo saldo; a carga recusada na volta é relançada, e a saída à mão pede confirmação")),
    "MANUAL_APPROVAL_ACTIVE": ("aprovacao", (
        "nova: ticket digitado espera; o aprovado entra no estoque, o que espera e o recusado não",
        "volta: \"Relançar\" é recusado no que espera e no recusado, e corrigir não os põe no estoque",
        "ida de novo: o que esperava é aprovado, com a correção da volta, e entra uma vez; o recusado fica fora")),
    "CONTRACTS_BY_VALUE_OPEN": ("valor", (
        "nova: contrato por valor cadastrado, e a carga ligada a ele soma em reais",
        "volta: lê o contrato por valor igual, soma outra carga, e não cadastra nem altera um",
        "ida de novo: o contrato por valor traz a carga da volta e volta a ser alterado")),
    "QUANTITY_OR_VALUE_OPEN": ("formulario", (
        "nova: formulário com \"Quantidade ou valor\" imprime o contrato por valor",
        "volta: o contrato por valor é emitido no mesmo formulário e num feito lá, e os dois arquivos abrem")),
    "REVERSAL_REASON_REQUIRED": ("motivo", (
        "nova: lançamento do extrato só é desfeito com motivo",
        "volta: o extrato mostra só o que vale, e um lançamento é desfeito sem motivo, como hoje",
        "ida de novo: o motivo continua lá, e o desfeito na volta aparece sem motivo")),
    "CUSTOMER_CREDIT_ACTIVE": ("credito", (
        "nova: um crédito do cliente é usado em outra conta e outro é devolvido em parte",
        "volta: mostra o que resta de cada crédito, e lá o uso e a devolução não se desfazem",
        "ida de novo: o uso e a devolução são desfeitos, e os créditos voltam inteiros")),
}
FIXACAO = (
    "nova: com corretor por percentual, a fixação usada é excluída, a carga espera preço e é fixada de novo",
    "volta: lê a comissão estornada, e também exclui a fixação usada e fixa a carga de novo",
    "ida de novo: vale a fixação da volta, e as duas comissões estornadas dizem que foi pela fixação")
FAZENDA = (
    "nova: a fazenda vê a saída do grão dela na cerealista, lançada ainda na antiga",
    "volta: a página da fazenda não existe, e a saída do grão dela é lançada como hoje",
    "ida de novo: a fazenda vê também a saída lançada na volta")
MES = (
    "nova: pagamento a funcionário é recusado em mês fechado e aceito em mês aberto",
    "volta: o pagamento aparece igual, e lá um prêmio em mês fechado entra, como hoje",
    "ida de novo: os dois aparecem, e o do mês fechado não se cancela")
GUIAS = (
    "nova: \"Compras à espera de nota\" soma igual à guia do imposto",
    "volta: a guia tem o mesmo valor, e uma compra digitada lá entra nela",
    "ida de novo: a compra da volta também espera a nota, e o bloco soma igual à guia")
SEMENTE = (
    "nova: semente cadastrada com o peso da embalagem",
    "volta: a semente muda de nome, e o peso não aparece",
    "ida de novo: a semente tem o nome da volta e o peso da nova")
CHAVE = (
    "nova: chave de integração com uma permissão que a volta não conhece",
    "volta: as permissões da chave mudam, e a que ela não conhece fica",
    "ida de novo: a chave tem a permissão da nova e a da volta")
RETIRADAS = (
    "nova: saída da companhia sem venda fica registrada, com o motivo ou à espera dele",
    "volta: desfazer o ticket desfaz a retirada, excluir quem recebeu apaga o motivo, e venda cancelada lá não entra",
    "ida de novo: a desfeita sai do total, e a que esperava é respondida")
NAVEGADOR = (
    "nova: a entrada grava o cookie do navegador, e no banco fica só o hash dele",
    "volta: a sessão da nova vale, e a pessoa entra com esse cookie, que lá ninguém grava",
    "ida de novo: a sessão da volta vale, e o navegador é o mesmo de antes")
LISTA_GUIAS = (
    "nova: a lista de guias do mês soma igual à guia do imposto",
    "volta: gravar compra lá não muda a guia anotada em cada retenção, nem a compra de cada estorno",
    "ida de novo: a lista de guias soma com a compra da volta")
RECEBIMENTO = (
    "nova: a compra de um insumo entra no estoque com o recebimento vazio, que nenhuma compra manda ainda",
    "volta: lê essa entrada e a desfaz, e a compra fica cancelada, como hoje",
    "ida de novo: a compra continua cancelada, e nem a entrada nem o estorno têm recebimento")
REMOVIDO = (
    "nova: contrato só é removido com o motivo, e fica em \"Removidos\"",
    "volta: o contrato removido não aparece, e o motivo e a via assinada continuam no banco",
    "ida de novo: ele está em \"Removidos\" com o motivo, e volta para a lista com a via assinada")
OUTRA_SAFRA = (
    "nova: saída relançada em outra safra só entra com o motivo, que fica no histórico",
    "volta: a troca de safra é feita sem motivo, como hoje, e o motivo dado na nova continua no histórico",
    "ida de novo: a saída trocada na volta está na outra safra, e só sai dela com o motivo")
PEDIDO = (
    "nova: pedido de compra aprovado, com quem aprovou, o valor e a observação",
    "volta: lê o pedido aprovado igual, e aprova outro",
    "ida de novo: os dois pedidos aprovados estão iguais")
VIA = (
    "nova: contrato com a via assinada enviada, e ela abre com os mesmos bytes",
    "volta: o contrato é removido lá, sem motivo, e a via assinada continua no banco",
    "ida de novo: ele está em \"Removidos\" sem motivo, volta para a lista, e a via abre com os mesmos bytes")
LIMITES = (
    "nova: o 4º pedido de excluir companhia em 24 horas é recusado, e a nota com 17 namespaces também",
    "volta: as recusas são iguais às da nova, e os pedidos feitos nela contam")
DIAS = (
    "nova: rotina de todo dia, com a execução de hoje",
    "volta: a rotina passa a ser de 9 dias atrás, mudada no banco, e lá nenhuma execução é criada",
    "ida de novo: são criadas a de hoje e as dos 6 dias anteriores, e nenhuma mais antiga")
ROTINA = (
    "nova: rotina com dois itens, concluída hoje com um deles sem marcar",
    "volta: as rotinas não existem, e as outras páginas da fazenda abrem iguais, com a observação da rotina",
    "ida de novo: a mesma execução de hoje, com as mesmas marcas e a mesma observação, e nenhuma outra")
DESCARTAVEL = (
    "nova: companhia descartável com uma rotina, a execução de hoje e uma observação dela",
    "volta: a companhia é excluída, e nada fica nas sete tabelas das rotinas")
DA_NOTA = (
    "nova: compra aberta de uma nota recebida fica ligada a ela, e a nota não abre uma segunda",
    "volta: as duas compras abertas de nota e as notas delas são lidas iguais, e uma compra é desfeita lá",
    "ida de novo: a nota da compra desfeita na volta abre outra, e a da que vale continua recusada")
MAQUINA = (
    "nova: conta a pagar da fazenda diz de que máquina é, e a busca por ela não traz a outra conta",
    "volta: a conta abre sem a máquina e é corrigida, e a máquina é desativada lá",
    "ida de novo: a conta corrigida na volta continua com a máquina, e outra não pode mais ter essa")
PARTES = (
    "nova: o vídeo de uma observação sobe em partes e é anexado, e dois envios ficam pela metade",
    "volta: esse vídeo abre, os dois envios não continuam e a limpeza os encerra, e um deles vai inteiro",
    "ida de novo: a observação tem os dois vídeos, e os dois envios continuam encerrados")
# (linha em que entrou, a migracao que diz se a nova a tem, os grupos dela)
POR_LINHA = (
    ("46c", "inventory/migrations/20270310110000_add_products_package_grams",
     {"mes": MES, "guias": GUIAS, "semente": SEMENTE, "chave": CHAVE}),
    ("47k", "auth/migrations/20270311110000_add_sessions_device_hash",
     {"retiradas": RETIRADAS, "navegador": NAVEGADOR}),
    ("47t", "finance/migrations/20270309100000_add_withholding_guides", {"lista_guias": LISTA_GUIAS}),
    ("48d", "inventory/migrations/20270312100000_add_movements_input_receipt", {"recebimento": RECEBIMENTO}),
    ("51e", "finance/migrations/20270310100000_add_contracts_removal_reason", {"removido": REMOVIDO}),
    ("53e", "tasks/migrations/20270313100000_create_routines",
     {"dias": DIAS, "rotina": ROTINA, "descartavel": DESCARTAVEL}),
    ("55d", "finance/migrations/20270312100000_create_purchase_fiscal_notes", {"da_nota": DA_NOTA}))
SAIDAS, CAPACIDADE = "/movements/at-grain-merchants", "/finance/reports/receiving-capacity"
TROCA = "motivo da troca de safra"
# o que entrou sem migracao: (grupo, itens, a versao que tem de ter o texto, o texto, onde ele esta)
POR_TEXTO = (("fazenda", FAZENDA, "NOVA", f'"{SAIDAS}"', "backend/openapi.json"),
             ("outra_safra", OUTRA_SAFRA, "NOVA", TROCA, "backend/crates/weighing/src"),
             ("via", VIA, "VOLTA", "removing_the_contract_keeps_its_attachments", "backend/crates/finance/src"),
             ("limites", LIMITES, "VOLTA", "company_purge_day_limit", "backend/crates/party/src"),
             ("maquina", MAQUINA, "NOVA", "Esta máquina está desativada", "backend/crates/finance/src"),
             ("partes", PARTES, "NOVA", "tasks_observation_attachment", "backend/crates/shared_kernel/src"))
A_ESPERA, SEM_SALARIO = "/purchase-withholdings/waiting-for-note", "title_without_salary:read"
SEM_VENDA, GUIAS_DO_MES = "/company-withdrawals", "/purchase-withholdings/guides"
PREMIO, RETIDO, EMBALAGEM = 50_000, 3_000, 20_000  # R$ 500,00; 1,5% de uma compra de R$ 2.000,00; 20 kg
V_PAGINAS = "volta: as páginas e listas do que as chaves gravaram abrem"
VALOR, SACA_FIXA = 5_000_000, 13_000  # centavos: contrato de R$ 50.000,00 a R$ 130,00 a saca
A_FIXAR, SACAS = 18 * T, 300  # a carga do contrato a fixar; a comissao e de 1%
COM_ARQUIVOS = {"ENSAIO_AMBIENTE": "development", "S3_ENDPOINT": "http://rustfs:9000"}
PDF = b"%PDF-1.4\n% via assinada inventada\n%%EOF\n"
PARTE = 1024 * 1024  # bytes: todas as partes de um envio, menos a ultima
# o que a subida muda, um minuto depois, no que ja existia: (tabela, o numero que sobe, o que muda junto)
NA_SUBIDA = (("fiscal.invoices", "version", ()), ("finance.fiscal_notes", "source_version", ("updated_at",)))
CONVITES = "staff.time_clock_invitations"
EMITENTE = "45723174000110"  # de todas as notas inventadas
DOCUMENTOS = ("22.333.444/0001-81", "22.333.555/0001-98", "22.333.666/0001-02", "22.333.777/0001-00")
PEDIDOS_DEMAIS = "Cada pessoa pede para apagar companhias no máximo 3 vezes em 24 horas. Tente de novo mais tarde."
XML_RECUSADO = "Não foi possível ler o XML da nota. Envie o XML de uma NF-e ou de um CT-e."
RECUSAS = [(429, "company_purge_day_limit", None, PEDIDOS_DEMAIS),
           (422, "invalid", "number", "O número não confere com o XML da nota."), (422, "invalid", "xml", XML_RECUSADO)]
# (tabela das rotinas, a coluna que a liga a rotina ou a execucao, as linhas de uma rotina do ensaio com uma observacao)
LINHAS = (("routines", "id", 1), ("routine_responsibles", "routine_id", 1), ("routine_items", "routine_id", 2),
          ("routine_runs", "routine_id", 1), ("routine_run_responsibles", "run_id", 1),
          ("routine_run_items", "run_id", 2), ("routine_run_observations", "run_id", 1))

TENTATIVAS, ESPERA = 3, 60  # segundos
REDE = re.compile(r"unexpected status|(?<![\w.:])(?:429|50[234])(?![\w:]|\.\d)|TLS handshake timeout|i/o timeout|"
                  r"connection reset|ECONNRESET", re.I)
COMPILACAO = re.compile(r"could not compile|build failed|Failed to compile|Type error:")
DEFINICAO = re.compile(rf"const ({'|'.join(GRUPOS)})\s*:\s*bool\s*=\s*(true|false);")
ID = re.compile(r"[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}")


def ligadas(texto):
    """{chave: "ligado" | "desligado"}. A que saiu do codigo ficou ligada para sempre."""
    return {chave: "ligado" for chave in GRUPOS} | {
        chave: "ligado" if valor == "true" else "desligado" for chave, valor in DEFINICAO.findall(texto)}


def formulario(campo):
    """A definicao de um documento de contrato de venda que so tem esse campo."""
    return {
        "format": 1, "kind": "document", "data_source": "sale_contract", "partner_role": "buyer", "free_fields": [],
        "body": [{"type": "paragraph", "align": "left", "content": [
            {"type": "text", "text": "Combinado: "}, {"type": "variable", "key": campo}]}],
        "signatures": None,
    }


def chave_da_nota(dia, numero):
    """A chave de acesso de uma NF-e inventada, com o digito dela."""
    chave = f"41{dia:%y%m}{EMITENTE}55001{numero:09d}1{numero:08d}"
    resto = sum(int(d) * (2 + i % 8) for i, d in enumerate(reversed(chave))) % 11
    return f"{chave}{0 if resto < 2 else 11 - resto}"


def nota_xml(dia, namespaces):
    """Uma NF-e inventada, de numero 1, com tantos namespaces declarados: a raiz ja declara o primeiro."""
    mais = "".join(f'<obs xmlns:e="urn:ensaio:{n}"/>' for n in range(namespaces - 1))
    return ('<?xml version="1.0" encoding="UTF-8"?><NFe xmlns="http://www.portalfiscal.inf.br/nfe"><infNFe '
            f'versao="4.00" Id="NFe{chave_da_nota(dia, 1)}"><ide><cUF>41</cUF><mod>55</mod>'
            f"<serie>1</serie><nNF>1</nNF><dhEmi>{dia}T08:00:00-03:00</dhEmi><tpNF>1</tpNF><tpAmb>1</tpAmb></ide>"
            f"<emit><CNPJ>{EMITENTE}</CNPJ><xNome>Fornecedor Inventado</xNome></emit>"
            f"<dest><CNPJ>11222333000181</CNPJ><xNome>Cerealista Ensaio Um</xNome></dest>"
            f"<total><ICMSTot><vNF>1234.56</vNF></ICMSTot></total><infAdic>{mais}</infAdic></infNFe></NFe>").encode()


def video(n):
    """Um MP4 inventado de duas partes: a segunda so tem 13 bytes."""
    return b"\0\0\0\x18ftypisom" + b"\0" * PARTE + bytes([n])


def multiparte(campo, tipo, dados, **textos):
    """(tipo, corpo) do envio de um arquivo, com os textos antes dele, como um navegador manda. Sem campo, so eles."""
    limite = uuid.uuid4().hex
    partes = [(f'name="{nome}"', texto.encode()) for nome, texto in textos.items()]
    if campo:
        partes.append((f'name="{campo}"; filename="arquivo"\r\nContent-Type: {tipo}', dados))
    corpo = b"".join(f"--{limite}\r\nContent-Disposition: form-data; {cabeca}\r\n\r\n".encode() + conteudo + b"\r\n"
                     for cabeca, conteudo in partes)
    return f"multipart/form-data; boundary={limite}", corpo + f"--{limite}--\r\n".encode()


def baixa_imagem(comando):
    return comando[:2] == ["docker", "build"] or (
        comando[:2] == ["docker", "compose"] and ("up" in comando or "run" in comando))


def insiste(roda):
    """Registro de imagens ou rede fora do ar: tenta de novo, e diz. Erro de compilacao para na hora."""
    def com_tentativas(self, comando, **resto):
        for tentativa in range(1, TENTATIVAS + 1):
            try:
                return roda(self, comando, **resto)
            except Parada as erro:
                texto, registro = str(erro), resto.get("registro")
                if tentativa == TENTATIVAS or not baixa_imagem(comando) or not (
                        " saiu com " in texto and REDE.search(texto)):
                    raise
                if COMPILACAO.search((self.pasta / "logs" / registro).read_text(encoding="utf-8")
                                     if registro else texto):
                    raise
                linha = [linha for linha in texto.splitlines() if REDE.search(linha)][-1].strip()
                self.nota(f"{registro or 'compose'}: tentativa {tentativa} de {TENTATIVAS} caiu no registro de imagens "
                          f"ou na rede; de novo em {ESPERA} s: {linha[:300]}")
                r1.PARAR.wait(ESPERA)
    return com_tentativas


class Estado(r8.Estado):
    def prepara(self):
        super().prepara()
        self.grupos = [("fixacao", FIXACAO), ("pedido", PEDIDO)]
        for nome, itens, versao, texto, onde in POR_TEXTO:
            if r7.git("grep", "-qF", texto, getattr(r1, versao), "--", onde).returncode == 0:
                self.grupos.append((nome, itens))
            else:
                self.nota(f"{texto} não existe na {versao.lower()}: parte pulada: {nome}")
        for linha, marca, grupos in POR_LINHA:
            if r7.git("cat-file", "-e", f"{r1.NOVA}:backend/crates/{marca}.up.sql").returncode == 0:
                self.grupos += grupos.items()
            else:
                self.nota(f"o que entrou na {linha} não existe na nova: partes puladas: {', '.join(grupos)}")
        for chave, (nome, itens) in GRUPOS.items():
            if self.ligada(chave) and (nome != "formulario" or self.ligada("CONTRACTS_BY_VALUE_OPEN")):
                self.grupos.append((nome, itens))
                self.nota(f"interruptor {chave} na nova: ligado: provado no ensaio 9")
            else:
                self.nota(f"interruptor {chave} na nova: {self.chaves[chave]}: parte pulada")
        for item in [item for _, itens in self.grupos for item in itens] + [V_PAGINAS]:
            self.planeja(self.item(item))
        self.escreve()

    def ligada(self, chave):
        return self.chaves[chave] == "ligado"

    def nota(self, texto):
        if not (texto.endswith("nenhuma prova escrita") and texto.split()[1] in GRUPOS):
            super().nota(texto)

    def fase(self, n):
        """Um erro na nova derruba o grupo inteiro; na volta e na ida de novo, so o item dele."""
        for nome, itens in self.grupos:
            if n < len(itens) and itens[n] not in self.recusadas:
                self.tenta(itens if n == 0 else itens[n:n + 1], getattr(self, f"{FASES[n]}_{nome}"))

    # ---------- o que se compara numa troca ----------

    def perdas(self, antes, depois):
        """A comparacao de sempre, sem o que a propria subida faz um minuto depois: antes ou depois dele, da igual."""
        antes = {tabela: dict(linhas) for tabela, linhas in antes.items()}
        for tabela, numero, junto in NA_SUBIDA:
            for chave, linha in antes.get(tabela, {}).items():
                agora = depois.get(tabela, {}).get(chave, linha)
                if agora[numero] > linha[numero]:
                    antes[tabela][chave] = {**linha, **{campo: agora[campo] for campo in (numero, *junto)}}
        sumiram = {chave for chave in antes.get(CONVITES, {}) if chave not in depois.get(CONVITES, {})}
        if sumiram:
            sem_uso = {quem for quem, in self.sql(
                "SELECT id FROM staff.employees WHERE user_id IS NOT NULL OR deleted_at IS NOT NULL "
                f"OR terminated_on < '{self.hoje}'")}
            for chave in sumiram:
                if antes[CONVITES][chave]["employee_id"] in sem_uso:
                    del antes[CONVITES][chave]
        return super().perdas(antes, depois)

    # ---------- a api com arquivos ----------

    def inventa_ambiente(self):
        super().inventa_ambiente()
        override, ajustes = self.pasta / "override.yml", self.pasta / "env"
        override.write_text(override.read_text().replace(
            "  api:\n", "  api:\n    environment:\n      APP_ENV: ${ENSAIO_AMBIENTE:?}\n", 1))
        ajustes.write_text(ajustes.read_text() + "ENSAIO_AMBIENTE=production\n")

    @contextlib.contextmanager
    def com_arquivos(self, rotulo):
        """So a api sobe de novo, com o armazenamento deste compose, e depois volta como estava: as trocas sao com os
        ajustes de producao, que pedem um endereco https."""
        ajustes = self.pasta / "env"
        de_sempre = ajustes.read_text()
        ficam = [linha for linha in de_sempre.splitlines() if linha.split("=", 1)[0] not in COM_ARQUIVOS]
        ajustes.write_text("\n".join(ficam + [f"{nome}={valor}" for nome, valor in COM_ARQUIVOS.items()]) + "\n")
        try:
            self.recria_api(f"{rotulo}-com-arquivos")
            yield
        finally:
            ajustes.write_text(de_sempre)
            self.recria_api(f"{rotulo}-sem-arquivos")

    def recria_api(self, rotulo):
        self.compose(self.no_ar, "up", "-d", "--no-build", "--no-deps", "api", prazo=300, registro=f"{rotulo}-up.txt")
        api = self.conteiner("api")
        self.segue_log(rotulo, "api", api)
        self.espera(180, "a api saudável", lambda: self.docker(
            "inspect", "-f", "{{.State.Health.Status}}", api).strip() == "healthy")

    def manda(self, empresa, metodo, caminho, tipo="application/json", corpo=None, mais=()):
        """(codigo, bytes), para o que nao e JSON na ida ou na volta."""
        codigo, _, veio = self.http("api", metodo, caminho, corpo, {
            "Origin": r1.base.SITE, "X-Forwarded-For": "203.0.113.7", "Cookie": self.sessao, "X-Company-Id": empresa,
            "Content-Type": tipo, **dict(mais)})
        return codigo, veio

    def manda_arquivo(self, empresa, caminho, campo, tipo, dados, **textos):
        codigo, veio = self.manda(empresa, "POST", caminho, *multiparte(campo, tipo, dados, **textos))
        return codigo, json.loads(veio)

    # ---------- o que as chaves mudam nos ensaios de antes ----------

    def manual(self, placa, bruto, aprova=True, **mais):
        """Com a aprovacao ligada o ticket digitado espera; quem so o quer no estoque o aprova aqui."""
        ticket = super().manual(placa, bruto, **mais)
        if aprova:
            self.aprova_se_espera(ticket)
        return ticket

    def aprova_se_espera(self, ticket):
        if self.aprovacao(ticket).get("status") == "waiting":
            self.decide(ticket, "approve")

    def espera_estoque(self, qual, situacao):
        """A carga de soja que o ensaio 7 ve recusada entra, com a companhia podendo ficar abaixo de zero."""
        if qual == getattr(self, "soja", None) and self.ligada("COMPANY_NEGATIVE_ACTIVE"):
            situacao = "posted"
        return super().espera_estoque(qual, situacao)

    # ---------- a ordem ----------

    def cria_dados(self):
        mes = super().cria_dados()
        for nomes, passo in ((("negativo",), self.prepara_cevada), (("fazenda",), self.prepara_vinculo),
                             (("fixacao", "aprovacao", "valor", "formulario", "retiradas", "removido", "outra_safra",
                               "via"), self.prepara_sorgo)):
            itens = [item for nome, itens in self.grupos if nome in nomes for item in itens]
            if itens:
                self.tenta(itens, passo)
        return mes

    def grava_na_nova(self):
        super().grava_na_nova()
        self.fase(0)
        self.tenta([V_PAGINAS], self.guarda_paginas)

    def confere_volta(self):
        if V_PAGINAS not in self.recusadas:
            self.tenta([V_PAGINAS], self.volta_paginas)  # antes de a volta gravar qualquer coisa
        super().confere_volta()
        self.fase(1)

    def prova_recusa(self):
        self.fase(2)
        super().prova_recusa()  # por ultimo: ela poe a antiga pura no lugar

    # ---------- na antiga ----------

    def grao(self, nome, cultura):
        self.produtos[cultura] = self.api("POST", "/products", {
            "name": nome, "category": "grain", "subcategory": cultura, "unit": "kilogram"}, empresa=self.f)["id"]
        return self.produtos[cultura]

    def prepara_cevada(self):
        """Sem estoque nenhum: a antiga recusa as duas cargas, de 10 e de 6 toneladas."""
        cevada = self.grao("Cevada inventada", "barley")
        self.sql("INSERT INTO weighing.product_aliases (id, company_id, scale_id, external_id, name, normalized_name, "
                 f"product_id, created_at) VALUES ('{uuid.uuid4()}', '{self.f}', '{self.balanca}', 'barley', 'barley', "
                 f"'barley', '{cevada}', now())")
        self.presas = [self.balanca_manda("barley", "outbound", bruto) for bruto in (25_000, 21_000)]
        for carga in self.presas:
            self.espera_estoque(carga, "rejected")

    def prepara_sorgo(self):
        sorgo, dias = self.grao("Sorgo inventado", "sorghum"), dt.timedelta(days=60)
        self.safras["sorghum"] = self.api("POST", "/harvests", {
            "name": "Sorgo em aberto", "crop": "sorghum", "starts_on": (self.hoje - dias).isoformat(),
            "ends_on": (self.hoje + dias).isoformat()}, empresa=self.f)["id"]
        self.safra_de_antes = self.api("POST", "/harvests", {
            "name": "Sorgo de antes", "crop": "sorghum", "starts_on": (self.hoje - 3 * dias).isoformat(),
            "ends_on": (self.hoje - dias - dt.timedelta(days=1)).isoformat()}, empresa=self.f)["id"]
        for safra, gramas in ((self.safras["sorghum"], 100 * T), (self.safra_de_antes, 20 * T)):
            self.movimento("adjustment", gramas, safra=safra, produto=sorgo, direction="increase",
                           reason="Contagem inventada de sorgo")

    def prepara_vinculo(self):
        """A fazenda ligada ao cadastro dela na cerealista, com 5 t guardadas e uma saida de 2 t."""
        self.da_fazenda = self.api("POST", "/partners", {
            "name": "Fazenda Exemplo", "types": ["producer"], "document": "12.345.678/0001-95"}, empresa=self.f)["id"]
        self.api("POST", "/company-links", {"farm_company_id": self.fazenda, "partner_id": self.da_fazenda},
                 empresa=self.f)
        self.movimento("entry", 5 * T, dono=self.da_fazenda)
        self.movimento("exit", 2 * T, dono=self.da_fazenda)

    # ---------- a fazenda ve o grao dela saindo da cerealista ----------

    def confere_saidas(self, *certas):
        veio = [(la["status"], la["recent_count"], [saida["quantity"] for saida in la["lines"]])
                for la in self.api("GET", SAIDAS, empresa=self.fazenda)]
        certo = [("ok", len(certas), list(certas))]
        return [] if veio == certo else [f"(situação, em 7 dias, gramas): {veio}, e não {certo}"]

    def nova_fazenda(self):
        self.confere(FAZENDA[0], self.confere_saidas(2 * T), "uma cerealista, uma saída, 2 t")

    def volta_fazenda(self):
        codigo = self.pede(self.fazenda, "GET", SAIDAS)[0]
        self.movimento("exit", T, dono=self.da_fazenda)
        self.confere(FAZENDA[1], [] if codigo == 400 else [f"o endereço da página respondeu {codigo}"],
                     "400 no endereço; saída de 1 t lançada")

    def ida_fazenda(self):
        self.confere(FAZENDA[2], self.confere_saidas(T, 2 * T), "duas saídas, 1 t e 2 t")

    # ---------- pagamento a funcionario, com o mes passado fechado desde a antiga ----------

    def premio(self, mes):
        e = self.empresas[0]
        return self.pede(e, "POST", "/employee-payments", {
            "employee_id": self.premiado, "kind": "bonus", "reference_month": mes, "amount": PREMIO,
            "category_id": self.alvos[e]["despesa"], "due_on": self.hoje.isoformat()})

    def confere_premios(self, *meses):
        """{mes: pagamento} do funcionario, e o que nao bate."""
        lista = self.api("GET", f"/employee-payments?employee_id={self.premiado}&per_page=100",
                         empresa=self.empresas[0])
        veio = sorted((p["reference_month"], p["amount"], p["status"]) for p in lista)
        certo = sorted((mes, PREMIO, "registered") for mes in meses)
        return {p["reference_month"]: p["id"] for p in lista}, [] if veio == certo else [
            f"pagamentos: {veio}, e não {certo}"]

    def nova_mes(self):
        self.este_mes = f"{self.hoje:%Y-%m}"
        self.premiado = self.pessoa_nova("Funcionário Exemplo Premiado", "employee", self.empresas[0])
        erros = self.recusado("mês fechado", "period_closed", lambda: self.premio(self.mes))
        codigo = self.premio(self.este_mes)[0]
        if codigo != 201:
            erros.append(f"mês aberto respondeu {codigo}")
        self.confere(MES[0], erros + self.confere_premios(self.este_mes)[1], "422 period_closed; no mês aberto, 201")

    def volta_mes(self):
        erros = self.confere_premios(self.este_mes)[1]
        codigo = self.premio(self.mes)[0]
        if codigo != 201:
            erros.append(f"mês fechado respondeu {codigo}")
        self.confere(MES[1], erros + self.confere_premios(self.mes, self.este_mes)[1], "o da nova; no mês fechado, 201")

    def ida_mes(self):
        pagos, erros = self.confere_premios(self.mes, self.este_mes)
        erros += self.recusado("cancelar", "period_closed", lambda: self.pede(
            self.empresas[0], "POST", f"/employee-payments/{pagos[self.mes]}/cancel"))
        self.confere(MES[2], erros, "os dois; cancelar o do mês fechado, 422 period_closed")

    # ---------- a guia do imposto e as compras a espera de nota ----------

    def confere_guia(self, compras):
        """O bloco, as compras dele, o aviso na guia e a guia. A compra do ensaio 7 e a unica com imposto na nova."""
        bloco = self.pede_ok(self.f, "GET", A_ESPERA)
        if len(bloco["data"]) != 1:
            return [f"{len(bloco['data'])} guias no bloco, e não uma"]
        guia, total = bloco["data"][0], bloco["meta"]
        self.guia = guia["title_id"]
        lista = self.api("GET", f"{A_ESPERA}/purchases?title_id={self.guia}&per_page=100", empresa=self.f)
        self.na_guia = lista[0]["purchase_id"]
        conta = self.api("GET", f"/titles/{self.guia}", empresa=self.f)
        aviso = conta.get("waiting_for_note") or {}
        contagens = [guia["purchases_count"], total["purchases_count"], len(lista), aviso.get("purchases_count")]
        valores = [guia["amount"], total["amount"], sum(c["amount"] for c in lista), aviso.get("amount"),
                   conta["open_amount"]]
        if (contagens, valores) == ([compras] * 4, [compras * RETIDO] * 5):
            return []
        return [f"bloco, total, lista e aviso têm {contagens} compras, e não {compras}; com a guia, {valores} centavos"]

    def valor_da_guia(self):
        return self.api("GET", f"/titles/{self.guia}", empresa=self.f)["open_amount"]

    def nova_guias(self):
        self.confere(GUIAS[0], self.confere_guia(1), "uma compra, R$ 30,00 em todos")

    def volta_guias(self):
        veio = self.pede(self.f, "GET", A_ESPERA)[0], self.valor_da_guia()
        erros = [] if veio == (404, RETIDO) else [f"(endereço do bloco, valor da guia): {veio}"]
        produtor = self.api("GET", f"/purchases/{self.na_guia}", empresa=self.f)["producer_id"]
        self.compra(produtor, producer_note="note_to_come")
        self.espera(120, "a compra da volta na guia", lambda: self.valor_da_guia() == 2 * RETIDO)
        self.confere(GUIAS[1], erros, "o bloco não existe; guia de R$ 30,00, e R$ 60,00 com a compra de lá")

    def ida_guias(self):
        self.confere(GUIAS[2], self.confere_guia(2), "duas compras, R$ 60,00 em todos")

    # ---------- a lista de guias do mes, e as duas colunas que so a nova conhece ----------

    def confere_lista_guias(self, compras):
        veio = self.pede_ok(self.f, "GET", f"{GUIAS_DO_MES}?from={self.hoje:%Y-%m}-01&to={self.hoje}")
        numeros = ("title_id", "number", "original", "reversed", "paid", "open", "difference")
        linhas, total = [[guia[n] for n in numeros] for guia in veio["data"]], veio["meta"]
        valor = compras * RETIDO
        certo = [[self.guia, 1, valor, 0, 0, valor, 0]], {
            "in_force": valor, "paid": 0, "open": valor, "count": 1, "reversed_count": 0}
        return [] if (linhas, total) == certo else [f"(guias, total): {(linhas, total)}, e não {certo}"]

    def anotadas(self):
        """A guia de cada retencao e a compra de cada estorno; vazias enquanto nenhuma versao as grava."""
        return dict(self.sql(
            "SELECT 'retencao ' || purchase_id || ' ' || tax_id, coalesce(guide_title_id::text, '') "
            "FROM finance.purchase_withholdings UNION ALL "
            "SELECT 'estorno ' || id, coalesce(purchase_id::text, '') FROM finance.offsets"))

    def nova_lista_guias(self):
        self.na_nova = self.anotadas()
        self.confere(LISTA_GUIAS[0], self.confere_lista_guias(1), "uma guia, R$ 30,00 em aberto")

    def volta_lista_guias(self):
        codigo, veio = self.pede(self.f, "GET", GUIAS_DO_MES)[0], self.anotadas()
        erros = [] if codigo == 404 else [f"o endereço da lista respondeu {codigo}"]
        mudou = sum(veio.get(linha) != valor for linha, valor in self.na_nova.items())
        if mudou:
            erros.append(f"{mudou} linha(s) mudaram ou sumiram")
        self.confere(LISTA_GUIAS[1], erros, f"404 no endereço; {len(self.na_nova)} linhas iguais")

    def ida_lista_guias(self):
        self.confere(LISTA_GUIAS[2], self.confere_lista_guias(2), "uma guia, R$ 60,00 em aberto")

    # ---------- saida da companhia sem venda ----------

    def sai_sem_venda(self, placa, bruto, **motivo):
        """Ticket de saida sem comprador, com a venda dele cancelada: com o motivo, ou sem."""
        ticket, venda = self.saida_de_sorgo(placa, bruto)
        self.pede_ok(self.f, "POST", f"/sales/{venda}/cancel", motivo or None)
        return ticket

    def confere_no_banco(self, **certas):
        """A volta nao mostra as retiradas: aqui, (situacao, motivo) da doada e da que espera."""
        veio = {ticket: (situacao, motivo) for ticket, situacao, motivo in self.sql(
            "SELECT ticket_id, status, coalesce(reason, '') FROM finance.company_withdrawals "
            f"WHERE company_id = '{self.f}'")}
        certo = {self.doada: certas["doada"], self.sem_resposta: ("waiting", "")}
        return [] if veio == certo else [f"retiradas: {sorted(veio.values())}, e não {sorted(certo.values())}"]

    def confere_sem_venda(self, filtro, *certas):
        """(ticket, situacao, para que, motivo, gramas) de cada uma da lista, e as gramas do total, que so conta a
        desfeita quando a lista e so delas."""
        veio = self.pede_ok(self.f, "GET", f"{SEM_VENDA}?per_page=100{filtro}")
        linhas = sorted([r["ticket_id"], r["status"], r["purpose"] or "", r["reason"] or "", r["quantity"]]
                        for r in veio["data"])
        soma, certo = veio["meta"]["totals"]["quantity"], sorted(map(list, certas))
        contam = sum(c[-1] for c in certo if filtro or c[1] != "undone")
        self.da_lista = {r["ticket_id"]: r for r in veio["data"]}
        return [] if (linhas, soma) == (certo, contam) else [
            f"lista{filtro}: {[linha[1:] for linha in linhas]}, total {soma} g, e não {[c[1:] for c in certo]}, "
            f"total {contam} g"]

    def nova_retiradas(self):
        self.recebeu = self.pessoa_nova("Comunidade Exemplo", "customer", self.f)
        self.doada = self.sai_sem_venda("MNO7P34", 19_000, purpose="donation", reason=MOTIVO,
                                        recipient_id=self.recebeu)
        self.sem_resposta = self.sai_sem_venda("MNO8P34", 21_000)
        erros = self.confere_sem_venda("", (self.doada, "answered", "donation", MOTIVO, 4 * T),
                                       (self.sem_resposta, "waiting", "", "", 6 * T))
        self.confere(RETIRADAS[0], erros + self.confere_no_banco(doada=("answered", MOTIVO)),
                     "4 t doadas, com motivo, e 6 t à espera; total 10 t")

    def volta_retiradas(self):
        erros = self.confere_no_banco(doada=("answered", MOTIVO))
        self.sai_sem_venda("MNO9P34", 17_000)
        self.pede_desfazer(self.doada, "feito")
        self.espera(120, "a retirada desfeita", lambda: not self.confere_no_banco(doada=("undone", MOTIVO)))
        for metodo, caminho in (("DELETE", ""), ("POST", "/purge")):
            self.pede_ok(self.f, metodo, f"/partners/{self.recebeu}{caminho}")
        self.espera(120, "o motivo apagado", lambda: not self.confere_no_banco(doada=("undone", APAGADO)))
        self.confere(RETIRADAS[1], erros, "a doada desfeita e sem o motivo; a que espera igual; a de lá fora")

    def ida_retiradas(self):
        desfeita = self.doada, "undone", "donation", APAGADO, 4 * T
        erros = self.confere_sem_venda("&status=undone", desfeita)
        erros += self.confere_sem_venda("", desfeita, (self.sem_resposta, "waiting", "", "", 6 * T))
        linha = self.da_lista[self.sem_resposta]
        self.pede_ok(self.f, "PATCH", f"{SEM_VENDA}/{linha['id']}", {
            "version": linha["version"], "purpose": "own_use", "reason": MOTIVO})
        erros += self.confere_sem_venda("", desfeita, (self.sem_resposta, "answered", "own_use", MOTIVO, 6 * T))
        self.confere(RETIRADAS[2], erros, "as duas na lista, total de 6 t; a de 6 t respondida como uso próprio")

    # ---------- entrada com o cookie do navegador ----------

    def com_cookie(self, cookie, pedido):
        dono, self.sessao = self.sessao, cookie
        try:
            return pedido()
        finally:
            self.sessao = dono

    def codigo_guardado(self, onde):
        """O ultimo codigo de 6 digitos sem uso: o banco so tem o HMAC dele."""
        guardado = self.espera(60, "o código no banco", lambda: self.sql(
            f"SELECT code_hash FROM auth.login_codes WHERE {onde} AND used_at IS NULL "
            "ORDER BY created_at DESC LIMIT 1"))[0][0]
        codigo = next((c for c in (f"{n:06d}" for n in range(1_000_000)) if hmac.new(
            self.chave_dos_codigos, c.encode(), hashlib.sha256).hexdigest() == guardado), None)
        if codigo is None:
            raise Parada("nenhum código de 6 dígitos bate com o guardado")
        return codigo

    def entra_de_novo(self, navegador=None):
        """A pessoa do ensaio entra outra vez: a sessao, o cookie do navegador e o que ficou dele no banco."""
        contato = {"contact": "pessoa@ensaio.invalid"}
        self.com_cookie(None, lambda: self.api("POST", "/auth/codes", contato, aceita=(202,)))
        codigo = self.codigo_guardado(f"user_id = '{self.pessoa}'")
        _, cabeca, corpo = self.com_cookie(navegador and f"device={navegador}", lambda: self.api(
            "POST", "/auth/sessions", {**contato, "code": codigo}, inteiro=True))
        cookies = dict(c.split(";")[0].split("=", 1) for c in cabeca.get_all("Set-Cookie"))
        self.segredos += cookies.values()  # antes de qualquer nota: eles nao podem ir para o log
        no_banco = self.sql("SELECT id, coalesce(device_hash, '') FROM auth.sessions "
                            f"WHERE id = '{corpo['data']['id']}'")[0][1]
        return f"session={cookies['session']}", cookies.get("device"), no_banco

    def confere_sessao(self, sessao, de):
        lista = self.com_cookie(sessao, lambda: self.api("GET", "/auth/sessions?per_page=100"))
        return [] if sum(s["current"] for s in lista) == 1 else [f"a sessão {de} não é a da lista"]

    def nova_navegador(self):
        self.sessao_da_nova, self.navegador, no_banco = self.entra_de_novo()
        certo = self.navegador and hashlib.sha256(self.navegador.encode()).hexdigest()
        erros = [] if certo and no_banco == certo else [
            f"veio o cookie do navegador: {bool(self.navegador)}; o hash dele no banco: {no_banco == certo}"]
        self.confere(NAVEGADOR[0], erros + self.confere_sessao(self.sessao_da_nova, "da nova"),
                     "o cookie veio, e o banco tem o hash dele")

    def volta_navegador(self):
        erros = self.confere_sessao(self.sessao_da_nova, "da nova")
        self.sessao_da_volta, navegador, no_banco = self.entra_de_novo(self.navegador)
        if navegador or no_banco:
            erros.append(f"cookie novo do navegador: {bool(navegador)}; hash no banco: {bool(no_banco)}")
        self.confere(NAVEGADOR[1], erros + self.confere_sessao(self.sessao_da_volta, "da volta"),
                     "as duas sessões valem; a da volta sem hash do navegador")

    def ida_navegador(self):
        erros = self.confere_sessao(self.sessao_da_volta, "da volta")
        _, navegador, no_banco = self.entra_de_novo(self.navegador)
        iguais = navegador == self.navegador, no_banco == hashlib.sha256(self.navegador.encode()).hexdigest()
        if iguais != (True, True):
            erros.append(f"(mesmo cookie, mesmo hash): {iguais}")
        if self.chaves.get("LOCKOUT_PROTECTION_ACTIVE") != "ligado" and self.conta_linhas("auth.login_activity"):
            erros.append("auth.login_activity tem linhas, com a chave dela desligada")
        self.confere(NAVEGADOR[2], erros, "a sessão da volta vale; mesmo cookie e mesmo hash")

    # ---------- peso da embalagem da semente ----------

    def confere_semente(self, nome, peso):
        s = self.api("GET", f"/products/{self.semente}", empresa=self.f)
        veio = s["name"], s.get("package_grams")
        return [] if veio == (nome, peso) else [f"(nome, gramas): {veio}, e não {(nome, peso)}"]

    def nova_semente(self):
        self.semente = self.api("POST", "/products", {
            "name": "Semente inventada", "category": "seed", "subcategory": "wheat", "unit": "kilogram",
            "package_grams": EMBALAGEM}, empresa=self.f)["id"]
        self.confere(SEMENTE[0], self.confere_semente("Semente inventada", EMBALAGEM), "20 kg")

    def volta_semente(self):
        erros = self.confere_semente("Semente inventada", None)
        self.pede_ok(self.f, "PATCH", f"/products/{self.semente}", {"name": "Semente da volta"})
        self.confere(SEMENTE[1], erros + self.confere_semente("Semente da volta", None), "nome novo, sem o peso")

    def ida_semente(self):
        self.confere(SEMENTE[2], self.confere_semente("Semente da volta", EMBALAGEM), "nome da volta e 20 kg")

    # ---------- entrada de insumo, com o recebimento vazio ----------

    def situacao_da_compra(self):
        return self.api("GET", f"/input-purchases/{self.compra_de_insumo}", empresa=self.f)["status"]

    def confere_entrada(self, desfeita):
        """A compra, a pagina da entrada dela e o saldo do insumo; no banco, o recebimento dela e o do estorno."""
        m = self.api("GET", f"/movements/{self.do_insumo}", empresa=self.f)
        saldo = self.sql("SELECT coalesce(sum(quantity), 0) FROM inventory.stock_balances "
                         f"WHERE product_id = '{self.insumo}'")[0][0]
        recebimentos = [vazio for _, vazio in self.sql(
            "SELECT id, coalesce(input_receipt_id::text, '') FROM inventory.movements "
            f"WHERE '{self.do_insumo}' IN (id, origin_id)")]
        veio = self.situacao_da_compra(), m["kind"], bool(m["reversed_by_id"]), int(saldo), recebimentos
        certo = ("canceled", "entry", True, 0, ["", ""]) if desfeita else ("registered", "entry", False, T, [""])
        return [] if veio == certo else [f"(compra, tipo, desfeita, gramas, recebimentos): {veio}, e não {certo}"]

    def nova_recebimento(self):
        self.insumo = self.api("POST", "/products", {
            "name": "Semente recebida", "category": "seed", "subcategory": "wheat", "unit": "kilogram"},
            empresa=self.f)["id"]
        despesa = self.api("POST", "/categories", {"name": "Insumos inventados", "kind": "expense"},
                           empresa=self.f)["id"]
        self.compra_de_insumo = self.api("POST", "/input-purchases", {
            "supplier_id": self.pessoa_nova("Fornecedor Exemplo", "supplier", self.f), "category_id": despesa,
            "purchased_on": self.hoje.isoformat(), "items": [
                {"product_id": self.insumo, "quantity": T, "cost": 100_000}],
            "installments": [{"due_on": self.hoje.isoformat(), "amount": 100_000}]}, empresa=self.f)["id"]
        self.do_insumo = self.espera(120, "a entrada do insumo no estoque", lambda: self.sql(
            "SELECT id FROM inventory.movements WHERE origin = 'input_purchase' "
            f"AND origin_id = '{self.compra_de_insumo}'"))[0][0]
        self.confere(RECEBIMENTO[0], self.confere_entrada(False), "compra registrada; 1 t no estoque, sem recebimento")

    def volta_recebimento(self):
        erros = self.confere_entrada(False)
        self.pede_ok(self.f, "POST", f"/movements/{self.do_insumo}/reverse", {})
        self.espera(120, "a compra de insumo cancelada", lambda: self.situacao_da_compra() == "canceled")
        self.confere(RECEBIMENTO[1], erros + self.confere_entrada(True),
                     "1 t lida; desfeita, saldo zero, compra cancelada")

    def ida_recebimento(self):
        self.confere(RECEBIMENTO[2], self.confere_entrada(True), "cancelada, saldo zero; os dois sem recebimento")

    # ---------- contrato removido com o motivo ----------

    def contratos(self, mais=""):
        return {c["id"]: c for c in self.api("GET", f"/contracts?per_page=100{mais}", empresa=self.f)}

    def contrato_de_12_t(self):
        return self.api("POST", "/contracts", self.venda_de_sorgo(
            quantity=12 * T, pricing="fixed", price_per_sack=SACA_FIXA, payment_modality="on_delivery"),
            empresa=self.f)["id"]

    def confere_removido(self):
        c = self.contratos("&status=removed").get(self.engano, {})
        veio = self.engano in self.contratos(), c.get("removal_reason"), bool(c.get("removed_by_name"))
        return [] if veio == (False, MOTIVO, True) else [f"(na lista, motivo em \"Removidos\", com o nome): {veio}"]

    def nova_removido(self):
        """A via assinada entra so no banco: a que tem arquivo e a do contrato removido na volta."""
        self.engano = self.contrato_de_12_t()
        self.sql("INSERT INTO finance.contract_attachments (id, company_id, contract_id, kind, content_type, "
                 f"size_bytes, sha256, uploaded_by, uploaded_at) VALUES ('{uuid.uuid4()}', '{self.f}', "
                 f"'{self.engano}', 'document', 'application/pdf', 1000, '{'a' * 64}', '{self.pessoa}', now())")
        caminho = f"/contracts/{self.engano}"
        erros = self.recusado("sem motivo", "Informe o motivo, com pelo menos 10 caracteres.",
                              lambda: self.pede(self.f, "DELETE", caminho))
        self.pede_ok(self.f, "DELETE", caminho, {"reason": MOTIVO})
        self.confere(REMOVIDO[0], erros + self.confere_removido(), "422 sem motivo; com ele, em \"Removidos\"")

    def volta_removido(self):
        veio = self.pede(self.f, "GET", f"/contracts/{self.engano}")[0], self.engano in self.contratos(), self.sql(
            "SELECT c.removal_reason, count(a.id) FROM finance.contracts c LEFT JOIN finance.contract_attachments a "
            f"ON a.contract_id = c.id AND a.removed_at IS NULL WHERE c.id = '{self.engano}' GROUP BY c.id")
        self.confere(REMOVIDO[1], [] if veio == (404, False, [[MOTIVO, "1"]]) else [
            f"(página, na lista, motivo e vias no banco): {veio}"], "404; o motivo e uma via no banco")

    def ida_removido(self):
        erros = self.confere_removido()
        versao = self.contratos("&status=removed")[self.engano]["version"]
        self.pede_ok(self.f, "POST", f"/contracts/{self.engano}/restore", {"version": versao})
        c = self.contratos().get(self.engano, {})
        veio = c.get("signed"), c.get("removal_reason"), self.engano in self.contratos("&status=removed")
        if veio != (True, None, False):
            erros.append(f"depois de voltar, (via assinada, motivo, em \"Removidos\"): {veio}")
        self.confere(REMOVIDO[2], erros, "de volta na lista, com a via assinada")

    # ---------- contrato removido na volta, com a via assinada ----------

    def abre_via(self):
        codigo, veio = self.manda(self.f, "GET", f"/contracts/{self.com_via}/attachments/{self.via}")
        return [] if (codigo, veio) == (200, PDF) else [f"a via respondeu {codigo}, com {len(veio)} bytes"]

    def nova_via(self):
        self.com_via = self.contrato_de_12_t()
        with self.com_arquivos("via"):
            codigo, veio = self.manda_arquivo(
                self.f, f"/contracts/{self.com_via}/attachments", "file", "application/pdf", PDF)
            if codigo != 201:
                raise Parada(f"mandar a via respondeu {codigo}: {str(veio)[:300]}")
            self.via = veio["data"]["id"]
            erros = self.abre_via()
        if self.contratos()[self.com_via]["signed"] is not True:
            erros.append("na lista, o contrato está sem a via assinada")
        self.confere(VIA[0], erros, f"201; na lista, com a via assinada; {len(PDF)} bytes iguais")

    def volta_via(self):
        caminho = f"/contracts/{self.com_via}"
        self.pede_ok(self.f, "DELETE", caminho)
        veio = self.pede(self.f, "GET", caminho)[0], self.conta_linhas(
            f"finance.contract_attachments WHERE id = '{self.via}' AND removed_at IS NULL")
        self.confere(VIA[1], [] if veio == (404, 1) else [f"(página, vias no banco): {veio}"],
                     "200 sem motivo; depois, 404 na página e uma via no banco")

    def ida_via(self):
        c = self.contratos("&status=removed")[self.com_via]
        erros = [f"motivo em \"Removidos\": {c['removal_reason']}"] if c.get("removal_reason") else []
        self.pede_ok(self.f, "POST", f"/contracts/{self.com_via}/restore", {"version": c["version"]})
        if self.contratos().get(self.com_via, {}).get("signed") is not True:
            erros.append("não está na lista com a via assinada")
        with self.com_arquivos("via-de-novo"):
            erros += self.abre_via()
        self.confere(VIA[2], erros, f"de volta na lista, com a via assinada; {len(PDF)} bytes iguais")

    # ---------- compra aberta de uma nota recebida ----------

    def recebe_nota(self, numero):
        """So com o PDF, que fica no banco: a leitura dela nao pede o armazenamento de arquivos."""
        codigo, veio = self.manda_arquivo(
            self.f, "/invoices", "pdf", "application/pdf", PDF, kind="nfe", number=str(numero),
            access_key=chave_da_nota(self.hoje, numero), issuer_name="Fornecedor Inventado", issuer_document=EMITENTE,
            issued_on=self.hoje.isoformat(), total="200000")
        if codigo != 201:
            raise Parada(f"receber a nota respondeu {codigo}: {str(veio)[:300]}")
        return veio["data"]["id"]

    def na_compra(self, nota):
        """O que a compra manda a mais. Sem o imposto que vem marcado: as contas da guia sao de outro grupo."""
        return {"fiscal_invoice_id": nota, "withholding_tax_ids": [], "withholding_reason": MOTIVO}

    def compra_da_nota(self, nota):
        """(compra, movimento), quando a mensagem dela ja ligou a nota."""
        compra, movimento = self.compra(self.vendedor, **self.na_compra(nota))
        self.espera(120, "a nota ligada à compra", lambda: self.ligada_a(nota) == ("purchase", compra))
        return compra, movimento

    def ligada_a(self, nota):
        n = self.api("GET", f"/invoices/{nota}", empresa=self.f)
        return n["operation"], n["operation_id"]

    def segunda_compra(self, nota):
        return self.recusado("segunda compra da nota", "invoice_has_purchase", lambda: self.pede(
            self.f, "POST", "/purchases", {
                "producer_id": self.vendedor, "product_id": self.produto(), "quantity": T, "price_per_sack": 12_000,
                "purchased_on": self.hoje.isoformat(), "spot_price": {}, **self.na_compra(nota)}))

    def confere_nota_na_compra(self, compra, nota, numero):
        veio = self.api("GET", f"/purchases/{compra}", empresa=self.f)["fiscal_note"]
        return [] if veio == {"invoice_id": nota, "number": str(numero)} else [f"nota {numero} na compra: {veio}"]

    def nova_da_nota(self):
        self.vendedor = self.pessoa_nova("Produtor Exemplo da Nota", "producer", self.f)
        self.movimento("entry", 4 * T, dono=self.vendedor)
        self.nota_solta, self.nota_presa = self.recebe_nota(101), self.recebe_nota(102)
        self.compra_desfeita, self.movimento_dela = self.compra_da_nota(self.nota_solta)
        self.compra_firme = self.compra_da_nota(self.nota_presa)[0]
        erros = self.confere_nota_na_compra(self.compra_desfeita, self.nota_solta, 101)
        erros += self.confere_nota_na_compra(self.compra_firme, self.nota_presa, 102)
        self.confere(DA_NOTA[0], erros + self.segunda_compra(self.nota_solta) + self.segunda_compra(self.nota_presa),
                     "duas notas, cada uma com a compra dela; segunda compra, 422 invoice_has_purchase")

    def volta_da_nota(self):
        """As paginas sao as lidas ao chegar na volta, contra as guardadas na nova com o banco quieto."""
        erros = []
        for compra, nota in ((self.compra_desfeita, self.nota_solta), (self.compra_firme, self.nota_presa)):
            aqui, na_nova = (veio[f"/purchases/{compra}"]["data"] for veio in (self.paginas_na_volta, self.paginas))
            erros += self.diferencas(aqui, na_nova, "compra")
            if self.ligada_a(nota) != ("purchase", compra):
                erros.append("a nota não aparece ligada à compra dela")
        self.pede_ok(self.f, "POST", f"/movements/{self.movimento_dela}/reverse", {})
        self.espera(120, "a compra desfeita", lambda: self.api(
            "GET", f"/purchases/{self.compra_desfeita}", empresa=self.f)["status"] == "canceled")
        self.confere(DA_NOTA[1], erros, "páginas iguais, cada nota ligada; uma compra cancelada")

    def ida_da_nota(self):
        firme = f"/purchases/{self.compra_firme}"
        erros = self.diferencas(self.paginas[firme]["data"], self.api("GET", firme, empresa=self.f), "compra")
        erros += self.segunda_compra(self.nota_presa)
        outra = self.compra_da_nota(self.nota_solta)[0]
        erros += self.confere_nota_na_compra(outra, self.nota_solta, 101) + self.segunda_compra(self.nota_solta)
        self.confere(DA_NOTA[2], erros, "a nota livre abre outra compra; a da que vale, 422 invoice_has_purchase")

    # ---------- a maquina de uma conta da fazenda ----------

    def abre_conta(self, descricao, **mais):
        return self.pede(self.fazenda, "POST", "/titles", {
            "kind": "payable", "category_id": self.oficina, "description": descricao, "confirm_duplicate": True,
            "installments": [{"amount": 45_000, "due_on": self.hoje.isoformat()}], **mais})

    def confere_maquina(self, descricao):
        veio = [(c["description"], c["machine_name"], c["id"] == self.do_trator) for c in self.api(
            "GET", f"/titles?machine_id={self.maquina}&per_page=100", empresa=self.fazenda)]
        certo = [(descricao, "Trator inventado", True)]
        return [] if veio == certo else [f"(conta, máquina, é a dela): {veio}, e não {certo}"]

    def nova_maquina(self):
        f = self.fazenda
        self.maquina = self.api("POST", "/machines", {"name": "Trator inventado", "kind": "tractor"}, empresa=f)["id"]
        self.oficina = self.api("POST", "/categories", {"name": "Oficina", "kind": "expense"}, empresa=f)["id"]
        codigos, contas = zip(*(self.abre_conta(descricao, **mais) for descricao, mais in (
            ("Revisão inventada", {"machine_id": self.maquina}), ("Material inventado", {}))))
        if codigos != (201, 201):
            raise Parada(f"abrir as duas contas respondeu {codigos}: {str(contas)[:300]}")
        self.do_trator = contas[0]["data"]["id"]
        self.confere(MAQUINA[0], self.confere_maquina("Revisão inventada"), "duas contas; a busca traz só a do trator")

    def volta_maquina(self):
        caminho = f"/titles/{self.do_trator}"
        conta = self.api("GET", caminho, empresa=self.fazenda)
        self.pede_ok(self.fazenda, "PATCH", caminho, {
            "version": conta["version"], "description": "Revisão corrigida na volta",
            "installments": [{"amount": 45_000, "due_on": (self.hoje + dt.timedelta(days=30)).isoformat()}]})
        self.pede_ok(self.fazenda, "PATCH", f"/machines/{self.maquina}", {"active": False})
        self.confere(MAQUINA[1], ["a conta mostra a máquina lá"] if "machine_id" in conta else [],
                     "descrição e vencimento novos; máquina desativada")

    def ida_maquina(self):
        erros = self.confere_maquina("Revisão corrigida na volta")
        erros += self.recusado("outra conta com ela", '"field": "machine_id"',
                               lambda: self.abre_conta("Outra conta", machine_id=self.maquina))
        self.confere(MAQUINA[2], erros, "a descrição da volta, com a máquina; conta nova com ela, 422 em machine_id")

    # ---------- o arquivo de uma observacao, enviado em partes ----------

    def manda_parte(self, envio, dados, n):
        """(codigo, as partes recebidas ou a recusa) da parte n desse envio."""
        parte = dados[(n - 1) * PARTE:n * PARTE]
        codigo, veio = self.manda(self.f, "PUT", f"/uploads/{envio}/parts/{n}", "application/octet-stream", parte,
                                  {"Part-Sha256": hashlib.sha256(parte).hexdigest()})
        veio = json.loads(veio)
        return codigo, veio["data"]["received"] if codigo == 200 else veio

    def anexa(self, *arquivo, **textos):
        """O id do anexo novo da observacao."""
        codigo, veio = self.manda_arquivo(self.f, self.observada + "/attachments", *arquivo, **textos)
        if codigo != 201:
            raise Parada(f"anexar o vídeo respondeu {codigo}: {str(veio)[:300]}")
        return veio["data"]["id"]

    def abre_video(self, anexo, dados):
        codigo, veio = self.manda(self.f, "GET", f"{self.observada}/attachments/{anexo}")
        return [] if (codigo, veio) == (200, dados) else [f"o vídeo respondeu {codigo}, com {len(veio)} bytes"]

    def nova_partes(self):
        def cria(caminho, corpo):
            return self.api("POST", caminho, corpo, empresa=self.f)["id"]

        area = cria("/areas", {"name": "Área dos vídeos"})
        setor = cria("/sectors", {"area_id": area, "name": "Setor dos vídeos", "frequency_days": 7})
        observacao = cria("/observations", {"sector_id": setor, "situation": "ok", "text": "Vídeo inventado"})
        self.observada = f"/observations/{observacao}"
        with self.com_arquivos("partes"):
            inteiro, *self.pela_metade = (cria("/uploads", {
                "purpose": "tasks_observation_attachment", "target": {"observation_id": observacao},
                "size_bytes": len(video(n)), "sha256": hashlib.sha256(video(n)).hexdigest()}) for n in (1, 2, 3))
            veio = [self.manda_parte(envio, video(n), parte) for envio, n, parte in (
                (inteiro, 1, 1), (inteiro, 1, 2), (self.pela_metade[0], 2, 1), (self.pela_metade[1], 3, 1))]
            erros = [] if veio == [(200, [1]), (200, [1, 2]), (200, [1]), (200, [1])] else [f"as partes: {veio}"]
            self.em_partes = self.anexa(None, None, None, upload_id=inteiro)
            erros += self.abre_video(self.em_partes, video(1))
        self.confere(PARTES[0], erros, "duas partes, anexado, os mesmos bytes; os outros dois com uma parte de duas")

    def volta_partes(self):
        """Um a pessoa cancela, o outro vence. Aqui os prazos vencem por SQL, e a limpeza e a de um minuto depois da
        subida, com os arquivos ligados: so ela apaga as partes."""
        cancelado, vencido = self.pela_metade
        codigo, veio = self.manda_parte(cancelado, video(2), 2)
        erros = [] if codigo == 422 and '"field": "purpose"' in json.dumps(veio) else [f"a parte 2: {codigo} {veio}"]
        self.pede_ok(self.f, "DELETE", f"/uploads/{cancelado}", aceita=(204,))
        self.sql("UPDATE upload.sessions SET ended_at = ended_at - interval '3 minutes' "
                 f"WHERE id = '{cancelado}'; UPDATE upload.sessions SET expires_at = now() WHERE id = '{vencido}'")
        with self.com_arquivos("partes-na-volta"):
            erros += self.abre_video(self.em_partes, video(1))
            self.de_novo = self.anexa("file", "video/mp4", video(2))
            self.espera(180, "a limpeza dos dois envios", lambda: self.conta_linhas(
                f"upload.sessions WHERE (id = '{cancelado}' AND state = 'canceled' AND cleaned_at IS NOT NULL) "
                f"OR (id = '{vencido}' AND state = 'expired')") == 2, passo=5)
        self.confere(PARTES[1], erros, "os mesmos bytes; 422 em purpose; um cancelado, sem as partes, um vencido; 201")

    def ida_partes(self):
        veio = {anexo["id"] for anexo in self.api("GET", self.observada, empresa=self.f)["attachments"]}
        envios = [self.api("GET", f"/uploads/{envio}", empresa=self.f)["state"] for envio in self.pela_metade]
        erros = [] if veio == {self.em_partes, self.de_novo} else [f"são {len(veio)} vídeos, ou outros"]
        if envios != ["canceled", "expired"]:
            erros.append(f"os envios: {envios}")
        self.confere(PARTES[2], erros, "os dois vídeos; um envio cancelado e um vencido")

    # ---------- pedido de compra aprovado ----------

    def aprova_pedido(self, item):
        """Cadastra, escolhe a loja e aprova. Guarda a pagina dele, e devolve o que nao bate."""
        caminho = "/purchase-requests/" + self.api("POST", "/purchase-requests", {
            "item": item, "quantity": "2", "unit": "unit", "requested_by": "Pessoa do Ensaio"}, empresa=self.f)["id"]
        self.pede_ok(self.f, "POST", caminho + "/choose", {"store_name": "Loja Exemplo", "amount": 45_000})
        self.pede_ok(self.f, "POST", caminho + "/approve", {"note": "Pode comprar."})
        self.aprovados[caminho] = pagina = self.api("GET", caminho, empresa=self.f)
        decisao = pagina["approval"] or {}
        veio = pagina["status"], *(decisao.get(c) for c in ("decision", "decided_by", "store_name", "amount", "note"))
        certo = "approved", "approved", self.pessoa, "Loja Exemplo", 45_000, "Pode comprar."
        return [] if veio == certo else [f"(situação, decisão, quem, loja, centavos, observação): {veio}"]

    def confere_pedidos(self):
        return [erro for caminho, antes in self.aprovados.items() for erro in self.diferencas(
            antes, self.api("GET", caminho, empresa=self.f), "pedido")]

    def nova_pedido(self):
        self.aprovados = {}
        self.pede_ok(self.f, "PATCH", "/procurement/settings", {"approval_required": True})
        self.confere(PEDIDO[0], self.aprova_pedido("Pregos inventados"), "R$ 450,00 na Loja Exemplo, aprovado")

    def volta_pedido(self):
        erros = self.confere_pedidos()
        self.confere(PEDIDO[1], erros + self.aprova_pedido("Parafusos inventados"), "página igual; outro aprovado")

    def ida_pedido(self):
        self.confere(PEDIDO[2], self.confere_pedidos(), "as duas páginas iguais")

    # ---------- as recusas dos limites, e o que ja foi contado ----------

    def pede_excluir(self, empresa):
        return self.pede(empresa, "POST", "/company/purge", {"channel": "email"})

    def alem_dos_limites(self):
        """O 4o pedido de excluir, e a nota com 16 e com 17 namespaces: a primeira e lida, e o numero nao confere."""
        respostas = [self.como_membro(lambda: self.pede_excluir(self.descartaveis[3]))] + [
            self.manda_arquivo(self.f, "/invoices", "xml", "application/xml", nota_xml(self.hoje, n), number="999")
            for n in (16, 17)]
        return [(codigo, corpo.get("error") or {}) for codigo, corpo in respostas]

    def nova_limites(self):
        """A segunda pessoa cria e pede para excluir: os codigos e as companhias da primeira nao entram na conta."""
        self.dona_delas = self.sql(f"SELECT user_id FROM party.members WHERE id = '{self.membro}'")[0][0]
        self.descartaveis = self.como_membro(lambda: [self.api("POST", "/companies", {
            "name": f"Fazenda Descartável {n}", "kind": "farm", "document": documento})["id"]
            for n, documento in enumerate(DOCUMENTOS, 1)])
        pedidos = self.como_membro(lambda: [self.pede_excluir(e)[0] for e in self.descartaveis[:3]])
        erros = [] if pedidos == [202] * 3 else [f"os 3 primeiros pedidos responderam {pedidos}"]
        self.recusas_na_nova = self.alem_dos_limites()
        veio = [(codigo, *(e.get(c) for c in ("code", "field", "message"))) for codigo, e in self.recusas_na_nova]
        self.confere(LIMITES[0], erros + ([] if veio == RECUSAS else [f"recusas: {veio}"]),
                     "3 pedidos aceitos, o 4º com 429; nota com 16 lida, e com 17 recusada, 422")

    def volta_limites(self):
        antes, veio = self.conta_linhas("party.company_purge_requests"), self.alem_dos_limites()
        depois = self.conta_linhas("party.company_purge_requests")
        erros = [] if veio == self.recusas_na_nova else [f"recusas: {veio}, e não {self.recusas_na_nova}"]
        if depois != antes:
            erros.append(f"pedidos no banco: {antes} -> {depois}")
        self.confere(LIMITES[1], erros, "as três respostas iguais; nenhum pedido a mais no banco")

    # ---------- rotinas ----------

    def execucoes(self, empresa, rotina):
        return self.api("GET", f"/routine-runs?routine_id={rotina}&per_page=100", empresa=empresa)

    def cria_rotina(self, empresa, titulo, quem):
        """De todo dia, com dois itens, num setor so dela: (rotina, setor, a execucao de hoje)."""
        def cria(caminho, corpo):
            return self.api("POST", caminho, corpo, empresa=empresa)["id"]

        area = cria("/areas", {"name": f"Área da {titulo}"})
        setor = cria("/sectors", {"area_id": area, "name": f"Setor da {titulo}", "frequency_days": 7})
        rotina = cria("/routines", {
            "title": titulo, "area_id": area, "sector_id": setor, "recurrence": {"kind": "daily"},
            "responsibles": [{"kind": "member", "id": quem}],
            "items": [{"text": "Primeiro item"}, {"text": "Segundo item"}]})
        feitas = self.execucoes(empresa, rotina)
        if [e["day"] for e in feitas] != [self.hoje.isoformat()]:
            raise Parada(f"a rotina nasceu com as execuções de {[e['day'] for e in feitas]}")
        return rotina, setor, feitas[0]["id"]

    def observa(self, empresa, setor, execucao):
        """Enquanto a rota responde 404 para a execucao, a observacao e do setor, e a ligacao entra por SQL."""
        corpo = {"situation": "ok", "text": "Tudo certo no setor inventado"}
        codigo, veio = self.pede(empresa, "POST", "/observations", {**corpo, "routine_run_id": execucao})
        if codigo == 201:
            return veio["data"]["id"]
        if codigo != 404:
            raise Parada(f"observar a execução respondeu {codigo}: {str(veio)[:300]}")
        observacao = self.api("POST", "/observations", {**corpo, "sector_id": setor}, empresa=empresa)["id"]
        self.sql("INSERT INTO tasks.routine_run_observations (observation_id, run_id) "
                 f"VALUES ('{observacao}', '{execucao}')")
        return observacao

    def confere_linhas(self, rotina, execucao, ficam=True):
        """As linhas da rotina em cada uma das sete tabelas, ou nenhuma."""
        ids = {"id": rotina, "routine_id": rotina, "run_id": execucao}
        veio = [self.conta_linhas(f"tasks.{tabela} WHERE {coluna} = '{ids[coluna]}'") for tabela, coluna, _ in LINHAS]
        certo = [quantas if ficam else 0 for *_, quantas in LINHAS]
        return [] if veio == certo else [f"linhas nas sete tabelas: {veio}, e não {certo}"]

    def nova_dias(self):
        self.de_antes = self.cria_rotina(self.fazenda, "Rotina de antes", self.pessoa)[0]
        self.confere(DIAS[0], [], "uma execução, a de hoje")

    def volta_dias(self):
        self.sql("BEGIN; UPDATE tasks.routines SET start_date = start_date - 9, applies_from = applies_from - 9, "
                 f"created_at = created_at - interval '9 days' WHERE id = '{self.de_antes}'; "
                 "UPDATE tasks.routine_runs SET day = day - 9, created_at = created_at - interval '9 days' "
                 f"WHERE routine_id = '{self.de_antes}'; COMMIT;")
        quantas = self.conta_linhas(f"tasks.routine_runs WHERE routine_id = '{self.de_antes}'")
        self.confere(DIAS[1], [] if quantas == 1 else [f"{quantas} execuções no banco"], "só a de 9 dias atrás")

    def ida_dias(self):
        """O trabalho da nova faz todas as que faltam de uma vez, um minuto depois de ela subir."""
        feitas = self.espera(180, "as execuções dos dias que faltavam", lambda: (
            veio if len(veio := self.execucoes(self.fazenda, self.de_antes)) > 1 else None))
        veio = sorted((self.hoje - dt.date.fromisoformat(e["day"])).days for e in feitas)
        self.confere(DIAS[2], [] if veio == [*range(7), 9] else [f"há execuções de {veio} dias atrás"],
                     "de hoje a 6 dias atrás, e a de 9; de 7 e de 8, nenhuma")

    def paginas_da_fazenda(self):
        """As linhas das tres listas, sem o que a observacao diz sobre a rotina: a volta a le como vistoria."""
        listas = {c: self.api("GET", f"{c}?per_page=100", empresa=self.fazenda)
                  for c in ("/areas", "/sectors", "/observations")}
        for observacao in listas["/observations"]:
            del observacao["record_of"]
        return listas

    def nova_rotina(self):
        f = self.fazenda
        self.rotina, setor, self.execucao = self.cria_rotina(f, "Rotina inventada", self.pessoa)
        caminho = f"/routine-runs/{self.execucao}"
        feito = self.api("GET", caminho, empresa=f)["items"][0]["item_id"]
        self.pede_ok(f, "POST", caminho + "/conclude", {"checked_item_ids": [feito]})
        caminhos = caminho, f"/observations/{self.observa(f, setor, self.execucao)}"
        self.da_rotina = {c: self.api("GET", c, empresa=f) for c in caminhos}
        pagina = self.da_rotina[caminho]
        veio = pagina["status"], [i["checked"] for i in pagina["items"]], (pagina["concluded_by"] or {}).get("user_id")
        erros = [] if veio == ("done", [True, False], self.pessoa) else [f"(situação, marcas, quem): {veio}"]
        self.na_fazenda = self.paginas_da_fazenda()
        self.confere(ROTINA[0], erros + self.confere_linhas(self.rotina, self.execucao),
                     "concluída, com o primeiro item marcado e o segundo não")

    def volta_rotina(self):
        erros = self.diferencas(self.na_fazenda, self.paginas_da_fazenda(), "fazenda")
        for caminho, certo in (("/routines", 404), ("/tasks", 200), (f"/tasks/summary?month={self.hoje:%Y-%m}", 200),
                               (f"/daily-reports/{self.hoje}", 200)):
            codigo = self.pede(self.fazenda, "GET", caminho)[0]
            if codigo != certo:
                erros.append(f"{caminho} respondeu {codigo}")
        self.confere(ROTINA[1], erros, "404 nas rotinas; áreas, setores e observações iguais; tarefas e o dia abrem")

    def ida_rotina(self):
        erros = [erro for c, antes in self.da_rotina.items() for erro in self.diferencas(
            antes, self.api("GET", c, empresa=self.fazenda), ID.sub("{id}", c))]
        quantas = len(self.execucoes(self.fazenda, self.rotina))
        if quantas != 1:
            erros.append(f"{quantas} execuções")
        self.confere(ROTINA[2], erros + self.confere_linhas(self.rotina, self.execucao),
                     "execução e observação iguais; uma execução só, com as mesmas linhas no banco")

    # ---------- companhia com rotina, excluida na volta ----------

    def nova_descartavel(self):
        e = self.descartaveis[0]

        def monta():
            rotina, setor, execucao = self.cria_rotina(e, "Rotina descartável", self.dona_delas)
            self.observa(e, setor, execucao)
            return rotina, execucao

        self.some_com_ela = self.como_membro(monta)
        self.confere(DESCARTAVEL[0], self.confere_linhas(*self.some_com_ela), "linhas nas sete tabelas")

    def volta_descartavel(self):
        """Pelo caminho de sempre, com o codigo e o arquivo que ela recebe antes. So a espera ate a data e pulada, e os
        codigos da nova ficam para tras: sai um por minuto e cinco por hora para cada contato."""
        e = self.descartaveis[0]
        with self.com_arquivos("exclusao"):
            self.sql("UPDATE auth.login_codes SET created_at = created_at - interval '2 hours' "
                     f"WHERE user_id = '{self.dona_delas}'")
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
        self.confere(DESCARTAVEL[1], self.confere_linhas(*self.some_com_ela, ficam=False),
                     "excluída com o código, como sempre; zero linhas nas sete")

    # ---------- saida relancada em outra safra ----------

    def relanca_em(self, ticket, safra, **motivo):
        return self.pede(self.f, "POST", f"/tickets/{ticket}/repost", {"harvest_id": safra, **motivo})

    def troca_de_safra(self, ticket, safra, **motivo):
        """Aprovado antes, o ticket digitado espera de novo: a safra mudou."""
        codigo, corpo = self.relanca_em(ticket, safra, **motivo)
        if codigo != 200:
            raise Parada(f"relançar em outra safra respondeu {codigo}: {str(corpo)[:300]}")
        self.aprova_se_espera(ticket)
        self.espera_estoque(ticket, "posted")

    def motivos_da_troca(self):
        return self.sql("SELECT after->>'reason' FROM audit.change_records WHERE action = 'weighing.ticket.repost' "
                        f"AND entity_id = '{self.trocada}' AND after->>'reason' IS NOT NULL")

    def confere_outra_safra(self, gramas):
        linhas = self.api("GET", f"/stock-balances?harvest_id={self.safra_de_antes}&company_stock=true", empresa=self.f)
        veio = [linha["quantity"] for linha in linhas], self.motivos_da_troca()
        return [] if veio == ([gramas], [[MOTIVO]]) else [
            f"(gramas na outra safra, motivos): {veio}, e não {gramas} g"]

    def nova_outra_safra(self):
        """Sem o motivo pede tambem a aba aberta antes da troca de versao, e uma chave de integracao."""
        self.trocada = self.saida_de_sorgo("STU1V23", 18_000, partners={"customer": self.cliente})[0]
        self.pede_desfazer(self.trocada, "feito")
        erros = self.recusado("sem motivo", f"Informe o {TROCA}.",
                              lambda: self.relanca_em(self.trocada, self.safra_de_antes))
        self.troca_de_safra(self.trocada, self.safra_de_antes, reason=MOTIVO)
        self.espera(120, "o motivo no histórico", self.motivos_da_troca)
        self.confere(OUTRA_SAFRA[0], erros + self.confere_outra_safra(17 * T),
                     "422 sem motivo; 3 t saíram da outra safra")

    def volta_outra_safra(self):
        erros = self.confere_outra_safra(17 * T)
        self.trocada_la = self.saida_de_sorgo("STU2V23", 19_000, partners={"customer": self.cliente})[0]
        self.pede_desfazer(self.trocada_la, "feito")
        erros += self.recusado("com motivo", "bad_request",
                               lambda: self.relanca_em(self.trocada_la, self.safra_de_antes, reason=MOTIVO))
        self.troca_de_safra(self.trocada_la, self.safra_de_antes)
        self.confere(OUTRA_SAFRA[1], erros + self.confere_outra_safra(13 * T),
                     "mais 4 t saíram da outra safra, sem motivo; com ele, que lá não existe, 400")

    def ida_outra_safra(self):
        erros = self.confere_outra_safra(13 * T)
        self.pede_desfazer(self.trocada_la, "feito")
        erros += self.recusado("sem motivo", f"Informe o {TROCA}.",
                               lambda: self.relanca_em(self.trocada_la, self.safras["sorghum"]))
        self.troca_de_safra(self.trocada_la, self.safras["sorghum"], reason=MOTIVO)
        self.confere(OUTRA_SAFRA[2], erros + self.confere_outra_safra(17 * T),
                     "422 sem motivo; as 4 t voltaram para ela")

    # ---------- chave de integracao com permissao so da nova ----------

    def confere_chave(self, *certas):
        veio = sorted(self.api("GET", f"/integration-keys/{self.chave}", empresa=self.f)["permissions"])
        return [] if veio == sorted(certas) else [f"permissões da chave: {veio}, e não {sorted(certas)}"]

    def nova_chave(self):
        self.chave = self.api("POST", "/integration-keys", {
            "name": "Chave inventada", "permissions": ["partner:read", SEM_SALARIO]}, empresa=self.f)["id"]
        self.confere(CHAVE[0], self.confere_chave("partner:read", SEM_SALARIO), f"partner:read e {SEM_SALARIO}")

    def volta_chave(self):
        erros = self.confere_chave("partner:read", SEM_SALARIO)
        self.pede_ok(self.f, "PATCH", f"/integration-keys/{self.chave}", {
            "permissions": ["partner:read", "partner:create", SEM_SALARIO]})  # a tela manda de volta as que ja tem
        self.confere(CHAVE[1], erros + self.confere_chave("partner:read", "partner:create", SEM_SALARIO),
                     "200, com as três")

    def ida_chave(self):
        self.confere(CHAVE[2], self.confere_chave("partner:read", "partner:create", SEM_SALARIO), "as três")

    # ---------- estoque da companhia abaixo de zero ----------

    def confere_casa(self, certo):
        """O saldo da companhia em cevada, na lista do produto e na dos negativos."""
        cevada = self.produtos["barley"]
        do_produto = self.api("GET", f"/stock-balances?product_id={cevada}&company_stock=true", empresa=self.f)
        negativos = self.api("GET", "/stock-balances?negative=true&per_page=100", empresa=self.f)
        veio = [linha["quantity"] for linha in do_produto], [
            linha["quantity"] for linha in negativos if linha["product_id"] == cevada and linha["owner_id"] is None]
        return [] if veio == ([certo], [certo]) else [f"cevada da companhia: {veio}, e não {certo} g nas duas listas"]

    def relanca(self, carga):
        """Como "Relançar", e como "Relançar várias", que a tela faz uma por uma."""
        self.pede_ok(self.f, "POST", f"/tickets/{carga}/repost", {})
        self.espera_estoque(carga, "posted")

    def saida_de_cevada(self, **mais):
        return self.pede(self.f, "POST", "/movements", {
            "kind": "exit", "counterparty_id": self.cliente,
            "lines": [{"product_id": self.produtos["barley"], "quantity": T}], **mais})

    def nova_negativo(self):
        lista = {linha["ticket"]["id"]: linha["can_repost"] for linha in self.api(
            "GET", "/tickets/refused?per_page=100", empresa=self.f)}
        veio = [lista.get(carga) for carga in self.presas]
        erros = [] if veio == [True, True] else [f"em Cargas recusadas, com \"Relançar\": {veio}"]
        for carga in self.presas:
            self.relanca(carga)
        self.confere(GRUPOS["COMPANY_NEGATIVE_ACTIVE"][1][0], erros + self.confere_casa(-16 * T),
                     f"duas relançadas; saldo {-16 * T} g, também em \"só negativos\"")

    def volta_negativo(self):
        erros = self.confere_casa(-16 * T)
        self.movimento("adjustment", 3 * T, produto=self.produtos["barley"], direction="increase",
                       reason="Contagem inventada de cevada")
        erros += self.recusado("saída", "insufficient_stock",
                               lambda: self.saida_de_cevada(confirm_negative_balance=True))
        self.presa_na_volta = self.balanca_manda("barley", "outbound", 17_000)
        self.espera_estoque(self.presa_na_volta, "rejected")
        self.confere(GRUPOS["COMPANY_NEGATIVE_ACTIVE"][1][1], erros + self.confere_casa(-13 * T),
                     f"{-16 * T} g; com 3 t de entrada, {-13 * T} g; saída e carga com insufficient_stock")

    def ida_negativo(self):
        erros = self.confere_casa(-13 * T)
        self.relanca(self.presa_na_volta)
        erros += self.confere_casa(-15 * T)
        erros += self.recusado("saída sem confirmar", "negative_balance_unconfirmed", self.saida_de_cevada)
        codigo = self.saida_de_cevada(confirm_negative_balance=True)[0]
        if codigo not in (200, 201):
            erros.append(f"a saída confirmada respondeu {codigo}")
        self.confere(GRUPOS["COMPANY_NEGATIVE_ACTIVE"][1][2], erros + self.confere_casa(-16 * T),
                     f"{-13 * T} g; carga da volta lançada; 422 sem confirmar; confirmada, {-16 * T} g")

    # ---------- aprovacao do ticket digitado ----------

    def aprovacao(self, ticket):
        return (self.ticket(ticket).get("manual") or {}).get("approval") or {}

    def decide(self, ticket, como, **mais):
        self.pede_ok(self.f, "POST", f"/manual-tickets/{ticket}/{como}",
                     {"version": self.aprovacao(ticket)["version"], **mais})

    def confere_fora(self):
        """O que espera e o recusado: fora do estoque, cada um com o seu motivo, e sem "Relançar"."""
        erros = []
        for ticket, motivo, codigo in ((self.esperando, "awaiting_approval", "manual_ticket_awaiting_approval"),
                                       (self.negado, "approval_refused", "manual_ticket_refused")):
            t = self.ticket(ticket)
            if (t["stock_status"], t["stock_rejection"]) != ("rejected", motivo):
                erros.append(f"{motivo}: está {t['stock_status']} {t['stock_rejection']}")
            erros += self.recusado(f"\"Relançar\" ({motivo})", codigo,
                                   lambda: self.pede(self.f, "POST", f"/tickets/{ticket}/repost", {}))
        return erros

    def nova_aprovacao(self):
        saldo, sorgo = self.saldo("sorghum"), self.produtos["sorghum"]
        aprovado, self.esperando, self.negado = (
            self.manual(f"MNO{n}P34", 24_000 + 1_000 * n, aprova=n == 1, product_id=sorgo) for n in (1, 2, 3))
        self.espera_estoque(aprovado, "posted")
        self.decide(self.negado, "refuse", reason=MOTIVO)
        erros = self.confere_fora()
        for filtro, certo in (("waiting", self.esperando), ("refused", self.negado)):
            veio = [t["id"] for t in self.api("GET", f"/tickets?manual_approval={filtro}&per_page=100", empresa=self.f)]
            if veio != [certo]:
                erros.append(f"{len(veio)} ticket(s) no filtro {filtro}, e não só o do ensaio")
        if self.saldo("sorghum") != saldo + 10 * T:
            erros.append(f"saldo {saldo} -> {self.saldo('sorghum')}")
        self.confere(GRUPOS["MANUAL_APPROVAL_ACTIVE"][1][0], erros, "só as 10 t do aprovado entraram")

    def volta_aprovacao(self):
        saldo = self.saldo("sorghum")
        codigo = self.pede(self.f, "PATCH", f"/tickets/{self.esperando}",
                           {"gross_weight_kg": 26_600, "reason": MOTIVO})[0]
        erros = [] if codigo == 200 else [f"corrigir o peso respondeu {codigo}"]
        erros += self.confere_fora()
        lista = {t["id"] for t in self.api("GET", "/tickets?stock_status=rejected&per_page=100", empresa=self.f)}
        if not {self.esperando, self.negado} <= lista:
            erros.append("fora da lista de recusados pelo estoque")
        if self.saldo("sorghum") != saldo:
            erros.append(f"o saldo mudou: {saldo} -> {self.saldo('sorghum')}")
        self.confere(GRUPOS["MANUAL_APPROVAL_ACTIVE"][1][1], erros, "422 com o motivo de cada um; saldo igual")

    def ida_aprovacao(self):
        saldo, erros = self.saldo("sorghum"), self.confere_fora()
        self.decide(self.esperando, "approve")
        self.espera_estoque(self.esperando, "posted")
        vezes = self.um_efeito(f"inventory.movements WHERE origin = 'ticket' AND origin_id = '{self.esperando}'")
        entrou = self.saldo("sorghum") - saldo
        if (vezes, entrou) != (1, 11_600_000):
            erros.append(f"entrou {vezes} vez(es), {entrou} g, e não 11.600.000 g uma vez")
        self.confere(GRUPOS["MANUAL_APPROVAL_ACTIVE"][1][2], erros, "11.600 kg, o peso corrigido na volta")

    # ---------- fixacao usada, em contrato com corretor por percentual ----------

    def venda_de_sorgo(self, **mais):
        return {"kind": "sale", "partner_id": self.cliente, "product_id": self.produtos["sorghum"],
                "harvest_id": self.safras["sorghum"], "delivery_from": self.hoje.isoformat(),
                "delivery_until": (self.hoje + dt.timedelta(days=30)).isoformat(), **mais}

    def fixa(self, preco):
        self.fixacao = self.api("POST", "/fixations", {
            "contract_id": self.a_fixar, "quantity": A_FIXAR, "price_per_sack": preco,
            "fixed_on": self.hoje.isoformat()}, empresa=self.f)["id"]

    def exclui_fixacao(self):
        self.pede_ok(self.f, "DELETE", f"/fixations/{self.fixacao}", {"reason": MOTIVO})

    def confere_fixacao(self, preco, *estornadas):
        """O valor da carga, a comissao que vale e as estornadas; sem preco, a carga e a comissao esperam."""
        carga = self.api("GET", f"/sales/{self.carga_a_fixar}", empresa=self.f)["value"]
        comissoes = self.api("GET", f"/commissions?contract_id={self.a_fixar}&per_page=100", empresa=self.f)
        veio = carga, sorted((c["status"], c["value"] or 0) for c in comissoes)
        vale = ("earned", preco * SACAS // 100) if preco else ("pending", 0)
        certo = preco and preco * SACAS, sorted([vale, *(("reversed", p * SACAS // 100) for p in estornadas)])
        return [] if veio == certo else [f"(valor da carga, comissões): {veio}, e não {certo}"]

    def nova_fixacao(self):
        contrato = self.venda_de_sorgo(
            quantity=30 * T, pricing="to_be_fixed", payment_modality="on_fixation", payment_term_days=0)
        contrato["brokerage"] = {"broker_id": self.pessoa_nova("Corretor Exemplo Percentual", "broker", self.f),
                                 "rate": {"kind": "percentage", "value": "1.00"}, "due_on": contrato["delivery_until"]}
        self.a_fixar = self.api("POST", "/contracts", contrato, empresa=self.f)["id"]
        self.carga_a_fixar = self.carga_do_contrato("MNO6P34", 33_000, self.a_fixar)
        erros = self.confere_fixacao(None)
        self.fixa(10_000)
        erros += self.confere_fixacao(10_000)
        self.exclui_fixacao()
        erros += self.confere_fixacao(None, 10_000)
        self.fixa(11_000)
        self.confere(FIXACAO[0], erros + self.confere_fixacao(11_000, 10_000),
                     "300 sacas: R$ 100,00, esperando, R$ 110,00; comissão de R$ 300,00 estornada, vale R$ 330,00")

    def volta_fixacao(self):
        erros = self.confere_fixacao(11_000, 10_000)
        self.exclui_fixacao()
        erros += self.confere_fixacao(None, 10_000, 11_000)
        self.fixa(12_000)
        self.confere(FIXACAO[1], erros + self.confere_fixacao(12_000, 10_000, 11_000),
                     "mesmos números; excluída e fixada a R$ 120,00: vale R$ 360,00, com duas estornadas")

    def ida_fixacao(self):
        erros = self.confere_fixacao(12_000, 10_000, 11_000)
        motivos = self.sql("SELECT r.reason_code, r.amount FROM finance.commission_reversals r "
                           "JOIN finance.commissions c ON c.id = r.commission_id "
                           "JOIN finance.brokerages b ON b.id = c.brokerage_id "
                           f"WHERE b.contract_id = '{self.a_fixar}' ORDER BY r.amount")
        if motivos != [["fixation_released", "30000"], ["fixation_released", "33000"]]:
            erros.append(f"motivos dos estornos: {motivos}")
        self.confere(FIXACAO[2], erros, "R$ 360,00; as duas com fixation_released, R$ 300,00 e R$ 330,00")

    # ---------- contrato por valor ----------

    def saida_de_sorgo(self, placa, bruto, **mais):
        """O ticket de saida e a venda que ele abre."""
        ticket = self.manual(placa, bruto, direction="outbound", product_id=self.produtos["sorghum"],
                             harvest_id=self.safras["sorghum"], **mais)
        self.espera_estoque(ticket, "posted")
        return ticket, self.espera(120, "a venda da carga", lambda: self.api(
            "GET", f"/sales?ticket_id={ticket}", empresa=self.f))[0]["id"]

    def carga_do_contrato(self, placa, bruto, contrato):
        _, venda = self.saida_de_sorgo(placa, bruto, partners={"customer": self.cliente})
        self.pede_ok(self.f, "PATCH", f"/sales/{venda}", {"contract_id": contrato})
        return venda

    def confere_valor(self, entregue, valor=VALOR):
        c = self.api("GET", f"/contracts/{self.contrato_valor}", empresa=self.f)
        veio = c["quantity"], c["agreed_value"], c["delivered_value"], c["missing_value"]
        certo = None, valor, entregue, valor - entregue
        return [] if veio == certo else [f"(sacas, valor, entregue, falta): {veio}, e não {certo}"]

    def nova_valor(self):
        self.por_valor = self.venda_de_sorgo(
            pricing="fixed", price_per_sack=SACA_FIXA, payment_modality="on_delivery", agreed_value=VALOR)
        self.contrato_valor = self.api("POST", "/contracts", self.por_valor, empresa=self.f)["id"]
        self.carga_do_contrato("MNO4P34", 27_000, self.contrato_valor)
        self.confere(GRUPOS["CONTRACTS_BY_VALUE_OPEN"][1][0], self.confere_valor(200 * SACA_FIXA),
                     "12 t: 200 sacas, R$ 26.000,00 de R$ 50.000,00")

    def volta_valor(self):
        erros, caminho = self.confere_valor(200 * SACA_FIXA), f"/contracts/{self.contrato_valor}"
        erros += self.recusado("cadastro", "contract_by_value_unavailable",
                               lambda: self.pede(self.f, "POST", "/contracts", self.por_valor))
        erros += self.recusado("alteração", "contract_by_value_unavailable",
                               lambda: self.pede(self.f, "PATCH", caminho, {"notes": "Observação inventada"}))
        self.carga_do_contrato("MNO5P34", 21_000, self.contrato_valor)
        self.confere(GRUPOS["CONTRACTS_BY_VALUE_OPEN"][1][1], erros + self.confere_valor(300 * SACA_FIXA),
                     "mesmos números; com mais 6 t, R$ 39.000,00; cadastro e alteração recusados")

    def ida_valor(self):
        erros, novo = self.confere_valor(300 * SACA_FIXA), VALOR + 100_000
        self.pede_ok(self.f, "PATCH", f"/contracts/{self.contrato_valor}", {"agreed_value": novo})
        self.confere(GRUPOS["CONTRACTS_BY_VALUE_OPEN"][1][2], erros + self.confere_valor(300 * SACA_FIXA, novo),
                     "R$ 39.000,00 entregues; valor alterado para R$ 51.000,00")

    # ---------- "Quantidade ou valor" no formulario ----------

    def imprime(self):
        veio = self.pede_ok(self.f, "POST", f"/printable-forms/templates/{self.formulario}/issue-preview", {
            "template_version": 1, "record_id": self.contrato_valor, "free_values": {}})["data"]
        certo = veio["page_count"] == 1 and not (veio["missing"] or veio["invalid"] or veio["too_long"])
        return [] if certo else [f"páginas {veio['page_count']}, falta {veio['missing']}, inválido {veio['invalid']}"]

    def publica(self, nome, campo):
        """O id do modelo feito e publicado com esse campo do contrato."""
        f, caminho = self.f, "/printable-forms/templates"
        modelo = self.api("POST", caminho, {"kind": "document", "name": nome}, empresa=f)["id"]
        caminho += f"/{modelo}"

        def versao():
            return self.api("GET", caminho, empresa=f)["draft"]["row_version"]

        self.pede_ok(f, "PUT", caminho + "/draft", {"definition": formulario(campo), "row_version": versao()})
        self.pede_ok(f, "POST", caminho + "/publish", {"row_version": versao()})
        return modelo

    def emite(self, modelo):
        """Emite o contrato por valor nesse modelo, e abre o arquivo que ficou guardado."""
        feito = self.pede_ok(self.f, "POST", "/printable-forms/issued", {
            "request_id": str(uuid.uuid4()), "template_id": modelo, "template_version": 1,
            "record_id": self.contrato_valor, "free_values": {}}, aceita=(201,))["data"]
        codigo, arquivo = self.manda(self.f, "GET", f"/printable-forms/issued/{feito['id']}/pdf")
        certo = codigo == 200 and arquivo.startswith(b"%PDF-") and len(arquivo) == feito["file_size"]
        return [] if certo else [f"o arquivo emitido respondeu {codigo}, com {len(arquivo)} bytes"]

    def nova_formulario(self):
        self.formulario = self.publica("Contrato por valor inventado", "contract.quantity_or_value")
        self.confere(GRUPOS["QUANTITY_OR_VALUE_OPEN"][1][0], self.imprime(), "uma página, sem nada faltando")

    def volta_formulario(self):
        """"Quantidade ou valor" so se publica na nova: o modelo feito la leva o nome do comprador."""
        erros, feito_la = self.imprime(), self.publica("Contrato feito na volta", "partner.name")
        with self.com_arquivos("impressos"):
            erros += self.emite(self.formulario) + self.emite(feito_la)
        self.confere(GRUPOS["QUANTITY_OR_VALUE_OPEN"][1][1], erros,
                     "uma página, sem nada faltando; dois documentos emitidos, e os dois arquivos abrem")

    # ---------- motivo ao desfazer um lancamento ----------

    def caixa(self):
        return self.conta_de(self.f, "Caixa inventado")

    def extrato(self, mais=""):
        return {t["id"]: t for t in self.api(
            "GET", f"/transactions?account_id={self.caixa()}&per_page=100{mais}", empresa=self.f)}

    def nova_motivo(self):
        tarifa = self.api("POST", "/categories", {"name": "Tarifa inventada", "kind": "expense"}, empresa=self.f)["id"]
        self.com_motivo, self.sem_motivo = (self.api("POST", "/transactions", {
            "account_id": self.caixa(), "category_id": tarifa, "direction": "out", "amount": 10_000 * n,
            "occurred_on": self.hoje.isoformat(), "description": f"Tarifa inventada {n}"}, empresa=self.f)["id"]
            for n in (1, 2))
        caminho = f"/transactions/{self.com_motivo}"
        erros = self.recusado("desfazer sem motivo", '"field": "reason"',
                              lambda: self.pede(self.f, "DELETE", caminho, {}))
        self.pede_ok(self.f, "DELETE", caminho, {"reason": MOTIVO})
        if self.extrato("&include_reversed=true")[self.com_motivo].get("reversal_reason") != MOTIVO:
            erros.append("o motivo não ficou com o lançamento")
        self.confere(GRUPOS["REVERSAL_REASON_REQUIRED"][1][0], erros, "422 em reason; com motivo, desfeito e guardado")

    def volta_motivo(self):
        extrato = self.extrato()
        vivos = self.sem_motivo in extrato, self.com_motivo in extrato
        erros = [] if vivos == (True, False) else [f"no extrato (o vivo, o desfeito): {vivos}"]
        codigo = self.pede(self.f, "DELETE", f"/transactions/{self.sem_motivo}")[0]
        if codigo != 200 or self.sem_motivo in self.extrato():
            erros.append(f"desfazer sem motivo respondeu {codigo}")
        self.confere(GRUPOS["REVERSAL_REASON_REQUIRED"][1][1], erros, "o desfeito não aparece; desfazer responde 200")

    def ida_motivo(self):
        extrato = self.extrato("&include_reversed=true")
        veio = [extrato[i].get("reversal_reason") for i in (self.com_motivo, self.sem_motivo)]
        self.confere(GRUPOS["REVERSAL_REASON_REQUIRED"][1][2],
                     [] if veio == [MOTIVO, None] else [f"tem motivo: {[v is not None for v in veio]}"],
                     "o motivo da nova; o da volta vazio")

    # ---------- credito do cliente ----------

    def creditos(self, campo):
        """{credito: valor}. Na nova, `balance` e o que resta; na volta, `amount` ja e o que resta."""
        return {c["id"]: c[campo] for c in self.api(
            "GET", f"/titles/{self.com_credito}", empresa=self.f).get("customer_credits", [])}

    def confere_restam(self, campo):
        veio, certo = self.creditos(campo), self.restam
        return [] if veio == certo else [f"restam {sorted(veio.values())}, e não {sorted(certo.values())}"]

    def capacidade(self):
        """Quanto ainda posso receber, em centavos."""
        return self.api("GET", CAPACIDADE, empresa=self.f)["capacity"]

    def confere_capacidade(self, certa):
        veio = self.capacidade()
        return [] if veio == certa else [f"quanto ainda posso receber: {veio} centavos, e não {certa}"]

    def versao_da_conta(self, conta):
        return self.api("GET", f"/titles/{conta}", empresa=self.f)["version"]

    def comprovante(self, baixa, valor):
        """O da devolucao, por SQL: no ensaio o endereco dos arquivos nao existe, e o envio nao funciona."""
        documento, f, quem = uuid.uuid4(), self.f, self.pessoa
        self.sql(
            "BEGIN; INSERT INTO finance.documents (id, company_id, doc_type, created_by, created_at, updated_at, "
            f"refund) VALUES ('{documento}', '{f}', 'comprovante', '{quem}', now(), now(), true); "
            "INSERT INTO finance.document_versions (id, company_id, document_id, number, media, content_type, "
            f"size_bytes, sha256, uploaded_by, uploaded_at) VALUES ('{uuid.uuid4()}', '{f}', '{documento}', 1, 'pdf', "
            f"'application/pdf', 1, '{'0' * 64}', '{quem}', now()); "
            "INSERT INTO finance.document_payment_proofs (document_id, company_id, doc_type, source, amount) "
            f"VALUES ('{documento}', '{f}', 'comprovante', 'manual', {valor}); "
            "INSERT INTO finance.document_links (id, company_id, document_id, doc_type, target, settlement_id, "
            f"linked_by, linked_at) VALUES ('{uuid.uuid4()}', '{f}', '{documento}', 'comprovante', 'settlement', "
            f"'{baixa}', '{quem}', now()); COMMIT;")
        return str(documento)

    def nova_credito(self):
        f, hoje, caixa = self.f, self.hoje.isoformat(), self.caixa()
        saida = self.movimento("exit", 3 * T, counterparty_id=self.cliente)
        venda = self.espera(120, "a venda do crédito", lambda: self.api(
            "GET", f"/sales?movement_id={saida}", empresa=f))[0]["id"]
        self.pede_ok(f, "PATCH", f"/sales/{venda}", {"price_per_sack": 12_000})
        self.vendida = self.api("GET", f"/sales/{venda}", empresa=f)["title_id"]
        receita = next(c["id"] for c in self.api("GET", "/categories?kind=income&per_page=100", empresa=f)
                       if c["name"] == "Receita inventada")
        self.com_credito = self.api("POST", "/titles", {
            "kind": "receivable", "partner_id": self.cliente, "category_id": receita, "confirm_duplicate": True,
            "description": "Conta paga com crédito", "installments": [{"amount": 80_000, "due_on": hoje}]},
            empresa=f)["id"]
        for falta in self.api("GET", CAPACIDADE, empresa=f)["missing_board_prices"]:  # sem lousa ele nao da o valor
            self.api("POST", "/board-prices", {"product_id": falta["product_id"], "price_per_sack": 10_000}, empresa=f)
        self.foto_quieta()  # nada em curso: dai em diante, so este passo muda quanto ainda posso receber
        podia, baixas = self.capacidade(), []
        for valor in (100_000, 60_000):
            baixas.append(self.api("POST", "/settlements", {
                "title_id": self.vendida, "version": self.versao_da_conta(self.vendida), "installment_number": 1,
                "account_id": caixa, "amount": valor, "settled_on": hoje}, empresa=f)["id"])
            self.pede_ok(f, "DELETE", f"/settlements/{baixas[-1]}",
                         {"reason": MOTIVO, "to_correct": False, "keep_as_credit": True})
        inteiros = self.creditos("balance")
        erros = [] if sorted(inteiros.values()) == [60_000, 100_000] else [f"créditos: {sorted(inteiros.values())}"]
        erros += self.confere_capacidade(podia)  # o dinheiro entrou, e e do cliente
        usado, devolvido = sorted(inteiros, key=inteiros.get, reverse=True)
        self.movidos = []
        for credito, como, corpo in (
                (usado, "use", {"title_id": self.com_credito, "version": self.versao_da_conta(self.com_credito),
                                "amount": 50_000}),
                (devolvido, "return", {"account_id": caixa, "amount": 25_000, "returned_on": hoje,
                                       "refund_document_id": self.comprovante(baixas[1], 25_000)})):
            feito = self.pede_ok(f, "POST", f"/partner-credits/{credito}/{como}", corpo)["data"]
            self.movidos.append((credito, feito["id"]))
        self.restam = {usado: 50_000, devolvido: 35_000}
        self.usos = [s["id"] for s in self.api("GET", f"/titles/{self.com_credito}", empresa=f)["settlements"]
                     if s["offset_purpose"] == "credit_use"]
        self.devolucoes = [i for i, t in self.extrato().items() if t["origin"] == "credit_return"]
        erros += self.confere_restam("balance") + self.confere_capacidade(podia + 50_000)
        if (len(self.usos), len(self.devolucoes)) != (1, 1):
            erros.append(f"{len(self.usos)} uso(s) na conta e {len(self.devolucoes)} devolução(ões) no extrato")
        self.confere(GRUPOS["CUSTOMER_CREDIT_ACTIVE"][1][0], erros,
                     "restam R$ 500,00 e R$ 350,00, fora de quanto ainda posso receber")

    def volta_credito(self):
        erros = self.confere_restam("amount")
        na_nova, aqui = (veio[CAPACIDADE]["data"]["capacity"] for veio in (self.paginas, self.paginas_na_volta))
        if na_nova != aqui:
            erros.append(f"quanto ainda posso receber: {na_nova} centavos na nova, {aqui} ao chegar na volta")
        erros += self.recusado("desfazer o uso", "settlement_of_customer_credit", lambda: self.pede(
            self.f, "DELETE", f"/settlements/{self.usos[0]}", {"reason": MOTIVO, "to_correct": False}))
        erros += self.recusado("desfazer a devolução", "transaction_of_customer_credit", lambda: self.pede(
            self.f, "DELETE", f"/transactions/{self.devolucoes[0]}"))
        self.confere(GRUPOS["CUSTOMER_CREDIT_ACTIVE"][1][1], erros,
                     "R$ 500,00 e R$ 350,00; quanto ainda posso receber igual ao da nova; as duas com 422")

    def ida_credito(self):
        erros, podia = self.confere_restam("balance"), self.capacidade()
        for credito, movido in self.movidos:
            self.pede_ok(self.f, "DELETE", f"/partner-credits/{credito}/moves/{movido}", {"reason": MOTIVO})
        inteiros = sorted(self.creditos("balance").values())
        if inteiros != [60_000, 100_000]:
            erros.append(f"depois de desfazer: {inteiros}")
        erros += self.confere_capacidade(podia - 50_000)
        self.confere(GRUPOS["CUSTOMER_CREDIT_ACTIVE"][1][2], erros,
                     "de volta a R$ 1.000,00 e R$ 600,00; quanto ainda posso receber cai R$ 500,00")

    # ---------- paginas e listas ----------

    def onde_aparece(self):
        nomes = {nome for nome, _ in self.grupos}
        listas = ["/tickets", "/tickets?stock_status=rejected", "/stock-balances",
                  "/stock-balances?negative=true&exclude_closed_harvests=true", "/movements", "/sales", "/contracts",
                  "/titles", "/settlements", "/fixations", "/commissions"]
        caminhos = [c + ("&" if "?" in c else "?") + "per_page=100" for c in listas]
        caminhos += ["/accounts", "/dashboard", CAPACIDADE]
        if nomes & {"motivo", "credito"}:
            caminhos.append(f"/transactions?account_id={self.caixa()}&per_page=100")
        if "sorghum" in self.safras:
            caminhos += [f"/finance/reports/{relatorio}?harvest_id={self.safras['sorghum']}"
                         for relatorio in ("harvest-position", "contracts-totals")]
        return caminhos + [f"/{rota}/{getattr(self, atributo)}" for rota, atributo in (
            ("contracts", "a_fixar"), ("sales", "carga_a_fixar"), ("tickets", "esperando"), ("tickets", "negado"),
            ("contracts", "contrato_valor"), ("printable-forms/templates", "formulario"), ("titles", "vendida"),
            ("titles", "com_credito"), ("purchases", "compra_desfeita"), ("purchases", "compra_firme"))
            if hasattr(self, atributo)]

    def guarda_paginas(self):
        self.foto_quieta()  # um evento em curso mudaria os numeros entre a nova e a volta
        self.paginas = {}
        for caminho in self.onde_aparece():
            codigo, self.paginas[caminho] = self.pede(self.f, "GET", caminho)
            if codigo != 200:
                raise Parada(f"{ID.sub('{id}', caminho)} respondeu {codigo} já na nova")

    def volta_paginas(self):
        erros, self.paginas_na_volta = [], {}
        for caminho, na_nova in self.paginas.items():
            codigo, corpo = self.pede(self.f, "GET", caminho)
            self.paginas_na_volta[caminho] = corpo
            rota = ID.sub("{id}", caminho)
            if codigo != 200:
                erros.append(f"{rota}: {codigo}")
            elif campos := sorted(set(self.diferencas(corpo, na_nova))):
                self.nota(f"na volta, {rota} difere da nova em: {'; '.join(campos[:12])}")
        self.confere(V_PAGINAS, erros, f"{len(self.paginas)} endereços responderam 200")


def mais_escritas():
    rotas, modelo = r7.rotas, "/printable-forms/templates"
    r7.ESCRITAS["antiga"] += rotas("post", "/company-links")
    r7.ESCRITAS["nova"] += (
        rotas("post", "/tickets/{id}/repost", "/manual-tickets/{id}/approve", "/manual-tickets/{id}/refuse",
              "/contracts", "/fixations", "/titles", "/settlements", "/transactions", "/partner-credits/{id}/use",
              "/partner-credits/{id}/return", modelo, modelo + "/{id}/publish", modelo + "/{id}/issue-preview",
              "/employee-payments", "/employee-payments/{id}/cancel", "/products", "/integration-keys",
              "/sales/{id}/cancel", "/auth/codes", "/auth/sessions", "/input-purchases", "/partners",
              "/purchase-requests", "/purchase-requests/{id}/choose", "/purchase-requests/{id}/approve",
              "/contracts/{id}/attachments", "/companies", "/company/purge", "/invoices", "/sectors", "/observations",
              "/machines", "/uploads", "/observations/{id}/attachments")
        + rotas("put", modelo + "/{id}/draft", "/uploads/{id}/parts/{n}")
        + rotas("patch", "/contracts/{id}", "/procurement/settings")
        + rotas("delete", "/fixations/{id}", "/transactions/{id}", "/settlements/{id}", "/contracts/{id}",
                "/partner-credits/{id}/moves/{move_id}"))
    r7.ESCRITAS["volta"] += (
        rotas("post", "/tickets", "/tickets/{id}/repost", "/manual-tickets", "/movements", "/contracts", "/fixations",
              modelo + "/{id}/issue-preview", "/employee-payments", "/sales/{id}/cancel", "/partners/{id}/purge",
              "/auth/codes", "/auth/sessions", "/purchase-requests", "/purchase-requests/{id}/choose",
              "/purchase-requests/{id}/approve", "/company/purge", "/auth/company-purge-confirmations", "/invoices",
              modelo, modelo + "/{id}/publish", "/printable-forms/issued", "/observations/{id}/attachments")
        + rotas("put", modelo + "/{id}/draft", "/uploads/{id}/parts/{n}")
        + rotas("patch", "/contracts/{id}", "/sales/{id}", "/products/{id}", "/integration-keys/{id}", "/titles/{id}",
                "/machines/{id}")
        + rotas("delete", "/fixations/{id}", "/transactions/{id}", "/settlements/{id}", "/partners/{id}",
                "/contracts/{id}", "/uploads/{id}"))


def instala_chaves():
    """O ensaio 7 so le as chaves _ACTIVE, _OPEN e _OFFERED; estas sao lidas aqui, do servidor da nova."""
    de_antes = r7.interruptores

    def todas(linhas):
        no_servidor = r7.git("grep", "-hE", f"const ({'|'.join(GRUPOS)})", r1.NOVA, "--", "backend").stdout
        return de_antes(linhas) | ligadas(no_servidor)

    r7.interruptores = todas


def vezes(comando, *erros):
    """Quantas vezes roda um comando que falha com estes erros, nesta ordem, e quantas ele avisa."""
    class Mudo:
        avisos = 0

        def nota(self, texto):
            self.avisos += 1

    def roda(self, comando, **resto):
        nonlocal rodou
        rodou += 1
        if rodou <= len(erros):
            raise Parada(f"docker build saiu com 1: {erros[rodou - 1]}")

    rodou, mudo = 0, Mudo()
    try:
        insiste(roda)(mudo, comando)
    except Parada:
        return rodou, mudo.avisos, "parou"
    return rodou, mudo.avisos, "seguiu"


def autoteste_da_rede():
    monta, fora = ["docker", "build", "-t", "x"], "rust:1: unexpected status from HEAD request to x: 502 Bad Gateway"
    rust = "503 |     soma(a);\nerror: could not compile `finance` (lib) due to 1 previous error"
    r1.PARAR.set()  # para nao esperar os 60 s
    assert vezes(monta) == (1, 0, "seguiu")
    assert vezes(monta, fora, "net/http: TLS handshake timeout") == (3, 2, "seguiu")
    assert vezes(monta, *[fora] * 3) == (3, 2, "parou")
    assert vezes(["docker", "compose", "-p", "x", "up", "-d"], "429 Too Many Requests") == (2, 1, "seguiu")
    for erro in (rust, "#12 502.3 No space left on device", "src/a.rs:504:9: outro erro"):
        assert vezes(monta, erro) == (1, 0, "parou"), erro
    assert vezes(["docker", "exec", "x", "psql"], "connection reset by peer") == (1, 0, "parou")
    r1.PARAR.clear()


def autoteste_dos_arquivos():
    dia = dt.date(2027, 1, 5)
    assert chave_da_nota(dia, 1) == "41270145723174000110550010000000011000000018", chave_da_nota(dia, 1)
    for n in (16, 17):
        marcas = list(arvore.iterparse(io.BytesIO(nota_xml(dia, n)), events=("start-ns",)))
        assert len(marcas) == n, len(marcas)
    tipo, corpo = multiparte("xml", "application/xml", b"<a/>\r\n", number="999")
    partes = email.message_from_bytes(f"Content-Type: {tipo}\r\n\r\n".encode() + corpo).get_payload()
    assert [(p.get_param("name", header="Content-Disposition"), p.get_payload(decode=True)) for p in partes] == [
        ("number", b"999"), ("xml", b"<a/>\r\n")]
    tipo, corpo = multiparte(None, None, None, upload_id="1")
    parte, = email.message_from_bytes(f"Content-Type: {tipo}\r\n\r\n".encode() + corpo).get_payload()
    assert (parte.get_filename(), parte.get_payload(decode=True)) == (None, b"1")
    assert [len(video(1)[n * PARTE:][:PARTE]) for n in range(3)] == [PARTE, 13, 0]


def autoteste_da_comparacao():
    """So passa o que a subida muda; o resto da linha, um numero que desce e o convite de quem ainda o usa, nao."""
    mudo = Estado.__new__(Estado)
    mudo.hoje, mudo.sql = dt.date(2027, 1, 5), lambda texto: [["saiu"]]
    antes = {"fiscal.invoices": {"1": {"version": 3, "number": "7"}},
             "finance.fiscal_notes": {"1": {"source_version": 3, "updated_at": "a", "status": "active"}},
             CONVITES: {"saiu": {"employee_id": "saiu"}, "fica": {"employee_id": "fica"}},
             "finance.titles": {"1": {"version": 1}}}
    casos = (
        ((), []),
        ((("fiscal.invoices", "1", "version", 4), ("finance.fiscal_notes", "1", "source_version", 4),
          ("finance.fiscal_notes", "1", "updated_at", "b"), (CONVITES, "saiu")), []),
        ((("fiscal.invoices", "1", "version", 4), ("fiscal.invoices", "1", "number", "8")),
         ["fiscal.invoices mudou em number"]),
        ((("fiscal.invoices", "1", "version", 2),), ["fiscal.invoices mudou em version"]),
        ((("finance.fiscal_notes", "1", "updated_at", "b"),), ["finance.fiscal_notes mudou em updated_at"]),
        ((("finance.fiscal_notes", "1", "source_version", 4), ("finance.fiscal_notes", "1", "status", "inactive")),
         ["finance.fiscal_notes mudou em status"]),
        ((("fiscal.invoices", "1"),), ["fiscal.invoices perdeu uma linha"]),
        (((CONVITES, "fica"),), [f"{CONVITES} perdeu uma linha"]),
        ((("finance.titles", "1", "version", 2),), ["finance.titles mudou em version"]))
    for mudancas, certo in casos:
        depois = {tabela: {chave: dict(linha) for chave, linha in linhas.items()} for tabela, linhas in antes.items()}
        for tabela, chave, *campo in mudancas:
            if campo:
                depois[tabela][chave][campo[0]] = campo[1]
            else:
                del depois[tabela][chave]
        assert mudo.perdas(antes, depois) == certo, (mudancas, mudo.perdas(antes, depois))


def autoteste():
    r8.autoteste()
    autoteste_da_rede()
    autoteste_dos_arquivos()
    autoteste_da_comparacao()
    por_linha = [grupo for _, _, grupos in POR_LINHA for grupo in grupos.items()]
    grupos = [("fixacao", FIXACAO), ("pedido", PEDIDO), *(g[:2] for g in POR_TEXTO), *por_linha, *GRUPOS.values()]
    nomes = [item for _, itens in grupos for item in itens] + [V_PAGINAS]
    assert len(set(nomes)) == len(nomes) == 79
    assert not set(nomes) & {*r7.ESPERAS, *r7.NOVOS, *r8.ITENS}
    for nome, itens in grupos:
        for fase, _ in zip(FASES, itens):
            assert callable(getattr(Estado, f"{fase}_{nome}", None)), (fase, nome)
    lidas = ligadas("pub const COMPANY_NEGATIVE_ACTIVE: bool = true;\nconst QUANTITY_OR_VALUE_OPEN: bool = false;\n"
                    "pub const CUSTOMER_CREDIT_ACTIVE : bool = false;\n")
    assert [c for c in GRUPOS if lidas[c] == "desligado"] == ["QUANTITY_OR_VALUE_OPEN", "CUSTOMER_CREDIT_ACTIVE"]
    assert ID.sub("{id}", f"/titles/{uuid.uuid4()}?x=1") == "/titles/{id}?x=1"
    mais_escritas()
    assert ("post", "/tickets/{id}/repost") in r7.ESCRITAS["volta"]
    print("autoteste 9: certo")


if __name__ == "__main__":
    if "--autoteste" in sys.argv:
        autoteste()
        sys.exit(0)
    r8.mais_escritas()
    mais_escritas()
    instala_chaves()
    r1.Comum.roda = insiste(r1.Comum.roda)
    r7.Estado = Estado
    sys.exit(r7.principal())
