//! Canonical XML 1.0 (inclusive, without comments), `http://www.w3.org/TR/2001/REC-xml-c14n-20010315`,
//! over a `roxmltree` document. It is the only canonicalization the NF-e verifier runs.
//!
//! The input has already been through the kernel's pre-scan, so there is no DTD: no default
//! attributes, no attribute types other than CDATA, and every entity is one of the five predefined
//! ones or a character reference. `roxmltree` has resolved those references, normalized line ends
//! and attribute values, and merged CDATA into text, which is the XPath data model C14N needs.
//!
//! What this file renders, as the recommendation says:
//! - a document subset rooted at one element (the "apex"), or a whole document;
//! - on each element, the in-scope namespace declarations that differ from the output parent's
//!   (on the apex, all of them), with `xmlns=""` when the default namespace is undeclared;
//! - on the apex of a subset, the `xml:*` attributes inherited from its ancestors;
//! - namespace declarations first (default first, then by prefix), then attributes sorted by
//!   (namespace URI, local name);
//! - text and attribute values with the C14N escapes;
//! - processing instructions; comments are dropped;
//! - an optional excluded element (the enveloped-signature transform) left out with its subtree.
//!
//! Names are written with the prefixes of the source, which are read back from the input text
//! and checked against the namespace `roxmltree` resolved. Any disagreement is an error, never a
//! guess.

use std::collections::BTreeMap;

use roxmltree::{Node, NodeType};

const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Unrepresentable;

type Namespaces<'a> = BTreeMap<&'a str, &'a str>;

/// The in-scope namespaces of an element, keyed by prefix ("" for the default one). An undeclared
/// default namespace (`xmlns=""`) is absent from the map.
fn in_scope<'a>(element: Node<'a, '_>) -> Namespaces<'a> {
    element
        .namespaces()
        .filter_map(|namespace| match (namespace.name(), namespace.uri()) {
            (None, "") => None,
            (None, uri) => Some(("", uri)),
            (Some(prefix), uri) => Some((prefix, uri)),
        })
        .collect()
}

fn qualified_name<'input>(element: Node<'_, 'input>) -> Result<&'input str, Unrepresentable> {
    let source = element.document().input_text();
    let start = element.range().start;
    let tag = source.get(start..).ok_or(Unrepresentable)?;
    let tag = tag.strip_prefix('<').ok_or(Unrepresentable)?;
    let end = tag
        .find(|character: char| character.is_ascii_whitespace() || matches!(character, '/' | '>'))
        .ok_or(Unrepresentable)?;
    let name = &tag[..end];
    let (prefix, local) = match name.split_once(':') {
        Some((prefix, local)) => (Some(prefix), local),
        None => (None, name),
    };
    let resolved = element
        .lookup_namespace_uri(prefix)
        .filter(|uri| !uri.is_empty());
    let namespace = element
        .tag_name()
        .namespace()
        .filter(|uri| !uri.is_empty());
    if local != element.tag_name().name() || resolved != namespace {
        return Err(Unrepresentable);
    }
    Ok(name)
}

struct Attribute<'a> {
    namespace: &'a str,
    local: &'a str,
    name: &'a str,
    value: &'a str,
}

fn attributes<'a>(
    element: Node<'a, '_>,
    apex_of_subset: bool,
) -> Result<Vec<Attribute<'a>>, Unrepresentable> {
    let source = element.document().input_text();
    let mut found = Vec::new();
    for attribute in element.attributes() {
        let name = source
            .get(attribute.range_qname())
            .ok_or(Unrepresentable)?;
        let local = name.rsplit(':').next().unwrap_or(name);
        if local != attribute.name() || (name.contains(':') != attribute.namespace().is_some()) {
            return Err(Unrepresentable);
        }
        found.push(Attribute {
            namespace: attribute.namespace().unwrap_or(""),
            local: attribute.name(),
            name,
            value: attribute.value(),
        });
    }
    if apex_of_subset {
        for ancestor in element.ancestors().skip(1).filter(Node::is_element) {
            for attribute in ancestor.attributes() {
                if attribute.namespace() != Some(XML_NS)
                    || found
                        .iter()
                        .any(|seen| seen.namespace == XML_NS && seen.local == attribute.name())
                {
                    continue;
                }
                let name = source
                    .get(attribute.range_qname())
                    .ok_or(Unrepresentable)?;
                found.push(Attribute {
                    namespace: XML_NS,
                    local: attribute.name(),
                    name,
                    value: attribute.value(),
                });
            }
        }
    }
    found.sort_by(|left, right| (left.namespace, left.local).cmp(&(right.namespace, right.local)));
    Ok(found)
}

