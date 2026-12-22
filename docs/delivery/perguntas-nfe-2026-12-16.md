# Notas fiscais: perguntas para você (Q-1 a Q-19 (nfe))

Specs na branch `agent/po-nfe`: carta de correção (#16), inutilização (#17), contingência (#18), regras fiscais preenchidas pelo contador (#142) e vigência (#143). Lista para o contador: `docs/product/features/accountant-list.md` na mesma branch.

**Carta de correção (CC-e) e inutilização**
- **Q-1 (nfe)** Quem envia carta de correção? (a) dono ou "Notas fiscais: editar", igual ao cancelamento; (b) dono ou "Notas fiscais: criar"; (c) só o dono. **Recomendo (a).**
- **Q-2 (nfe)** PDF da carta para imprimir e mandar ao comprador? (a) sim, numa 2ª etapa; (b) só o XML. **Recomendo (a).**
- **Q-3 (nfe)** Quem inutiliza números? (a) dono ou "Notas fiscais: editar"; (b) só o dono; (c) permissão nova. **Recomendo (a).**
- **Q-4 (nfe)** Que números podem ser inutilizados? (a) só os que o sistema já passou; (b) também à frente, pulando a faixa. **Recomendo (a).**
- **Q-5 (nfe)** Homologação e produção usam a mesma numeração (se os testes usarem 1 a 30, a produção começa no 31). (a) inutilizar em produção os números dos testes; (b) recomeçar do 1 na troca (muda uma restrição do banco, precisa da sua aprovação); (c) nada. **Recomendo (a)**, salvo se o contador disser que pode começar do 1.
- **Q-6 (nfe)** Pelo assistente, em produção, CC-e e inutilização pedem sempre a sua confirmação, como emitir e cancelar? (a) sim; (b) "sempre permitir" vale. **Recomendo (a).**

**Contingência (SEFAZ fora do ar)**
- **Q-7 (nfe)** Como se entra em contingência? (a) uma pessoa entra, com motivo (dono ou "Notas fiscais: criar"), com o sistema sugerindo quando a SEFAZ cai e saindo sozinho quando volta; (b) o sistema entra sozinho. **Recomendo (a).**
- **Q-8 (nfe)** Avisar os donos por e-mail e WhatsApp quando a SEFAZ cair com notas esperando? (a) sim, uma vez quando cai e uma quando volta; (b) só na tela. **Recomendo (a).**
- **Q-9 (nfe)** O problema real é (a) só a SEFAZ fora do ar, ou (b) também a internet do armazém? (b) seria um projeto à parte (modo offline, e para NF-e só existe o formulário de segurança em papel). **Recomendo tratar (a) agora.**

**Placas (#104)**
- **Q-10 (nfe)** Venda sem ticket de balança leva placa na nota? (a) não, como hoje; (b) placas opcionais digitadas; (c) obrigatórias. **Recomendo (a)** até o contador responder.
- **Q-11 (nfe)** O ticket tem a placa do cavalo e as das carretas. (a) uma UF por placa, cada uma sugerida pela última usada; (b) uma UF para o conjunto. **Recomendo (a)**: a NF-e pede a UF de cada veículo.

**Textos**
- **Q-12 (nfe)** Os textos das três specs (avisos, erros, prévias do assistente) vão numa lista para você aprovar antes de construir as telas.

**Contador preenchendo as regras (#142)**
- **Q-13 (nfe)** Acesso "Contador": (a) um atalho na tela de membros que marca só as permissões fiscais (ele continua um membro Restrito comum); (b) um papel novo no sistema. **Recomendo (a)**: hoje só existem Dono e Restrito com permissões por membro; um papel novo mexe em toda a autorização sem ganho real.
- **Q-14 (nfe)** O que entra no acesso do contador, além de ver/criar/editar regras fiscais e tipos de cliente (sem remover): dados fiscais dos produtos (NCM): **sim**; ver o perfil fiscal da empresa (IE, regime, série), só leitura: **sim** (certificado e ambiente ficam só com o dono); perfis fiscais dos parceiros: **não** (mostram CPF/CNPJ dos clientes, LGPD).
- **Q-15 (nfe)** As permissões de regras fiscais passam a ser concedidas só pelo dono? (a) sim; (b) quem edita membros também concede. **Recomendo (a).**
- **Q-16 (nfe)** Quais CST de ICMS o formulário aceita? (a) os sem substituição tributária: 00, 20, 40, 41, 50, 51, 90; (b) todos. **Recomendo (a)**; amplia se o contador pedir.
- **Q-17 (nfe)** Vigência das regras: (a) sem datas, o contador edita no dia; (b) versões "vale a partir de", a nota pega a versão da data dela; (c) "de" e "até". **Recomendo (b)**, sem urgência (troca um índice único do banco e precisa da sua aprovação).
- **Q-18 (nfe)** Meio de pagamento das parcelas na nota: (a) um padrão no perfil fiscal, com o valor que o contador indicar; (b) escolhido em cada emissão. **Recomendo (a).**
- **Q-19 (nfe)** Quem vê o histórico de uma regra (quem mudou, quando, antes → depois) na tela? (a) o dono e quem vê regras, incluindo o contador; (b) só o dono. **Recomendo (a).**

**Histórico de alterações:** já é gravado hoje (quem, quando, antes e depois, para sempre); só não aparece na tela da regra. A etapa 3 do #142 mostra.
