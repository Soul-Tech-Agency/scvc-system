use roxmltree::{Document as Xml, Node};

use super::NfeKind;

pub(crate) const NFE_NS: &str = "http://www.portalfiscal.inf.br/nfe";
pub(crate) const CTE_NS: &str = "http://www.portalfiscal.inf.br/cte";
pub(crate) const DSIG_NS: &str = "http://www.w3.org/2000/09/xmldsig#";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SignatureSlot<'a, 'input> {
    Absent,
    One(Node<'a, 'input>),
    Malformed,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Located<'a, 'input> {
    pub kind: NfeKind,
    pub info: Node<'a, 'input>,
    pub signature: SignatureSlot<'a, 'input>,
    pub protocol: Option<Node<'a, 'input>>,
}

struct Shape {
    kind: NfeKind,
    namespace: &'static str,
    info: &'static str,
    envelope: &'static str,
    wrapper: &'static str,
    protocol: &'static str,
}

const NFE: Shape = Shape {
    kind: NfeKind::Nfe,
    namespace: NFE_NS,
    info: "infNFe",
    envelope: "NFe",
    wrapper: "nfeProc",
    protocol: "protNFe",
};

const CTE: Shape = Shape {
    kind: NfeKind::Cte,
    namespace: CTE_NS,
    info: "infCte",
    envelope: "CTe",
    wrapper: "cteProc",
    protocol: "protCTe",
};

fn named<'a, 'input: 'a>(
    xml: &'a Xml<'input>,
    name: &'a str,
) -> impl Iterator<Item = Node<'a, 'input>> + 'a {
    xml.descendants()
        .filter(move |node| node.is_element() && node.tag_name().name() == name)
}

fn only<'a, 'input: 'a>(xml: &'a Xml<'input>, name: &'a str) -> Option<Node<'a, 'input>> {
    let mut found = named(xml, name);
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

pub(crate) fn is(node: Node<'_, '_>, namespace: &str, name: &str) -> bool {
    node.is_element()
        && node.tag_name().name() == name
        && node.tag_name().namespace() == Some(namespace)
}

fn signature_slot<'a, 'input: 'a>(
    xml: &'a Xml<'input>,
    envelope: Node<'a, 'input>,
) -> SignatureSlot<'a, 'input> {
    let mut found = named(xml, "Signature");
    match (found.next(), found.next()) {
        (None, _) => SignatureSlot::Absent,
        (Some(signature), None)
            if is(signature, DSIG_NS, "Signature")
                && signature.parent_element() == Some(envelope)
                && !signature
                    .children()
                    .any(|child| child.is_element() && child.tag_name().name() == "Object") =>
        {
            SignatureSlot::One(signature)
        }
        _ => SignatureSlot::Malformed,
    }
}

pub(crate) fn locate<'a, 'input: 'a>(xml: &'a Xml<'input>) -> Option<Located<'a, 'input>> {
    let shape = match (named(xml, NFE.info).count(), named(xml, CTE.info).count()) {
        (1, 0) => NFE,
        (0, 1) => CTE,
        _ => return None,
    };
    let info = only(xml, shape.info).filter(|info| is(*info, shape.namespace, shape.info))?;
    let envelope = info
        .parent_element()
        .filter(|envelope| is(*envelope, shape.namespace, shape.envelope))?;
    if only(xml, shape.envelope) != Some(envelope) {
        return None;
    }
    let root = xml.root_element();
    let wrapped = if envelope == root {
        false
    } else if envelope.parent_element() == Some(root) && is(root, shape.namespace, shape.wrapper) {
        true
    } else {
        return None;
    };
    let protocol = only(xml, shape.protocol).filter(|protocol| {
        wrapped
            && is(*protocol, shape.namespace, shape.protocol)
            && protocol.parent_element() == Some(root)
    });
    Some(Located {
        kind: shape.kind,
        info,
        signature: signature_slot(xml, envelope),
        protocol,
    })
}