fn escape_text(text: &str, out: &mut String) {
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#xD;"),
            other => out.push(other),
        }
    }
}

fn escape_attribute(value: &str, out: &mut String) {
    for character in value.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '"' => out.push_str("&quot;"),
            '\t' => out.push_str("&#x9;"),
            '\n' => out.push_str("&#xA;"),
            '\r' => out.push_str("&#xD;"),
            other => out.push(other),
        }
    }
}

fn processing_instruction(node: Node<'_, '_>, out: &mut String) {
    let Some(pi) = node.pi() else {
        return;
    };
    out.push_str("<?");
    out.push_str(pi.target);
    if let Some(value) = pi.value {
        out.push(' ');
        out.push_str(&value.replace("\r\n", "\n").replace('\r', "\n"));
    }
    out.push_str("?>");
}

fn open_tag(
    element: Node<'_, '_>,
    parent: Option<Node<'_, '_>>,
    apex_of_subset: bool,
    out: &mut String,
) -> Result<(), Unrepresentable> {
    let name = qualified_name(element)?;
    let own = in_scope(element);
    let inherited = parent.map(in_scope).unwrap_or_default();
    out.push('<');
    out.push_str(name);
    if !own.contains_key("") && inherited.contains_key("") {
        out.push_str(" xmlns=\"\"");
    }
    for (prefix, uri) in &own {
        if inherited.get(prefix) == Some(uri) {
            continue;
        }
        if prefix.is_empty() {
            out.push_str(" xmlns=\"");
        } else {
            out.push_str(" xmlns:");
            out.push_str(prefix);
            out.push_str("=\"");
        }
        escape_attribute(uri, out);
        out.push('"');
    }
    for attribute in attributes(element, apex_of_subset)? {
        out.push(' ');
        out.push_str(attribute.name);
        out.push_str("=\"");
        escape_attribute(attribute.value, out);
        out.push('"');
    }
    out.push('>');
    Ok(())
}

fn close_tag(element: Node<'_, '_>, out: &mut String) -> Result<(), Unrepresentable> {
    out.push_str("</");
    out.push_str(qualified_name(element)?);
    out.push('>');
    Ok(())
}

/// Renders the subtree of `apex` (an element, or the document root for a whole document),
/// leaving out `excluded` and everything under it.
fn render(
    apex: Node<'_, '_>,
    excluded: Option<Node<'_, '_>>,
    out: &mut String,
) -> Result<(), Unrepresentable> {
    let subset = apex.is_element();
    // An explicit stack instead of recursion: (node, entering).
    let mut stack = vec![(apex, true)];
    while let Some((node, entering)) = stack.pop() {
        if Some(node) == excluded {
            continue;
        }
        match node.node_type() {
            NodeType::Element if entering => {
                let parent = if node == apex {
                    None
                } else {
                    node.parent_element()
                };
                open_tag(node, parent, subset && node == apex, out)?;
                stack.push((node, false));
                let children: Vec<_> = node.children().collect();
                stack.extend(children.into_iter().rev().map(|child| (child, true)));
            }
            NodeType::Element => close_tag(node, out)?,
            NodeType::Text => escape_text(node.text().unwrap_or_default(), out),
            NodeType::PI => {
                let in_document = node.parent().is_some_and(|parent| parent.is_root());
                if in_document && node.prev_siblings().skip(1).any(|n| n.is_element()) {
                    out.push('\n');
                }
                processing_instruction(node, out);
                if in_document && node.next_siblings().skip(1).any(|n| n.is_element()) {
                    out.push('\n');
                }
            }
            NodeType::Comment => {}
            NodeType::Root => {
                let children: Vec<_> = node.children().collect();
                stack.extend(children.into_iter().rev().map(|child| (child, true)));
            }
        }
    }
    Ok(())
}

/// Canonical XML 1.0 (without comments) of `apex`'s subtree, or of the whole document when `apex`
/// is the document root, with `excluded` left out.
pub(crate) fn canonicalize(
    apex: Node<'_, '_>,
    excluded: Option<Node<'_, '_>>,
) -> Result<String, Unrepresentable> {
    let mut out = String::with_capacity(apex.range().len());
    render(apex, excluded, &mut out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use roxmltree::Document as Xml;

    use super::*;

    fn whole(input: &str) -> String {
        let xml = Xml::parse(input).unwrap();
        canonicalize(xml.root(), None).unwrap()
    }

    fn subset(input: &str, name: &str) -> String {
        let xml = Xml::parse(input).unwrap();
        let apex = xml
            .descendants()
            .find(|node| node.is_element() && node.tag_name().name() == name)
            .unwrap();
        canonicalize(apex, None).unwrap()
    }

    // W3C Canonical XML 1.0, section 3.1 "PIs, Comments, and Outside of Document Element".
    // The DOCTYPE (`<!DOCTYPE doc SYSTEM "doc.dtd">`) is left out: the kernel never parses a DTD,
    // and C14N drops it from the output anyway.
    #[test]
    fn w3c_3_1_pis_comments_and_outside_of_the_document_element() {
        let input = "<?xml version=\"1.0\"?>\n\n<?xml-stylesheet   href=\"doc.xsl\"\n   type=\"text/xsl\"   ?>\n\n\n<doc>Hello, world!<!-- Comment 1 --></doc>\n\n<?pi-without-data     ?>\n\n<!-- Comment 2 -->\n\n<!-- Comment 3 -->";
        let expected = "<?xml-stylesheet href=\"doc.xsl\"\n   type=\"text/xsl\"   ?>\n<doc>Hello, world!</doc>\n<?pi-without-data?>";

        assert_eq!(whole(input), expected);
    }

    // W3C 3.2 "Whitespace in Document Content": the canonical form equals the input.
    #[test]
    fn w3c_3_2_whitespace_in_document_content() {
        let input = "<doc>\n   <clean>   </clean>\n   <dirty>   A   B   </dirty>\n   <mixed>\n      A\n      <clean>   </clean>\n      B\n      <dirty>   A   B   </dirty>\n      C\n   </mixed>\n</doc>";

        assert_eq!(whole(input), input);
    }

    // W3C 3.3 "Start and End Tags". The DTD only supplies `attr="default"` on `e9`, so the input
    // writes it explicitly; the expected output is the recommendation's, byte for byte.
    #[test]
    fn w3c_3_3_start_and_end_tags() {
        let input = r#"<doc>
   <e1   />
   <e2   ></e2>
   <e3   name = "elem3"   id="elem3"   />
   <e4   name="elem4"   id="elem4"   ></e4>
   <e5 a:attr="out" b:attr="sorted" attr2="all" attr="I'm"
      xmlns:b="http://www.ietf.org"
      xmlns:a="http://www.w3.org"
      xmlns="http://example.org"/>
   <e6 xmlns="" xmlns:a="http://www.w3.org">
      <e7 xmlns="http://www.ietf.org">
         <e8 xmlns="" xmlns:a="http://www.w3.org">
            <e9 xmlns="" xmlns:a="http://www.ietf.org" attr="default"/>
         </e8>
      </e7>
   </e6>
</doc>"#;
        let expected = r#"<doc>
   <e1></e1>
   <e2></e2>
   <e3 id="elem3" name="elem3"></e3>
   <e4 id="elem4" name="elem4"></e4>
   <e5 xmlns="http://example.org" xmlns:a="http://www.w3.org" xmlns:b="http://www.ietf.org" attr="I'm" attr2="all" b:attr="sorted" a:attr="out"></e5>
   <e6 xmlns:a="http://www.w3.org">
      <e7 xmlns="http://www.ietf.org">
         <e8 xmlns="">
            <e9 xmlns:a="http://www.ietf.org" attr="default"></e9>
         </e8>
      </e7>
   </e6>
</doc>"#;

        assert_eq!(whole(input), expected);
    }

    // W3C 3.4 "Character Modifications and Character References". Without the DTD, `normNames`
    // and `normId` are CDATA attributes, so they normalize like `norm` (the recommendation's
    // NMTOKENS/ID collapsing needs the DTD, which the kernel never reads). Every other line is
    // the recommendation's expected output.
    #[test]
    fn w3c_3_4_character_modifications_and_character_references() {
        let input = "<doc>\n   <text>First line&#x0d;&#10;Second line</text>\n   <value>&#x32;</value>\n   <compute><![CDATA[value>\"0\" && value<\"10\" ?\"valid\":\"error\"]]></compute>\n   <compute expr='value>\"0\" &amp;&amp; value&lt;\"10\" ?\"valid\":\"error\"'>valid</compute>\n   <norm attr=' &apos;   &#x20;&#13;&#xa;&#9;   &apos; '/>\n   <normNames attr='   A   &#x20;&#13;&#xa;&#9;   B   '/>\n   <normId id=' &apos;   &#x20;&#13;&#xa;&#9;   &apos; '/>\n</doc>";
        let expected = "<doc>\n   <text>First line&#xD;\nSecond line</text>\n   <value>2</value>\n   <compute>value&gt;\"0\" &amp;&amp; value&lt;\"10\" ?\"valid\":\"error\"</compute>\n   <compute expr=\"value>&quot;0&quot; &amp;&amp; value&lt;&quot;10&quot; ?&quot;valid&quot;:&quot;error&quot;\">valid</compute>\n   <norm attr=\" '    &#xD;&#xA;&#x9;   ' \"></norm>\n   <normNames attr=\"   A    &#xD;&#xA;&#x9;   B   \"></normNames>\n   <normId id=\" '    &#xD;&#xA;&#x9;   ' \"></normId>\n</doc>";

        assert_eq!(whole(input), expected);
    }

    // W3C 3.6 "UTF-8 Encoding": the output is UTF-8 whatever the declaration says.
    #[test]
    fn w3c_3_6_utf8_encoding() {
        let input = "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\n<doc>&#169;</doc>";
        let output = whole(input);

        assert_eq!(output, "<doc>\u{a9}</doc>");
        assert_eq!(output.as_bytes(), b"<doc>\xC2\xA9</doc>");
    }

    #[test]
    fn attribute_values_keep_tab_newline_and_cr_references() {
        let input = "<r><e a=\"x&#9;y&#10;z&#13;w\" b=\"lit\teral\nline\"/></r>";

        assert_eq!(
            subset(input, "e"),
            "<e a=\"x&#x9;y&#xA;z&#xD;w\" b=\"lit eral line\"></e>"
        );
    }

    #[test]
    fn text_escapes_cr_greater_than_and_ampersand() {
        let input = "<r><e>a&#xD;b &gt; c &amp; d &lt; e\r\nf</e></r>";

        assert_eq!(
            subset(input, "e"),
            "<e>a&#xD;b &gt; c &amp; d &lt; e\nf</e>"
        );
    }

    #[test]
    fn comments_are_dropped_and_whitespace_is_kept() {
        let input = "<r><e> a <!-- note --> b\n  <f/>\t</e></r>";

        assert_eq!(subset(input, "e"), "<e> a  b\n  <f></f>\t</e>");
    }

    #[test]
    fn the_apex_inherits_xml_attributes_and_keeps_its_own() {
        let input = r#"<r xml:lang="pt" xml:space="preserve"><m xml:lang="en"><e xml:space="default" a="1"><f/></e></m></r>"#;

        assert_eq!(
            subset(input, "e"),
            r#"<e a="1" xml:lang="en" xml:space="default"><f></f></e>"#
        );
    }

    #[test]
    fn the_apex_renders_every_in_scope_namespace_even_unused_ones() {
        let input = r#"<r xmlns="urn:d" xmlns:u="urn:unused" xmlns:x="urn:x"><e x:a="1"><f xmlns:u="urn:unused"/></e></r>"#;

        assert_eq!(
            subset(input, "e"),
            r#"<e xmlns="urn:d" xmlns:u="urn:unused" xmlns:x="urn:x" x:a="1"><f></f></e>"#
        );
    }

    #[test]
    fn an_undeclared_default_namespace_is_rendered_only_where_it_changes() {
        let input = r#"<r xmlns="urn:d"><e><f xmlns=""><g xmlns=""/></f><h/></e></r>"#;

        assert_eq!(
            subset(input, "e"),
            r#"<e xmlns="urn:d"><f xmlns=""><g></g></f><h></h></e>"#
        );
        assert_eq!(
            subset(r#"<r><e xmlns=""/></r>"#, "e"),
            "<e></e>",
            "no xmlns=\"\" on an apex without a default namespace"
        );
    }

    #[test]
    fn prefixed_names_keep_their_source_prefix() {
        let input = r#"<ds:Signature xmlns:ds="http://www.w3.org/2000/09/xmldsig#"><ds:SignedInfo Id="s"/></ds:Signature>"#;

        assert_eq!(
            subset(input, "SignedInfo"),
            r#"<ds:SignedInfo xmlns:ds="http://www.w3.org/2000/09/xmldsig#" Id="s"></ds:SignedInfo>"#
        );
    }

    #[test]
    fn the_excluded_element_is_left_out_with_its_subtree() {
        let input = "<r><a>1</a><s><t>2</t></s><b>3</b></r>";
        let xml = Xml::parse(input).unwrap();
        let excluded = xml
            .descendants()
            .find(|node| node.tag_name().name() == "s")
            .unwrap();

        assert_eq!(
            canonicalize(xml.root_element(), Some(excluded)).unwrap(),
            "<r><a>1</a><b>3</b></r>"
        );
    }

    #[test]
    fn processing_instructions_inside_the_subset_are_kept() {
        assert_eq!(
            subset("<r><e><?p  data ?><?q?></e></r>", "e"),
            "<e><?p data ?><?q?></e>"
        );
    }
}
